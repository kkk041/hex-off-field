use sqlx::{FromRow, SqliteConnection};

use crate::store::{StoreError, now};

pub(crate) const HEARTBEAT_TIMEOUT_MS: i64 = 30_000;

#[derive(FromRow)]
pub(crate) struct Source {
    pub token_hash: String,
    pub user_id: i64,
    pub gameflow: String,
    pub heartbeat_at: i64,
}

// Retain a healthy source. A different connection can take over after loss of
// identity, party membership, client connection, or the heartbeat deadline.
pub(crate) async fn source(
    connection: &mut SqliteConnection,
    room_id: i64,
) -> Result<Option<Source>, StoreError> {
    Ok(sqlx::query_as(
        "SELECT c.token_hash,c.user_id,c.gameflow,c.heartbeat_at
         FROM rooms r JOIN members m ON m.room_id=r.id JOIN collectors c ON c.user_id=m.user_id
         JOIN users u ON u.id=c.user_id AND u.puuid=c.puuid AND u.disabled=0 AND u.account_status IS NULL
         LEFT JOIN room_collector_leases lease ON lease.room_id=r.id
         WHERE r.id=? AND c.lcu_status='ready' AND c.heartbeat_at>? AND c.gameflow IS NOT NULL
           AND ((c.active_room_key=r.room_key AND (c.desktop=1 OR c.coordinated=1 OR c.user_id=r.owner_id))
                OR (c.coordinated=0 AND c.user_id=r.owner_id))
         ORDER BY (json_extract(c.gameflow,'$.phase')='None'),
                  (c.token_hash IS lease.token_hash) DESC, (c.user_id=r.owner_id) DESC,
                  m.id,c.token_hash LIMIT 1"
    ).bind(room_id).bind(now()-HEARTBEAT_TIMEOUT_MS).fetch_optional(connection).await?)
}

pub(crate) async fn remember_source(
    connection: &mut SqliteConnection,
    room_id: i64,
) -> Result<(), StoreError> {
    if let Some(source) = source(connection, room_id).await? {
        sqlx::query(
            "INSERT INTO room_collector_leases(room_id,token_hash) VALUES(?,?)
            ON CONFLICT(room_id) DO UPDATE SET token_hash=excluded.token_hash
            WHERE room_collector_leases.token_hash<>excluded.token_hash",
        )
        .bind(room_id)
        .bind(source.token_hash)
        .execute(connection)
        .await?;
    } else {
        sqlx::query("DELETE FROM room_collector_leases WHERE room_id=?")
            .bind(room_id)
            .execute(connection)
            .await?;
    }
    Ok(())
}

pub(crate) async fn is_coordinated(
    connection: &mut SqliteConnection,
    hash: &str,
) -> Result<bool, StoreError> {
    Ok(
        sqlx::query_scalar("SELECT coordinated FROM collectors WHERE token_hash=?")
            .bind(hash)
            .fetch_optional(connection)
            .await?
            .ok_or(StoreError::CollectorUnauthorized)?,
    )
}

