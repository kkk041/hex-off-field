use reqwest::{Client, Response};
use serde_json::{Value, json};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

use crate::{
    api,
    store::{Store, StoreError, now},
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
async fn account_mismatch_allows_repair_without_reusing_old_tokens_or_other_identities() {
    use crate::collector::{Identity, LcuStatus, PairScope};

    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("repair.sqlite")).await.unwrap();
    let user = store.register("repair_owner", "房主", LEGACY_HASH).await.unwrap();
    store.create_room(user.id).await.unwrap();
    let identity = Identity {
        puuid: "lcu-owner".into(),
        game_name: "房主".into(),
        tag_line: "CN1".into(),
    };
    store.create_pairing(user.id, "first-code", now() + 60_000, PairScope::Room).await.unwrap();
    store.pair_collector("first-code", "old-token", &identity).await.unwrap();
    store.create_pairing(user.id, "new-code", now() + 60_000, PairScope::Room).await.unwrap();
    assert!(matches!(store.pair_collector("new-code", "new-token", &identity).await, Err(StoreError::CollectorForbidden)));

    store.collector_heartbeat("old-token", LcuStatus::AccountMismatch, None).await.unwrap();
    let other = Identity { puuid: "other-player".into(), game_name: "他人".into(), tag_line: "CN1".into() };
    assert!(matches!(store.pair_collector("new-code", "new-token", &other).await, Err(StoreError::IdentityChanged)));
    store.pair_collector("new-code", "new-token", &identity).await.unwrap();
    assert!(matches!(store.collector_heartbeat("old-token", LcuStatus::Ready, None).await, Err(StoreError::CollectorUnauthorized)));
    store.collector_heartbeat("new-token", LcuStatus::Ready, None).await.unwrap();
    assert!(matches!(store.pair_collector("new-code", "third-token", &identity).await, Err(StoreError::CollectorUnauthorized)));
}

#[tokio::test]
async fn room_invitations_keep_permissions_capacity_and_idempotency() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("invitations.sqlite")).await.unwrap();
    let mut users = Vec::new();
    for index in 0..8 {
        users.push(store.register(&format!("invite_{index}"), &format!("队友{index}"), LEGACY_HASH).await.unwrap());
    }
    let owner = &users[0];
    store.create_room(owner.id).await.unwrap();
    let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
        .bind(owner.id).fetch_one(&store.0).await.unwrap();
    assert!(matches!(store.invite_to_room(owner.id, users[1].friend_id).await, Err(StoreError::RoomInviteForbidden)));
    for user in &users[1..] {
        store.request_friend(owner.id, user.friend_id).await.unwrap();
        store.respond_friend(user.id, owner.friend_id, true).await.unwrap();
    }
    for user in &users[1..4] { store.join_room(user.id, &code).await.unwrap(); }
    for user in &users[4..] { store.invite_to_room(owner.id, user.friend_id).await.unwrap(); }
    store.invite_to_room(owner.id, users[4].friend_id).await.unwrap();
    let a = store.room_invitations(users[4].id).await.unwrap();
    let b = store.room_invitations(users[5].id).await.unwrap();
    assert_eq!(a.len(), 1);
    assert!(matches!(store.respond_room_invitation(users[5].id, a[0].id, true).await, Err(StoreError::RoomInviteExpired)));
    let (first, second) = tokio::join!(
        store.respond_room_invitation(users[4].id, a[0].id, true),
        store.respond_room_invitation(users[5].id, b[0].id, true),
    );
    first.unwrap(); second.unwrap();
    let members: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM members").fetch_one(&store.0).await.unwrap();
    let spectators: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM room_spectators").fetch_one(&store.0).await.unwrap();
    assert_eq!((members, spectators), (5, 1));
    store.respond_room_invitation(users[4].id, a[0].id, true).await.unwrap();
    store.respond_room_invitation(users[5].id, b[0].id, true).await.unwrap();
    let remaining = store.room_invitations(users[6].id).await.unwrap();
    store.create_room(users[6].id).await.unwrap();
    assert!(matches!(store.respond_room_invitation(users[6].id, remaining[0].id, true).await, Err(StoreError::AlreadyInRoom)));
    store.leave_room(users[6].id).await.unwrap();
    sqlx::query("UPDATE room_invitations SET expires_at=0 WHERE id=?").bind(remaining[0].id).execute(&store.0).await.unwrap();
    assert!(store.room_invitations(users[6].id).await.unwrap().is_empty());
    assert!(matches!(store.respond_room_invitation(users[6].id, remaining[0].id, true).await, Err(StoreError::RoomInviteExpired)));
    let last = store.room_invitations(users[7].id).await.unwrap();
    store.leave_room(owner.id).await.unwrap();
    assert!(store.room_invitations(users[7].id).await.unwrap().is_empty());
    assert!(matches!(store.respond_room_invitation(users[7].id, last[0].id, true).await, Err(StoreError::RoomInviteExpired)));
}

#[tokio::test]
async fn friend_presence_expires_and_is_only_shared_with_accepted_friends() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("presence.sqlite")).await.unwrap();
    let owner = store.register("presence_a", "甲", LEGACY_HASH).await.unwrap();
    let guest = store.register("presence_b", "乙", LEGACY_HASH).await.unwrap();
    store.add_session("presence-test", guest.id, now() + 600_000).await.unwrap();
    store.touch_presence("presence-test").await.unwrap();
    assert!(store.search_friends(owner.id, "乙").await.unwrap()[0].online.is_none());
    store.request_friend(owner.id, guest.friend_id).await.unwrap();
    assert!(store.friend_overview(owner.id).await.unwrap().outgoing[0].online.is_none());
    store.respond_friend(guest.id, owner.friend_id, true).await.unwrap();
    store.create_room(guest.id).await.unwrap();
    let overview = store.friend_overview(owner.id).await.unwrap();
    assert_eq!(overview.friends[0].online, Some(true));
    assert_eq!(overview.friends[0].activity.as_deref(), Some("inRoom"));
    sqlx::query("UPDATE sessions SET last_seen_at=0").execute(&store.0).await.unwrap();
    assert_eq!(store.friend_overview(owner.id).await.unwrap().friends[0].online, Some(false));
}

#[tokio::test]
async fn room_invitation_api_requires_login_and_accepts_for_recipient_only() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("invite-api.sqlite")).await.unwrap();
    let owner = store.register("invite_api_a", "甲", LEGACY_HASH).await.unwrap();
    let guest = store.register("invite_api_b", "乙", LEGACY_HASH).await.unwrap();
    let mut cookies = Vec::new();
    for (index, id) in [owner.id, guest.id].into_iter().enumerate() {
        let secret = format!("{:064x}", index + 31);
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&secret));
        store.add_session(&hash, id, now() + 600_000).await.unwrap();
        cookies.push(format!("tongzhuo_session={secret}"));
    }
    store.create_room(owner.id).await.unwrap();
    store.request_friend(owner.id, guest.friend_id).await.unwrap();
    store.respond_friend(guest.id, owner.friend_id, true).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api { client: Client::new(), url: format!("http://{}", listener.local_addr().unwrap()) };
    let router = api::router(store.clone(), false, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let body = json!({"friendId":guest.friend_id.to_string()});
    assert_eq!(api.post("/rooms/invite", body.clone(), "").await.status(), 401);
    assert_eq!(api.post("/rooms/invite", body, &cookies[0]).await.status(), 200);
    let state = api.state(&cookies[1]).await;
    let id = state["roomInvitations"][0]["id"].clone();
    assert_eq!(api.post("/rooms/invitations/respond", json!({"invitationId":id,"accept":true}), &cookies[0]).await.status(), 409);
    let response: Value = api.post("/rooms/invitations/respond", json!({"invitationId":id,"accept":true}), &cookies[1]).await
        .error_for_status().unwrap().json().await.unwrap();
    assert_eq!(response["room"]["members"].as_array().unwrap().len(), 2);
    assert!(response["roomInvitations"].as_array().unwrap().is_empty());
    assert_eq!(api.post("/presence", json!({}), &cookies[1]).await.status(), 200);
    assert_eq!(store.friend_overview(owner.id).await.unwrap().friends[0].online, Some(true));

    assert_eq!(api.post("/friends/status", json!({"status":"away","message":"吃饭去了"}), "").await.status(), 401);
    let status: Value = api.post("/friends/status", json!({"status":"away","message":"吃饭去了"}), &cookies[1]).await
        .error_for_status().unwrap().json().await.unwrap();
    assert_eq!(status["status"], "away");
    let grouped: Value = api.post("/friends/groups", json!({"name":"大乱斗"}), &cookies[0]).await
        .error_for_status().unwrap().json().await.unwrap();
    let group = grouped["groups"][0]["id"].clone();
    assert!(group.is_number());
    let noted: Value = api.post("/friends/preferences", json!({"friendId":guest.friend_id.to_string(),"note":"好兄弟","groupId":group}), &cookies[0]).await
        .error_for_status().unwrap().json().await.unwrap();
    assert_eq!(noted["friends"][0]["note"], "好兄弟");
    assert_eq!(noted["friends"][0]["groupId"], group);
    assert_eq!(noted["friends"][0]["status"], "away");
    assert!(!api.post("/friends/groups", json!({"id":group,"name":null}), &cookies[1]).await.status().is_success());
    let deleted: Value = api.post("/friends/groups", json!({"id":group,"name":null}), &cookies[0]).await
        .error_for_status().unwrap().json().await.unwrap();
    assert!(deleted["groups"].as_array().unwrap().is_empty());
    assert!(deleted["friends"][0]["groupId"].is_null());
}

