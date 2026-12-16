use serde::Serialize;
use sqlx::{FromRow, SqliteConnection};

use crate::{collector::Identity, store::{Store, StoreError}};

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameAccount {
    id: i64,
    riot_id: String,
    active: bool,
}

impl Store {
    pub async fn select_game_account(&self, user_id: i64, account_id: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let account: Option<(String, String, String)> = sqlx::query_as("SELECT puuid,riot_id,tag_line FROM user_game_accounts WHERE id=? AND user_id=?")
            .bind(account_id).bind(user_id).fetch_optional(&mut *tx).await?;
        let (puuid, game_name, tag_line) = account.ok_or(StoreError::IdentityChanged)?;
        activate(&mut tx, user_id, &Identity { puuid: puuid.clone(), game_name, tag_line }).await?;
        sqlx::query("UPDATE users SET account_status='awaitingClient' WHERE id=? AND EXISTS(SELECT 1 FROM collectors WHERE user_id=? AND puuid<>?)")
            .bind(user_id).bind(user_id).bind(&puuid).execute(&mut *tx).await?;
        sqlx::query("UPDATE collectors SET lcu_status='accountMismatch',gameflow=NULL,active_room_key=NULL WHERE user_id=? AND puuid<>?")
            .bind(user_id).bind(&puuid).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn game_accounts(&self, user_id: i64) -> Result<Vec<GameAccount>, StoreError> {
        Ok(sqlx::query_as(
            "SELECT a.id,a.riot_id||'#'||a.tag_line AS riot_id,
                    COALESCE(a.puuid=u.puuid,0) AS active
             FROM user_game_accounts a JOIN users u ON u.id=a.user_id
             WHERE a.user_id=? ORDER BY active DESC,a.id",
        ).bind(user_id).fetch_all(&self.0).await?)
    }
}

pub async fn save(connection: &mut SqliteConnection, user_id: i64, identity: &Identity) -> Result<(), StoreError> {
    sqlx::query("INSERT INTO user_game_accounts(user_id,puuid,riot_id,tag_line) VALUES(?,?,?,?)
        ON CONFLICT(user_id,puuid) DO UPDATE SET riot_id=excluded.riot_id,tag_line=excluded.tag_line")
        .bind(user_id).bind(&identity.puuid).bind(&identity.game_name).bind(&identity.tag_line)
        .execute(connection).await?;
    Ok(())
}

pub async fn activate(connection: &mut SqliteConnection, user_id: i64, identity: &Identity) -> Result<(), StoreError> {
    sqlx::query("UPDATE users SET puuid=?,riot_id=?,tag_line=?,account_status=NULL WHERE id=?")
        .bind(&identity.puuid).bind(&identity.game_name).bind(&identity.tag_line).bind(user_id)
        .execute(connection).await?;
    Ok(())
}

pub async fn known(connection: &mut SqliteConnection, user_id: i64, puuid: &str) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_game_accounts WHERE user_id=?1 AND puuid=?2)
        OR EXISTS(SELECT 1 FROM users WHERE id=?1 AND puuid=?2)")
        .bind(user_id).bind(puuid).fetch_one(connection).await?)
}