// Before teammates' names are resolved there may be no proven shared party yet.
// Allow one connected room member to resolve names, without granting match authority.
pub(crate) async fn lookup_source(
    connection: &mut SqliteConnection,
    room_id: i64,
) -> Result<Option<String>, StoreError> {
    if let Some(current) = source(connection, room_id).await? {
        return Ok(Some(current.token_hash));
    }
    Ok(sqlx::query_scalar("SELECT c.token_hash FROM members m JOIN collectors c ON c.user_id=m.user_id
        JOIN users u ON u.id=c.user_id AND u.puuid=c.puuid AND u.disabled=0 AND u.account_status IS NULL
        WHERE m.room_id=? AND c.lcu_status='ready' AND c.heartbeat_at>?
        AND EXISTS(SELECT 1 FROM json_each(c.gameflow,'$.partyPuuids') WHERE value=c.puuid)
        ORDER BY c.token_hash LIMIT 1")
        .bind(room_id).bind(now()-HEARTBEAT_TIMEOUT_MS).fetch_optional(connection).await?)
}

pub(crate) async fn history_source(
    connection: &mut SqliteConnection,
    user_id: i64,
) -> Result<Option<String>, StoreError> {
    Ok(sqlx::query_scalar("SELECT c.token_hash FROM collectors c JOIN users u ON u.id=c.user_id AND u.puuid=c.puuid
        WHERE c.user_id=? AND c.lcu_status='ready' AND c.heartbeat_at>? AND u.account_status IS NULL
        ORDER BY EXISTS(SELECT 1 FROM room_collector_leases lease WHERE lease.token_hash=c.token_hash) DESC,
                 c.desktop DESC,c.token_hash LIMIT 1")
        .bind(user_id).bind(now()-HEARTBEAT_TIMEOUT_MS).fetch_optional(connection).await?)
}

pub(crate) async fn mark_account_problem(
    connection: &mut SqliteConnection,
    user_id: i64,
    reason: &str,
) -> Result<(), StoreError> {
    // A stale second program must not invalidate a healthy connection for the
    // account the user has selected. Its own requests still fail identity checks.
    sqlx::query(
        "UPDATE users SET account_status=CASE WHEN EXISTS(
        SELECT 1 FROM collectors c WHERE c.user_id=users.id AND c.puuid=users.puuid
        AND c.lcu_status='ready' AND c.heartbeat_at>?) THEN NULL ELSE ? END WHERE id=?",
    )
    .bind(now() - HEARTBEAT_TIMEOUT_MS)
    .bind(reason)
    .bind(user_id)
    .execute(connection)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        collector::{Gameflow, Identity, LcuStatus, PairScope},
        store::Store,
    };
    use serde_json::{Value, json};

    fn identity(name: &str) -> Identity {
        Identity {
            puuid: name.into(),
            game_name: name.into(),
            tag_line: "CN1".into(),
        }
    }

    async fn member(store: &Store, name: &str) -> i64 {
        let id = store.register(name, name, "unused").await.unwrap().id;
        let mut connection = store.0.acquire().await.unwrap();
        crate::game_accounts::save(&mut connection, id, &identity(name))
            .await
            .unwrap();
        crate::game_accounts::activate(&mut connection, id, &identity(name))
            .await
            .unwrap();
        id
    }

    async fn pair(store: &Store, id: i64, name: &str, token: &str, scope: PairScope) {
        store
            .create_pairing(id, token, now() + 60_000, scope)
            .await
            .unwrap();
        store
            .pair_collector_connection(token, token, &identity(name), true)
            .await
            .unwrap();
    }

    async fn sync(store: &Store, token: &str, name: &str, party: &[&str]) -> Value {
        let flow: Gameflow =
            serde_json::from_value(json!({"phase":"Lobby","partyPuuids":party})).unwrap();
        store
            .collector_sync(
                token,
                LcuStatus::Ready,
                Some(flow),
                Some(identity(name)),
                true,
            )
            .await
            .unwrap();
        serde_json::to_value(store.pending_identities(token).await.unwrap()).unwrap()
    }

    #[tokio::test]
    async fn independent_and_desktop_connections_coexist_and_fail_over_without_changing_owner() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("coordination.sqlite"))
            .await
            .unwrap();
        let host = member(&store, "host").await;
        let guest = member(&store, "guest").await;
        store.create_room(host).await.unwrap();
        let (room, code): (i64, String) =
            sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
                .bind(host)
                .fetch_one(&store.0)
                .await
                .unwrap();
        store.join_room(guest, &code).await.unwrap();
        // Outstanding pairing codes are independent, even for the same website account.
        store
            .create_pairing(guest, "desktop-code", now() + 60_000, PairScope::Desktop)
            .await
            .unwrap();
        store
            .create_pairing(guest, "web-code", now() + 60_000, PairScope::Room)
            .await
            .unwrap();
        store
            .pair_collector_connection("desktop-code", "desktop", &identity("guest"), true)
            .await
            .unwrap();
        store
            .pair_collector_connection("web-code", "web", &identity("guest"), true)
            .await
            .unwrap();
        let party = ["host", "guest"];
        assert_eq!(
            sync(&store, "web", "guest", &party).await["role"],
            "primary"
        );
        let standby = sync(&store, "desktop", "guest", &party).await;
        assert_eq!(standby["role"], "standby");
        assert_eq!(standby["syncHistory"], false);
        assert_eq!(standby["uploadRoom"], false);
        pair(&store, host, "host", "host-token", PairScope::Room).await;
        assert_eq!(
            sync(&store, "host-token", "host", &party).await["role"],
            "standby"
        );
        sqlx::query("UPDATE collectors SET heartbeat_at=? WHERE token_hash='web'")
            .bind(now() - 31_000)
            .execute(&store.0)
            .await
            .unwrap();
        // The host is preferred only when the current source is no longer healthy.
        assert_eq!(
            sync(&store, "host-token", "host", &party).await["role"],
            "primary"
        );
        assert_eq!(
            sync(&store, "web", "guest", &party).await["role"],
            "standby"
        );
        store
            .collector_sync("host-token", LcuStatus::WaitingForLol, None, None, true)
            .await
            .unwrap();
        let primary = source(&mut *store.0.acquire().await.unwrap(), room)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(primary.user_id, guest);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT owner_id FROM rooms WHERE id=?")
                .bind(room)
                .fetch_one(&store.0)
                .await
                .unwrap(),
            host
        );
        store.revoke_collector(guest).await.unwrap();
        for token in ["web", "desktop"] {
            assert!(matches!(
                store.pending_identities(token).await,
                Err(StoreError::CollectorUnauthorized)
            ));
        }
    }

    #[tokio::test]
    async fn mismatched_connection_cannot_invalidate_a_healthy_same_account_connection() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("identity.sqlite"))
            .await
            .unwrap();
        let host = member(&store, "host").await;
        store.create_room(host).await.unwrap();
        pair(&store, host, "host", "good", PairScope::Desktop).await;
        pair(&store, host, "host", "bad", PairScope::Room).await;
        sync(&store, "good", "host", &["host"]).await;
        assert!(matches!(
            store
                .collector_sync("bad", LcuStatus::Ready, None, Some(identity("wrong")), true)
                .await,
            Err(StoreError::IdentityChanged)
        ));
        let status: Option<String> =
            sqlx::query_scalar("SELECT account_status FROM users WHERE id=?")
                .bind(host)
                .fetch_one(&store.0)
                .await
                .unwrap();
        assert!(status.is_none());
        assert_eq!(
            serde_json::to_value(store.collector_status(host).await.unwrap()).unwrap(),
            "ready"
        );
        assert_eq!(
            sync(&store, "good", "host", &["host"]).await["role"],
            "primary"
        );
        store
            .collector_sync("bad", LcuStatus::WaitingForLol, None, None, true)
            .await
            .unwrap();
        assert!(store.pending_identities("bad").await.is_ok());
    }

    #[tokio::test]
    async fn unverified_teammates_can_be_resolved_before_a_shared_party_is_proven() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("bootstrap.sqlite"))
            .await
            .unwrap();
        let host = member(&store, "host").await;
        let guest = member(&store, "guest").await;
        store.create_room(host).await.unwrap();
        let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
            .bind(host)
            .fetch_one(&store.0)
            .await
            .unwrap();
        store.join_room(guest, &code).await.unwrap();
        store
            .add_session("host-session", host, now() + 60_000)
            .await
            .unwrap();
        store
            .request_identity("host-session", "newhost", "CN1")
            .await
            .unwrap();
        let account: i64 = sqlx::query_scalar(
            "SELECT id FROM user_game_accounts WHERE user_id=? AND riot_id='newhost'",
        )
        .bind(host)
        .fetch_one(&store.0)
        .await
        .unwrap();
        store.select_game_account(host, account).await.unwrap();
        pair(&store, guest, "guest", "guest-token", PairScope::Desktop).await;
        let queue = sync(&store, "guest-token", "guest", &["newhost", "guest"]).await;
        assert_eq!(queue["role"], "standby");
        let pending = &queue["members"][0];
        assert_eq!(pending["userId"], host);
        store
            .resolve_identity(
                "guest-token",
                crate::collector::IdentityResult {
                    user_id: host,
                    request_id: pending["requestId"].as_str().unwrap().into(),
                    identity: Some(identity("newhost")),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            sync(&store, "guest-token", "guest", &["newhost", "guest"]).await["role"],
            "primary"
        );
    }
}
