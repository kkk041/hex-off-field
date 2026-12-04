use reqwest::{Client, Response};
use serde_json::{Value, json};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

use crate::{
    api,
    store::{Store, now},
};

struct Api {
    client: Client,
    url: String,
}

impl Api {
    async fn call(&self, path: &str, body: Option<Value>, cookie: &str, bearer: &str) -> Response {
        let url = format!("{}/api{path}", self.url);
        let request = match body {
            Some(body) => self.client.post(url).json(&body),
            None => self.client.get(url),
        };
        request
            .header("cookie", cookie)
            .bearer_auth(bearer)
            .send()
            .await
            .unwrap()
    }

    async fn state(&self, cookie: &str) -> Value {
        self.call("/state", None, cookie, "")
            .await
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    async fn post(&self, path: &str, body: Value, cookie: &str) -> Response {
        self.call(path, Some(body), cookie, "").await
    }

    async fn bearer(&self, path: &str, body: Option<Value>, token: &str) -> Response {
        self.call(path, body, "", token).await
    }

    async fn pair(&self, cookie: &str, puuid: &str, name: &str) -> (String, Value) {
        let code: Value = self
            .post("/collector/auto-pair-code", json!({}), cookie)
            .await
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let payload = json!({"code":code["code"], "identity":{"puuid":puuid,"gameName":name,"tagLine":"CN1"}});
        let token: Value = self
            .post("/collector/pair", payload.clone(), "")
            .await
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        (token["token"].as_str().unwrap().to_owned(), payload)
    }
}

const LEGACY_HASH: &str = "00112233445566778899aabbccddeeff:b6758039ef898cc0fc5bb22a9ce9d467afe0cd8ffcc4d07933d0da17e01eff393d4994011b53a8bae7fbb63f09faa38b30fcfead9f227c76697451c3f846d3e6";

#[tokio::test]
async fn room_draft_refreshes_each_slot_once_and_locks_current_cards() {
    use std::collections::HashSet;

    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("draft.sqlite")).await.unwrap();
    let mut users = Vec::new();
    for index in 1..=3 {
        let user = store
            .register(&format!("draft_{index}"), "玩家", LEGACY_HASH)
            .await
            .unwrap();
        let secret = format!("{index:064x}");
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&secret));
        store
            .add_session(&hash, user.id, now() + 600_000)
            .await
            .unwrap();
        users.push((user.id, format!("tongzhuo_session={secret}")));
    }
    let [(host_id, host), (guest_id, guest), (late_id, late)] = users.as_slice() else {
        unreachable!()
    };
    store.create_room(*host_id).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api {
        client: Client::new(),
        url: format!("http://{}", listener.local_addr().unwrap()),
    };
    let router = api::router(store.clone(), false, false);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let room = api.state(host).await["room"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    store.join_room(*guest_id, &room).await.unwrap();
    let start = json!({"roomCode":room, "previousRoundId":null});
    assert_eq!(
        api.post("/rooms/draft/start", start.clone(), guest)
            .await
            .status(),
        403
    );
    let before = now();
    let opened: Value = api
        .post("/rooms/draft/start", start.clone(), host)
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let draft = &opened["room"]["draft"];
    let id = draft["id"].as_i64().unwrap();
    assert_eq!(draft["participants"], 2);
    assert!((before + 60_000..=now() + 60_000).contains(&draft["deadlineAt"].as_i64().unwrap()));
    assert_eq!(
        api.post("/rooms/draft/start", start, host).await.status(),
        409
    );

    store.join_room(*late_id, &room).await.unwrap();
    assert!(
        api.state(late).await["room"]["draft"]["options"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let mut seen = HashSet::new();
    for option in draft["options"].as_array().unwrap() {
        assert!(seen.insert(option["card"]["id"].as_str().unwrap().to_owned()));
    }
    assert_eq!(seen.len(), 3);
    let mut current = draft.clone();
    for slot in 0..3 {
        let previous_card = current["options"][slot]["card"]["id"].clone();
        let payload = json!({"roundId":id,"slot":slot,"cardId":previous_card});
        let refreshed: Value = api
            .post("/rooms/draft/refresh", payload.clone(), host)
            .await
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let after = &refreshed["room"]["draft"];
        assert_eq!(after["deadlineAt"], draft["deadlineAt"]);
        for other in (0..3).filter(|&other| other != slot) {
            assert_eq!(after["options"][other], current["options"][other]);
        }
        assert!(
            seen.insert(
                after["options"][slot]["card"]["id"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            )
        );
        assert_eq!(after["options"][slot]["refreshed"], true);
        assert_eq!(
            api.post("/rooms/draft/pick", payload, host).await.status(),
            409
        );
        let replay =
            json!({"roundId":id,"slot":slot,"cardId":after["options"][slot]["card"]["id"]});
        assert_eq!(
            api.post("/rooms/draft/refresh", replay.clone(), host)
                .await
                .status(),
            409
        );
        assert_eq!(
            api.post("/rooms/draft/pick", replay, late).await.status(),
            403
        );
        current = after.clone();
    }
    assert_eq!(seen.len(), 6);
    assert_eq!(
        api.state(host).await["room"]["draft"]["options"],
        current["options"]
    );
    let payload = json!({"roundId":id,"slot":1,"cardId":current["options"][1]["card"]["id"]});
    let locked: Value = api
        .post("/rooms/draft/pick", payload.clone(), host)
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(locked["room"]["draft"]["selectedSlot"], 1);
    let shared = api.state(guest).await["room"]["draft"].clone();
    assert_eq!(
        shared["selections"],
        json!([{"userId":host_id,"card":current["options"][1]["card"],"automatic":false}])
    );
    assert_eq!(
        api.state(late).await["room"]["draft"]["selections"],
        shared["selections"]
    );
    assert_eq!(
        api.post("/rooms/draft/pick", payload, host).await.status(),
        409
    );
    let next = json!({"roomCode":room,"previousRoundId":id});
    assert_eq!(
        api.post("/rooms/draft/start", next.clone(), host)
            .await
            .status(),
        409
    );

    let waiting = api.state(guest).await["room"]["draft"].clone();
    sqlx::query("UPDATE hex_rounds SET deadline_at = ? WHERE id = ?")
        .bind(now() - 1)
        .bind(id)
        .execute(&store.0)
        .await
        .unwrap();
    let late_pick = json!({"roundId":id,"slot":0,"cardId":waiting["options"][0]["card"]["id"]});
    assert_eq!(
        api.post("/rooms/draft/pick", late_pick, guest)
            .await
            .status(),
        409
    );
    crate::draft::settle_expired(&store).await.unwrap();
    let auto = api.state(guest).await["room"]["draft"].clone();
    assert_eq!(auto["automatic"], true);
    assert_eq!(auto["locked"], 2);
    assert!((0..3).contains(&auto["selectedSlot"].as_i64().unwrap()));
    assert_eq!(auto["options"], waiting["options"]);
    let guest_slot = auto["selectedSlot"].as_u64().unwrap() as usize;
    assert!(
        api.state(host).await["room"]["draft"]["selections"]
            .as_array()
            .unwrap()
            .contains(&json!({
                "userId":guest_id,"card":waiting["options"][guest_slot]["card"],"automatic":true
            }))
    );
    crate::draft::settle_expired(&store).await.unwrap();
    assert_eq!(
        api.state(guest).await["room"]["draft"]["selectedSlot"],
        auto["selectedSlot"]
    );
    assert_eq!(api.state(host).await["room"]["draft"]["automatic"], false);
    assert_eq!(
        api.post("/rooms/draft/start", next, host).await.status(),
        200
    );
    assert_eq!(
        api.state(guest).await["room"]["draft"]["selections"],
        json!([])
    );
    assert_eq!(
        api.state(late).await["room"]["draft"]["options"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

fn game(code: &Value) -> Value {
    let players: Vec<_> = (1..=10).map(|id| json!({
        "participantId": id, "puuid": format!("lcu-{id}"), "gameName": format!("玩家{id}"), "championId": id,
        "teamId": if id <= 5 { 100 } else { 200 },
        "stats": { "totalDamageDealtToChampions": id * 1000, "totalHeal": id * 150, "totalDamageTaken": id * 2000,
           "kills": id, "deaths": 4, "assists": 3, "totalMinionsKilled": id * 20 }
    })).collect();
    json!({"roomCode":code, "platformId":"HN1", "gameId":"301056769722", "startedAt":now()-1_800_000,
        "gameDuration":1200, "gameMode":"CLASSIC", "mapId":11, "queueId":420, "winningTeamId":100,"players":players})
}

#[tokio::test]
async fn migrate_legacy_identities_and_report_a_room_match() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.sqlite");
    let options = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    let mut legacy = SqliteConnection::connect_with(&options).await.unwrap();
    sqlx::raw_sql(include_str!("../migrations/202612030001_baseline.sql"))
        .execute(&mut legacy)
        .await
        .unwrap();
    let tokens: Vec<_> = (1..=7)
        .map(|id| format!("tongzhuo_session={id:064x}"))
        .collect();
    for (index, token) in tokens.iter().enumerate() {
        let id = index as i64 + 1;
        sqlx::query("INSERT INTO users VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(format!("legacy_{id}"))
            .bind(format!("成员 {id}"))
            .bind(LEGACY_HASH)
            .execute(&mut legacy)
            .await
            .unwrap();
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(
            token.split_once('=').unwrap().1,
        ));
        sqlx::query("INSERT INTO sessions VALUES (?, ?, ?)")
            .bind(hash)
            .bind(id)
            .bind(now() + 60_000)
            .execute(&mut legacy)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO rooms VALUES (1, 'ABC234', 1)")
        .execute(&mut legacy)
        .await
        .unwrap();
    sqlx::query("INSERT INTO members VALUES (1, 1, 1, 54321)")
        .execute(&mut legacy)
        .await
        .unwrap();
    legacy.close().await.unwrap();
    let partial_store = Store::open(&path).await.unwrap();
    sqlx::query("UPDATE users SET pending_name='房主',pending_tag='CN1', pending_request=lower(hex(randomblob(16))) WHERE id=1")
        .execute(&partial_store.0).await.unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api {
        client: Client::new(),
        url: format!("http://{}", listener.local_addr().unwrap()),
    };
    let router = api::router(partial_store.clone(), false, false);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (owner, member, _) = (&tokens[0], &tokens[1], &tokens[2]);

    let login = api
        .post(
            "/auth/login",
            json!({"username":"legacy_1","password":"legacy-password"}),
            "",
        )
        .await;
    assert_eq!(login.status(), 200);
    assert_eq!(api.state(owner).await["user"]["pendingRiotId"], "房主#CN1");
    assert_eq!(api.state(owner).await["collectorStatus"], "unpaired");
    let fresh_room: Value = api
        .post("/rooms", json!({}), &tokens[6])
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(fresh_room["room"]["ownerId"], 7);
    assert_eq!(fresh_room["room"]["members"][0]["identityVerified"], false);
    assert_eq!(
        api.post("/rooms/leave", json!({}), &tokens[6])
            .await
            .status(),
        200
    );
    assert_eq!(
        api.post("/rooms/join", json!({"code":"ABC234"}), member)
            .await
            .status(),
        200
    );
    assert_eq!(
        api.post("/rooms/leave", json!({}), member).await.status(),
        200
    );
    assert_eq!(api.post("/rooms", json!({}), "").await.status(), 401);
    assert_eq!(
        api.post("/rooms/join", json!({"code":"ABC234"}), "")
            .await
            .status(),
        401
    );

    assert_eq!(
        api.post("/collector/auto-pair-code", json!({}), member)
            .await
            .status(),
        403
    );
    let (token, used_pairing) = api.pair(owner, "lcu-1", "房主").await;
    assert_eq!(
        api.post("/collector/pair", used_pairing, "").await.status(),
        401
    );
    let host = api.state(owner).await;
    assert_eq!(host["user"]["riotId"], "房主#CN1");
    assert_eq!(host["collectorStatus"], "ready");
    assert_eq!(host["room"]["members"][0]["joinedAt"], 54321);
    assert!(host["user"].get("puuid").is_none());
    let personal_game = json!({"platformId":"HN10", "gameId":"98765", "startedAt":now()-1800000,
        "gameMode":"KIWI", "duration":900, "queueId":2400,
        "players":[{"participantId":1, "teamId":100, "puuid":"lcu-1", "riotId":"房主#CN1", "championId":79,
        "spells":[4,32], "win":true, "stats":{"totalHeal":77406,"item0":3157,"playerAugment1":1388}}]});
    assert_eq!(
        api.bearer("/collector/history", Some(personal_game), &token)
            .await
            .status(),
        204
    );
    let details: Value = api
        .call("/history/HN10/98765", None, owner, "")
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(details["players"][0]["stats"]["playerAugment1"], 1388);
    assert_eq!(details["players"][0]["own"], true);
    assert!(details["players"][0].get("puuid").is_none());
    assert_eq!(
        api.call("/history/HN10/98765", None, member, "")
            .await
            .status(),
        404
    );
    let active_code: Value = api
        .post("/collector/auto-pair-code", json!({}), owner)
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(api.post("/collector/pair", json!({"code":active_code["code"], "identity":{"puuid":"lcu-1","gameName":"房主","tagLine":"CN1"}}), "").await.status(), 403);
    for status in ["waitingForLol", "accountMismatch", "ready"] {
        assert_eq!(
            api.bearer(
                "/collector/heartbeat",
                Some(json!({"status": status})),
                &token
            )
            .await
            .status(),
            204
        );
        assert_eq!(api.state(owner).await["collectorStatus"], status);
        assert_eq!(api.state(member).await["collectorStatus"], "unpaired");
    }
    sqlx::query("UPDATE collectors SET heartbeat_at = ? WHERE user_id = 1")
        .bind(now() - 31_000)
        .execute(&partial_store.0)
        .await
        .unwrap();
    assert_eq!(api.state(owner).await["collectorStatus"], "offline");

    for (index, cookie) in tokens.iter().enumerate().skip(1) {
        assert_eq!(
            api.post(
                "/profile/riot-id",
                json!({"riotId":format!("队友{}#CN1", index+1)}),
                cookie
            )
            .await
            .status(),
            200
        );
    }
    let mut joins = tokio::task::JoinSet::new();
    for (index, cookie) in tokens.iter().enumerate().skip(1) {
        let client = Api {
            client: api.client.clone(),
            url: api.url.clone(),
        };
        let cookie = cookie.clone();
        joins.spawn(async move {
            (
                index,
                client
                    .post("/rooms/join", json!({"code":"abc234"}), &cookie)
                    .await
                    .status(),
            )
        });
    }
    let mut admitted = Vec::new();
    while let Some(join) = joins.join_next().await {
        let (index, status) = join.unwrap();
        if status == 200 {
            admitted.push(index);
        } else {
            assert_eq!(status, 409);
        }
    }
    assert_eq!(admitted.len(), 4);

    let queue: Value = api
        .bearer("/collector/pending", None, &token)
        .await
        .json()
        .await
        .unwrap();
    let first = &queue["members"][0];
    let index = first["userId"].as_u64().unwrap() as usize;
    assert_eq!(
        api.state(&tokens[index - 1]).await["room"]["code"],
        "ABC234"
    );
    assert_eq!(
        api.state(&tokens[index - 1]).await["user"]["riotId"],
        Value::Null
    );
    let identity = json!({"userId":index,"requestId":first["requestId"],
        "identity":{"puuid":"lcu-2","gameName":first["gameName"],"tagLine":first["tagLine"]}});
    let report = game(&host["room"]["code"]);
    assert_eq!(
        api.bearer("/match/report", Some(report.clone()), "")
            .await
            .status(),
        401
    );
    let mut wrong_room = report.clone();
    wrong_room["roomCode"] = json!("QWE234");
    assert_eq!(
        api.bearer("/match/report", Some(wrong_room), &token)
            .await
            .status(),
        403
    );
    let mut missing_owner = report.clone();
    missing_owner["players"][0]["puuid"] = json!("other-host");
    assert_eq!(
        api.bearer("/match/report", Some(missing_owner), &token)
            .await
            .status(),
        422
    );
    assert_eq!(
        api.bearer("/collector/identity", Some(identity.clone()), &token)
            .await
            .status(),
        204
    );
    assert_eq!(
        api.bearer("/collector/identity", Some(identity), &token)
            .await
            .status(),
        409
    );

    for (expected, _) in [(false, 1), (true, 2)] {
        let receipt: Value = api
            .bearer("/match/report", Some(report.clone()), &token)
            .await
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(receipt["duplicate"], expected);
    }
    let snapshot_sql = "SELECT member_snapshot FROM room_match";
    let snapshot: String = sqlx::query_scalar(snapshot_sql)
        .fetch_one(&partial_store.0)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&snapshot)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM match_player")
            .fetch_one(&partial_store.0)
            .await
            .unwrap(),
        10
    );

    let opened: Value = api
        .post("/rooms/draft/start", json!({"roomCode":"ABC234"}), owner)
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let round_id = opened["room"]["draft"]["id"].as_i64().unwrap();
    let began = now() - 200_000;
    sqlx::query("UPDATE hex_rounds SET deadline_at = ? WHERE id = ?")
        .bind(began - 1000)
        .bind(round_id)
        .execute(&partial_store.0)
        .await
        .unwrap();
    sqlx::query("UPDATE hex_hands SET selected_slot = 0, locked_at = ?, cards = json_set(cards, '$[0]', 'dmg_001') WHERE round_id = ?")
        .bind(began - 2000).bind(round_id).execute(&partial_store.0).await.unwrap();
    let mut scored = report.clone();
    scored["gameId"] = json!("301056769723");
    scored["queueId"] = json!(2400);
    scored["mapId"] = json!(12);
    scored["gameMode"] = json!("KIWI");
    scored["startedAt"] = json!(began);
    scored["gameDuration"] = json!(180);
    scored["players"][0]["stats"]["totalDamageDealtToChampions"] = json!(25000);
    scored["players"][0]["stats"]["totalHeal"] = json!(5000);
    assert_eq!(
        api.bearer("/match/report", Some(scored.clone()), &token)
            .await
            .status(),
        200
    );
    let room_reader = &tokens[index - 1];
    assert_eq!(
        api.state(room_reader).await["room"]["latestGame"]["gameId"],
        "301056769723"
    );
    let room_result: Value = api
        .call("/rooms/matches/HN1/301056769723", None, room_reader, "")
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        room_result["players"][0]["stats"]["totalDamageDealtToChampions"],
        25000
    );
    assert!(room_result["players"][0].get("puuid").is_none());
    let host_result = &room_result["settlement"]["players"][0];
    assert_eq!(host_result["card"]["id"], "dmg_001");
    assert_eq!(host_result["originalDamage"], 25000);
    assert_eq!(host_result["adjustedDamage"], 27000);
    let outsider = (1..7).find(|index| !admitted.contains(index)).unwrap();
    assert_eq!(
        api.call(
            "/rooms/matches/HN1/301056769723",
            None,
            &tokens[outsider],
            ""
        )
        .await
        .status(),
        404
    );
    assert_eq!(
        api.bearer("/match/report", Some(scored.clone()), &token)
            .await
            .status(),
        200
    );
    scored["gameId"] = json!("301056769724");
    scored["startedAt"] = json!(began + 1000);
    assert_eq!(
        api.bearer("/match/report", Some(scored), &token)
            .await
            .status(),
        200
    );
    let unscored: Value = api
        .call("/rooms/matches/HN1/301056769724", None, room_reader, "")
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(unscored["settlement"].is_null());
    assert_eq!(
        api.post("/rooms/leave", json!({}), owner).await.status(),
        200
    );
    assert_eq!(
        api.bearer("/match/report", Some(report), &token)
            .await
            .status(),
        403
    );
    for index in admitted {
        assert_eq!(
            api.post("/rooms/leave", json!({}), &tokens[index])
                .await
                .status(),
            200
        );
    }
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT member_snapshot FROM room_match WHERE game_id = '301056769722'"
        )
        .fetch_one(&partial_store.0)
        .await
        .unwrap(),
        snapshot
    );
    assert_eq!(
        api.post("/collector/revoke", json!({}), owner)
            .await
            .status(),
        200
    );
    assert_eq!(
        api.bearer("/collector/pending", None, &token)
            .await
            .status(),
        401
    );
    assert_eq!(
        api.bearer(
            "/collector/heartbeat",
            Some(json!({"status":"ready"})),
            &token
        )
        .await
        .status(),
        401
    );
    assert_eq!(api.state(owner).await["collectorStatus"], "unpaired");
}
