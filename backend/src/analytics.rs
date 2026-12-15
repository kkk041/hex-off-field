use crate::store::{Store, now};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Filter {
    pub days: Option<i64>,
    pub user_id: Option<i64>,
    pub room_key: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn confirmed_refreshed_choices_survive_room_deletion_and_merge_versions() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("analytics.sqlite"))
            .await
            .unwrap();
        let user = store
            .register("analyst", "分析玩家", "unused")
            .await
            .unwrap();
        store.create_room(user.id).await.unwrap();
        let (room, key, code): (i64, String, String) =
            sqlx::query_as("SELECT id,room_key,code FROM rooms")
                .fetch_one(&store.0)
                .await
                .unwrap();
        let at = now();
        let round: i64 = sqlx::query_scalar(
            "INSERT INTO hex_rounds(room_id,deadline_at) VALUES(?,?) RETURNING id",
        )
        .bind(room)
        .bind(at)
        .fetch_one(&store.0)
        .await
        .unwrap();
        let original = "v2_convert_01";
        let latest: String =
            sqlx::query_scalar("SELECT id FROM hex_catalog WHERE family=? AND current=1")
                .bind(original)
                .fetch_one(&store.0)
                .await
                .unwrap();
        let cards = json!([
            original,
            "v2_convert_02",
            "v2_convert_03",
            latest,
            "v2_convert_04",
            "v2_convert_05"
        ]);
        sqlx::query("INSERT INTO hex_hands(round_id,user_id,cards,refreshed) VALUES(?,?,?,1)")
            .bind(round)
            .bind(user.id)
            .bind(cards.to_string())
            .execute(&store.0)
            .await
            .unwrap();
        assert_eq!(
            store.pick_analytics(&Filter::default()).await.unwrap()["summary"]["picks"],
            0
        );
        sqlx::query("UPDATE hex_hands SET selected_slot=0,locked_at=? WHERE round_id=?")
            .bind(at)
            .bind(round)
            .execute(&store.0)
            .await
            .unwrap();
        // A historical selection without candidate data contributes to usage, not offer rate.
        sqlx::query("INSERT INTO hex_pick_events VALUES(?,?,?,?,?,?,?,?)")
            .bind(round + 1)
            .bind(user.id)
            .bind(&key)
            .bind(&code)
            .bind(at)
            .bind(original)
            .bind("[]")
            .bind(1)
            .execute(&store.0)
            .await
            .unwrap();
        let stats = store.pick_analytics(&Filter::default()).await.unwrap();
        assert_eq!(stats["summary"]["picks"], 2);
        assert_eq!(stats["summary"]["knownOptions"], 1);
        assert_eq!(stats["cards"][0]["family"], original);
        assert_eq!(stats["cards"][0]["picks"], 2);
        assert_eq!(stats["cards"][0]["knownPicks"], 1);
        assert_eq!(stats["cards"][0]["status"], "enabled");
        sqlx::query("UPDATE hex_catalog SET enabled=0 WHERE family=? AND current=1")
            .bind(original)
            .execute(&store.0)
            .await
            .unwrap();
        let stats = store.pick_analytics(&Filter::default()).await.unwrap();
        assert_eq!(stats["cards"][0]["status"], "disabled");
        assert_eq!(stats["cards"][0]["picks"], 2);
        assert_eq!(stats["cards"][0]["offered"], 1);
        assert_eq!(stats["cards"][0]["automatic"], 1);
        store.leave_room(user.id).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_hands")
                .fetch_one(&store.0)
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            store.pick_analytics(&Filter::default()).await.unwrap()["summary"]["picks"],
            2
        );
        assert_eq!(
            store
                .pick_analytics(&Filter {
                    user_id: Some(user.id + 1),
                    ..Default::default()
                })
                .await
                .unwrap()["summary"]["picks"],
            0
        );
        assert_eq!(
            store
                .pick_analytics(&Filter {
                    room_key: Some("another-room".into()),
                    ..Default::default()
                })
                .await
                .unwrap()["summary"]["picks"],
            0
        );
    }

    #[tokio::test]
    async fn migration_recovers_settled_choices_without_inventing_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backfill.sqlite");
        let store = Store::open(&path).await.unwrap();
        let user = store
            .register("earlier", "历史玩家", "unused")
            .await
            .unwrap();
        sqlx::query("INSERT INTO match VALUES('CN','123',?,1200,'ARAM',12,450,100)")
            .bind(now())
            .execute(&store.0)
            .await
            .unwrap();
        sqlx::query("INSERT INTO match_player VALUES('CN','123','historic-puuid',1,'历史玩家',1,100,12000,'{}')").execute(&store.0).await.unwrap();
        sqlx::query(
            "INSERT INTO room_match VALUES('deleted-room','OLD123','CN','123',100,?,NULL,?)",
        )
        .bind(
            json!([{"userId":user.id,"puuid":"historic-puuid","nickname":"历史玩家"}]).to_string(),
        )
        .bind(
            json!({"players":[{"participantId":1,"card":{"id":"dmg_001"},"automatic":false}]})
                .to_string(),
        )
        .execute(&store.0)
        .await
        .unwrap();
        sqlx::query("INSERT INTO match VALUES('SIMULATION','124',?,1200,'ARAM',12,450,100)")
            .bind(now())
            .execute(&store.0)
            .await
            .unwrap();
        sqlx::query("INSERT INTO match_player VALUES('SIMULATION','124','historic-puuid',1,'历史玩家',1,100,12000,'{}')").execute(&store.0).await.unwrap();
        sqlx::query("INSERT INTO room_match SELECT room_key,room_code,'SIMULATION','124',owner_player_team_id,member_snapshot,NULL,hex_result FROM room_match WHERE game_id='123'").execute(&store.0).await.unwrap();
        sqlx::raw_sql("DROP TRIGGER hex_pick_inserted; DROP TRIGGER hex_pick_locked; DROP TABLE hex_pick_events; DELETE FROM _sqlx_migrations WHERE version=202612060001;").execute(&store.0).await.unwrap();
        store.0.close().await;
        let store = Store::open(&path).await.unwrap();
        let stats = store.pick_analytics(&Filter::default()).await.unwrap();
        assert_eq!(stats["summary"]["picks"], 1);
        assert_eq!(stats["summary"]["knownOptions"], 0);
        assert_eq!(stats["cards"][0]["offered"], 0);
        assert_eq!(stats["cards"][0]["knownPicks"], 0);
        assert_eq!(stats["cards"][0]["card"]["name"], "救赎者的怒火");
        assert_eq!(stats["cards"][0]["status"], "retired");
        let overview = store.admin_overview().await.unwrap();
        let cards = overview["cards"].as_array().unwrap();
        assert!(cards.iter().any(|card| card["family"] == "fun_001"
            && card["status"] == "retired" && card["version"].is_null()));
        assert!(cards.iter().any(|card| card["family"] == "v2_convert_08"
            && card["status"] == "retired"));
        store.0.close().await;
        let store = Store::open(&path).await.unwrap();
        assert_eq!(
            store.pick_analytics(&Filter::default()).await.unwrap()["summary"]["picks"],
            1
        );
    }
}