#[tokio::test]
async fn friend_notes_groups_and_status_are_private_validated_and_persistent() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("friend-settings.sqlite")).await.unwrap();
    let a = store.register("friend_setting_a", "甲", LEGACY_HASH).await.unwrap();
    let b = store.register("friend_setting_b", "乙", LEGACY_HASH).await.unwrap();
    store.request_friend(a.id, b.friend_id).await.unwrap();
    store.respond_friend(b.id, a.friend_id, true).await.unwrap();
    store.save_friend_group(a.id, None, Some("开黑队")).await.unwrap();
    let group = store.friend_overview(a.id).await.unwrap().groups[0].id;
    store.save_friend_preference(a.id, b.friend_id, "布鲁斯", Some(group)).await.unwrap();
    let overview = store.friend_overview(a.id).await.unwrap();
    assert_eq!(overview.friends[0].note, "布鲁斯");
    assert_eq!(overview.friends[0].group_id, Some(group));
    assert!(store.friend_overview(b.id).await.unwrap().friends[0].note.is_empty());
    assert!(store.friend_overview(b.id).await.unwrap().groups.is_empty());
    assert!(store.save_friend_preference(b.id, a.friend_id, "偷用分组", Some(group)).await.is_err());
    assert!(store.save_friend_group(b.id, Some(group), None).await.is_err());
    assert!(store.save_friend_group(a.id, None, Some("\n")).await.is_err());
    store.save_friend_group(a.id, Some(group), Some("大乱斗")).await.unwrap();
    assert_eq!(store.friend_overview(a.id).await.unwrap().groups[0].name, "大乱斗");
    store.set_friend_status(b.id, "away", "吃饭去了").await.unwrap();
    assert_eq!(store.friend_overview(a.id).await.unwrap().friends[0].status.as_deref(), Some("away"));
    assert!(store.set_friend_status(b.id, "invented", "").await.is_err());
    store.save_friend_group(a.id, Some(group), None).await.unwrap();
    assert_eq!(store.friend_overview(a.id).await.unwrap().friends[0].group_id, None);
    store.remove_friend(a.id, b.friend_id).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM friend_preferences").fetch_one(&store.0).await.unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn only_room_owner_can_kick_a_current_teammate_without_erasing_hands() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("kick.sqlite")).await.unwrap();
    let mut users = Vec::new();
    for index in 1..=4 {
        let user = store
            .register(
                &format!("kick_{index}"),
                &format!("队员{index}"),
                LEGACY_HASH,
            )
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
    let [
        (owner_id, owner),
        (guest_id, guest),
        (other_id, other),
        (outsider_id, outsider),
    ] = users.as_slice()
    else {
        unreachable!()
    };
    store.create_room(*owner_id).await.unwrap();
    store.create_room(*outsider_id).await.unwrap();
    let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
        .bind(owner_id)
        .fetch_one(&store.0)
        .await
        .unwrap();
    store.join_room(*guest_id, &code).await.unwrap();
    store.join_room(*other_id, &code).await.unwrap();
    // Administrator privileges do not grant control over someone else's room.
    sqlx::query("UPDATE users SET is_admin=1 WHERE id=?")
        .bind(guest_id)
        .execute(&store.0)
        .await
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api {
        client: Client::new(),
        url: format!("http://{}", listener.local_addr().unwrap()),
    };
    let router = api::router(store.clone(), false, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    assert_eq!(api.state(owner).await["room"]["canKickMembers"], true);
    assert_eq!(api.state(guest).await["room"]["canKickMembers"], false);
    assert_eq!(api.call("/updates", None, "", "").await.status(), 401);
    let updates = api.call("/updates", None, guest, "").await;
    assert_eq!(updates.status(), 200);
    assert_eq!(updates.headers()["cache-control"], "no-store");
    let updates = updates.json::<Value>().await.unwrap();
    let published: Value = serde_json::from_str(include_str!("site_updates.json")).unwrap();
    assert_eq!(updates[0]["date"], published[0]["date"]);
    let farewell_path = "/rooms/cities/perfect-farewell";
    let confirmed = json!({"roomCode":code,"confirmed":true});
    assert_eq!(api.post(farewell_path, confirmed.clone(), guest).await.status(), 403);
    assert_eq!(api.post(farewell_path, json!({"roomCode":code,"confirmed":false}), owner).await.status(), 422);
    assert_eq!(api.state(owner).await["room"]["farewellQueued"], false);
    assert_eq!(api.post(farewell_path, confirmed, owner).await.status(), 200);
    assert_eq!(api.state(guest).await["room"]["farewellQueued"], true);
    let room_id = sqlx::query_scalar("SELECT id FROM rooms WHERE owner_id=?")
        .bind(owner_id).fetch_one(&store.0).await.unwrap();
    let mut tx = store.room_write().await.unwrap();
    crate::draft::deal_round(&mut tx, room_id, vec![*owner_id, *guest_id, *other_id], None, false).await.unwrap();
    tx.commit().await.unwrap();
    let farewell = api.state(guest).await;
    assert_eq!(farewell["room"]["farewellQueued"], true);
    assert_eq!(farewell["room"]["draft"]["city"], "perfectFarewell");
    // Reset this independent scenario so the existing kick assertions can start a new draft.
    sqlx::query("DELETE FROM hex_rounds WHERE room_id=?").bind(room_id).execute(&store.0).await.unwrap();
    let kick = json!({"roomCode":code,"userId":guest_id});
    assert_eq!(
        api.post("/rooms/kick", kick.clone(), "").await.status(),
        401
    );
    assert_eq!(
        api.post(
            "/rooms/kick",
            json!({"roomCode":code,"userId":other_id}),
            guest
        )
        .await
        .status(),
        403
    );
    assert_eq!(
        api.post("/rooms/kick", kick.clone(), outsider)
            .await
            .status(),
        404
    );
    assert_eq!(
        api.post(
            "/rooms/kick",
            json!({"roomCode":"WRONG1","userId":guest_id}),
            owner
        )
        .await
        .status(),
        404
    );
    for target in [*owner_id, *outsider_id, 999999] {
        assert_eq!(
            api.post(
                "/rooms/kick",
                json!({"roomCode":code,"userId":target}),
                owner
            )
            .await
            .status(),
            409
        );
    }
    assert_eq!(api.post("/rooms/draft/start", json!({"roomCode":code}), owner).await.status(), 409);
    api.post("/rooms/draft/start", json!({"roomCode":code,"simulation":true}), owner)
        .await
        .error_for_status()
        .unwrap();
    let hands_before: Vec<(i64, i64, String)> =
        sqlx::query_as("SELECT round_id,user_id,cards FROM hex_hands ORDER BY user_id")
            .fetch_all(&store.0)
            .await
            .unwrap();
    let changed: Value = api
        .post("/rooms/kick", kick.clone(), owner)
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(changed["room"]["ownerId"], *owner_id);
    assert_eq!(changed["room"]["members"].as_array().unwrap().len(), 2);
    assert!(api.state(guest).await["room"].is_null());
    assert_eq!(
        api.state(other).await["room"]["members"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        api.call("/rooms/matches", None, guest, "").await.status(),
        404
    );
    let hands_after: Vec<(i64, i64, String)> =
        sqlx::query_as("SELECT round_id,user_id,cards FROM hex_hands ORDER BY user_id")
            .fetch_all(&store.0)
            .await
            .unwrap();
    assert_eq!(hands_before, hands_after);
    assert_eq!(api.post("/rooms/kick", kick, owner).await.status(), 409);
    assert_eq!(
        api.post("/rooms/join", json!({"code":code}), guest)
            .await
            .status(),
        200
    );
    assert_eq!(
        api.state(owner).await["room"]["members"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    let seat = json!({"code":code});
    assert_eq!(api.post("/rooms/spectate", seat.clone(), owner).await.status(), 409);
    for _ in 0..2 {
        assert_eq!(api.post("/rooms/spectate", seat.clone(), other).await.status(), 200);
    }
    assert_eq!(api.state(other).await["room"]["spectating"], true);
    assert_eq!(api.state(owner).await["room"]["spectators"].as_array().unwrap().len(), 1);
    assert_eq!(api.post("/rooms/seat", seat.clone(), other).await.status(), 200);
    assert_eq!(api.state(other).await["room"]["spectating"], false);
    assert_eq!(api.post("/rooms/spectate", seat, other).await.status(), 200);

    let transfer = "/rooms/transfer-owner";
    let target = |id: i64| json!({"roomCode":code,"userId":id});
    assert_eq!(api.post(transfer, target(*owner_id), guest).await.status(), 403);
    for invalid in [*owner_id, *other_id, *outsider_id] {
        assert_eq!(api.post(transfer, target(invalid), owner).await.status(), 409);
    }
    assert_eq!(api.post(transfer, target(*guest_id), owner).await.status(), 200);
    assert_eq!(api.state(owner).await["room"]["canKickMembers"], false);
    assert_eq!(api.state(guest).await["room"]["ownerId"], *guest_id);
    assert_eq!(api.post("/rooms/kick", target(*other_id), owner).await.status(), 403);
    assert_eq!(api.post("/rooms/kick", target(*other_id), guest).await.status(), 200);
    assert!(api.state(other).await["room"].is_null());
    assert_eq!(api.state(guest).await["room"]["spectators"], json!([]));
}

#[tokio::test]
async fn perfect_farewell_binds_to_the_observed_game_and_settles_without_cards() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("farewell.sqlite")).await.unwrap();
    let owner = store.register("farewell_owner", "房主", LEGACY_HASH).await.unwrap();
    let guest = store.register("farewell_guest", "队友", LEGACY_HASH).await.unwrap();
    let owner_secret = "a".repeat(64);
    let guest_secret = "b".repeat(64);
    for (user, secret) in [(&owner, &owner_secret), (&guest, &guest_secret)] {
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(secret));
        store.add_session(&hash, user.id, now() + 60_000).await.unwrap();
    }
    let owner_cookie = format!("tongzhuo_session={owner_secret}");
    store.create_room(owner.id).await.unwrap();
    let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
        .bind(owner.id).fetch_one(&store.0).await.unwrap();
    store.join_room(guest.id, &code).await.unwrap();
    sqlx::query("UPDATE users SET puuid='lcu-2',riot_id='队友',tag_line='CN1' WHERE id=?")
        .bind(guest.id).execute(&store.0).await.unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api { client: Client::new(), url: format!("http://{}", listener.local_addr().unwrap()) };
    let router = api::router(store.clone(), false, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (token, _) = api.pair(&owner_cookie, "lcu-1", "房主").await;

    let mut previous = game(&json!(code));
    previous["gameId"] = json!("9100000001");
    previous["startedAt"] = json!(now() - 7_200_000);
    previous["gameMode"] = json!("KIWI");
    previous["mapId"] = json!(12);
    previous["queueId"] = json!(2400);
    assert_eq!(api.bearer("/match/report", Some(previous), &token).await.status(), 200);

    assert_eq!(api.post(
        "/rooms/cities/perfect-farewell",
        json!({"roomCode":code,"confirmed":true}),
        &owner_cookie,
    ).await.status(), 200);
    assert_eq!(api.state(&owner_cookie).await["room"]["farewellQueued"], true);

    let game_id = "9100000002";
    let heartbeat = json!({"status":"ready","gameflow":{"phase":"InProgress","gameId":game_id}});
    assert_eq!(api.bearer("/collector/heartbeat", Some(heartbeat), &token).await.status(), 204);
    let active = api.state(&owner_cookie).await;
    assert_eq!(active["room"]["farewellQueued"], false);
    assert_eq!(active["room"]["farewellActive"], true);

    let mut current = game(&json!(code));
    current["gameId"] = json!(game_id);
    current["startedAt"] = json!(now() - 1_800_000);
    current["gameMode"] = json!("KIWI");
    current["mapId"] = json!(12);
    current["queueId"] = json!(2400);
    current["players"][0]["stats"]["totalDamageDealtToChampions"] = json!(9_000);
    current["players"][1]["stats"]["totalDamageDealtToChampions"] = json!(6_000);
    assert_eq!(api.bearer("/match/report", Some(current), &token).await.status(), 200);

    let result: String = sqlx::query_scalar("SELECT hex_result FROM room_match WHERE game_id=?")
        .bind(game_id).fetch_one(&store.0).await.unwrap();
    let result: Value = serde_json::from_str(&result).unwrap();
    assert_eq!(result["city"], "perfectFarewell");
    let players = result["players"].as_array().unwrap();
    let owner_result = players.iter().find(|row| row["participantId"] == 1).unwrap();
    let guest_result = players.iter().find(|row| row["participantId"] == 2).unwrap();
    assert_eq!(owner_result["preCityDamage"], 9_000);
    assert_eq!(owner_result["adjustedDamage"], 5_000);
    assert_eq!(owner_result["cityAdjustment"]["previousGames"], 1);
    assert_eq!(guest_result["adjustedDamage"], 4_000);
}

#[tokio::test]
async fn room_host_can_deal_without_a_lol_roster_and_auto_deal_reuses_the_round() {
    use crate::collector::{GamePhase, Gameflow, LcuStatus};
    use crate::draft::{DraftError, StartDraft};
    use crate::store::StoreError;

    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("manual-draft.sqlite")).await.unwrap();
    let host = store.register("manual_host", "房主", LEGACY_HASH).await.unwrap().id;
    let guest = store.register("manual_guest", "队友", LEGACY_HASH).await.unwrap().id;
    let viewer = store.register("manual_viewer", "观众", LEGACY_HASH).await.unwrap().id;
    store.create_room(host).await.unwrap();
    let (room_id, code): (i64, String) = sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
        .bind(host).fetch_one(&store.0).await.unwrap();
    store.join_room(guest, &code).await.unwrap();
    sqlx::query("INSERT INTO room_spectators(user_id,room_id,joined_at) VALUES(?,?,?)")
        .bind(viewer).bind(room_id).bind(now()).execute(&store.0).await.unwrap();
    for (id, puuid) in [(host, "manual-host-puuid"), (guest, "manual-guest-puuid")] {
        sqlx::query("UPDATE users SET puuid=? WHERE id=?").bind(puuid).bind(id)
            .execute(&store.0).await.unwrap();
    }
    sqlx::query("INSERT INTO collectors(user_id,token_hash,puuid) VALUES(?,'manual-token','manual-host-puuid')")
        .bind(host).execute(&store.0).await.unwrap();
    let request = |previous| -> StartDraft {
        serde_json::from_value(json!({"roomCode":code,"previousRoundId":previous,"manual":true})).unwrap()
    };
    assert!(matches!(store.start_draft(guest, request(None)).await, Err(StoreError::Draft(DraftError::OwnerOnly))));
    assert!(matches!(store.start_draft(viewer, request(None)).await, Err(StoreError::RoomMissing)));
    let champ_select = |party_puuids| Some(Gameflow { champions: Default::default(),
        phase: GamePhase::ChampSelect, game_id: None, party_puuids, champ_select_id: Some("90210".into()),
    });
    store.collector_heartbeat("manual-token", LcuStatus::Ready, champ_select(None)).await.unwrap();
    store.start_draft(host, request(None)).await.unwrap();
    let hands: Vec<(i64, i64, String)> = sqlx::query_as("SELECT round_id,user_id,cards FROM hex_hands ORDER BY user_id")
        .fetch_all(&store.0).await.unwrap();
    assert_eq!(hands.iter().map(|h| h.1).collect::<Vec<_>>(), vec![host, guest]);
    let round = hands[0].0;
    sqlx::query("UPDATE hex_hands SET selected_slot=0,locked_at=? WHERE round_id=?")
        .bind(now()).bind(round).execute(&store.0).await.unwrap();
    assert!(matches!(store.start_draft(host, request(Some(round))).await, Err(StoreError::Draft(DraftError::Active))));
    store.collector_heartbeat("manual-token", LcuStatus::Ready,
        champ_select(Some(vec!["manual-host-puuid".into(), "manual-guest-puuid".into()]))).await.unwrap();
    let reused: Vec<(i64, i64, String)> = sqlx::query_as("SELECT round_id,user_id,cards FROM hex_hands ORDER BY user_id")
        .fetch_all(&store.0).await.unwrap();
    assert_eq!(reused, hands);
    store.collector_heartbeat("manual-token", LcuStatus::Ready, Some(Gameflow { champions: Default::default(),
        phase: GamePhase::InProgress, game_id: Some("90210".into()), party_puuids: None, champ_select_id: None,
    })).await.unwrap();
    assert!(matches!(store.start_draft(host, request(Some(round))).await, Err(StoreError::Draft(DraftError::GameStarted))));
}

#[tokio::test]
async fn champ_select_deals_once_for_the_owner_room_and_reuses_prepared_hands() {
    use crate::collector::{GamePhase, Gameflow, LcuStatus};
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("auto-draft.sqlite"))
        .await
        .unwrap();
    let owner = store.register("host", "房主", LEGACY_HASH).await.unwrap();
    let guest = store.register("guest", "队友", LEGACY_HASH).await.unwrap();
    let outsider = store
        .register("other", "其他房间", LEGACY_HASH)
        .await
        .unwrap();
    store.create_room(owner.id).await.unwrap();
    store.create_room(outsider.id).await.unwrap();
    let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
        .bind(owner.id)
        .fetch_one(&store.0)
        .await
        .unwrap();
    store.join_room(guest.id, &code).await.unwrap();
    for (user, hash, puuid) in [
        (owner.id, "owner-token", "owner-puuid"),
        (guest.id, "guest-token", "guest-puuid"),
    ] {
        sqlx::query("UPDATE users SET puuid=? WHERE id=?")
            .bind(puuid)
            .bind(user)
            .execute(&store.0)
            .await
            .unwrap();
        sqlx::query("INSERT INTO collectors(user_id,token_hash,puuid) VALUES(?,?,?)")
            .bind(user)
            .bind(hash)
            .bind(puuid)
            .execute(&store.0)
            .await
            .unwrap();
    }
    let champ = || {
        Some(Gameflow { champions: Default::default(),
            phase: GamePhase::ChampSelect,
            game_id: None,
            party_puuids: Some(vec!["owner-puuid".into(), "guest-puuid".into()]),
            champ_select_id: None,
        })
    };
    store
        .collector_heartbeat("guest-token", LcuStatus::Ready, champ())
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_rounds")
            .fetch_one(&store.0)
            .await
            .unwrap(),
        0
    );
    store
        .collector_heartbeat("owner-token", LcuStatus::AccountMismatch, champ())
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_rounds")
            .fetch_one(&store.0)
            .await
            .unwrap(),
        0
    );
    store
        .collector_heartbeat("owner-token", LcuStatus::Ready, champ())
        .await
        .unwrap();
    let hands: Vec<(i64, String)> =
        sqlx::query_as("SELECT user_id,cards FROM hex_hands ORDER BY user_id")
            .fetch_all(&store.0)
            .await
            .unwrap();
    assert_eq!(hands.len(), 2);
    assert!(
        hands
            .iter()
            .all(|(id, _)| *id == owner.id || *id == guest.id)
    );
    let (a, b) = tokio::join!(
        store.collector_heartbeat("owner-token", LcuStatus::Ready, champ()),
        store.collector_heartbeat("owner-token", LcuStatus::Ready, champ())
    );
    a.unwrap();
    b.unwrap();
    assert_eq!(
        sqlx::query_as::<_, (i64, String)>("SELECT user_id,cards FROM hex_hands ORDER BY user_id")
            .fetch_all(&store.0)
            .await
            .unwrap(),
        hands
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_rounds")
            .fetch_one(&store.0)
            .await
            .unwrap(),
        1
    );
    // A completed match consumes this round. The next champion select starts exactly one new round.
    sqlx::query("INSERT INTO match VALUES('HN1','999',1,900,'ARAM',12,450,100)")
        .execute(&store.0)
        .await
        .unwrap();
    sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot,hex_round_id) SELECT room_key,code,'HN1','999',100,'[]',1 FROM rooms WHERE owner_id=?").bind(owner.id).execute(&store.0).await.unwrap();
    store
        .collector_heartbeat(
            "owner-token",
            LcuStatus::Ready,
            Some(Gameflow { champions: Default::default(),
                phase: GamePhase::Lobby,
                game_id: None,
                party_puuids: None,
                champ_select_id: None,
            }),
        )
        .await
        .unwrap();
    store
        .collector_heartbeat("owner-token", LcuStatus::Ready, champ())
        .await
        .unwrap();
    store
        .collector_heartbeat("owner-token", LcuStatus::Ready, champ())
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_rounds")
            .fetch_one(&store.0)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_hands WHERE round_id=2")
            .fetch_one(&store.0)
            .await
            .unwrap(),
        2
    );

    // Game two has started, but its result has not arrived yet. A guest leaving
    // the LOL lobby must not affect that game or receive a hand for game three.
    let heartbeat = |phase, party: Option<Vec<String>>, attempt: Option<&str>| {
        store.collector_heartbeat(
            "owner-token", LcuStatus::Ready,
            Some(Gameflow { champions: Default::default(), phase, game_id: None, party_puuids: party, champ_select_id: attempt.map(str::to_owned) }),
        )
    };
    let host_only = || Some(vec!["owner-puuid".into()]);
    let spectator = store.register("spectator", "旁观队友", LEGACY_HASH).await.unwrap();
    store.join_room(spectator.id, &code).await.unwrap();
    heartbeat(GamePhase::InProgress, None, None).await.unwrap();
    let in_game = serde_json::to_value(store.room_for(guest.id).await.unwrap()).unwrap();
    for member in in_game["members"].as_array().unwrap() {
        assert_eq!(member["inMatch"], member["id"] != spectator.id);
        assert!(member["inLolParty"].is_null());
    }
    heartbeat(GamePhase::Lobby, host_only(), None).await.unwrap();
    let lobby = serde_json::to_value(store.room_for(guest.id).await.unwrap()).unwrap();
    for member in lobby["members"].as_array().unwrap() {
        assert_eq!(member["inMatch"], false);
    }
    heartbeat(GamePhase::ChampSelect, None, None).await.unwrap();
    let room = serde_json::to_value(store.room_for(guest.id).await.unwrap()).unwrap();
    assert_eq!(room["draft"]["id"], 2);
    heartbeat(GamePhase::ChampSelect, host_only(), Some("300")).await.unwrap();
    let room = serde_json::to_value(store.room_for(guest.id).await.unwrap()).unwrap();
    assert_eq!(room["draft"]["id"], 3);
    assert_eq!(room["draft"]["dealtUserIds"], json!([owner.id]));
    assert_eq!(room["members"][1]["id"], guest.id);
    assert_eq!(room["members"][1]["inLolParty"], false);
    assert!(room["members"][1].get("puuid").is_none());
    assert!(room["gameflow"].get("partyPuuids").is_none());
    let owner_hand: String = sqlx::query_scalar("SELECT cards FROM hex_hands WHERE round_id=3 AND user_id=?")
        .bind(owner.id).fetch_one(&store.0).await.unwrap();
    sqlx::query("UPDATE hex_hands SET selected_slot=0,locked_at=? WHERE round_id=3 AND user_id=?")
        .bind(now()).bind(owner.id).execute(&store.0).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_hands WHERE round_id=2")
            .fetch_one(&store.0).await.unwrap(),
        2
    );

    // A roster update within the same selection preserves valid locked cards.
    store.collector_heartbeat("owner-token", LcuStatus::Ready, champ()).await.unwrap();
    let room = serde_json::to_value(store.room_for(guest.id).await.unwrap()).unwrap();
    assert_eq!(room["members"][1]["inLolParty"], true);
    assert_eq!(room["draft"]["dealtUserIds"], json!([owner.id, guest.id]));
    let preserved: (String, i64) = sqlx::query_as("SELECT cards,selected_slot FROM hex_hands WHERE round_id=4 AND user_id=?")
        .bind(owner.id).fetch_one(&store.0).await.unwrap();
    assert_eq!(preserved, (owner_hand, 0));

    // Even without a roster on the requeue heartbeat, the draft is cancelled.
    heartbeat(GamePhase::Matchmaking, None, None).await.unwrap();
    let room = serde_json::to_value(store.room_for(guest.id).await.unwrap()).unwrap();
    assert!(room["draft"].is_null());
    sqlx::query("UPDATE hex_rounds SET deadline_at=0 WHERE id=4")
        .execute(&store.0).await.unwrap();
    crate::draft::settle_expired(&store).await.unwrap();
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_pick_events WHERE round_id=4")
        .fetch_one(&store.0).await.unwrap(), 0);
    heartbeat(GamePhase::ChampSelect, host_only(), Some("500")).await.unwrap();
    heartbeat(GamePhase::ChampSelect, host_only(), Some("500")).await.unwrap();
    let room = serde_json::to_value(store.room_for(owner.id).await.unwrap()).unwrap();
    assert_eq!(room["draft"]["id"], 5);
    assert_eq!(room["draft"]["locked"], 0);
    assert_eq!(room["draft"]["options"].as_array().unwrap().len(), 4);

    // A new LCU session also catches a requeue that fell between polls.
    heartbeat(GamePhase::ChampSelect, host_only(), Some("600")).await.unwrap();
    let room = serde_json::to_value(store.room_for(owner.id).await.unwrap()).unwrap();
    assert_eq!(room["draft"]["id"], 6);
}

