use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteConnection};

use crate::store::{CAPACITY, Store, StoreError, now};

use crate::collector_coordination::{self, HEARTBEAT_TIMEOUT_MS};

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
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub champions: std::collections::BTreeMap<String, i64>,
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
        self.champions.len() <= 10 && self.champions.iter().all(|(puuid, champion)| valid_puuid(puuid) && *champion > 0 && *champion < 10000)
            && self.game_id.as_ref().is_none_or(valid_id)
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
        let row = collector_coordination::source(connection, room_id).await?;
        row.map(|source| {
            let json = source.gameflow;
            let gameflow: Gameflow = serde_json::from_str(&json)
                .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
            Ok(ObservedGameflow {
                champions: gameflow.champions,
                phase: gameflow.phase,
                game_id: gameflow.game_id,
                party_puuids: gameflow.party_puuids,
                champ_select_id: gameflow.champ_select_id,
                updated_at: source.heartbeat_at,
                source_id: source.user_id,
                source_token: source.token_hash,
            })
        })
        .transpose()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservedGameflow {
    #[serde(skip)]
    pub(crate) champions: std::collections::BTreeMap<String, i64>,
    pub(crate) phase: GamePhase,
    pub(crate) game_id: Option<String>,
    updated_at: i64,
    #[serde(skip)]
    pub(crate) source_id: i64,
    #[serde(skip)]
    pub(crate) source_token: String,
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
        "SELECT c.user_id, c.puuid, (c.desktop OR c.coordinated) FROM collectors c
         JOIN users u ON u.id = c.user_id AND u.puuid = c.puuid AND u.disabled = 0 AND u.account_status IS NULL
         WHERE c.token_hash = ?",
    ).bind(hash).fetch_optional(&mut *connection).await?;
    let (user_id, puuid, desktop) = user.ok_or(StoreError::CollectorUnauthorized)?;
    sqlx::query_as(
        "SELECT m.user_id, ? AS puuid, r.id AS room_id, r.room_key, r.code AS room_code,
                r.owner_id = m.user_id AS is_owner, json_extract(c.gameflow, '$.partyPuuids') AS party
         FROM members m JOIN rooms r ON r.id = m.room_id JOIN collectors c ON c.user_id = m.user_id
         WHERE m.user_id = ? AND (r.owner_id = m.user_id OR ?) AND c.token_hash=?",
    ).bind(puuid).bind(user_id).bind(desktop).bind(hash).fetch_optional(connection).await?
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
    role: &'static str,
    sync_history: bool,
    upload_room: bool,
    heartbeat_seconds: u64,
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
    crate::game_accounts::save(connection, user_id, identity).await?;
    crate::game_accounts::activate(connection, user_id, identity).await?;
    sqlx::query("UPDATE users SET pending_name=NULL,pending_tag=NULL,pending_request=NULL,binding_error=NULL
        WHERE id=? AND lower(pending_name)=lower(?) AND lower(pending_tag)=lower(?)")
        .bind(user_id).bind(&identity.game_name).bind(&identity.tag_line).execute(connection).await?;
    Ok(())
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
        // An explicit removal must not be undone by a collector reconnecting.
        let unselected: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id=? AND account_status='unselected')",
        ).bind(user_id).fetch_one(&mut *tx).await?;
        if unselected {
            return Err(StoreError::IdentityChanged);
        }
        let room_key: Option<String> = if matches!(scope, PairScope::Room) {
            Some(
                sqlx::query_scalar("SELECT r.room_key FROM rooms r JOIN members m ON m.room_id=r.id WHERE m.user_id = ?")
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
            let identified: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id = ? AND (puuid IS NOT NULL OR (pending_name IS NOT NULL AND pending_tag IS NOT NULL) OR EXISTS(SELECT 1 FROM user_game_accounts a WHERE a.user_id=users.id)))")
                .bind(user_id).fetch_one(&mut *tx).await?;
            if !identified {
                return Err(StoreError::IdentityChanged);
            }
        }
        sqlx::query("DELETE FROM collector_pairings WHERE expires_at<=? OR (user_id=? AND code_hash IN
            (SELECT code_hash FROM collector_pairings WHERE user_id=? ORDER BY expires_at DESC LIMIT -1 OFFSET 7))")
            .bind(now()).bind(user_id).bind(user_id).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO collector_pairings (code_hash,user_id,expires_at,room_key,history_scope,desktop) VALUES(?,?,?,?,?,?)")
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

    #[cfg(test)]
    pub async fn pair_collector(
        &self,
        code_hash: &str,
        token_hash: &str,
        identity: &Identity,
    ) -> Result<(), StoreError> {
        self.pair_collector_connection(code_hash, token_hash, identity, false).await
    }

    pub async fn pair_collector_connection(
        &self, code_hash: &str, token_hash: &str, identity: &Identity, coordinated: bool,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let Some((user_id, current_puuid, name, tag, room_key, history_scope, desktop)) = sqlx::query_as::<_, (i64, Option<String>, Option<String>, Option<String>, Option<String>, bool, bool)>(
            "SELECT u.id, u.puuid, u.pending_name, u.pending_tag, p.room_key, p.history_scope, p.desktop FROM collector_pairings p JOIN users u ON u.id = p.user_id WHERE p.code_hash = ? AND p.expires_at > ?"
        ).bind(code_hash).bind(now()).fetch_optional(&mut *tx).await? else { return Err(StoreError::CollectorUnauthorized) };
        if let Some(room_key) = &room_key {
            let owns_room: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM rooms r JOIN members m ON m.room_id=r.id WHERE r.room_key = ? AND m.user_id = ?)",
            )
            .bind(room_key)
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
            if !owns_room {
                return Err(StoreError::CollectorForbidden);
            }
        }
        let known = crate::game_accounts::known(&mut tx, user_id, &identity.puuid).await?
            || crate::game_accounts::saved_name(&mut tx, user_id, identity).await?;
        if (history_scope || desktop) && !known && current_puuid.is_none() && (name.is_none() || tag.is_none()) {
            return Err(StoreError::IdentityChanged);
        }
        if !coordinated && (room_key.is_some() || history_scope) {
            let has_active_collector: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM collectors WHERE user_id = ? AND puuid = ? AND heartbeat_at > ? AND lcu_status != 'accountMismatch')")
                .bind(user_id).bind(&current_puuid).bind(now() - HEARTBEAT_TIMEOUT_MS).fetch_one(&mut *tx).await?;
            if has_active_collector {
                return Err(StoreError::CollectorForbidden);
            }
        }
        let pending_matches = name.as_deref().zip(tag.as_deref())
            .is_some_and(|(name,tag)| same_riot_id(name, tag, identity));
        if !known && !pending_matches && (current_puuid.is_some() || name.is_some() || tag.is_some()) {
            collector_coordination::mark_account_problem(&mut tx, user_id, "unknownCurrent").await?;
            tx.commit().await?;
            return Err(StoreError::IdentityChanged);
        }
        let has_selection: bool = sqlx::query_scalar("SELECT riot_id IS NOT NULL OR puuid IS NOT NULL FROM users WHERE id=?")
            .bind(user_id).fetch_one(&mut *tx).await?;
        let selected_matches = !has_selection || crate::game_accounts::selected_matches(&mut tx, user_id, identity).await?;
        let room_conflict = crate::game_accounts::conflicts(&mut tx, user_id, &identity.puuid).await?;
        if selected_matches && !room_conflict {
            update_identity(&mut tx, user_id, identity).await?;
        } else {
            crate::game_accounts::save(&mut tx, user_id, identity).await?;
            sqlx::query("UPDATE users SET account_status=?3,
                pending_name=CASE WHEN ?2 THEN NULL ELSE pending_name END,
                pending_tag=CASE WHEN ?2 THEN NULL ELSE pending_tag END,
                pending_request=CASE WHEN ?2 THEN NULL ELSE pending_request END,
                binding_error=CASE WHEN ?2 THEN NULL ELSE binding_error END WHERE id=?1")
                .bind(user_id).bind(pending_matches).bind(if room_conflict { "roomConflict" } else { "unknownCurrent" })
                .execute(&mut *tx).await?;
        }
        sqlx::query("DELETE FROM collector_pairings WHERE code_hash = ?")
            .bind(code_hash)
            .execute(&mut *tx)
            .await?;
        if !coordinated {
            sqlx::query("DELETE FROM collectors WHERE user_id=? AND coordinated=0")
                .bind(user_id).execute(&mut *tx).await?;
        }
        // Remove abandoned connections while retaining independent active programs.
        sqlx::query("DELETE FROM collectors WHERE user_id=? AND heartbeat_at<?")
            .bind(user_id).bind(now()-7*24*60*60*1000).execute(&mut *tx).await?;
        let status = if selected_matches && !room_conflict { "ready" } else { "accountMismatch" };
        sqlx::query("INSERT INTO collectors(user_id,token_hash,puuid,heartbeat_at,lcu_status,desktop,coordinated) VALUES(?,?,?,?,?,?,?)")
            .bind(user_id).bind(token_hash).bind(&identity.puuid).bind(now()).bind(status).bind(desktop).bind(coordinated)
            .execute(&mut *tx).await?;
        if !selected_matches || room_conflict {
            collector_coordination::mark_account_problem(&mut tx, user_id, if room_conflict { "roomConflict" } else { "unknownCurrent" }).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    #[cfg(test)]
    pub async fn collector_heartbeat(
        &self,
        hash: &str,
        status: LcuStatus,
        gameflow: Option<Gameflow>,
    ) -> Result<(), StoreError> {
        self.collector_heartbeat_with_identity(hash, status, gameflow, None).await
    }

    pub async fn collector_heartbeat_with_identity(
        &self,
        hash: &str,
        status: LcuStatus,
        gameflow: Option<Gameflow>,
        identity: Option<Identity>,
    ) -> Result<(), StoreError> {
        self.collector_sync(hash, status, gameflow, identity, false).await
    }

    pub async fn collector_sync(
        &self, hash: &str, status: LcuStatus, gameflow: Option<Gameflow>,
        identity: Option<Identity>, coordinated: bool,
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
        if coordinated {
            sqlx::query("UPDATE collectors SET coordinated=1 WHERE token_hash=? AND coordinated=0")
                .bind(hash).execute(&mut *tx).await?;
        }
        if matches!(status, LcuStatus::Ready) {
            if let Some(identity) = &identity {
                let user_id: i64 = sqlx::query_scalar("SELECT c.user_id FROM collectors c JOIN users u ON u.id=c.user_id AND u.disabled=0 WHERE c.token_hash=?")
                    .bind(hash).fetch_optional(&mut *tx).await?.ok_or(StoreError::CollectorUnauthorized)?;
                let unchanged: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users u JOIN collectors c ON c.user_id=u.id
                    WHERE c.token_hash=? AND u.puuid=? AND c.puuid=? AND u.riot_id=? AND u.tag_line=?
                    AND u.account_status IS NULL AND u.pending_request IS NULL AND u.binding_error IS NULL)")
                    .bind(hash).bind(&identity.puuid).bind(&identity.puuid).bind(&identity.game_name).bind(&identity.tag_line)
                    .fetch_one(&mut *tx).await?;
                if !unchanged {
                    let pending: bool = sqlx::query_scalar("SELECT pending_name IS NOT NULL AND lower(pending_name)=lower(?) AND lower(pending_tag)=lower(?) FROM users WHERE id=?")
                        .bind(&identity.game_name).bind(&identity.tag_line).bind(user_id).fetch_one(&mut *tx).await?;
                    let known = crate::game_accounts::known(&mut tx, user_id, &identity.puuid).await?
                        || crate::game_accounts::saved_name(&mut tx, user_id, identity).await?;
                    if pending || known {
                        crate::game_accounts::save(&mut tx, user_id, identity).await?;
                        sqlx::query("UPDATE users SET pending_name=NULL,pending_tag=NULL,pending_request=NULL,binding_error=NULL
                            WHERE id=? AND lower(pending_name)=lower(?) AND lower(pending_tag)=lower(?)")
                            .bind(user_id).bind(&identity.game_name).bind(&identity.tag_line).execute(&mut *tx).await?;
                    }
                    let matches_selected = crate::game_accounts::selected_matches(&mut tx, user_id, identity).await?;
                    let conflict = crate::game_accounts::conflicts(&mut tx, user_id, &identity.puuid).await?;
                    let result = if conflict {
                        Err(StoreError::RiotIdTaken)
                    } else if (pending || known) && matches_selected {
                        update_identity(&mut tx, user_id, identity).await
                    } else {
                        Err(StoreError::IdentityChanged)
                    };
                    if let Err(error @ (StoreError::RiotIdTaken | StoreError::IdentityChanged)) = result {
                        let reason = if matches!(error, StoreError::RiotIdTaken) { "roomConflict" } else { "unknownCurrent" };
                        sqlx::query("UPDATE collectors SET heartbeat_at=?,puuid=?,lcu_status='accountMismatch',gameflow=NULL,active_room_key=NULL WHERE token_hash=?")
                            .bind(now()).bind(&identity.puuid).bind(hash).execute(&mut *tx).await?;
                        collector_coordination::mark_account_problem(&mut tx, user_id, reason).await?;
                        tx.commit().await?;
                        return Err(error);
                    }
                    result?;
                    sqlx::query("UPDATE collectors SET puuid=?,active_room_key=CASE WHEN puuid=? THEN active_room_key ELSE NULL END WHERE token_hash=?")
                        .bind(&identity.puuid).bind(&identity.puuid).bind(hash).execute(&mut *tx).await?;
                }
            }
        }
        let observer: Option<(i64, String, bool)> = sqlx::query_as("UPDATE collectors SET heartbeat_at = ?, lcu_status = ?, gameflow = ?
            WHERE token_hash = ? AND EXISTS (SELECT 1 FROM users u WHERE u.id = collectors.user_id AND (u.puuid = collectors.puuid OR ? <> 'ready') AND u.disabled=0)
            RETURNING user_id, puuid, (desktop OR coordinated)")
            .bind(now()).bind(status.as_str()).bind(json).bind(hash).bind(status.as_str()).fetch_optional(&mut *tx).await?;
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
                    "SELECT u.puuid FROM members m JOIN users u ON u.id = m.user_id WHERE m.room_id = ? AND u.puuid IS NOT NULL AND u.account_status IS NULL",
                ).bind(room_id).fetch_all(&mut *tx).await?;
                let owns_room: bool = sqlx::query_scalar("SELECT owner_id=? FROM rooms WHERE id=?")
                    .bind(user_id).bind(room_id).fetch_one(&mut *tx).await?;
                let shared_party = owns_room || members.iter().filter(|member| party.contains(member)).count() >= 2;
                sqlx::query("UPDATE collectors SET active_room_key = ? WHERE token_hash = ?")
                    .bind(shared_party.then_some(key)).bind(hash).execute(&mut *tx).await?;
            } else if room.is_none() || gameflow.is_none() || gameflow.as_ref().is_some_and(|flow| !flow.phase.has_started()) {
                sqlx::query("UPDATE collectors SET active_room_key = NULL WHERE token_hash = ?")
                    .bind(hash).execute(&mut *tx).await?;
            }
        }
        if let Some((room_id, _)) = &room {
            collector_coordination::remember_source(&mut tx, *room_id).await?;
        }
        if let (Some(flow), Some((room_id, _))) = (&gameflow, room) {
            let source = Gameflow::load(&mut tx, room_id).await?;
            if source.is_some_and(|source| source.source_token == hash) {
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
                if matches!(flow.phase, GamePhase::ChampSelect | GamePhase::GameStart | GamePhase::InProgress | GamePhase::InGame | GamePhase::Reconnect) {
                    crate::adventure::publish_room_tasks(&mut tx, room_id).await?;
                }
            }
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn collector_status(&self, user_id: i64) -> Result<CollectorStatus, StoreError> {
        let row = sqlx::query_as::<_, (Option<i64>, Option<String>)>(
            "SELECT c.heartbeat_at, c.lcu_status FROM collectors c
            JOIN users u ON u.id = c.user_id WHERE c.user_id = ?
             ORDER BY (c.heartbeat_at>?) DESC, (c.puuid IS u.puuid AND c.lcu_status='ready') DESC, c.heartbeat_at DESC LIMIT 1",
        )
        .bind(user_id)
        .bind(now()-HEARTBEAT_TIMEOUT_MS)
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
        let user_id = collector_user(&mut tx, hash).await?;
        let owner = match room_collector(&mut tx, hash).await {
            Ok(owner) => Some(owner),
            Err(StoreError::CollectorForbidden | StoreError::CollectorUnauthorized) => None,
            Err(error) => return Err(error),
        };
        let coordinated = collector_coordination::is_coordinated(&mut tx, hash).await?;
        let source = if let Some(owner) = &owner {
            collector_coordination::source(&mut tx, owner.room_id).await?
        } else { None };
        let primary = source.as_ref().is_some_and(|source| source.token_hash==hash);
        let upload_room = primary || source.is_none();
        let history_source = collector_coordination::history_source(&mut tx, user_id).await?;
        let sync_history = !coordinated || history_source.as_deref().is_none_or(|source| source==hash);
        let room_id = if let Some(owner) = &owner {
            let can_lookup = !coordinated || collector_coordination::lookup_source(&mut tx, owner.room_id).await?.as_deref()==Some(hash);
            can_lookup.then_some(owner.room_id)
        } else { None };
        let members = sqlx::query_as("SELECT a.user_id,a.request_id,a.riot_id AS game_name,a.tag_line
            FROM user_game_accounts a WHERE (a.user_id=? OR a.user_id IN (SELECT user_id FROM members WHERE room_id=?))
            AND a.request_id IS NOT NULL AND a.lookup_error IS NULL ORDER BY a.user_id,a.id")
            .bind(user_id).bind(room_id).fetch_all(&mut *tx).await?;
        tx.commit().await?;
        let role = if primary { "primary" } else if owner.is_some() { "standby" } else { "personal" };
        Ok(PendingRoom {
            room_code: owner.map(|owner| owner.room_code).unwrap_or_default(), members, role, sync_history, upload_room,
            heartbeat_seconds: if primary { 10 } else if role=="standby" { 15 } else { 20 },
        })
    }

    pub async fn resolve_identity(
        &self,
        hash: &str,
        result: IdentityResult,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let user_id = collector_user(&mut tx, hash).await?;
        if user_id != result.user_id {
            let owner = room_collector(&mut tx, hash).await?;
            if collector_coordination::is_coordinated(&mut tx, hash).await?
                && collector_coordination::lookup_source(&mut tx, owner.room_id).await?.as_deref()!=Some(hash) {
                return Err(StoreError::CollectorStandby);
            }
            let same_room: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM members WHERE user_id=? AND room_id=?)")
                .bind(result.user_id).bind(owner.room_id).fetch_one(&mut *tx).await?;
            if !same_room { return Err(StoreError::IdentityChanged); }
            if !owner.is_owner {
                let party: Vec<String> = owner.party.as_deref().map(serde_json::from_str).transpose()
                    .map_err(|error| sqlx::Error::Decode(Box::new(error)))?.unwrap_or_default();
                // A desktop teammate also needs to report misspelled or absent accounts.
                // Participation is checked separately against the actual party PUUIDs.
                if !party.contains(&owner.puuid) {
                    return Err(StoreError::IdentityChanged);
                }
            }
        }
        let Some((account_id, name, tag)) = sqlx::query_as::<_, (i64, String, String)>(
            "SELECT id,riot_id,tag_line FROM user_game_accounts WHERE user_id=? AND request_id=? AND lookup_error IS NULL"
        ).bind(result.user_id).bind(&result.request_id).fetch_optional(&mut *tx).await? else {
            return Err(StoreError::IdentityChanged);
        };

        let issue = match result.identity {
            Some(identity) => {
                update_verified_candidate(&mut tx, result.user_id, &name, &tag, &identity).await?;
                None
            }
            None => Some("notFound"),
        };
        if let Some(issue) = issue {
            sqlx::query("UPDATE user_game_accounts SET lookup_error=? WHERE id=?")
                .bind(issue).bind(account_id).execute(&mut *tx).await?;
            sqlx::query("UPDATE users SET binding_error=? WHERE id=? AND puuid IS NULL AND lower(riot_id)=lower(?) AND lower(tag_line)=lower(?)")
                .bind(issue).bind(result.user_id).bind(&name).bind(&tag).execute(&mut *tx).await?;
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
) -> Result<(), StoreError> {
    if !same_riot_id(name, tag, identity) {
        return Err(StoreError::IdentityChanged);
    }
    let selected = crate::game_accounts::selected_matches(connection, user_id, identity).await?;
    crate::game_accounts::save(connection, user_id, identity).await?;
    sqlx::query("UPDATE users SET pending_name=NULL,pending_tag=NULL,pending_request=NULL,binding_error=NULL
        WHERE id=? AND lower(pending_name)=lower(?) AND lower(pending_tag)=lower(?)")
        .bind(user_id).bind(name).bind(tag).execute(&mut *connection).await?;
    if selected {
        match crate::game_accounts::activate(connection, user_id, identity).await {
            Err(StoreError::RiotIdTaken) => {
                sqlx::query("UPDATE users SET account_status='roomConflict' WHERE id=?")
                    .bind(user_id).execute(connection).await?;
            }
            other => other?,
        }
    }
    Ok(())
}

async fn collector_user(connection: &mut SqliteConnection, hash: &str) -> Result<i64, StoreError> {
    sqlx::query_scalar("SELECT c.user_id FROM collectors c JOIN users u ON u.id=c.user_id AND u.disabled=0 WHERE c.token_hash=?")
        .bind(hash).fetch_optional(connection).await?.ok_or(StoreError::CollectorUnauthorized)
}