// Bind values, never interpolate identifiers supplied by a client.
const SCOPE: &str = "WITH scoped AS (SELECT * FROM hex_pick_events
    WHERE chosen_at>=? AND (? IS NULL OR user_id=?) AND (? IS NULL OR room_key=?))";

impl Store {
    pub(crate) async fn pick_analytics(&self, filter: &Filter) -> Result<Value, sqlx::Error> {
        let days = match filter.days {
            Some(7) => 7,
            Some(30) => 30,
            _ => 0,
        };
        let since = if days == 0 {
            0
        } else {
            now() - days * 86_400_000
        };
        let uid = filter.user_id;
        let room = filter.room_key.as_deref();
        // A read transaction gives totals, charts and ranking the same snapshot.
        let mut tx = self.0.begin().await?;
        let summary_sql = format!("{SCOPE} SELECT json_object('picks',count(*),'rounds',count(DISTINCT round_id),
            'people',count(DISTINCT user_id),'rooms',count(DISTINCT room_key),
            'automatic',COALESCE(sum(automatic),0),'knownOptions',COALESCE(sum(json_array_length(options)>0),0)) FROM scoped");
        let summary: String = sqlx::query_scalar(&summary_sql)
            .bind(since)
            .bind(uid)
            .bind(uid)
            .bind(room)
            .bind(room)
            .fetch_one(&mut *tx)
            .await?;
        let card_sql = format!("{SCOPE},
            choices AS (SELECT COALESCE(c.family,s.card_id) family,count(*) picks,sum(s.automatic) automatic,
                sum(json_array_length(s.options)>0) known_picks FROM scoped s LEFT JOIN hex_catalog c ON c.id=s.card_id GROUP BY 1),
            exposures AS (SELECT DISTINCT s.round_id,s.user_id,COALESCE(c.family,o.value) family FROM scoped s,json_each(s.options) o
                LEFT JOIN hex_catalog c ON c.id=o.value WHERE o.type='text'),
            offers AS (SELECT family,count(*) offered FROM exposures GROUP BY family),
            families AS (SELECT family FROM choices UNION SELECT family FROM offers)
            SELECT json_object('family',f.family,'card',json(c.body),'enabled',c.enabled,'picks',COALESCE(p.picks,0),
                'automatic',COALESCE(p.automatic,0),'offered',COALESCE(o.offered,0),'knownPicks',COALESCE(p.known_picks,0))
            FROM families f LEFT JOIN choices p ON p.family=f.family LEFT JOIN offers o ON o.family=f.family
            LEFT JOIN hex_catalog c ON c.family=f.family AND c.current=1
            ORDER BY COALESCE(p.picks,0) DESC,COALESCE(o.offered,0) DESC,f.family");
        let cards: Vec<String> = sqlx::query_scalar(&card_sql)
            .bind(since)
            .bind(uid)
            .bind(uid)
            .bind(room)
            .bind(room)
            .fetch_all(&mut *tx)
            .await?;
        let trend_sql = format!("{SCOPE} SELECT json_object('day',date(chosen_at/1000,'unixepoch','+8 hours'),
            'picks',count(*),'automatic',sum(automatic)) FROM scoped GROUP BY date(chosen_at/1000,'unixepoch','+8 hours') ORDER BY 1");
        let trend: Vec<String> = sqlx::query_scalar(&trend_sql)
            .bind(since)
            .bind(uid)
            .bind(uid)
            .bind(room)
            .bind(room)
            .fetch_all(&mut *tx)
            .await?;
        tx.commit().await?;
        fn decode(s: String) -> Result<Value, sqlx::Error> {
            serde_json::from_str(&s).map_err(|e| sqlx::Error::Decode(Box::new(e)))
        }
        let mut cards = cards
            .into_iter()
            .map(decode)
            .collect::<Result<Vec<_>, _>>()?;
        for entry in &mut cards {
            let enabled = entry.as_object_mut().and_then(|object| object.remove("enabled"));
            let enabled = enabled.and_then(|value| value.as_i64()).map(|value| value == 1);
            let family = entry["family"].as_str().unwrap_or_default();
            let status = crate::draft::catalog_status(family, enabled);
            if entry["card"].is_null() {
                if family == crate::draft::REBEL_HUNT_ID {
                    entry["card"] = json!(&*crate::draft::REBEL_HUNT);
                } else if let Some(card) = crate::draft::LEGACY_CARDS.iter().find(|c| c.id == family) {
                    entry["card"] = json!(card);
                    entry["historical"] = json!(true);
                }
            }
            entry["status"] = json!(status);
        }
        Ok(json!({"summary":decode(summary)?,"cards":cards,
            "trend":trend.into_iter().map(decode).collect::<Result<Vec<_>,_>>()?,"days":days}))
    }

    pub(crate) async fn analytics_options(&self) -> Result<Value, sqlx::Error> {
        let rooms: Vec<(String,String,i64,i64)> = sqlx::query_as("SELECT room_key,room_code,count(*),max(chosen_at)
            FROM hex_pick_events GROUP BY room_key,room_code ORDER BY max(chosen_at) DESC LIMIT 1000").fetch_all(&self.0).await?;
        let users: Vec<(i64, String)> =
            sqlx::query_as("SELECT id,nickname FROM users ORDER BY nickname,id")
                .fetch_all(&self.0)
                .await?;
        Ok(
            json!({"rooms":rooms.into_iter().map(|(key,code,picks,last)|json!({"key":key,"code":code,"picks":picks,"lastAt":last})).collect::<Vec<_>>(),
            "users":users.into_iter().map(|(id,name)|json!({"id":id,"nickname":name})).collect::<Vec<_>>()}),
        )
    }
}