#[tokio::test]
async fn only_the_unique_super_admin_can_delegate_and_revoke_access() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("permissions.sqlite"))
        .await
        .unwrap();
    let owner = store.register("root", "kkk", LEGACY_HASH).await.unwrap();
    let delegated = store.register("friend", "kkk", LEGACY_HASH).await.unwrap();
    let outsider = store.register("other", "朋友", LEGACY_HASH).await.unwrap();
    assert!(store.bootstrap_super_admin("root").await.unwrap());
    assert!(!store.bootstrap_super_admin("friend").await.unwrap());
    let mut cookies = Vec::new();
    for id in [owner.id, delegated.id, outsider.id] {
        let secret = format!("{id:064x}");
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&secret));
        store.add_session(&hash, id, now() + 600000).await.unwrap();
        cookies.push(format!("tongzhuo_session={secret}"));
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api {
        client: Client::new(),
        url: format!("http://{}", listener.local_addr().unwrap()),
    };
    let router = api::router(store.clone(), false, false);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let route = format!("/admin/users/{}/permission", delegated.id);
    let other_route = format!("/admin/users/{}/permission", outsider.id);
    assert_eq!(
        api.call("/admin", None, &cookies[1], "").await.status(),
        403
    );
    api.post(&route, json!({"isAdmin":true}), &cookies[0])
        .await
        .error_for_status()
        .unwrap();
    assert_eq!(
        api.call("/admin", None, &cookies[1], "").await.status(),
        200
    );
    assert_eq!(
        api.post(&other_route, json!({"isAdmin":true}), &cookies[1])
            .await
            .status(),
        403
    );
    assert!(
        !store
            .admin_permission(delegated.id, outsider.id, true)
            .await
            .unwrap()
    );
    assert_eq!(
        api.post(
            &format!("/admin/users/{}/permission", owner.id),
            json!({"isAdmin":false}),
            &cookies[0]
        )
        .await
        .status(),
        422
    );
    assert_eq!(
        api.post(
            &format!("/admin/users/{}", owner.id),
            json!({"disabled":true}),
            &cookies[1]
        )
        .await
        .status(),
        422
    );
    api.post(&route, json!({"isAdmin":false}), &cookies[0])
        .await
        .error_for_status()
        .unwrap();
    assert_eq!(
        api.call("/admin", None, &cookies[1], "").await.status(),
        403
    );
    assert_eq!(api.state(&cookies[1]).await["user"]["isAdmin"], false);
    assert_eq!(api.state(&cookies[0]).await["user"]["isSuperAdmin"], true);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users WHERE is_super_admin=1")
            .fetch_one(&store.0)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM admin_audit WHERE action='account.permission'"
        )
        .fetch_one(&store.0)
        .await
        .unwrap(),
        2
    );
}

#[tokio::test]
async fn owner_room_rules_are_scoped() {
    use sha2::Digest;
    let dir=tempfile::tempdir().unwrap();
    let store=Store::open(&dir.path().join("rules.sqlite")).await.unwrap();
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api=Api{client:Client::new(),url:format!("http://{}",listener.local_addr().unwrap())};
    let router=api::router(store.clone(),false,false);
    tokio::spawn(async move {axum::serve(listener,router).await.unwrap()});
    let mut rooms=vec![];
    for name in ["a","b"] {
        let uid=store.register(name,name,"unused").await.unwrap().id;
        store.create_room(uid).await.unwrap();
        let token=name.repeat(64);
        store.add_session(&hex::encode(sha2::Sha256::digest(&token)),uid,now()+60000).await.unwrap();
        let row:(i64,String)=sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?").bind(uid).fetch_one(&store.0).await.unwrap();
        rooms.push((row.0,row.1,format!("tongzhuo_session={token}")));
    }
    let (id,code,cookie)=&rooms[0];
    let path=format!("/rooms/rules?roomCode={code}");
    let read=|| api.call(&path,None,cookie,"");
    let settings:Value=read().await.json().await.unwrap();
    let mut body=json!({"roomCode":code,"blocked":["rebel_hunt"],"cities":{}});
    for city in settings["cities"].as_array().unwrap(){
        let key=city["id"].as_str().unwrap();
        body["cities"][key]=json!({"enabled":false});
    }
    body["cities"]["littleK"]=json!({"enabled":true,"probability":100});
    assert!(!api.post("/rooms/rules",body.clone(),&rooms[1].2).await.status().is_success());
    let saved=api.post("/rooms/rules",body.clone(),cookie).await;
    assert!(saved.status().is_success(),"{}",saved.text().await.unwrap());
    assert_eq!(crate::city::draw(&store.0,*id,99,None,3).await.unwrap(),Some(crate::city::City::LittleK));
    assert_ne!(crate::city::draw(&store.0,rooms[1].0,99,None,3).await.unwrap(),Some(crate::city::City::LittleK));
    body["cities"]["heartsteel"]=json!({"enabled":true,"probability":1});
    assert_eq!(api.post("/rooms/rules",body,cookie).await.status(),400);
    assert_eq!(api.post("/rooms/rules",json!({"roomCode":code,"blocked":[],"cities":{}}),cookie).await.status(),200);
    assert_eq!(read().await.json::<Value>().await.unwrap(),settings);
}

#[tokio::test]
async fn email_recovery_and_binding() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("mail.sqlite")).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api { client: Client::new(), url: format!("http://{}", listener.local_addr().unwrap()) };
    let router = api::router(store.clone(), false, false);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let email = "owner@example.org";
    let send = json!({"purpose":"register","email":email});
    assert_eq!(api.post("/auth/email-code", send.clone(), "").await.status(),200);
    assert_eq!(api.post("/auth/email-code", send, "").await.status(),429);
    let body=json!({"username":"owner","nickname":"房主","email":email,"emailCode":"012345","password":"original1"});
    let r=api.post("/auth/register",body.clone(),"").await;
    assert_eq!(r.status(),201);
    let cookie=r.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap();
    assert_eq!(api.post("/auth/register",body,"").await.status(),400);
    let change=json!({"purpose":"change","emailCode":"012345","password":"modified2","currentPassword":"original1"});
    let reset=json!({"purpose":"reset","email":email,"emailCode":"012345","password":"recovered3"});
    // Restart the isolated router to advance past the rate limit without sleeping.
    let restart=|| async {
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let router=api::router(store.clone(),false,false);
        let next=Api{client:Client::new(),url:format!("http://{}",listener.local_addr().unwrap())};
        tokio::spawn(async move { axum::serve(listener,router).await.unwrap() });
        next
    };
    let api=restart().await;
    assert_eq!(api.post("/auth/email-code",json!({"purpose":"change"}),cookie).await.status(),200);
    assert_eq!(api.post("/auth/password",reset.clone(),"").await.status(),400);
    assert_eq!(api.post("/auth/password",change,cookie).await.status(),200);
    assert!(api.state(cookie).await["user"].is_null());
    let api=restart().await;
    assert_eq!(api.post("/auth/email-code",json!({"purpose":"reset","email":email}),"").await.status(),200);
    assert_eq!(api.post("/auth/password",reset.clone(),"").await.status(),200);
    assert_eq!(api.post("/auth/password",reset,"").await.status(),400);
    let login=api.post("/auth/login",json!({"username":"owner","password":"recovered3"}),"").await;
    assert_eq!(login.status(),200);
    let cookie=login.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap();
    sqlx::query("UPDATE users SET verified_email=NULL").execute(&store.0).await.unwrap();
    let bind=json!({"purpose":"bind","email":"new@example.org","emailCode":"012345","currentPassword":"recovered3"});
    assert_eq!(api.post("/auth/email-code",bind.clone(),cookie).await.status(),200);
    let bound=api.post("/profile/email",bind,cookie).await;
    assert_eq!(bound.json::<Value>().await.unwrap()["maskedEmail"],"n***@example.org");
    assert!(!api.state(cookie).await.to_string().contains("new@example.org"));
}

#[tokio::test]
async fn local_registration_checks_supplied_invite() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("registration.sqlite")).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api { client: Client::new(), url: format!("http://{}", listener.local_addr().unwrap()) };
    tokio::spawn(async move {
        axum::serve(listener, api::router(store, false, false)).await.unwrap()
    });
    assert_eq!(api.state("").await["registrationRequiresInvite"], false);
    let mut body = json!({"username":"guest","nickname":"朋友","password":"long-password","inviteCode":"012345"});
    assert_eq!(api.post("/auth/register", body.clone(), "").await.status(), 403);
    body["inviteCode"] = json!("");
    assert_eq!(api.post("/auth/register", body.clone(), "").await.status(), 400);
    body["email"] = json!("Guest@example.org");
    body["riotId"]=json!("游戏昵称#12345");
    body["emailCode"] = json!("012345");
    assert_eq!(api.post("/auth/email-code", json!({"purpose":"register","email":"guest@example.org"}), "").await.status(), 200);
    let r=api.post("/auth/register",body,"").await;
    assert_eq!(r.status(),201);
    assert!(r.text().await.unwrap().contains("游戏昵称"));
}

