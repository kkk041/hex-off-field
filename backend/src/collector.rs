use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteConnection};

use crate::store::{CAPACITY, Store, StoreError, now};

const HEARTBEAT_TIMEOUT_MS: i64 = 30_000;

#[derive(Clone, Copy, Deserialize, Serialize)]
pub enum GamePhase {
    None,
    Lobby,
    Matchmaking,
    ReadyCheck,
    ChampSelect,
    GameStart,
    InProgress,
    InGame,
    Reconnect,
    WaitingForStats,
    PreEndOfGame,
    EndOfGame,
    TerminatedInError,
    #[serde(other)]
    Unknown,
}

impl GamePhase {
    pub(crate) fn is_playing(self) -> bool {
        matches!(self, Self::GameStart | Self::InProgress | Self::InGame | Self::Reconnect)
    }

    pub(crate) fn has_started(self) -> bool {
        self.is_playing() || matches!(self, Self::WaitingForStats | Self::PreEndOfGame | Self::EndOfGame)
    }

    pub(crate) fn has_party(self) -> bool {
        matches!(self, Self::Lobby | Self::Matchmaking | Self::ReadyCheck | Self::ChampSelect)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gameflow {
    pub phase: GamePhase,
    pub game_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub party_puuids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub champ_select_id: Option<String>,
}

impl Gameflow {
    pub fn valid(&self) -> bool {
        let valid_id = |id: &String| {
            !id.is_empty()
                && id.len() <= 20
                && !id.starts_with('0')
                && id.bytes().all(|byte| byte.is_ascii_digit())
        };
        self.game_id.as_ref().is_none_or(valid_id)
            && self.champ_select_id.as_ref().is_none_or(|id| {
                matches!(self.phase, GamePhase::ChampSelect) && valid_id(id)
            })
            && self.party_puuids.as_ref().is_none_or(|members| {
                self.phase.has_party()
                    && !members.is_empty()
                    && members.len() <= CAPACITY as usize
                    && members.iter().enumerate().all(|(index, puuid)| {
                        !puuid.is_empty()
                            && puuid.len() <= 128
                            && puuid.trim() == puuid
                            && !members[..index].contains(puuid)
                    })
            })
    }

    pub async fn load(
        connection: &mut SqliteConnection,
        room_id: i64,
    ) -> Result<Option<ObservedGameflow>, StoreError> {
        let row: Option<(String, i64, i64)> = sqlx::query_as(
            "SELECT c.gameflow, c.heartbeat_at, c.user_id FROM rooms r
             JOIN members m ON m.room_id = r.id JOIN collectors c ON c.user_id = m.user_id
             JOIN users u ON u.id = c.user_id AND u.puuid = c.puuid AND u.disabled = 0
             WHERE r.id = ? AND c.lcu_status = 'ready' AND c.heartbeat_at > ?
               AND c.gameflow IS NOT NULL AND (c.user_id = r.owner_id OR (c.desktop = 1 AND c.active_room_key = r.room_key))
             ORDER BY (json_extract(c.gameflow, '$.phase') = 'None'),
                      (c.active_room_key IS r.room_key) DESC, (c.user_id = r.owner_id) DESC, m.id
             LIMIT 1",
        )
        .bind(room_id)
        .bind(now() - HEARTBEAT_TIMEOUT_MS)
        .fetch_optional(connection)
        .await?;
        row.map(|(json, updated_at, source_id)| {
            let gameflow: Gameflow = serde_json::from_str(&json)
                .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
            Ok(ObservedGameflow {
                phase: gameflow.phase,
                game_id: gameflow.game_id,
                party_puuids: gameflow.party_puuids,
                champ_select_id: gameflow.champ_select_id,
                updated_at,
                source_id,
            })
        })
        .transpose()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservedGameflow {
    pub(crate) phase: GamePhase,
    pub(crate) game_id: Option<String>,
    updated_at: i64,
    #[serde(skip)]
    pub(crate) source_id: i64,
    #[serde(skip)]
    pub(crate) party_puuids: Option<Vec<String>>,
    #[serde(skip)]
    pub(crate) champ_select_id: Option<String>,
}

pub enum PairScope {
    Manual,
    Room,
    History,
    Desktop,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LcuStatus {
    Ready,
    WaitingForLol,
    AccountMismatch,
}

impl LcuStatus {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::WaitingForLol => "waitingForLol",
            Self::AccountMismatch => "accountMismatch",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CollectorStatus {
    Unpaired,
    Offline,
    Ready,
    WaitingForLol,
    AccountMismatch,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub puuid: String,
    pub game_name: String,
    pub tag_line: String,
}

impl Identity {
    pub fn valid(&self) -> bool {
        valid_puuid(&self.puuid) && valid_riot_id(&self.game_name, &self.tag_line)
    }
}

pub fn valid_puuid(puuid: &str) -> bool {
    !puuid.is_empty()
        && puuid.len() <= 256
        && puuid
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'=' | b'+' | b'/'))
}

pub fn valid_riot_id(name: &str, tag: &str) -> bool {
    !name.trim().is_empty()
        && !tag.is_empty()
        && !name.contains('#')
        && !tag.contains('#')
        && name.chars().count() <= 64
        && tag.chars().count() <= 16
        && !name.chars().any(char::is_control)
        && !tag.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[derive(FromRow)]
pub struct RoomCollector {
    pub user_id: i64,
    pub puuid: String,
    pub room_id: i64,
    pub room_key: String,
    pub room_code: String,
    pub is_owner: bool,
    pub party: Option<String>,
}

pub async fn room_collector(
    connection: &mut SqliteConnection,
    hash: &str,
) -> Result<RoomCollector, StoreError> {
    let user: Option<(i64, String, bool)> = sqlx::query_as(
        "SELECT c.user_id, c.puuid, c.desktop FROM collectors c
         JOIN users u ON u.id = c.user_id AND u.puuid = c.puuid AND u.disabled = 0
         WHERE c.token_hash = ?",
    ).bind(hash).fetch_optional(&mut *connection).await?;
    let (user_id, puuid, desktop) = user.ok_or(StoreError::CollectorUnauthorized)?;
    sqlx::query_as(
        "SELECT m.user_id, ? AS puuid, r.id AS room_id, r.room_key, r.code AS room_code,
                r.owner_id = m.user_id AS is_owner, json_extract(c.gameflow, '$.partyPuuids') AS party
         FROM members m JOIN rooms r ON r.id = m.room_id JOIN collectors c ON c.user_id = m.user_id
         WHERE m.user_id = ? AND (r.owner_id = m.user_id OR ?)",
    ).bind(puuid).bind(user_id).bind(desktop).fetch_optional(connection).await?
        .ok_or(StoreError::CollectorForbidden)
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingIdentity {
    user_id: i64,
    request_id: String,
    game_name: String,
    tag_line: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingRoom {
    room_code: String,
    members: Vec<PendingIdentity>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentityResult {
    pub user_id: i64,
    pub request_id: String,
    pub identity: Option<Identity>,
}

fn same_riot_id(name: &str, tag: &str, identity: &Identity) -> bool {
    name.to_lowercase() == identity.game_name.to_lowercase()
        && tag.to_lowercase() == identity.tag_line.to_lowercase()
}

async fn update_identity(
    connection: &mut SqliteConnection,
    user_id: i64,
    identity: &Identity,
) -> Result<(), StoreError> {
    let update = sqlx::query("UPDATE users SET puuid = ?, riot_id = ?, tag_line = ?, pending_name = NULL, pending_tag = NULL, pending_request = NULL, binding_error = NULL WHERE id = ?")
        .bind(&identity.puuid).bind(&identity.game_name).bind(&identity.tag_line).bind(user_id).execute(connection).await;
    match update {
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
            Err(StoreError::RiotIdTaken)
        }
        Err(error) => Err(error.into()),
    }
}

impl Store {
    pub async fn create_pairing(
        &self,
        user_id: i64,
        hash: &str,
        expires_at: i64,
        scope: PairScope,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room_key: Option<String> = if matches!(scope, PairScope::Room) {
            Some(
                sqlx::query_scalar("SELECT room_key FROM rooms WHERE owner_id = ?")
                    .bind(user_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or(StoreError::CollectorForbidden)?,
            )
        } else {
            None
        };
        let history_scope = matches!(scope, PairScope::History);
        let desktop = matches!(scope, PairScope::Desktop);
        if history_scope || desktop {
            let identified: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id = ? AND (puuid IS NOT NULL OR (pending_name IS NOT NULL AND pending_tag IS NOT NULL)))")
                .bind(user_id).fetch_one(&mut *tx).await?;
            if !identified {
                return Err(StoreError::IdentityChanged);
            }
        }
        sqlx::query("INSERT INTO collector_pairings (code_hash, user_id, expires_at, room_key, history_scope, desktop) VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(user_id) DO UPDATE SET code_hash = excluded.code_hash, expires_at = excluded.expires_at, room_key = excluded.room_key, history_scope = excluded.history_scope, desktop = excluded.desktop")
            .bind(hash).bind(user_id).bind(expires_at).bind(room_key).bind(history_scope).bind(desktop).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn revoke_collector(&self, user_id: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        sqlx::query("DELETE FROM collector_pairings WHERE user_id = ?")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM collectors WHERE user_id = ?")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn pair_collector(
        &self,
        code_hash: &str,
        token_hash: &str,
        identity: &Identity,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let Some((user_id, current_puuid, name, tag, room_key, history_scope, desktop)) = sqlx::query_as::<_, (i64, Option<String>, Option<String>, Option<String>, Option<String>, bool, bool)>(
            "SELECT u.id, u.puuid, u.pending_name, u.pending_tag, p.room_key, p.history_scope, p.desktop FROM collector_pairings p JOIN users u ON u.id = p.user_id WHERE p.code_hash = ? AND p.expires_at > ?"
        ).bind(code_hash).bind(now()).fetch_optional(&mut *tx).await? else { return Err(StoreError::CollectorUnauthorized) };
        if let Some(room_key) = &room_key {
            let owns_room: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM rooms WHERE room_key = ? AND owner_id = ?)",
            )
            .bind(room_key)
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
            if !owns_room {
                return Err(StoreError::CollectorForbidden);
            }
        }
        if (history_scope || desktop) && current_puuid.is_none() && (name.is_none() || tag.is_none()) {
            return Err(StoreError::IdentityChanged);
        }
        if room_key.is_some() || history_scope {
            let has_active_collector: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM collectors WHERE user_id = ? AND puuid = ? AND heartbeat_at > ?)")
                .bind(user_id).bind(&current_puuid).bind(now() - HEARTBEAT_TIMEOUT_MS).fetch_one(&mut *tx).await?;
            if has_active_collector {
                return Err(StoreError::CollectorForbidden);
            }
        }
        if let Some((name, tag)) = name.zip(tag) {
            if !same_riot_id(&name, &tag, identity) {
                return Err(StoreError::IdentityChanged);
            }
        } else if current_puuid.is_some_and(|puuid| puuid != identity.puuid) {
            return Err(StoreError::IdentityChanged);
        }
        update_identity(&mut tx, user_id, identity).await?;
        sqlx::query("DELETE FROM collector_pairings WHERE code_hash = ?")
            .bind(code_hash)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO collectors (user_id, token_hash, puuid, heartbeat_at, lcu_status, desktop) VALUES (?, ?, ?, ?, 'ready', ?)
            ON CONFLICT(user_id) DO UPDATE SET token_hash = excluded.token_hash, puuid = excluded.puuid,
            heartbeat_at = excluded.heartbeat_at, lcu_status = excluded.lcu_status, desktop = excluded.desktop, gameflow = NULL, active_room_key = NULL")
            .bind(user_id).bind(token_hash).bind(&identity.puuid).bind(now()).bind(desktop).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn collector_heartbeat(
        &self,
        hash: &str,
        status: LcuStatus,
        gameflow: Option<Gameflow>,
    ) -> Result<(), StoreError> {
        let gameflow = if matches!(status, LcuStatus::Ready) {
            gameflow
        } else {
            None
        };
        let json = gameflow
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
        let mut tx = self.room_write().await?;
        let observer: Option<(i64, String, bool)> = sqlx::query_as("UPDATE collectors SET heartbeat_at = ?, lcu_status = ?, gameflow = ?
            WHERE token_hash = ? AND EXISTS (SELECT 1 FROM users u WHERE u.id = collectors.user_id AND u.puuid = collectors.puuid AND u.disabled=0)
            RETURNING user_id, puuid, desktop")
            .bind(now()).bind(status.as_str()).bind(json).bind(hash).fetch_optional(&mut *tx).await?;
        let Some((user_id, puuid, desktop)) = observer else {
            return Err(StoreError::CollectorUnauthorized);
        };
        let room: Option<(i64, String)> = sqlx::query_as(
            "SELECT r.id, r.room_key FROM members m JOIN rooms r ON r.id = m.room_id WHERE m.user_id = ?",
        ).bind(user_id).fetch_optional(&mut *tx).await?;
        let party = gameflow.as_ref().and_then(|flow| flow.party_puuids.as_ref())
            .filter(|party| party.contains(&puuid));
        if desktop || room.is_some() {
            if let (Some((room_id, key)), Some(party)) = (&room, party) {
                let members: Vec<String> = sqlx::query_scalar(
                    "SELECT u.puuid FROM members m JOIN users u ON u.id = m.user_id WHERE m.room_id = ? AND u.puuid IS NOT NULL",
                ).bind(room_id).fetch_all(&mut *tx).await?;
                let shared_party = members.iter().filter(|member| party.contains(member)).count() >= 2;
                sqlx::query("UPDATE collectors SET active_room_key = ? WHERE token_hash = ?")
                    .bind(shared_party.then_some(key)).bind(hash).execute(&mut *tx).await?;
            } else if room.is_none() || gameflow.is_none() || gameflow.as_ref().is_some_and(|flow| matches!(flow.phase, GamePhase::None | GamePhase::Lobby)) {
                sqlx::query("UPDATE collectors SET active_room_key = NULL WHERE token_hash = ?")
                    .bind(hash).execute(&mut *tx).await?;
            }
        }
        if let (Some(flow), Some((room_id, _))) = (&gameflow, room) {
            let source = Gameflow::load(&mut tx, room_id).await?;
            if source.is_some_and(|source| source.source_id == user_id) {
                if flow.phase.has_started() {
                    if let Some(game_id) = flow.game_id.as_deref().filter(|_| flow.phase.is_playing()) {
                        crate::draft::bind_queued_farewell(&mut tx, room_id, game_id).await?;
                    }
                    crate::draft::mark_party_round_started(&mut tx, room_id).await?;
                } else {
                    crate::draft::cancel_interrupted_draft(&mut tx, room_id, flow).await?;
                    if let Some(party) = party {
                        crate::draft::sync_party_draft(&mut tx, room_id, user_id, flow, party).await?;
                    }
                }
            }
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn collector_status(&self, user_id: i64) -> Result<CollectorStatus, StoreError> {
        let row = sqlx::query_as::<_, (Option<i64>, Option<String>)>(
            "SELECT c.heartbeat_at, c.lcu_status FROM collectors c
            JOIN users u ON u.id = c.user_id AND u.puuid = c.puuid WHERE c.user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.0)
        .await?;
        let Some((last_seen, status)) = row else {
            return Ok(CollectorStatus::Unpaired);
        };
        if !last_seen.is_some_and(|seen| seen > now() - HEARTBEAT_TIMEOUT_MS) {
            return Ok(CollectorStatus::Offline);
        }
        Ok(match status.as_deref() {
            Some("ready") => CollectorStatus::Ready,
            Some("waitingForLol") => CollectorStatus::WaitingForLol,
            Some("accountMismatch") => CollectorStatus::AccountMismatch,
            _ => CollectorStatus::Offline,
        })
    }

    pub async fn pending_identities(&self, hash: &str) -> Result<PendingRoom, StoreError> {
        let mut tx = self.0.begin().await?;
        let owner = room_collector(&mut tx, hash).await?;
        let members = sqlx::query_as("SELECT u.id AS user_id, u.pending_request AS request_id, u.pending_name AS game_name, u.pending_tag AS tag_line
            FROM members m JOIN users u ON u.id = m.user_id
            WHERE m.room_id = ? AND u.id <> ? AND u.pending_request IS NOT NULL AND u.binding_error IS NULL ORDER BY m.id")
            .bind(owner.room_id).bind(owner.user_id).fetch_all(&mut *tx).await?;
        tx.commit().await?;
        Ok(PendingRoom {
            room_code: owner.room_code,
            members,
        })
    }

    pub async fn resolve_identity(
        &self,
        hash: &str,
        result: IdentityResult,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let owner = room_collector(&mut tx, hash).await?;
        let Some((name, tag)) = sqlx::query_as::<_, (String, String)>(
            "SELECT u.pending_name, u.pending_tag FROM members m JOIN users u ON u.id = m.user_id
            WHERE m.room_id = ? AND u.id = ? AND u.id <> ? AND u.pending_request = ? AND u.binding_error IS NULL"
        ).bind(owner.room_id).bind(result.user_id).bind(owner.user_id).bind(result.request_id).fetch_optional(&mut *tx).await? else {
            return Err(StoreError::IdentityChanged);
        };

        if !owner.is_owner {
            let party: Option<Vec<String>> = owner.party.as_deref()
                .map(serde_json::from_str).transpose().map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
            if !result.identity.as_ref().is_some_and(|identity| {
                party.as_ref().is_some_and(|party| party.contains(&owner.puuid) && party.contains(&identity.puuid))
            }) {
                return Err(StoreError::IdentityChanged);
            }
        }
        let issue = match result.identity {
            Some(identity) => {
                match update_verified_candidate(&mut tx, result.user_id, &name, &tag, &identity)
                    .await?
                {
                    true => None,
                    false => Some("duplicate"),
                }
            }
            None => Some("notFound"),
        };
        if let Some(issue) = issue {
            sqlx::query("UPDATE users SET binding_error = ? WHERE id = ?")
                .bind(issue)
                .bind(result.user_id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

async fn update_verified_candidate(
    connection: &mut SqliteConnection,
    user_id: i64,
    name: &str,
    tag: &str,
    identity: &Identity,
) -> Result<bool, StoreError> {
    if !same_riot_id(name, tag, identity) {
        return Err(StoreError::IdentityChanged);
    }
    match update_identity(connection, user_id, identity).await {
        Ok(()) => Ok(true),
        Err(StoreError::RiotIdTaken) => Ok(false),
        Err(error) => Err(error),
    }
}