pub async fn conflicts(connection: &mut SqliteConnection, user_id: i64, puuid: &str) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM members own JOIN members other ON other.room_id=own.room_id
        JOIN users u ON u.id=other.user_id WHERE own.user_id=? AND u.id<>own.user_id AND u.puuid=?)")
        .bind(user_id).bind(puuid).fetch_one(connection).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collector::{Gameflow, IdentityResult, LcuStatus, PairScope};
    use crate::store::now;
    use serde_json::{Value, json};

    fn identity(puuid: &str) -> Identity {
        Identity { puuid: puuid.into(), game_name: puuid.into(), tag_line: "CN1".into() }
    }

    async fn remember(store: &Store, user: i64, puuid: &str) -> i64 {
        let mut connection = store.0.acquire().await.unwrap();
        save(&mut connection, user, &identity(puuid)).await.unwrap();
        sqlx::query_scalar("SELECT id FROM user_game_accounts WHERE user_id=? AND puuid=?")
            .bind(user).bind(puuid).fetch_one(&mut *connection).await.unwrap()
    }

    async fn selected(store: &Store, user: i64) -> Option<String> {
        sqlx::query_scalar("SELECT puuid FROM users WHERE id=?")
            .bind(user).fetch_one(&store.0).await.unwrap()
    }

    #[tokio::test]
    async fn multiple_bindings_keep_one_selection_and_only_conflict_inside_room() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("accounts.sqlite")).await.unwrap();
        let a = store.register("alice", "甲", "unused").await.unwrap().id;
        let b = store.register("bruce", "乙", "unused").await.unwrap().id;
        let shared_a = remember(&store, a, "shared").await;
        let other_a = remember(&store, a, "alternate").await;
        let shared_b = remember(&store, b, "shared").await;
        store.select_game_account(a, shared_a).await.unwrap();
        store.select_game_account(b, shared_b).await.unwrap();
        assert!(matches!(store.select_game_account(a, shared_b).await, Err(StoreError::IdentityChanged)));
        store.create_room(a).await.unwrap();
        let room: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
            .bind(a).fetch_one(&store.0).await.unwrap();
        assert!(matches!(store.join_room(b, &room).await, Err(StoreError::RiotIdTaken)));
        store.select_game_account(a, other_a).await.unwrap();
        store.join_room(b, &room).await.unwrap();
        assert!(matches!(store.select_game_account(a, shared_a).await, Err(StoreError::RiotIdTaken)));
        assert_eq!(selected(&store, a).await.as_deref(), Some("alternate"));
        let accounts = serde_json::to_value(store.game_accounts(a).await.unwrap()).unwrap();
        assert_eq!(accounts.as_array().unwrap().len(), 2);
        assert_eq!(accounts.as_array().unwrap().iter().filter(|a| a["active"]==true).count(), 1);
        assert!(accounts[0].get("puuid").is_none());
        store.leave_room(b).await.unwrap();
        store.select_game_account(a, shared_a).await.unwrap();
    }

    #[tokio::test]
    async fn concurrent_selection_has_only_one_winner_and_spectators_cannot_bypass_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("concurrent.sqlite")).await.unwrap();
        let mut users = Vec::new();
        for n in 0..6 {
            let user = store.register(&format!("user{n}"), "队友", "unused").await.unwrap().id;
            let account = remember(&store, user, &format!("own{n}")).await;
            store.select_game_account(user, account).await.unwrap();
            users.push(user);
        }
        store.create_room(users[0]).await.unwrap();
        let room: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
            .bind(users[0]).fetch_one(&store.0).await.unwrap();
        for user in &users[1..] { store.join_room(*user, &room).await.unwrap(); }
        let a = remember(&store, users[1], "shared").await;
        let b = remember(&store, users[2], "shared").await;
        let (first, second) = tokio::join!(store.select_game_account(users[1], a), store.select_game_account(users[2], b));
        assert_eq!(usize::from(first.is_ok())+usize::from(second.is_ok()), 1);
        let spectator = remember(&store, users[5], "shared").await;
        store.select_game_account(users[5], spectator).await.unwrap();
        store.leave_room(users[4]).await.unwrap();
        assert!(matches!(store.take_room_seat(users[5], &room).await, Err(StoreError::RiotIdTaken)));
        let watching: i64 = sqlx::query_scalar("SELECT count(*) FROM room_spectators WHERE user_id=?")
            .bind(users[5]).fetch_one(&store.0).await.unwrap();
        assert_eq!(watching, 1);
    }

    #[tokio::test]
    async fn collector_verifies_selected_account_and_can_add_without_leaving_profile() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("collector.sqlite")).await.unwrap();
        let user = store.register("user", "队友", "unused").await.unwrap().id;
        let a = remember(&store, user, "A").await;
        store.select_game_account(user, a).await.unwrap();
        store.create_pairing(user, "code", now()+60_000, PairScope::Desktop).await.unwrap();
        store.pair_collector("code", "token", &identity("A")).await.unwrap();
        store.add_session("session", user, now()+60_000).await.unwrap();
        store.request_identity("session", "B", "CN1").await.unwrap();
        let queue: Value = serde_json::to_value(store.pending_identities("token").await.unwrap()).unwrap();
        assert_eq!(queue["roomCode"], "");
        store.resolve_identity("token", IdentityResult {
            user_id: user, request_id: queue["members"][0]["requestId"].as_str().unwrap().into(), identity: Some(identity("B")),
        }).await.unwrap();
        assert_eq!(selected(&store, user).await.as_deref(), Some("A"));
        assert_eq!(store.game_accounts(user).await.unwrap().len(), 2);
        assert!(matches!(store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("B"))).await, Err(StoreError::IdentityChanged)));
        assert_eq!(selected(&store, user).await.as_deref(), Some("A"));
        assert!(matches!(store.history_keys("token").await, Err(StoreError::CollectorUnauthorized)));
        let b = remember(&store, user, "B").await;
        store.select_game_account(user, b).await.unwrap();
        store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("B"))).await.unwrap();
        let actual: String = sqlx::query_scalar("SELECT puuid FROM collectors WHERE user_id=?")
            .bind(user).fetch_one(&store.0).await.unwrap();
        assert_eq!(actual, "B");
        assert!(store.history_keys("token").await.is_ok());
        store.select_game_account(user, a).await.unwrap();
        store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("A"))).await.unwrap();
        assert_eq!(selected(&store, user).await.as_deref(), Some("A"));
    }

    #[tokio::test]
    async fn pairing_adds_requested_alternate_without_overriding_selected_account() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("pair.sqlite")).await.unwrap();
        let user = store.register("user", "队友", "unused").await.unwrap().id;
        let a = remember(&store, user, "A").await;
        store.select_game_account(user, a).await.unwrap();
        store.add_session("session", user, now()+60_000).await.unwrap();
        store.request_identity("session", "B", "CN1").await.unwrap();
        store.create_pairing(user, "code", now()+60_000, PairScope::Desktop).await.unwrap();
        store.pair_collector("code", "token", &identity("B")).await.unwrap();
        assert_eq!(selected(&store, user).await.as_deref(), Some("A"));
        assert_eq!(store.game_accounts(user).await.unwrap().len(), 2);
        assert!(matches!(store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("B"))).await, Err(StoreError::IdentityChanged)));
        let b = remember(&store, user, "B").await;
        store.select_game_account(user, b).await.unwrap();
        store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("B"))).await.unwrap();
    }

    #[tokio::test]
    async fn initial_pairing_keeps_shared_binding_and_reports_room_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("conflicted-pair.sqlite")).await.unwrap();
        let owner = store.register("owner", "房主", "unused").await.unwrap().id;
        let guest = store.register("guest", "队友", "unused").await.unwrap().id;
        let account = remember(&store, owner, "shared").await;
        store.select_game_account(owner, account).await.unwrap();
        store.create_room(owner).await.unwrap();
        let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
            .bind(owner).fetch_one(&store.0).await.unwrap();
        store.join_room(guest, &code).await.unwrap();
        store.add_session("session", guest, now()+60_000).await.unwrap();
        store.request_identity("session", "shared", "CN1").await.unwrap();
        store.create_pairing(guest, "code", now()+60_000, PairScope::Desktop).await.unwrap();
        store.pair_collector("code", "token", &identity("shared")).await.unwrap();
        assert_eq!(store.game_accounts(guest).await.unwrap().len(), 1);
        assert!(selected(&store, guest).await.is_none());
        assert!(matches!(store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("shared"))).await, Err(StoreError::RiotIdTaken)));
        let status: String = sqlx::query_scalar("SELECT account_status FROM users WHERE id=?")
            .bind(guest).fetch_one(&store.0).await.unwrap();
        assert_eq!(status, "roomConflict");
        let alternate = remember(&store, guest, "alternate").await;
        store.select_game_account(guest, alternate).await.unwrap();
        store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("alternate"))).await.unwrap();
        assert_eq!(selected(&store, guest).await.as_deref(), Some("alternate"));
    }

    #[tokio::test]
    async fn switching_before_play_redeals_identity_snapshot_but_started_round_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("draft.sqlite")).await.unwrap();
        let user = store.register("user", "队友", "unused").await.unwrap().id;
        let a = remember(&store, user, "A").await;
        let b = remember(&store, user, "B").await;
        store.select_game_account(user, a).await.unwrap();
        store.create_room(user).await.unwrap();
        store.create_pairing(user, "code", now()+60_000, PairScope::Room).await.unwrap();
        store.pair_collector("code", "token", &identity("A")).await.unwrap();
        let selecting = |puuid| serde_json::from_value::<Gameflow>(json!({"phase":"ChampSelect","partyPuuids":[puuid],"champSelectId":"123"})).unwrap();
        store.collector_heartbeat_with_identity("token", LcuStatus::Ready, Some(selecting("A")), Some(identity("A"))).await.unwrap();
        store.select_game_account(user, b).await.unwrap();
        store.collector_heartbeat_with_identity("token", LcuStatus::Ready, Some(selecting("B")), Some(identity("B"))).await.unwrap();
        let dealt: String = sqlx::query_scalar("SELECT puuid_at_deal FROM hex_hands WHERE user_id=? ORDER BY round_id DESC LIMIT 1")
            .bind(user).fetch_one(&store.0).await.unwrap();
        assert_eq!(dealt, "B");
        let playing = serde_json::from_value(json!({"phase":"InProgress","gameId":"123"})).unwrap();
        store.collector_heartbeat_with_identity("token", LcuStatus::Ready, Some(playing), Some(identity("B"))).await.unwrap();
        store.select_game_account(user, a).await.unwrap();
        let dealt: String = sqlx::query_scalar("SELECT puuid_at_deal FROM hex_hands WHERE user_id=? ORDER BY round_id DESC LIMIT 1")
            .bind(user).fetch_one(&store.0).await.unwrap();
        assert_eq!(dealt, "B");
    }
}