#[tokio::test]
async fn production_origin_invitation_cookie_flags_and_login_rate_limits() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("secure.sqlite"))
        .await
        .unwrap();
    let root = store.register("root", "站长", "test-hash").await.unwrap();
    let helper = store.register("helper", "管理员", "test-hash").await.unwrap();
    assert!(store.bootstrap_super_admin("root").await.unwrap());
    assert!(store.admin_permission(root.id, helper.id, true).await.unwrap());
    for (user_id, secret) in [(root.id, "a".repeat(64)), (helper.id, "b".repeat(64))] {
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&secret));
        store.add_session(&hash, user_id, now() + 60_000).await.unwrap();
    }
    let running_store = store.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let client = Client::new();
    let config = crate::security::Config {
        origin: Some("https://play.example.com".into()),
        trust_proxy: false,
    };
    tokio::spawn(async move {
        axum::serve(listener, api::configured_router(running_store, true, false, config))
            .await
            .unwrap()
    });
    let invite = |secret| client.post(format!("{url}/api/admin/registration-invites"))
        .header("Origin", "https://play.example.com")
        .header("Cookie", format!("tongzhuo_session={secret}"));
    assert_eq!(invite("b".repeat(64)).send().await.unwrap().status(), 403);
    let created = invite("a".repeat(64)).send().await.unwrap();
    assert_eq!(created.status(), 201);
    let invite: Value = created.json().await.unwrap();
    let code = invite["code"].as_str().unwrap();
    assert_eq!(code.len(), 6);
    assert!(code.bytes().all(|digit| digit.is_ascii_digit()));
    assert!((299_000..=300_000).contains(&(invite["expiresAt"].as_i64().unwrap() - invite["serverNow"].as_i64().unwrap())));
    let send = |email: &str| client.post(format!("{url}/api/auth/email-code"))
        .header("Origin","https://play.example.com").json(&json!({"purpose":"register","email":email}));
    assert_eq!(send("friend@example.org").send().await.unwrap().status(),200);
    let body = json!({"username":"friend","nickname":"朋友","password":"long-password","inviteCode":code,"email":"friend@example.org","emailCode":"012345"});
    assert_eq!(
        client
            .post(format!("{url}/api/auth/register"))
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .post(format!("{url}/api/auth/register"))
            .header("Origin", "https://other.example.com")
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let mut wrong = body.clone();
    wrong["inviteCode"] = json!("wrong");
    assert_eq!(
        client
            .post(format!("{url}/api/auth/register"))
            .header("Origin", "https://play.example.com")
            .json(&wrong)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let signed = client
        .post(format!("{url}/api/auth/register"))
        .header("Origin", "https://play.example.com")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(signed.status(), 201);
    let cookie = signed.headers()["set-cookie"].to_str().unwrap();
    assert!(cookie.contains("Secure"));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));
    let mut replay = body.clone();
    replay["username"] = json!("another_friend");
    assert_eq!(client.post(format!("{url}/api/auth/register"))
        .header("Origin", "https://play.example.com").json(&replay)
        .send().await.unwrap().status(), 403);
    for mut registration in [
        json!({"username":"no_code","nickname":"朋友","password":"long-password"}),
        json!({"username":"blank_code","nickname":"朋友","password":"long-password","inviteCode":"  "}),
    ] {
        let email = format!("{}@example.org",registration["username"].as_str().unwrap());
        assert_eq!(send(&email).send().await.unwrap().status(),200);
        registration["email"]=json!(email);
        registration["emailCode"]=json!("012345");
        let response = client.post(format!("{url}/api/auth/register"))
            .header("Origin", "https://play.example.com")
            .json(&registration).send().await.unwrap();
        assert_eq!(response.status(), 201);
        assert!(response.headers()["set-cookie"].to_str().unwrap().contains("Secure"));
    }
    assert!(matches!(store.register_with_invite("late", "朋友", "hash", "expired").await,
        Err(crate::store::StoreError::InvalidRegistrationInvite)));
    assert!(store.save_registration_invite("expired", now()).await.unwrap());
    assert!(matches!(store.register_with_invite("late", "朋友", "hash", "expired").await,
        Err(crate::store::StoreError::InvalidRegistrationInvite)));
    assert!(store.save_registration_invite("concurrent", now() + 60_000).await.unwrap());
    assert!(matches!(store.register_with_invite("root", "朋友", "hash", "concurrent").await,
        Err(crate::store::StoreError::UsernameTaken)));
    let (one, two) = tokio::join!(
        store.register_with_invite("racer_one", "朋友", "hash", "concurrent"),
        store.register_with_invite("racer_two", "朋友", "hash", "concurrent"),
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    assert!(matches!(one.err().or_else(|| two.err()), Some(crate::store::StoreError::InvalidRegistrationInvite)));
    for _ in 0..15 {
        assert_eq!(
            client
                .post(format!("{url}/api/auth/login"))
                .header("Origin", "https://play.example.com")
                .json(&json!({"username":"!","password":"!"}))
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
    }
    let blocked = client
        .post(format!("{url}/api/auth/login"))
        .header("Origin", "https://play.example.com")
        .json(&json!({"username":"!","password":"!"}))
        .send()
        .await
        .unwrap();
    assert_eq!(blocked.status(), 429);
    assert!(blocked.headers().contains_key("retry-after"));
}

#[tokio::test]
async fn history_pages_filter_the_entire_dataset_and_keep_more_than_fifty_matches() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("pages.sqlite")).await.unwrap();
    let own = store
        .register("history", "玩家", LEGACY_HASH)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET puuid='history-puuid' WHERE id=?")
        .bind(own.id)
        .execute(&store.0)
        .await
        .unwrap();
    sqlx::query("INSERT INTO collectors(user_id,token_hash,puuid) VALUES(?,'collector-token','history-puuid')").bind(own.id).execute(&store.0).await.unwrap();
    let base_time = now() - 9_000_000;
    for id in 1..=65 {
        let game=serde_json::from_value(json!({"platformId":"HN1","gameId":id.to_string(),"startedAt":base_time+id*1000,"duration":900,"queueId":if id%2==0 {450}else{2400},"gameMode":"ARAM","players":[{"participantId":1,"teamId":100,"puuid":"history-puuid","riotId":"玩家#CN1","championId":22,"spells":[],"win":true,"stats":{"totalDamageDealtToChampions":10000}}]})).unwrap();
        store.save_history("collector-token", game).await.unwrap();
    }
    let first = store.history_page(own.id, 1, 10, None).await.unwrap();
    let second = store.history_page(own.id, 2, 10, None).await.unwrap();
    assert_eq!(first["total"], 65);
    assert_eq!(first["items"].as_array().unwrap().len(), 10);
    assert_eq!(first["items"][0]["gameId"], "65");
    assert_eq!(second["items"][0]["gameId"], "55");
    let filtered = store.history_page(own.id, 2, 10, Some(450)).await.unwrap();
    assert_eq!(filtered["total"], 32);
    let admin_history = store
        .admin_account_detail(
            own.id,
            &crate::admin::Page {
                page: Some(1),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(admin_history["history"].as_array().unwrap().len(), 30);
    assert_eq!(admin_history["history"][0]["gameId"], "35");
    assert!(
        filtered["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|g| g["queueId"] == 450)
    );
    let end = store.history_page(own.id, 999, 20, None).await.unwrap();
    assert_eq!(end["page"], 4);
    assert_eq!(end["items"].as_array().unwrap().len(), 5);
    let other = store
        .register("other", "另一个账号", LEGACY_HASH)
        .await
        .unwrap();
    assert_eq!(
        store.history_page(other.id, 1, 10, None).await.unwrap()["total"],
        0
    );

    store.create_room(own.id).await.unwrap();
    let snapshot = json!([{"userId":own.id,"puuid":"history-puuid","nickname":"当时的昵称","riotId":"玩家#CN1"}]);
    sqlx::query("INSERT INTO match VALUES('HN1','65',?,900,'ARAM',12,2400,100)").bind(base_time + 65000)
        .execute(&store.0).await.unwrap();
    sqlx::query("INSERT INTO match_player VALUES('HN1','65','history-puuid',1,'玩家#CN1',22,100,10000,'{}')")
        .execute(&store.0).await.unwrap();
    sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot)
                 SELECT room_key,code,'HN1','65',100,? FROM rooms WHERE owner_id=?")
        .bind(snapshot.to_string()).bind(own.id).execute(&store.0).await.unwrap();
    store.leave_room(own.id).await.unwrap();

    let page = serde_json::to_value(store.match_history_page(own.id, 1, None).await.unwrap()).unwrap();
    assert_eq!(page["total"], 65);
    assert_eq!(page["items"].as_array().unwrap().len(), 10);
    assert_eq!(page["items"][0]["gameId"], "65");
    assert!(page["items"][0]["roomCode"].is_string());
    assert_eq!(page["items"][1]["gameId"], "64");
    assert!(page["items"][1]["roomCode"].is_null());
    let saved = serde_json::to_value(store.match_history_detail(own.id, "HN1", "65").await.unwrap().unwrap()).unwrap();
    assert_eq!(saved["roomCode"], page["items"][0]["roomCode"]);
    assert_eq!(saved["roomMembers"], json!([{"nickname":"当时的昵称","riotId":"玩家#CN1","own":true}]));
    assert_eq!(saved["canReview"], false);
    assert!(store.match_history_detail(own.id, "HN1", "64").await.unwrap().is_some());
    assert!(store.match_history_detail(other.id, "HN1", "65").await.unwrap().is_none());
}

#[tokio::test]
async fn admin_permissions_versions_and_account_disable_are_enforced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("admin.sqlite");
    let store = Store::open(&path).await.unwrap();
    let admin = store
        .register("owner", "管理员", LEGACY_HASH)
        .await
        .unwrap();
    let guest = store.register("guest", "kkk", LEGACY_HASH).await.unwrap();
    let mut cookies = Vec::new();
    for id in [admin.id, guest.id] {
        let secret = format!("{id:064x}");
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&secret));
        store.add_session(&hash, id, now() + 600000).await.unwrap();
        cookies.push(format!("tongzhuo_session={secret}"));
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api {
        client: Client::new(),
        url: format!("http://{}", listener.local_addr().unwrap()),
    };
    let router = api::router(store.clone(), false, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    assert_eq!(api.call("/admin", None, "", "").await.status(), 401);
    assert_eq!(
        api.call("/admin", None, &cookies[0], "").await.status(),
        403
    );
    sqlx::query("UPDATE users SET is_admin=1 WHERE id=?")
        .bind(admin.id)
        .execute(&store.0)
        .await
        .unwrap();
    assert_eq!(api.state(&cookies[0]).await["user"]["isAdmin"], true);
    for city in [
        "onePiece", "banquet", "treasury", "tournament", "quick-refine", "emperor", "deathBook", "shuffle",
    ] {
        let route = format!("/admin/cities/{city}");
        assert_eq!(api.call(&route, None, &cookies[1], "").await.status(), 403);
        let settings = api.call(&route, None, &cookies[0], "").await
            .error_for_status().unwrap().json::<Value>().await.unwrap();
        assert_eq!(settings, json!({"enabled": true, "probability": 5}));
    }
    let linked_route = "/admin/cities/rebellion";
    assert_eq!(api.call(linked_route, None, &cookies[1], "").await.status(), 403);
    let linked: Value = api.call(linked_route, None, &cookies[0], "").await.json().await.unwrap();
    assert_eq!(linked, json!({"enabled":true}));
    for body in [json!({"enabled":false}), json!({"enabled":true,"probability":100})] {
        let expected = json!({"enabled":body["enabled"]});
        let saved: Value = api.post(linked_route, body, &cookies[0]).await.error_for_status().unwrap().json().await.unwrap();
        assert_eq!(saved, expected);
        assert_eq!(api.call(linked_route, None, &cookies[0], "").await.json::<Value>().await.unwrap(), expected);
    }
    let stored: i64 = sqlx::query_scalar("SELECT probability FROM city_settings WHERE id='rebellion'")
        .fetch_one(&store.0).await.unwrap();
    assert_eq!(stored, 0);
    let library = api.call("/cards", None, &cookies[1], "").await
        .error_for_status().unwrap().json::<Vec<Value>>().await.unwrap();
    assert_eq!(library.iter().filter(|card| card["id"].as_str().unwrap().starts_with("adventure_")).count(), 15);
    for route in [
        "/admin",
        "/admin/users",
        "/admin/games",
        "/admin/users/1",
        "/admin/analytics",
        "/admin/analytics/options",
    ] {
        assert_eq!(api.call(route, None, &cookies[1], "").await.status(), 403);
    }
    let city_route = "/admin/cities/little-k";
    assert_eq!(api.call(city_route, None, &cookies[1], "").await.status(), 403);
    assert_eq!(api.post(city_route, json!({"enabled":false,"probability":0}), &cookies[1]).await.status(), 403);
    let defaults: Value = api.call(city_route, None, &cookies[0], "").await.json().await.unwrap();
    assert_eq!(defaults, json!({"enabled":true,"probability":5}));
    assert_eq!(api.post(city_route, json!({"enabled":true}), &cookies[0]).await.status(), 422);
    let dorm: Value = api.call("/admin/cities/dorm-vs-solo", None, &cookies[0], "").await.json().await.unwrap();
    assert_eq!(dorm, json!({"enabled":true,"probability":2}));
    assert_eq!(api.post(city_route, json!({"enabled":true,"probability":101}), &cookies[0]).await.status(), 422);
    let settings = json!({"enabled":false,"probability":25});
    let saved: Value = api.post(city_route, settings.clone(), &cookies[0]).await.error_for_status().unwrap().json().await.unwrap();
    assert_eq!(saved, settings);
    let persisted: Value = api.call(city_route, None, &cookies[0], "").await.json().await.unwrap();
    assert_eq!(persisted, settings);
    let chaos_route = "/admin/cities/chaos";
    let capped = json!({"enabled":true,"probability":5,"damageCapEnabled":true});
    let uncapped = json!({"enabled":true,"probability":5});
    assert_eq!(api.post(chaos_route, capped.clone(), &cookies[1]).await.status(), 403);
    assert_eq!(api.post(city_route, capped.clone(), &cookies[0]).await.status(), 422);
    for (body, expected) in [(capped.clone(), capped), (json!({"enabled":true,"probability":5,"damageCapEnabled":false}), uncapped)] {
        assert_eq!(api.post(chaos_route, body, &cookies[0]).await.error_for_status().unwrap().json::<Value>().await.unwrap(), expected);
        assert_eq!(api.call(chaos_route, None, &cookies[0], "").await.json::<Value>().await.unwrap(), expected);
    }
    let users: Value = api
        .call("/admin/users", None, &cookies[0], "")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(users["total"], 2);
    assert!(!users.to_string().contains("password"));
    assert!(!users.to_string().contains("token"));
    assert_eq!(
        api.call("/profile/analytics", None, "", "").await.status(),
        401
    );
    sqlx::query(
        "INSERT INTO hex_pick_events VALUES(9001,?,'private','DEMO12',?,'v2_convert_01','[]',0)",
    )
    .bind(admin.id)
    .bind(now())
    .execute(&store.0)
    .await
    .unwrap();
    let own: Value = api
        .call(
            &format!("/profile/analytics?userId={}", admin.id),
            None,
            &cookies[1],
            "",
        )
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(
        own["summary"]["picks"], 0,
        "A personal query must ignore another user's id"
    );
    let all: Value = api
        .call("/admin/analytics", None, &cookies[0], "")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(all["summary"]["picks"], 1);
    api.post("/rooms", json!({}), &cookies[0])
        .await
        .error_for_status()
        .unwrap();
    let code = api.state(&cookies[0]).await["room"]["code"].clone();
    api.post(
        "/rooms/draft/start",
        json!({"roomCode":code,"previousRoundId":null,"simulation":true}),
        &cookies[0],
    )
    .await
    .error_for_status()
    .unwrap();
    let before = api.state(&cookies[0]).await;
    let old = before["room"]["draft"]["options"][0]["card"].clone();
    let round = before["room"]["draft"]["id"].clone();
    let invalid = json!({"id":old["id"],"enabled":true,"card":{"id":"ignored","name":"越界测试","category":"增伤","effect":"骗过说明","rule":{"kind":"boost","condition":"always","rate":0.16}}});
    assert_eq!(
        api.post("/admin/cards", invalid.clone(), &cookies[1])
            .await
            .status(),
        403
    );
    assert_eq!(
        api.post("/admin/cards", invalid, &cookies[0])
            .await
            .status(),
        422
    );
    let edited = json!({"id":old["id"],"enabled":true,"card":{"id":"ignored","name":"新版测试","category":"增伤","effect":"不会使用此说明","rule":{"kind":"boost","condition":"always","rate":0.1}}});
    api.post("/admin/cards", edited.clone(), &cookies[0])
        .await
        .error_for_status()
        .unwrap();
    assert_eq!(
        api.post("/admin/cards", edited, &cookies[0]).await.status(),
        422
    );
    assert_eq!(
        api.state(&cookies[0]).await["room"]["draft"]["options"][0]["card"],
        old
    );
    api.post(
        "/rooms/draft/pick",
        json!({"roundId":round,"slot":0,"cardId":old["id"]}),
        &cookies[0],
    )
    .await
    .error_for_status()
    .unwrap();
    let mut connection = store.0.acquire().await.unwrap();
    let (hands, _) = crate::draft::simulation_hands(&mut connection, 1, round.as_i64().unwrap())
        .await
        .unwrap();
    assert_eq!(serde_json::to_value(hands[0].card().unwrap()).unwrap(), old);
    drop(connection);
    api.post(
        "/rooms/matches/simulate",
        json!({"roomCode":code,"roundId":round,"teammates":4}),
        &cookies[0],
    )
    .await
    .error_for_status()
    .unwrap();
    let games: Value = api
        .call("/admin/games", None, &cookies[0], "")
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(games["total"], 1);
    let g = &games["items"][0];
    let details: Value = api
        .call(
            &format!(
                "/admin/games/{}/{}/{}",
                g["roomKey"].as_str().unwrap(),
                g["platformId"].as_str().unwrap(),
                g["gameId"].as_str().unwrap()
            ),
            None,
            &cookies[0],
            "",
        )
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(details["players"].as_array().unwrap().len(), 10);
    assert!(
        details["settlement"]["players"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["card"]["id"] == old["id"])
    );
    let account: Value = api
        .call(&format!("/admin/users/{}", admin.id), None, &cookies[0], "")
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(account["hands"].as_array().unwrap().len(), 1);
    assert_eq!(account["hands"][0]["selectedCard"]["id"], old["id"]);
    assert_eq!(account["hands"][0]["selectedCard"]["effect"], old["effect"]);
    assert_eq!(account["hands"][0]["options"].as_array().unwrap().len(), 4);
    let overview: Value = api
        .call("/admin", None, &cookies[0], "")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(overview["counts"]["cards"], 86);
    assert!(
        overview["cards"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["card"]["name"] == "新版测试"
                && c["card"]["effect"] == "本局结算，伤害加10%。")
    );
    let new_id = overview["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["card"]["name"] == "新版测试")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(new_id, old["id"].as_str().unwrap());
    let audit = overview["audit"].as_array().unwrap();
    assert_eq!(audit.len(), 6);
    assert!(audit.iter().any(|entry| entry["action"] == "city.settings"
        && entry["details"]["before"] == linked && entry["details"]["after"] == json!({"enabled":false})));
    assert!(audit.iter().any(|entry| entry["action"] == "city.settings"
        && entry["details"]["after"]["damageCapEnabled"] == true));
    assert!(audit.iter().any(|entry| entry["action"] == "card.publish"));
    assert!(audit.iter().any(|entry| entry["action"] == "city.settings"
        && entry["details"]["before"] == defaults && entry["details"]["after"] == settings));
    let retired_id = "v2_convert_08_retired_v10";
    let public_cards: Vec<Value> = api.call("/cards", None, &cookies[1], "")
        .await.error_for_status().unwrap().json().await.unwrap();
    assert!(public_cards.iter().all(|card| card["enabled"] == true));
    assert!(public_cards.iter().all(|card| card["rule"]["variant"] != "lossStreak"));
    let library: Vec<Value> = api.call("/cards?includeDisabled=true", None, &cookies[1], "")
        .await.error_for_status().unwrap().json().await.unwrap();
    assert!(library.iter().all(|card| card["rule"]["variant"] != "lossStreak"));
    let disabled_id = "v2_fun_05_balance_20261213";
    assert!(library.iter().any(|card| card["id"] == retired_id && card["status"] == "retired"));
    assert!(library.iter().any(|card| card["id"] == disabled_id && card["status"] == "disabled"));
    let retired_path = format!("/admin/cards/{retired_id}/enable");
    assert_eq!(api.post(&retired_path, json!({}), &cookies[0]).await.status(), 404);
    let body_sql = "SELECT body FROM hex_catalog WHERE id=? AND current=1";
    let saved: String = sqlx::query_scalar(body_sql).bind(disabled_id).fetch_one(&store.0).await.unwrap();
    let enable_path = format!("/admin/cards/{disabled_id}/enable");
    assert_eq!(api.post(&enable_path, json!({}), &cookies[1]).await.status(), 403);
    api.post(&enable_path, json!({}), &cookies[0]).await.error_for_status().unwrap();
    let unchanged: String = sqlx::query_scalar(body_sql).bind(disabled_id).fetch_one(&store.0).await.unwrap();
    assert_eq!(saved, unchanged);
    let library: Vec<Value> = api.call("/cards", None, &cookies[1], "")
        .await.error_for_status().unwrap().json().await.unwrap();
    assert!(library.iter().all(|card| card["id"] != retired_id));
    assert!(library.iter().any(|card| card["id"] == disabled_id && card["status"] == "enabled"));
    api.post(
        &format!("/admin/users/{}", guest.id),
        json!({"disabled":true}),
        &cookies[0],
    )
    .await
    .error_for_status()
    .unwrap();
    assert!(api.state(&cookies[1]).await["user"].is_null());
    assert!(store.password_hash("guest").await.unwrap().is_none());
    assert_eq!(
        api.post(
            &format!("/admin/users/{}", admin.id),
            json!({"disabled":true}),
            &cookies[0]
        )
        .await
        .status(),
        422
    );
    let old_family: String = sqlx::query_scalar("SELECT family FROM hex_catalog WHERE id=?")
        .bind(old["id"].as_str().unwrap())
        .fetch_one(&store.0)
        .await
        .unwrap();
    drop(store);
    // Restart preserves old immutable records and keeps the edited current version.
    let reopened = Store::open(&path).await.unwrap();
    let current: String =
        sqlx::query_scalar("SELECT id FROM hex_catalog WHERE family=? AND current=1")
            .bind(old_family)
            .fetch_one(&reopened.0)
            .await
            .unwrap();
    assert_eq!(current, new_id);
}

#[tokio::test]
async fn adventure_catalog_seeds_existing_databases_and_preserves_admin_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("adventure-catalog.sqlite");
    let store = Store::open(&path).await.unwrap();
    let current_sql = "SELECT id,body,enabled FROM hex_catalog WHERE family LIKE 'adventure_%' AND current=1 ORDER BY family";
    let fresh: Vec<(String, String, bool)> = sqlx::query_as(current_sql)
        .fetch_all(&store.0).await.unwrap();
    assert_eq!(fresh.len(), 15);
    for (_, body, enabled) in &fresh {
        let card: crate::draft::Card = serde_json::from_str(body).unwrap();
        assert!(*enabled);
        assert!(!card.effect.is_empty());
    }

    // Model an existing installation that has not received any adventure cards.
    sqlx::query("DELETE FROM hex_catalog WHERE family LIKE 'adventure_%'")
        .execute(&store.0).await.unwrap();
    store.0.close().await;
    let store = Store::open(&path).await.unwrap();
    let upgraded: Vec<(String, String, bool)> = sqlx::query_as(current_sql)
        .fetch_all(&store.0).await.unwrap();
    assert_eq!(upgraded, fresh);

    let admin = store.register("catalog_admin", "管理员", LEGACY_HASH).await.unwrap();
    let mut card = serde_json::from_str::<Value>(&fresh[0].1).unwrap();
    card["name"] = json!("管理员保留的名称");
    let edit = serde_json::from_value(json!({"id":fresh[0].0,"enabled":false,"card":card})).unwrap();
    store.admin_save_card(admin.id, edit).await.unwrap().unwrap();
    let saved: Vec<(String, String, bool)> = sqlx::query_as(current_sql)
        .fetch_all(&store.0).await.unwrap();
    assert!(!saved[0].2);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM hex_catalog")
        .fetch_one(&store.0).await.unwrap();
    store.0.close().await;

    let reopened = Store::open(&path).await.unwrap();
    let restarted: Vec<(String, String, bool)> = sqlx::query_as(current_sql)
        .fetch_all(&reopened.0).await.unwrap();
    assert_eq!(restarted, saved);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_catalog")
        .fetch_one(&reopened.0).await.unwrap(), count);
    reopened.0.close().await;
}

