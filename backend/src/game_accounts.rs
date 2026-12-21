use serde::Serialize;
use sqlx::{FromRow, SqliteConnection};

use crate::{collector::Identity, store::{Store, StoreError}};

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameAccount {
    id: i64,
    riot_id: String,
    active: bool,
    lookup_error: Option<String>,
}

impl Store {
    pub async fn delete_game_account(&self, user_id: i64, account_id: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let active: bool = sqlx::query_scalar(
            "SELECT COALESCE(a.puuid=u.puuid OR (u.puuid IS NULL AND lower(a.riot_id)=lower(u.riot_id)
                AND lower(a.tag_line)=lower(u.tag_line)),0)
             FROM user_game_accounts a JOIN users u ON u.id=a.user_id WHERE a.id=? AND a.user_id=?",
        ).bind(account_id).bind(user_id).fetch_optional(&mut *tx).await?
            .ok_or(StoreError::IdentityChanged)?;
        if active {
            sqlx::query("UPDATE users SET puuid=NULL,riot_id=NULL,tag_line=NULL,
                pending_name=NULL,pending_tag=NULL,pending_request=NULL,binding_error=NULL,
                account_status='unselected' WHERE id=?")
                .bind(user_id).execute(&mut *tx).await?;
            sqlx::query("DELETE FROM collector_pairings WHERE user_id=?")
                .bind(user_id).execute(&mut *tx).await?;
            sqlx::query("DELETE FROM collectors WHERE user_id=?")
                .bind(user_id).execute(&mut *tx).await?;
        }
        sqlx::query("DELETE FROM user_game_accounts WHERE id=? AND user_id=?")
            .bind(account_id).bind(user_id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn select_game_account(&self, user_id: i64, account_id: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let account: Option<(Option<String>, String, String)> = sqlx::query_as("SELECT puuid,riot_id,tag_line FROM user_game_accounts WHERE id=? AND user_id=?")
            .bind(account_id).bind(user_id).fetch_optional(&mut *tx).await?;
        let (puuid, game_name, tag_line) = account.ok_or(StoreError::IdentityChanged)?;
        match select_saved(&mut tx, user_id, account_id, puuid.as_deref(), &game_name, &tag_line).await {
            Err(StoreError::RiotIdTaken) => {
                sqlx::query("UPDATE users SET account_status='roomConflict' WHERE id=?")
                    .bind(user_id).execute(&mut *tx).await?;
                tx.commit().await?;
                return Err(StoreError::RiotIdTaken);
            }
            other => other?,
        }
        sqlx::query("UPDATE users SET account_status='awaitingClient' WHERE id=? AND ? IS NOT NULL
            AND EXISTS(SELECT 1 FROM collectors WHERE user_id=? AND puuid<>? AND heartbeat_at>? AND lcu_status IN ('ready','accountMismatch'))
            AND NOT EXISTS(SELECT 1 FROM collectors WHERE user_id=users.id AND puuid=users.puuid AND heartbeat_at>? AND lcu_status='ready')")
            .bind(user_id).bind(&puuid).bind(user_id).bind(&puuid).bind(crate::store::now() - 30_000)
            .bind(crate::store::now() - 30_000)
            .execute(&mut *tx).await?;
        sqlx::query("UPDATE collectors SET lcu_status='accountMismatch',gameflow=NULL,active_room_key=NULL WHERE user_id=? AND puuid IS NOT ?")
            .bind(user_id).bind(&puuid).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn game_accounts(&self, user_id: i64) -> Result<Vec<GameAccount>, StoreError> {
        Ok(sqlx::query_as(
            "SELECT a.id,a.riot_id||'#'||a.tag_line AS riot_id,
                    COALESCE(a.puuid=u.puuid OR (u.puuid IS NULL AND lower(a.riot_id)=lower(u.riot_id) AND lower(a.tag_line)=lower(u.tag_line)),0) AS active,
                    a.lookup_error
             FROM user_game_accounts a JOIN users u ON u.id=a.user_id
             WHERE a.user_id=? ORDER BY active DESC,a.id",
        ).bind(user_id).fetch_all(&self.0).await?)
    }
}

pub async fn save(connection: &mut SqliteConnection, user_id: i64, identity: &Identity) -> Result<(), StoreError> {
    // Resolve the saved name in place so selection and account IDs survive lookup.
    let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM user_game_accounts WHERE user_id=?
        AND (puuid=? OR (lower(riot_id)=lower(?) AND lower(tag_line)=lower(?)))
        ORDER BY (puuid IS ?) DESC,id LIMIT 1")
        .bind(user_id).bind(&identity.puuid).bind(&identity.game_name).bind(&identity.tag_line)
        .bind(&identity.puuid).fetch_optional(&mut *connection).await?;
    if let Some(id) = existing {
        sqlx::query("DELETE FROM user_game_accounts WHERE user_id=? AND id<>? AND lower(riot_id)=lower(?) AND lower(tag_line)=lower(?)")
            .bind(user_id).bind(id).bind(&identity.game_name).bind(&identity.tag_line).execute(&mut *connection).await?;
        sqlx::query("UPDATE user_game_accounts SET puuid=?,riot_id=?,tag_line=?,request_id=NULL,lookup_error=NULL WHERE id=?")
            .bind(&identity.puuid).bind(&identity.game_name).bind(&identity.tag_line).bind(id)
            .execute(&mut *connection).await?;
        return Ok(());
    }
    sqlx::query("INSERT INTO user_game_accounts(user_id,puuid,riot_id,tag_line) VALUES(?,?,?,?)")
        .bind(user_id).bind(&identity.puuid).bind(&identity.game_name).bind(&identity.tag_line)
        .execute(connection).await?;
    Ok(())
}

pub async fn select_saved(connection: &mut SqliteConnection, user_id: i64, account_id: i64,
    puuid: Option<&str>, name: &str, tag: &str) -> Result<(), StoreError> {
    sqlx::query("UPDATE user_game_accounts SET request_id=CASE WHEN puuid IS NULL THEN lower(hex(randomblob(16))) ELSE NULL END,
        lookup_error=NULL WHERE id=? AND user_id=?")
        .bind(account_id).bind(user_id).execute(&mut *connection).await?;
    sqlx::query("UPDATE users SET puuid=?,riot_id=?,tag_line=?,account_status=NULL,binding_error=NULL,
        pending_name=CASE WHEN ? IS NULL THEN ? ELSE NULL END,
        pending_tag=CASE WHEN ? IS NULL THEN ? ELSE NULL END,
        pending_request=(SELECT request_id FROM user_game_accounts WHERE id=?) WHERE id=?")
        .bind(puuid).bind(name).bind(tag).bind(puuid).bind(name).bind(puuid).bind(tag)
        .bind(account_id).bind(user_id).execute(connection).await?;
    Ok(())
}

pub async fn saved_name(connection: &mut SqliteConnection, user_id: i64, identity: &Identity) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_game_accounts WHERE user_id=? AND lower(riot_id)=lower(?) AND lower(tag_line)=lower(?))")
        .bind(user_id).bind(&identity.game_name).bind(&identity.tag_line).fetch_one(connection).await?)
}

pub async fn selected_matches(connection: &mut SqliteConnection, user_id: i64, identity: &Identity) -> Result<bool, StoreError> {
    Ok(sqlx::query_scalar("SELECT COALESCE(puuid=? OR (puuid IS NULL AND lower(riot_id)=lower(?) AND lower(tag_line)=lower(?)),0) FROM users WHERE id=?")
        .bind(&identity.puuid).bind(&identity.game_name).bind(&identity.tag_line).bind(user_id).fetch_one(connection).await?)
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

    async fn request_id(store: &Store, user: i64, name: &str) -> String {
        sqlx::query_scalar("SELECT request_id FROM user_game_accounts WHERE user_id=? AND riot_id=?")
            .bind(user).bind(name).fetch_one(&store.0).await.unwrap()
    }

    async fn assert_public_issue(store: &Store, viewers: &[i64], subject: i64, issue: Option<&str>) {
        for viewer in viewers {
            let room = serde_json::to_value(store.room_for(*viewer).await.unwrap().unwrap()).unwrap();
            let member = room["members"].as_array().unwrap().iter().find(|member| member["id"] == subject).unwrap();
            assert_eq!(member["identityIssue"], json!(issue), "viewer {viewer}");
            assert!(!member["nickname"].as_str().unwrap().is_empty());
            assert!(member.get("puuid").is_none());
        }
    }

    #[tokio::test]
    async fn deleting_accounts_respects_ownership_and_stops_automatic_rebinding() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("delete.sqlite")).await.unwrap();
        let user = store.register("user", "队友", "unused").await.unwrap().id;
        let other = store.register("other", "房主", "unused").await.unwrap().id;
        let a = remember(&store, user, "A").await;
        let b = remember(&store, user, "B").await;
        store.select_game_account(user, a).await.unwrap();
        assert!(matches!(store.delete_game_account(other, a).await, Err(StoreError::IdentityChanged)));
        store.delete_game_account(user, b).await.unwrap();
        assert_eq!(selected(&store, user).await.as_deref(), Some("A"));
        let c = remember(&store, user, "C").await;
        store.create_pairing(user, "pair", now()+60_000, PairScope::Desktop).await.unwrap();
        store.pair_collector("pair", "token", &identity("A")).await.unwrap();
        store.create_pairing(user, "old", now()+60_000, PairScope::History).await.unwrap();
        store.delete_game_account(user, a).await.unwrap();
        assert!(selected(&store, user).await.is_none());
        assert!(store.pair_collector("old", "late", &identity("A")).await.is_err());
        assert!(store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("A"))).await.is_err());
        for scope in [PairScope::Desktop, PairScope::Room, PairScope::History] {
            assert!(matches!(store.create_pairing(user, "new", now()+60_000, scope).await, Err(StoreError::IdentityChanged)));
        }
        store.select_game_account(user, c).await.unwrap();
        store.create_pairing(user, "new", now()+60_000, PairScope::Desktop).await.unwrap();
        store.delete_game_account(user, c).await.unwrap();
        assert!(store.game_accounts(user).await.unwrap().is_empty());
        store.add_session("session", user, now()+60_000).await.unwrap();
        store.request_identity("session", "D", "CN1").await.unwrap();
        let pending = &store.game_accounts(user).await.unwrap()[0];
        assert!(pending.active);
        store.delete_game_account(user, pending.id).await.unwrap();
        assert!(store.game_accounts(user).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn saved_accounts_are_immediately_selectable_and_late_lookup_does_not_change_selection() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("saved.sqlite")).await.unwrap();
        let user = store.register("user", "队友", "unused").await.unwrap().id;
        store.add_session("session", user, now()+60_000).await.unwrap();
        store.request_identity("session", "A", "CN1").await.unwrap();
        store.request_identity("session", "B", "CN1").await.unwrap();
        store.request_identity("session", "b", "cn1").await.unwrap();
        let accounts = store.game_accounts(user).await.unwrap();
        assert_eq!(accounts.len(), 2);
        assert!(accounts[0].active);
        assert_eq!(accounts[0].riot_id, "A#CN1");
        let b = accounts[1].id;
        let stale_b = request_id(&store, user, "B").await;
        store.select_game_account(user, b).await.unwrap();
        assert!(selected(&store, user).await.is_none());
        assert_eq!(store.game_accounts(user).await.unwrap()[0].riot_id, "B#CN1");
        store.create_pairing(user, "pair", now()+60_000, PairScope::Desktop).await.unwrap();
        store.pair_collector("pair", "token", &identity("A")).await.unwrap();
        assert!(selected(&store, user).await.is_none());
        assert!(matches!(store.resolve_identity("token", IdentityResult {
            user_id: user, request_id: stale_b, identity: Some(identity("B")),
        }).await, Err(StoreError::IdentityChanged)));
        store.resolve_identity("token", IdentityResult {
            user_id: user, request_id: request_id(&store, user, "B").await, identity: Some(identity("B")),
        }).await.unwrap();
        assert_eq!(selected(&store, user).await.as_deref(), Some("B"));
        assert!(matches!(store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("A"))).await,
            Err(StoreError::IdentityChanged)));
        store.collector_heartbeat_with_identity("token", LcuStatus::Ready, None, Some(identity("B"))).await.unwrap();
        assert_eq!(store.game_accounts(user).await.unwrap().iter().filter(|a| a.active).count(), 1);
    }

    #[tokio::test]
    async fn web_host_and_desktop_teammate_publish_account_problems_to_the_whole_room() {
        for scope in [PairScope::Room, PairScope::Desktop] {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(&dir.path().join("public.sqlite")).await.unwrap();
            let owner = store.register("owner", "房主", "unused").await.unwrap().id;
            let source = store.register("source", "采集队友", "unused").await.unwrap().id;
            let guest = store.register("guest", "布鲁斯", "unused").await.unwrap().id;
            let owner_account = remember(&store, owner, "owner").await;
            let source_account = remember(&store, source, "source").await;
            store.select_game_account(owner, owner_account).await.unwrap();
            store.select_game_account(source, source_account).await.unwrap();
            store.create_room(owner).await.unwrap();
            let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
                .bind(owner).fetch_one(&store.0).await.unwrap();
            store.join_room(source, &code).await.unwrap();
            store.join_room(guest, &code).await.unwrap();
            let (collector, collector_name) = if matches!(scope, PairScope::Room) { (owner, "owner") } else { (source, "source") };
            store.create_pairing(collector, "pair", now()+60_000, scope).await.unwrap();
            store.pair_collector("pair", "token", &identity(collector_name)).await.unwrap();
            let lobby = || serde_json::from_value::<Gameflow>(json!({"phase":"Lobby","partyPuuids":["owner","source"]})).unwrap();
            store.collector_heartbeat_with_identity("token", LcuStatus::Ready, Some(lobby()), Some(identity(collector_name))).await.unwrap();
            let viewers = [owner, source, guest];
            assert_public_issue(&store, &viewers, guest, Some("missing")).await;
            store.add_session("guest-session", guest, now()+60_000).await.unwrap();
            store.request_identity("guest-session", "Guest", "CN1").await.unwrap();
            assert_public_issue(&store, &viewers, guest, Some("unconfirmed")).await;
            let failed_request = request_id(&store, guest, "Guest").await;
            store.resolve_identity("token", IdentityResult {
                user_id: guest, request_id: failed_request.clone(), identity: None,
            }).await.unwrap();
            assert_public_issue(&store, &viewers, guest, Some("notFound")).await;
            let account = store.game_accounts(guest).await.unwrap()[0].id;
            store.select_game_account(guest, account).await.unwrap();
            assert_public_issue(&store, &viewers, guest, Some("unconfirmed")).await;
            assert!(matches!(store.resolve_identity("token", IdentityResult {
                user_id: guest, request_id: failed_request, identity: Some(identity("Guest")),
            }).await, Err(StoreError::IdentityChanged)));
            store.resolve_identity("token", IdentityResult {
                user_id: guest, request_id: request_id(&store, guest, "Guest").await, identity: Some(identity("Guest")),
            }).await.unwrap();
            assert_public_issue(&store, &viewers, guest, Some("notInParty")).await;
            let together = serde_json::from_value(json!({"phase":"ChampSelect","partyPuuids":["owner","source","Guest"],"champSelectId":"456"})).unwrap();
            store.collector_heartbeat_with_identity("token", LcuStatus::Ready, Some(together), Some(identity(collector_name))).await.unwrap();
            assert_public_issue(&store, &viewers, guest, None).await;
            store.request_identity("guest-session", "owner", "CN1").await.unwrap();
            let conflict = store.game_accounts(guest).await.unwrap().into_iter().find(|a| a.riot_id == "owner#CN1").unwrap();
            assert!(matches!(store.select_game_account(guest, conflict.id).await, Err(StoreError::RiotIdTaken)));
            assert_public_issue(&store, &viewers, guest, Some("duplicate")).await;
            let again = serde_json::from_value(json!({"phase":"ChampSelect","partyPuuids":["owner","source","Guest"],"champSelectId":"456"})).unwrap();
            store.collector_heartbeat_with_identity("token", LcuStatus::Ready, Some(again), Some(identity(collector_name))).await.unwrap();
            let hands: i64 = sqlx::query_scalar("SELECT count(*) FROM hex_hands WHERE user_id=? AND round_id=(SELECT max(id) FROM hex_rounds)")
                .bind(guest).fetch_one(&store.0).await.unwrap();
            assert_eq!(hands, 0);
            store.select_game_account(guest, account).await.unwrap();
            assert_public_issue(&store, &viewers, guest, None).await;
            let alternate = remember(&store, guest, "Alternate").await;
            store.create_pairing(guest, "guest-pair", now()+60_000, PairScope::Desktop).await.unwrap();
            store.pair_collector("guest-pair", "guest-token", &identity("Alternate")).await.unwrap();
            assert_public_issue(&store, &viewers, guest, Some("clientMismatch")).await;
            store.select_game_account(guest, alternate).await.unwrap();
            store.collector_heartbeat_with_identity("guest-token", LcuStatus::Ready, None, Some(identity("Alternate"))).await.unwrap();
            assert_public_issue(&store, &viewers, guest, Some("notInParty")).await;
        }
    }

    #[tokio::test]
    async fn legacy_duplicate_names_resolve_to_one_saved_account() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("duplicates.sqlite")).await.unwrap();
        let user = store.register("user", "队友", "unused").await.unwrap().id;
        for puuid in ["old-one", "old-two"] {
            sqlx::query("INSERT INTO user_game_accounts(user_id,puuid,riot_id,tag_line) VALUES(?,?,'Name','CN1')")
                .bind(user).bind(puuid).execute(&store.0).await.unwrap();
        }
        let mut connection = store.0.acquire().await.unwrap();
        save(&mut connection, user, &Identity { puuid: "actual".into(), game_name: "Name".into(), tag_line: "CN1".into() }).await.unwrap();
        drop(connection);
        assert_eq!(store.game_accounts(user).await.unwrap().len(), 1);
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