#[tokio::test]
async fn bundled_balance_publishes_once_preserving_saved_cards_admin_edits_and_disabled_cards() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("balance.sqlite");
    let store = Store::open(&path).await.unwrap();
    // Recreate an existing installation that has not received the balance release.
    for family in ["v2_convert_02", "v2_convert_04", "v3_fun_reverse"] {
        sqlx::query("DELETE FROM hex_catalog WHERE family=? AND version>=2")
            .bind(family)
            .execute(&store.0)
            .await
            .unwrap();
        sqlx::query("UPDATE hex_catalog SET current=1 WHERE id=?")
            .bind(family)
            .execute(&store.0)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE hex_catalog SET enabled=0 WHERE id='v2_convert_04'")
        .execute(&store.0)
        .await
        .unwrap();
    let old_body: String =
        sqlx::query_scalar("SELECT body FROM hex_catalog WHERE id='v2_convert_02'")
            .fetch_one(&store.0)
            .await
            .unwrap();
    let admin = store
        .register("balance_admin", "管理员", LEGACY_HASH)
        .await
        .unwrap();
    let edit = serde_json::from_value(json!({"id":"v2_convert_05_balance_20261213_death_share","enabled":true,"card":{
        "id":"ignored","category":"增伤","name":"自定义保留","effect":"","rule":{"kind":"boost","condition":"always","rate":0.09}
    }})).unwrap();
    store
        .admin_save_card(admin.id, edit)
        .await
        .unwrap()
        .unwrap();
    // Simulate display labels written before the two-category catalog.
    sqlx::query("UPDATE hex_catalog SET body=json_set(body,'$.category', CASE family
        WHEN 'v2_fun_01' THEN '趣味' WHEN 'v3_team_mercy' THEN '协作' ELSE '转化' END)
        WHERE family IN ('v2_convert_02', 'v3_team_mercy', 'v2_fun_01')")
        .execute(&store.0).await.unwrap();
    store.0.close().await;
    let reopened = Store::open(&path).await.unwrap();
    let categories: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT family,json_extract(body,'$.category') FROM hex_catalog
         WHERE family IN ('v2_convert_02', 'v3_team_mercy', 'v2_fun_01') ORDER BY family",
    ).fetch_all(&reopened.0).await.unwrap();
    assert_eq!(categories, vec![
        ("v2_convert_02".into(), "增伤".into()),
        ("v2_fun_01".into(), "增伤".into()),
        ("v3_team_mercy".into(), "趣味".into()),
    ]);
    let current: String =
        sqlx::query_scalar("SELECT id FROM hex_catalog WHERE family='v2_convert_02' AND current=1")
            .fetch_one(&reopened.0)
            .await
            .unwrap();
    assert_eq!(current, "v2_convert_02_enchanter_20261213");
    let still_old: String =
        sqlx::query_scalar("SELECT body FROM hex_catalog WHERE id='v2_convert_02'")
            .fetch_one(&reopened.0)
            .await
            .unwrap();
    assert_eq!(still_old, old_body);
    let reverse_rules: Vec<(i64, String)> = sqlx::query_as("SELECT current,json_extract(body,'$.rule.variant') FROM hex_catalog WHERE family='v3_fun_reverse' ORDER BY version")
        .fetch_all(&reopened.0).await.unwrap();
    assert_eq!(
        reverse_rules,
        vec![(0, "reverseDisplay".into()), (1, "reverseDamage".into())]
    );
    let mut connection = reopened.0.acquire().await.unwrap();
    let old = crate::draft::saved_card(&mut connection, "v2_convert_02")
        .await
        .unwrap();
    assert!(matches!(
        old.rule,
        Some(crate::hex_rules::Rule::Conversion {
            absolute_cap: 5000,
            ..
        })
    ));
    drop(connection);
    let disabled: (String, i64) = sqlx::query_as(
        "SELECT id,enabled FROM hex_catalog WHERE family='v2_convert_04' AND current=1",
    )
    .fetch_one(&reopened.0)
    .await
    .unwrap();
    assert_eq!(disabled, ("v2_convert_04_death_share".into(), 0));
    let edited: String =
        sqlx::query_scalar("SELECT id FROM hex_catalog WHERE family='v2_convert_05' AND current=1")
            .fetch_one(&reopened.0)
            .await
            .unwrap();
    assert_eq!(edited, "v2_convert_05_r8");
    let capped_current: i64 = sqlx::query_scalar("SELECT count(*) FROM hex_catalog WHERE current=1 AND enabled=1 AND json_extract(body,'$.rule.kind')='conversion' AND (json_extract(body,'$.rule.absoluteCap')>0 OR json_extract(body,'$.rule.cap')>0)")
        .fetch_one(&reopened.0).await.unwrap();
    assert_eq!(capped_current, 0);
    let fun_rules: Vec<String> = sqlx::query_scalar("SELECT json_extract(body,'$.rule.variant') FROM hex_catalog WHERE current=1 AND family IN ('v2_fun_07','v2_fun_08') ORDER BY family")
        .fetch_all(&reopened.0).await.unwrap();
    assert_eq!(fun_rules, vec!["boxBuffed", "roundUncapped"]);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM hex_catalog")
        .fetch_one(&reopened.0)
        .await
        .unwrap();
    reopened.0.close().await;
    let again = Store::open(&path).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_catalog")
            .fetch_one(&again.0)
            .await
            .unwrap(),
        count
    );
}

#[tokio::test]
async fn gameflow_is_shared_by_room_owner_and_expires_with_the_connection() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("gameflow.sqlite"))
        .await
        .unwrap();
    let mut users = Vec::new();
    for index in 1..=3 {
        let user = store
            .register(&format!("gameflow_{index}"), "玩家", LEGACY_HASH)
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
    let [(host_id, host), (guest_id, guest), (other_id, other)] = users.as_slice() else {
        unreachable!()
    };
    store.create_room(*host_id).await.unwrap();
    store.create_room(*other_id).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api {
        client: Client::new(),
        url: format!("http://{}", listener.local_addr().unwrap()),
    };
    let router = api::router(store.clone(), false, false);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let code = api.state(host).await["room"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    store.join_room(*guest_id, &code).await.unwrap();
    let (token, _) = api.pair(host, "host-puuid", "房主").await;
    assert!(api.state(host).await["room"]["gameflow"].is_null());

    for phase in [
        "ChampSelect",
        "GameStart",
        "InProgress",
        "Reconnect",
        "WaitingForStats",
        "EndOfGame",
        "Lobby",
    ] {
        let game_id = if phase == "Lobby" || phase == "ChampSelect" {
            Value::Null
        } else {
            json!("9114340644")
        };
        let before = now();
        assert_eq!(
            api.bearer(
                "/collector/heartbeat",
                Some(json!({
                    "status":"ready", "gameflow":{"phase":phase,"gameId":game_id}
                })),
                &token
            )
            .await
            .status(),
            204
        );
        for cookie in [host, guest] {
            let state = api.state(cookie).await;
            let gameflow = &state["room"]["gameflow"];
            assert_eq!(gameflow["phase"], phase);
            assert_eq!(gameflow["gameId"], game_id);
            assert!(gameflow["updatedAt"].as_i64().unwrap() >= before);
        }
        assert!(api.state(other).await["room"]["gameflow"].is_null());
    }
    let playing =
        json!({"status":"ready", "gameflow":{"phase":"InProgress","gameId":"9114340644"}});
    assert_eq!(
        api.bearer(
            "/collector/heartbeat",
            Some(playing.clone()),
            &"f".repeat(64)
        )
        .await
        .status(),
        401
    );
    assert_eq!(
        api.bearer(
            "/collector/heartbeat",
            Some(json!({"status":"ready", "gameflow":{"phase":"InProgress","gameId":"invalid"}})),
            &token
        )
        .await
        .status(),
        400
    );
    assert_eq!(
        api.bearer("/collector/heartbeat", Some(playing.clone()), &token)
            .await
            .status(),
        204
    );
    sqlx::query("UPDATE collectors SET heartbeat_at = ? WHERE user_id = ?")
        .bind(now() - 31_000)
        .bind(host_id)
        .execute(&store.0)
        .await
        .unwrap();
    assert!(api.state(guest).await["room"]["gameflow"].is_null());
    assert_eq!(api.state(host).await["collectorStatus"], "offline");
    for status in ["waitingForLol", "accountMismatch"] {
        assert_eq!(
            api.bearer("/collector/heartbeat", Some(playing.clone()), &token)
                .await
                .status(),
            204
        );
        assert_eq!(
            api.bearer(
                "/collector/heartbeat",
                Some(
                    json!({"status":status,"gameflow":{"phase":"InProgress","gameId":"9114340644"}})
                ),
                &token
            )
            .await
            .status(),
            204
        );
        assert!(api.state(guest).await["room"]["gameflow"].is_null());
    }
    assert_eq!(
        api.bearer("/collector/heartbeat", Some(playing.clone()), &token)
            .await
            .status(),
        204
    );
    assert_eq!(
        api.bearer(
            "/collector/heartbeat",
            Some(json!({"status":"ready"})),
            &token
        )
        .await
        .status(),
        204
    );
    assert!(api.state(guest).await["room"]["gameflow"].is_null());
    assert_eq!(
        api.bearer("/collector/heartbeat", Some(playing), &token)
            .await
            .status(),
        204
    );
    store.leave_room(*host_id).await.unwrap();
    assert_eq!(
        api.state(guest).await["room"]["ownerId"],
        guest_id.to_owned()
    );
    assert!(api.state(guest).await["room"]["gameflow"].is_null());
}

#[tokio::test]
async fn room_draft_refreshes_each_slot_once_and_locks_current_cards() {
    use std::collections::HashSet;

    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("draft.sqlite")).await.unwrap();
    // This test needs the original slot to remain selectable throughout the round.
    sqlx::query("UPDATE city_settings SET enabled=0 WHERE id IN ('shuffle', 'onePiece')")
        .execute(&store.0)
        .await
        .unwrap();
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
    let router = api::router(store.clone(), false, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let room = api.state(host).await["room"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    store.join_room(*guest_id, &room).await.unwrap();
    let start = json!({"roomCode":room, "previousRoundId":null,"simulation":true});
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
    assert_eq!(seen.len(), 4);
    for slot in 0..3 {
        assert_eq!(draft["options"][slot]["card"]["category"], "增伤");
        assert_eq!(draft["options"][slot]["refreshable"], true);
    }
    assert_eq!(draft["options"][3]["card"]["category"], "趣味");
    assert_eq!(draft["options"][3]["refreshable"], false);
    let fun_slot = json!({"roundId":id,"slot":3,"cardId":draft["options"][3]["card"]["id"]});
    assert_eq!(api.post("/rooms/draft/refresh", fun_slot, host).await.status(), 409);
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
        for other in (0..4).filter(|&other| other != slot) {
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
        assert_eq!(after["options"][slot]["card"]["category"], "增伤");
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
    assert_eq!(seen.len(), 7);
    assert_eq!(
        api.state(host).await["room"]["draft"]["options"],
        current["options"]
    );
    let picked_slot = current["options"]
        .as_array()
        .unwrap()
        .iter()
        .position(|o| !matches!(o["card"]["rule"]["variant"].as_str(), Some("duel" | "twin" | "hatred" | "imperialBrand")))
        .unwrap();
    let payload = json!({"roundId":id,"slot":picked_slot,"cardId":current["options"][picked_slot]["card"]["id"]});
    let locked: Value = api
        .post("/rooms/draft/pick", payload.clone(), host)
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(locked["room"]["draft"]["selectedSlot"], picked_slot);
    let shared = api.state(guest).await["room"]["draft"].clone();
    assert_eq!(
        shared["selections"],
        json!([{"userId":host_id,"card":current["options"][picked_slot]["card"],"automatic":false}])
    );
    assert_eq!(
        api.state(late).await["room"]["draft"]["selections"],
        shared["selections"]
    );
    assert_eq!(
        api.post("/rooms/draft/pick", payload, host).await.status(),
        409
    );
    let next = json!({"roomCode":room,"previousRoundId":id,"simulation":true});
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
    assert!((0..4).contains(&auto["selectedSlot"].as_i64().unwrap()));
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
        4
    );
    let round = api.state(host).await["room"]["draft"]["id"].as_i64().unwrap();
    sqlx::query("UPDATE hex_hands SET cards=json_set(cards, '$[6]', 'v12_team_twin') WHERE round_id=? AND user_id=?")
        .bind(round).bind(host_id).execute(&store.0).await.unwrap();
    let pick = json!({"roundId":round,"slot":3,"cardId":"v12_team_twin","targetUserId":guest_id});
    let original_deadline = now() + 2_000;
    sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
        .bind(original_deadline).bind(round).execute(&store.0).await.unwrap();
    assert_eq!(api.post("/rooms/draft/pick", pick.clone(), host).await.status(), 200);
    let shared = api.state(late).await;
    let invite = &shared["room"]["draft"]["bindingInvite"];
    assert_eq!(invite["senderId"], *host_id);
    assert_eq!(invite["targetId"], *guest_id);
    assert!(shared["room"]["draft"]["selections"].as_array().unwrap().is_empty());

    let (original, extended, expires_at): (i64, i64, i64) = sqlx::query_as(
        "SELECT r.original_deadline_at,r.deadline_at,i.expires_at FROM hex_rounds r
         JOIN hex_binding_invites i ON i.round_id=r.id WHERE r.id=?",
    ).bind(round).fetch_one(&store.0).await.unwrap();
    assert_eq!(original, original_deadline);
    assert_eq!(extended - expires_at, 30_000);
    assert_eq!(invite["expiresAt"], expires_at);
    assert!((29_000..=30_000).contains(&(expires_at - shared["room"]["draft"]["serverNow"].as_i64().unwrap())));
    let mut response = json!({"roundId":round,"inviteId":invite["id"],"accept":true});
    assert_eq!(api.post("/rooms/draft/binding", response.clone(), late).await.status(), 403);
    response["accept"] = json!(false);
    assert_eq!(api.post("/rooms/draft/binding", response.clone(), guest).await.status(), 200);
    let declined = api.state(host).await;
    assert_eq!(declined["room"]["draft"]["bindingInvite"]["declined"], true);
    assert!(declined["room"]["draft"]["selectedSlot"].is_null());
    let remaining = declined["room"]["draft"]["deadlineAt"].as_i64().unwrap()
        - declined["room"]["draft"]["serverNow"].as_i64().unwrap();
    assert!(remaining >= 30_000);
    sqlx::query("UPDATE hex_rounds SET original_deadline_at=? WHERE id=?")
        .bind(now() - 1).bind(round).execute(&store.0).await.unwrap();
    crate::draft::settle_expired(&store).await.unwrap();
    assert_eq!(api.state(guest).await["room"]["draft"]["locked"], 0);
    // Simulate a later invitation expiring with a separate 30-second pick window.
    sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
        .bind(now() + 62_000).bind(round).execute(&store.0).await.unwrap();
    assert_eq!(api.post("/rooms/draft/pick", pick.clone(), host).await.status(), 200);
    let expired_at = now() - 1;
    sqlx::query("UPDATE hex_binding_invites SET expires_at=? WHERE round_id=?")
        .bind(expired_at).bind(round).execute(&store.0).await.unwrap();
    sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
        .bind(expired_at + 30_000).bind(round).execute(&store.0).await.unwrap();
    let expired = api.state(guest).await;
    let draft = &expired["room"]["draft"];
    let expired_response = json!({"roundId":round,"inviteId":draft["bindingInvite"]["id"],"accept":true});
    assert_eq!(draft["bindingInvite"]["expired"], true);
    assert_eq!(api.post("/rooms/draft/binding", expired_response, guest).await.status(), 409);
    crate::draft::settle_expired(&store).await.unwrap();
    assert_eq!(api.state(guest).await["room"]["draft"]["locked"], 0);
    // Guest can now pick manually. Leave enough time to test another invitation.

    sqlx::query("UPDATE hex_hands SET cards=json_set(cards, '$[0]', 'v2_tactic_01') WHERE round_id=? AND user_id=?")
        .bind(round).bind(guest_id).execute(&store.0).await.unwrap();
    let guest_pick = json!({"roundId":round,"slot":0,"cardId":"v2_tactic_01"});
    assert_eq!(api.post("/rooms/draft/pick", guest_pick.clone(), guest).await.status(), 200);
    sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
        .bind(now() + 62_000).bind(round).execute(&store.0).await.unwrap();
    assert_eq!(api.post("/rooms/draft/pick", pick, host).await.status(), 200);
    response["accept"] = json!(true);
    assert_eq!(api.post("/rooms/draft/binding", response.clone(), guest).await.status(), 409);
    response["inviteId"] = api.state(guest).await["room"]["draft"]["bindingInvite"]["id"].clone();
    assert_eq!(api.post("/rooms/draft/binding", response, guest).await.status(), 200);
    let accepted = api.state(late).await;
    assert!(accepted["room"]["draft"]["bindingInvite"].is_null());
    let draft = &accepted["room"]["draft"];
    let bound_at = draft["twinBoundAt"].as_i64().expect("teammates see when the binding was accepted");
    assert!(bound_at <= draft["serverNow"].as_i64().unwrap());
    assert_eq!(api.state(host).await["room"]["draft"]["twinBoundAt"], bound_at);
    let selections = draft["selections"].as_array().unwrap();
    assert_eq!(selections.len(), 2);
    for (user, partner) in [(host_id, guest_id), (guest_id, host_id)] {
        let choice = selections.iter().find(|item| item["userId"] == *user).unwrap();
        assert_eq!(choice["targetUserId"], *partner);
        assert_eq!(choice["card"]["id"], "v12_team_twin");
    }
    assert_eq!(draft["locked"], 2);
    assert_eq!(api.post("/rooms/draft/pick", guest_pick.clone(), guest).await.status(), 409);
    assert_eq!(api.post("/rooms/draft/refresh", guest_pick, guest).await.status(), 409);
    let recorded: (String, String) = sqlx::query_as("SELECT card_id,options FROM hex_pick_events WHERE round_id=? AND user_id=?")
        .bind(round).bind(guest_id).fetch_one(&store.0).await.unwrap();
    assert_eq!(recorded, ("v12_team_twin".into(), "[]".into()));
    let sender_pick: (String, String) = sqlx::query_as("SELECT card_id,options FROM hex_pick_events WHERE round_id=? AND user_id=?")
        .bind(round).bind(host_id).fetch_one(&store.0).await.unwrap();
    assert_eq!(sender_pick.0, "v12_team_twin");
    let offers: Vec<String> = serde_json::from_str(&sender_pick.1).unwrap();
    assert_eq!(offers.len(), 4);
    assert_eq!(offers[3], "v12_team_twin");

    let next = json!({"roomCode":room,"previousRoundId":round,"simulation":true});
    // A recipient who has not picked must also count as locked and skip timeout selection.
    sqlx::query("UPDATE hex_hands SET cards=json_set(cards, '$[0]', 'v2_tactic_01') WHERE round_id=? AND user_id=?")
        .bind(round).bind(late_id).execute(&store.0).await.unwrap();
    let late_pick = json!({"roundId":round,"slot":0,"cardId":"v2_tactic_01"});
    assert_eq!(api.post("/rooms/draft/pick", late_pick, late).await.status(), 200);
    assert_eq!(api.post("/rooms/draft/start", next, host).await.status(), 200);
    let draft = api.state(host).await["room"]["draft"].clone();
    let round = draft["id"].as_i64().unwrap();
    sqlx::query("UPDATE hex_hands SET cards=json_set(cards, '$[6]', 'v12_team_twin') WHERE round_id=? AND user_id=?")
        .bind(round).bind(host_id).execute(&store.0).await.unwrap();
    let pick = json!({"roundId":round,"slot":3,"cardId":"v12_team_twin","targetUserId":guest_id});
    assert_eq!(api.post("/rooms/draft/pick", pick, host).await.status(), 200);
    let guest_draft = api.state(guest).await["room"]["draft"].clone();
    let invite_id = &guest_draft["bindingInvite"]["id"];
    let response = json!({"roundId":round,"inviteId":invite_id,"accept":true});
    assert_eq!(api.post("/rooms/draft/binding", response, guest).await.status(), 200);
    let selection = json!({"roundId":round,"slot":0,"cardId":guest_draft["options"][0]["card"]["id"]});
    assert_eq!(api.post("/rooms/draft/pick", selection, guest).await.status(), 409);
    sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
        .bind(now()-1).bind(round).execute(&store.0).await.unwrap();
    crate::draft::settle_expired(&store).await.unwrap();
    let draft = api.state(guest).await["room"]["draft"].clone();
    assert_eq!(draft["locked"], 3);
    assert_eq!(draft["automatic"], false);
    assert!(draft["selections"].as_array().unwrap().iter().any(|choice| {
        choice["userId"] == *guest_id && choice["card"]["id"] == "v12_team_twin"
    }));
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
async fn audience_can_watch_but_only_one_can_take_the_open_seat() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("audience.sqlite")).await.unwrap();
    let mut accounts = Vec::new();
    for n in 1..=7 {
        let user = store.register(&format!("audience_{n}"), &format!("队员{n}"), LEGACY_HASH).await.unwrap();
        let secret = format!("{n:064x}");
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&secret));
        store.add_session(&hash, user.id, now() + 60_000).await.unwrap();
        accounts.push((user.id, format!("tongzhuo_session={secret}")));
    }
    let (owner_id, owner) = &accounts[0];
    store.create_room(*owner_id).await.unwrap();
    let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
        .bind(owner_id).fetch_one(&store.0).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api { client: Client::new(), url: format!("http://{}", listener.local_addr().unwrap()) };
    let router = api::router(store.clone(), false, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let join = json!({"code":code});
    for (_, cookie) in &accounts[1..] {
        assert_eq!(api.post("/rooms/join", join.clone(), cookie).await.status(), 200);
    }
    let (id_a, spectator_a) = &accounts[5];
    let (id_b, spectator_b) = &accounts[6];
    for (id, viewer) in [(&accounts[5].0, spectator_a), (&accounts[6].0, spectator_b)] {
        let snapshot = api.state(viewer).await;
        assert_eq!(snapshot["room"]["spectating"], true);
        assert_eq!(snapshot["room"]["members"].as_array().unwrap().len(), 5);
        assert!(snapshot["room"]["spectators"].as_array().unwrap().iter().any(|person| person["id"] == *id));
        assert_eq!(api.post("/rooms/seat", join.clone(), viewer).await.status(), 409);
    }
    let draft: Value = api.post("/rooms/draft/start", json!({"roomCode":code,"simulation":true}), owner)
        .await.error_for_status().unwrap().json().await.unwrap();
    assert_eq!(draft["room"]["draft"]["participants"], 5);
    let (token, _) = api.pair(owner, "lcu-1", "测试房主").await;
    for (id, game_identity) in [(id_a, "lcu-2"), (id_b, "lcu-3")] {
        sqlx::query("UPDATE users SET puuid=?,riot_id='观众',tag_line='CN1' WHERE id=?")
            .bind(game_identity).bind(id).execute(&store.0).await.unwrap();
    }
    let before_promotion = game(&json!(code));
    assert_eq!(api.bearer("/match/report", Some(before_promotion.clone()), &token).await.status(), 200);
    let endpoint = format!("/rooms/matches/HN1/{}", before_promotion["gameId"].as_str().unwrap());
    let detail: Value = api.call(&endpoint, None, spectator_a, "").await.error_for_status().unwrap().json().await.unwrap();
    assert_eq!(detail["roomMembers"].as_array().unwrap().len(), 1);
    assert_eq!(detail["canReview"], false);
    let reactions = format!("{endpoint}/reactions");
    let rose = json!({"roomCode":code, "targetUserId":owner_id, "kind":"rose", "amount":20});
    assert_eq!(api.post(&reactions, rose.clone(), owner).await.status(), 409);
    let mut invalid = rose.clone();
    invalid["amount"] = json!(21);
    assert_eq!(api.post(&reactions, invalid, spectator_a).await.status(), 400);
    let absent = json!({"roomCode":code, "targetUserId":accounts[1].0, "kind":"egg", "amount":1});
    assert_eq!(api.post(&reactions, absent, spectator_a).await.status(), 409);
    let egg = json!({"roomCode":code, "targetUserId":owner_id, "kind":"egg", "amount":20});
    let (left, right) = tokio::join!(api.post(&reactions, rose.clone(), spectator_a), api.post(&reactions, egg, spectator_a));
    let mut statuses = [left.status().as_u16(), right.status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 429]);
    let shared = api.state(owner).await;
    let received = shared["room"]["latestGame"]["reactions"].as_array().unwrap();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0]["participantId"], 1);
    assert_eq!(received[0]["count"], 20);
    assert_eq!(received[0]["sender"], "队员6");
    assert_eq!(api.post("/rooms/leave", json!({}), &accounts[4].1).await.status(), 200);
    let (a, b) = tokio::join!(api.post("/rooms/seat", join.clone(), spectator_a), api.post("/rooms/seat", join, spectator_b));
    let mut statuses = [a.status().as_u16(), b.status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200,409]);
    let current = api.state(owner).await;
    assert_eq!(current["room"]["members"].as_array().unwrap().len(), 5);
    assert_eq!(current["room"]["spectators"].as_array().unwrap().len(), 1);
    let mut mid_match = before_promotion.clone();
    mid_match["gameId"] = json!("301056769723");
    assert_eq!(api.bearer("/match/report", Some(mid_match), &token).await.status(), 200);
    let mut next_match = before_promotion;
    next_match["gameId"] = json!("301056769724");
    next_match["startedAt"] = json!(now());
    next_match["gameDuration"] = json!(180);
    assert_eq!(api.bearer("/match/report", Some(next_match), &token).await.status(), 200);
    assert_eq!(api.post(&reactions, rose, spectator_b).await.status(), 409);
    assert_eq!(api.state(owner).await["room"]["latestGame"]["reactions"], json!([]));
    let saved: Value = api.call(&endpoint, None, owner, "").await.json().await.unwrap();
    assert_eq!(saved["reactions"], json!(received));
    for (id, number) in [("301056769723",1),("301056769724",2)] {
        let detail: Value = api.call(&format!("/rooms/matches/HN1/{id}"), None, owner, "")
            .await.error_for_status().unwrap().json().await.unwrap();
        assert_eq!(detail["roomMembers"].as_array().unwrap().len(), number);
    }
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
        assert_eq!(status, 200);
        if api.state(&tokens[index]).await["room"]["spectating"] == false {
            admitted.push(index);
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
        format!("{}#{}", first["gameName"].as_str().unwrap(), first["tagLine"].as_str().unwrap())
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
    let room_detail: Value = api
        .call(
            &format!(
                "/rooms/matches/{}/{}",
                report["platformId"].as_str().unwrap(),
                report["gameId"].as_str().unwrap()
            ),
            None,
            member,
            "",
        )
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(room_detail["roomTeamId"], 100);
    assert_eq!(room_detail["players"].as_array().unwrap().len(), 10);
    for (participant, champion) in [(owner, 1), (&tokens[index - 1], 2)] {
        let history: Vec<Value> = api
            .call("/rooms/matches", None, participant, "")
            .await
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0]["gameId"], report["gameId"]);
        assert_eq!(history[0]["championId"], champion);
        assert_eq!(history[0]["win"], true);
    }
    let spectator = &tokens[*admitted.iter().find(|&&i| i != index - 1).unwrap()];
    let history: Vec<Value> = api
        .call("/rooms/matches", None, spectator, "")
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(history.is_empty());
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

    let host_puuid: String = sqlx::query_scalar("SELECT puuid FROM users WHERE id=(SELECT owner_id FROM rooms WHERE code='ABC234')")
        .fetch_one(&partial_store.0).await.unwrap();
    api.bearer("/collector/heartbeat", Some(json!({"status":"ready","gameflow":{"phase":"Lobby","partyPuuids":[host_puuid]}})), &token)
        .await.error_for_status().unwrap();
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
        .bind(began + 20_000)
        .bind(round_id)
        .execute(&partial_store.0)
        .await
        .unwrap();
    sqlx::query("UPDATE hex_hands SET selected_slot = 0, locked_at = ?, cards = json_set(cards, '$[0]', 'dmg_001') WHERE round_id = ?")
        .bind(began + 13_212).bind(round_id).execute(&partial_store.0).await.unwrap();
    let mut scored = report.clone();
    scored["gameId"] = json!("301056769723");
    scored["queueId"] = json!(2400);
    scored["mapId"] = json!(12);
    scored["gameMode"] = json!("KIWI");
    scored["startedAt"] = json!(began);
    scored["gameDuration"] = json!(180);
    scored["players"][0]["stats"]["totalDamageDealtToChampions"] = json!(25000);
    scored["players"][0]["stats"]["totalHeal"] = json!(5000);
    // Room uploads include additional client and event statistics beyond the base scoreboard.
    let stats = scored["players"][0]["stats"].as_object_mut().unwrap();
    for index in stats.len()..129 {
        stats.insert(format!("extraClientStat{index}"), json!(1));
    }
    let mut over_limit = scored.clone();
    let stats = over_limit["players"][0]["stats"].as_object_mut().unwrap();
    for index in stats.len()..161 {
        stats.insert(format!("extraClientStat{index}"), json!(1));
    }
    assert_eq!(
        api.bearer("/match/report", Some(over_limit), &token).await.status(),
        422
    );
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
    assert_eq!(room_result["players"][0]["stats"]["extraClientStat128"], 1);
    let host_result = &room_result["settlement"]["players"][0];
    assert_eq!(host_result["card"]["id"], "dmg_001");
    assert_eq!(host_result["originalDamage"], 25000);
    assert_eq!(host_result["adjustedDamage"], 27000);
    let outsider = (1..7).find(|index| !admitted.contains(index)).unwrap();
    assert_eq!(api.state(&tokens[outsider]).await["room"]["spectating"], true);
    assert_eq!(api.call("/rooms/matches/HN1/301056769723", None, &tokens[outsider], "").await.status(), 200);
    assert_eq!(api.post("/rooms/leave", json!({}), &tokens[outsider]).await.status(), 200);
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
    for id in 301056769725_i64..301056769776 {
        let mut extra = report.clone();
        extra["gameId"] = json!(id.to_string());
        assert_eq!(api.bearer("/match/report", Some(extra), &token).await.status(), 200);
    }
    for (query, expected_page, expected_items) in [("", 1, 10), ("?page=2", 2, 10), ("?page=99", 6, 4)] {
        let listing: Value = api
            .call(&format!("/rooms/matches/page{query}"), None, room_reader, "")
            .await
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(listing["page"], expected_page);
        assert_eq!(listing["total"], 54);
        let items = listing["items"].as_array().unwrap();
        assert_eq!(items.len(), expected_items);
        assert!(items.iter().all(|item| item["championId"] == 2));
        if expected_page == 6 {
            assert_eq!(items.last().unwrap()["gameId"], report["gameId"]);
        }
    }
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

#[tokio::test]
async fn desktop_members_collect_for_web_host_and_concurrent_reports_settle_once() {
    for coordinated in [false, true] {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("desktop.sqlite")).await.unwrap();
    let mut users = Vec::new();
    for index in 1..=3 {
        let user = store.register(&format!("desktop_{index}"), &format!("队员{index}"), LEGACY_HASH).await.unwrap();
        let secret = format!("{index:064x}");
        store.add_session(&hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&secret)), user.id, now() + 60_000).await.unwrap();
        sqlx::query("UPDATE users SET puuid=?, riot_id=?, tag_line='CN1' WHERE id=?")
            .bind(format!("lcu-{index}")).bind(format!("队员{index}")).bind(user.id).execute(&store.0).await.unwrap();
        users.push((user.id, format!("tongzhuo_session={secret}")));
    }
    let [(host, host_cookie), (first, first_cookie), (second, second_cookie)] = users.as_slice() else { unreachable!() };
    store.create_room(*host).await.unwrap();
    let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?").bind(host).fetch_one(&store.0).await.unwrap();
    store.join_room(*first, &code).await.unwrap();
    store.join_room(*second, &code).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api { client: Client::new(), url: format!("http://{}", listener.local_addr().unwrap()) };
    let router = api::router(store.clone(), false, false);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let heartbeat_path = if coordinated { "/collector/sync" } else { "/collector/heartbeat" };
    let heartbeat_status = if coordinated { 200 } else { 204 };
    let mut tokens = Vec::new();
    for (index, cookie) in [(2, first_cookie), (3, second_cookie)] {
        let pairing: Value = api.post("/collector/auto-pair-code", json!({"desktop": true}), cookie).await.error_for_status().unwrap().json().await.unwrap();
        let paired: Value = api.post("/collector/pair", json!({"code":pairing["code"], "coordinated":coordinated, "identity":{"puuid":format!("lcu-{index}"),"gameName":format!("队员{index}"),"tagLine":"CN1"}}), "")
            .await.error_for_status().unwrap().json().await.unwrap();
        tokens.push(paired["token"].as_str().unwrap().to_owned());
    }
    assert_eq!(api.state(host_cookie).await["collectorStatus"], "unpaired");
    let solo = json!({"status":"ready","gameflow":{"phase":"Lobby","partyPuuids":["lcu-2"]}});
    assert_eq!(api.bearer(heartbeat_path, Some(solo), &tokens[0]).await.status(), heartbeat_status);
    assert!(api.state(host_cookie).await["room"]["gameflow"].is_null());
    let mut selecting = json!({"status":"ready","gameflow":{"phase":"ChampSelect","champSelectId":"54321",
        "partyPuuids":["lcu-1","lcu-2","lcu-3"],"champions":{"lcu-1":53,"lcu-2":22}}});
    for token in &tokens {
        assert_eq!(api.bearer(heartbeat_path, Some(selecting.clone()), token).await.status(), heartbeat_status);
    }
    let room = api.state(host_cookie).await["room"].clone();
    assert_eq!(room["gameflow"]["phase"], "ChampSelect");
    assert_eq!(room["championSelection"], json!({"championId":53,"attemptId":"54321"}));
    assert!(room["gameflow"].get("champions").is_none());
    assert_eq!(api.state(first_cookie).await["room"]["championSelection"]["championId"], 22);
    assert!(api.state(second_cookie).await["room"].get("championSelection").is_none());
    selecting["gameflow"]["champions"] = json!({"lcu-1":22,"lcu-2":53});
    for token in &tokens {
        assert_eq!(api.bearer(heartbeat_path, Some(selecting.clone()), token).await.status(), heartbeat_status);
    }
    assert_eq!(api.state(host_cookie).await["room"]["championSelection"]["championId"], 22);
    assert_eq!(api.state(first_cookie).await["room"]["championSelection"]["championId"], 53);
    assert!(room["draft"].is_object());
    sqlx::query("UPDATE hex_hands SET selected_slot = 0, locked_at = ? WHERE round_id = ?")
        .bind(now()).bind(room["draft"]["id"].as_i64().unwrap()).execute(&store.0).await.unwrap();
    assert_eq!(api.post("/rooms/kick", json!({"roomCode":code,"userId":second}), first_cookie).await.status(), 403);

    let waiting = json!({"status":"waitingForLol"});
    assert_eq!(api.bearer(heartbeat_path, Some(waiting), &tokens[0]).await.status(), heartbeat_status);
    assert_eq!(api.state(host_cookie).await["room"]["gameflow"]["phase"], "ChampSelect");
    let mut report = game(&json!(code));
    report["startedAt"] = json!(now());
    report["gameDuration"] = json!(60);
    report["gameMode"] = json!("KIWI");
    report["mapId"] = json!(12);
    report["queueId"] = json!(2400);
    let mut unrelated = report.clone();
    unrelated["players"][0]["puuid"] = json!("other-1");
    unrelated["players"][2]["puuid"] = json!("other-3");
    assert_eq!(api.bearer("/match/report", Some(unrelated), &tokens[0]).await.status(), 403);
    let (left, right) = tokio::join!(
        api.bearer("/match/report", Some(report.clone()), &tokens[0]),
        api.bearer("/match/report", Some(report.clone()), &tokens[1]),
    );
    let right: Value = right.error_for_status().unwrap().json().await.unwrap();
    if coordinated {
        assert!(left.status().is_success() || left.status() == 503);
        let retry: Value = api.bearer("/match/report", Some(report.clone()), &tokens[0]).await.error_for_status().unwrap().json().await.unwrap();
        assert_eq!(retry["duplicate"], true);
    } else {
        let left: Value = left.error_for_status().unwrap().json().await.unwrap();
        assert_ne!(left["duplicate"], right["duplicate"]);
    }
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM room_match WHERE game_id = ? AND hex_result IS NOT NULL")
        .bind(report["gameId"].as_str().unwrap()).fetch_one(&store.0).await.unwrap();
    assert_eq!(saved, 1);
    assert_eq!(api.state(host_cookie).await["room"]["latestGame"]["gameId"], report["gameId"]);
    assert_eq!(api.post("/rooms/kick", json!({"roomCode":code,"userId":second}), host_cookie).await.status(), 200);
    assert_eq!(api.bearer("/match/report", Some(report), &tokens[1]).await.status(), 403);
    }
}

#[tokio::test]
async fn profile_changes_the_signed_in_users_nickname_and_serves_a_versioned_avatar() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("profile.sqlite")).await.unwrap();
    let user = store.register("profile_test", "旧昵称", LEGACY_HASH).await.unwrap();
    let secret = "c".repeat(64);
    let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&secret));
    store.add_session(&hash, user.id, now() + 60_000).await.unwrap();
    let cookie = format!("tongzhuo_session={secret}");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api { client: Client::new(), url: format!("http://{}", listener.local_addr().unwrap()) };
    let router = api::router(store, false, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let png = "89504e470d0a1a0a0000000d4948445200000001000000010804000000b51c0c020000000b4944415478da6364f80f00010501012718e3660000000049454e44ae426082";
    let save = json!({"nickname":"  新昵称  ","avatarPng":png});
    assert_eq!(api.post("/profile/details", save.clone(), "").await.status(), 401);
    assert_eq!(api.post("/profile/details", json!({"nickname":"新昵称","avatarPng":"3c7376673e"}), &cookie).await.status(), 400);
    let state: Value = api.post("/profile/details", save, &cookie).await.error_for_status().unwrap().json().await.unwrap();
    let version = state["user"]["avatarUpdatedAt"].as_i64().unwrap();
    assert_eq!(state["user"]["nickname"], "新昵称");
    let path = format!("/profile/avatar/{}/{version}", user.id);
    let image = api.call(&path, None, &cookie, "").await.error_for_status().unwrap();
    assert_eq!(image.headers()["content-type"], "image/png");
    assert_eq!(hex::encode(image.bytes().await.unwrap()), png);
    assert_eq!(api.call(&path, None, "", "").await.status(), 401);

    let appearance = "/profile/appearance";
    let chains = json!({"lowestDamageEffect":"chains"});
    assert_eq!(state["user"]["lowestDamageEffect"], "simple");
    assert_eq!(api.post(appearance, chains.clone(), "").await.status(), 401);
    assert_eq!(api.post(appearance, json!({"lowestDamageEffect":"ghostTear"}), &cookie).await.status(), 400);
    assert_eq!(api.post(appearance, json!({"lowestDamageEffect":"unsupported"}), &cookie).await.status(), 400);
    api.post(appearance, json!({"lowestDamageEffect":"simple"}), &cookie).await.error_for_status().unwrap();
    assert_eq!(api.state(&cookie).await["user"]["lowestDamageEffect"], "simple");
    api.post(appearance, chains, &cookie).await.error_for_status().unwrap();
    let state = api.state(&cookie).await;
    assert_eq!(state["user"]["lowestDamageEffect"], "chains");
    assert_eq!(state["user"]["avatarUpdatedAt"], version);
}

#[tokio::test]
async fn friends_use_public_ids_and_nickname_search_without_confusing_duplicate_names() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("friends.sqlite")).await.unwrap();
    let owner = store.register("admin", "kkk", LEGACY_HASH).await.unwrap();
    let first = store.register("friend_one", "同名队友", LEGACY_HASH).await.unwrap();
    let second = store.register("friend_two", "同名队友", LEGACY_HASH).await.unwrap();
    let discarded = store.register("discarded", "临时账号", LEGACY_HASH).await.unwrap();
    assert_eq!(owner.friend_id, 0);
    assert_eq!(first.friend_id, 1);
    assert_eq!(second.friend_id, 2);
    assert_eq!(discarded.friend_id, 3);
    sqlx::query("DELETE FROM users WHERE id=?").bind(discarded.id).execute(&store.0).await.unwrap();
    let replacement = store.register("replacement", "后来注册", LEGACY_HASH).await.unwrap();
    assert_eq!(replacement.friend_id, 4);

    let owner_secret = "d".repeat(64);
    let first_secret = "e".repeat(64);
    for (secret, user_id) in [(&owner_secret, owner.id), (&first_secret, first.id)] {
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(secret));
        store.add_session(&hash, user_id, now() + 60_000).await.unwrap();
    }
    let owner_cookie = format!("tongzhuo_session={owner_secret}");
    let first_cookie = format!("tongzhuo_session={first_secret}");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api { client: Client::new(), url: format!("http://{}", listener.local_addr().unwrap()) };
    let router = api::router(store, false, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    assert_eq!(api.state(&owner_cookie).await["user"]["friendId"], "0");
    let matches: Value = api.call("/friends/search?q=同名", None, &owner_cookie, "").await
        .error_for_status().unwrap().json().await.unwrap();
    assert_eq!(matches.as_array().unwrap().len(), 2);
    assert_eq!(matches[0]["friendId"], "1");
    assert_eq!(matches[1]["friendId"], "2");
    let exact: Value = api.call("/friends/search?q=2", None, &owner_cookie, "").await
        .error_for_status().unwrap().json().await.unwrap();
    assert!(exact.as_array().unwrap().iter().any(|user| user["friendId"] == "2"));

    assert_eq!(api.post("/friends/request", json!({"friendId":"0"}), &owner_cookie).await.status(), 400);
    let owner_friends: Value = api.post("/friends/request", json!({"friendId":"1"}), &owner_cookie).await
        .error_for_status().unwrap().json().await.unwrap();
    assert_eq!(owner_friends["outgoing"][0]["friendId"], "1");
    assert_eq!(api.post("/friends/request", json!({"friendId":"1"}), &owner_cookie).await.status(), 409);
    let first_friends: Value = api.call("/friends", None, &first_cookie, "").await
        .error_for_status().unwrap().json().await.unwrap();
    assert_eq!(first_friends["incoming"][0]["friendId"], "0");
    assert_eq!(api.state(&first_cookie).await["hasIncomingFriendRequests"], true);
    assert_eq!(api.state(&owner_cookie).await["hasIncomingFriendRequests"], false);

    let accepted: Value = api.post("/friends/respond", json!({"friendId":"0","accept":true}), &first_cookie).await
        .error_for_status().unwrap().json().await.unwrap();
    assert_eq!(accepted["friends"][0]["friendId"], "0");
    assert_eq!(api.state(&first_cookie).await["hasIncomingFriendRequests"], false);
    let owner_friends: Value = api.call("/friends", None, &owner_cookie, "").await
        .error_for_status().unwrap().json().await.unwrap();
    assert_eq!(owner_friends["friends"][0]["friendId"], "1");
    let removed: Value = api.post("/friends/remove", json!({"friendId":"1"}), &owner_cookie).await
        .error_for_status().unwrap().json().await.unwrap();
    assert!(removed["friends"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn game_account_api_scopes_selection_and_healing_override_to_authorized_users() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("account-api.sqlite")).await.unwrap();
    let kkk = store.register("admin", "kkk", LEGACY_HASH).await.unwrap();
    let guest = store.register("guest", "kkk", LEGACY_HASH).await.unwrap();
    store.bootstrap_super_admin("admin").await.unwrap();
    let mut cookies = Vec::new();
    for (index, id) in [kkk.id, guest.id].into_iter().enumerate() {
        let secret = format!("{:064x}", index+31);
        let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&secret));
        store.add_session(&hash, id, now()+600_000).await.unwrap();
        cookies.push(format!("tongzhuo_session={secret}"));
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api { client: Client::new(), url: format!("http://{}", listener.local_addr().unwrap()) };
    let router = api::router(store.clone(), false, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    for user in [kkk.id, guest.id] {
        let identity = crate::collector::Identity { puuid: "shared".into(), game_name: "同一游戏号".into(), tag_line: "CN1".into() };
        let mut connection = store.0.acquire().await.unwrap();
        crate::game_accounts::save(&mut connection, user, &identity).await.unwrap();
    }
    let account = api.state(&cookies[0]).await["user"]["gameAccounts"][0]["id"].clone();
    let body = json!({"accountId":account});
    assert_eq!(api.post("/profile/game-account", body.clone(), "").await.status(), 401);
    assert_eq!(api.post("/profile/game-account", body.clone(), &cookies[1]).await.status(), 409);
    assert_eq!(api.post("/profile/game-account", body, &cookies[0]).await.status(), 200);
    let guest_account = api.state(&cookies[1]).await["user"]["gameAccounts"][0]["id"].clone();
    assert_eq!(api.post("/profile/game-account", json!({"accountId":guest_account}), &cookies[1]).await.status(), 200);
    store.create_room(kkk.id).await.unwrap();
    let code = api.state(&cookies[0]).await["room"]["code"].clone();
    let conflict = api.post("/rooms/join", json!({"code":code}), &cookies[1]).await;
    assert_eq!(conflict.status(), 409);
    let conflict: Value = conflict.json().await.unwrap();
    assert_eq!(conflict["code"], "ROOM_GAME_ACCOUNT_CONFLICT");
    let path = format!("/admin/users/{}/healing-card", kkk.id);
    assert_eq!(api.post(&path, json!({"enabled":true}), &cookies[1]).await.status(), 403);
    assert_eq!(api.post(&format!("/admin/users/{}/healing-card", guest.id), json!({"enabled":true}), &cookies[0]).await.status(), 400);
    assert_eq!(api.post(&path, json!({"enabled":true}), &cookies[0]).await.status(), 200);
    let detail: Value = api.call(&format!("/admin/users/{}", kkk.id), None, &cookies[0], "").await.json().await.unwrap();
    assert_eq!(detail["forceHealingCard"], true);
    assert_eq!(api.post(&path, json!({"enabled":false}), &cookies[0]).await.status(), 200);
    let audit_count: i64 = sqlx::query_scalar("SELECT count(*) FROM admin_audit WHERE action='account.healing_card'")
        .fetch_one(&store.0).await.unwrap();
    assert_eq!(audit_count, 2);
}

#[tokio::test]
async fn healing_override_is_guaranteed_only_for_kkk_and_publishes_additive_version_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("healing.sqlite");
    let store = Store::open(&path).await.unwrap();
    let kkk = store.register("admin", "kkk", LEGACY_HASH).await.unwrap().id;
    let guest = store.register("guest", "队友", LEGACY_HASH).await.unwrap().id;
    store.create_room(kkk).await.unwrap();
    let (room_id, code): (i64,String) = sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
        .bind(kkk).fetch_one(&store.0).await.unwrap();
    store.join_room(guest, &code).await.unwrap();
    let (current_id, body): (String,String) = sqlx::query_as("SELECT id,body FROM hex_catalog WHERE family='enchanter_heal_damage' AND current=1")
        .fetch_one(&store.0).await.unwrap();
    let card: crate::draft::Card = serde_json::from_str(&body).unwrap();
    assert!(matches!(&card.rule, Some(crate::hex_rules::Rule::Milestone { variant }) if variant=="enchanterHealBonus"));
    let old: String = sqlx::query_scalar("SELECT body FROM hex_catalog WHERE id='enchanter_heal_damage'")
        .fetch_one(&store.0).await.unwrap();
    assert!(old.contains("enchanterHealDamage"));
    // Even if the general draw pool disables it, this explicit override still offers it.
    sqlx::query("UPDATE hex_catalog SET enabled=0 WHERE id=?").bind(&current_id).execute(&store.0).await.unwrap();
    assert!(store.set_healing_card(kkk, kkk, true).await.unwrap());
    assert!(!store.set_healing_card(kkk, guest, true).await.unwrap());
    for _ in 0..12 {
        let mut tx = store.room_write().await.unwrap();
        let round = crate::draft::deal_round(&mut tx, room_id, vec![kkk, guest], None, true).await.unwrap();
        for user in [kkk,guest] {
            let raw: String = sqlx::query_scalar("SELECT cards FROM hex_hands WHERE round_id=? AND user_id=?")
                .bind(round).bind(user).fetch_one(&mut *tx).await.unwrap();
            let cards: Vec<String> = serde_json::from_str(&raw).unwrap();
            if user==kkk {
                assert_eq!(cards[0], current_id);
                assert_eq!(cards.iter().filter(|id| **id==current_id).count(), 1);
            } else { assert!(!cards.contains(&current_id)); }
        }
        tx.commit().await.unwrap();
    }
    store.set_healing_card(kkk, kkk, false).await.unwrap();
    let mut tx = store.room_write().await.unwrap();
    let round = crate::draft::deal_round(&mut tx, room_id, vec![kkk], None, true).await.unwrap();
    let raw: String = sqlx::query_scalar("SELECT cards FROM hex_hands WHERE round_id=?")
        .bind(round).fetch_one(&mut *tx).await.unwrap();
    assert!(!raw.contains(&current_id));
    tx.commit().await.unwrap();
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM hex_catalog WHERE family='enchanter_heal_damage'")
        .fetch_one(&store.0).await.unwrap();
    drop(store);
    let reopened = Store::open(&path).await.unwrap();
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM hex_catalog WHERE family='enchanter_heal_damage'")
        .fetch_one(&reopened.0).await.unwrap();
    assert_eq!(before, after);
}
