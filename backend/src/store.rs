use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use sqlx::{
    FromRow, Sqlite, SqliteConnection, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};

use crate::{
    collector::{GamePhase, Gameflow, ObservedGameflow},
    draft::{DraftError, DraftView},
    matches::{LatestRoomGame, RoomDamageLeaders, latest_room_game, room_damage_leaders},
};

pub(crate) const CAPACITY: i64 = 5;
pub const ROOM_CODE_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Debug)]
pub enum StoreError {
    UsernameTaken,
    EmailTaken,
    InvalidRegistrationInvite,
    InvalidFriendSettings,
    RiotIdTaken,
    FriendNotFound,
    FriendSelf,
    FriendRelationshipExists,
    FriendRequestMissing,
    RoomInviteForbidden,
    RoomInviteExpired,
    RoomInviteAlreadyJoined,
    SessionExpired,
    AlreadyInRoom,
    RoomMissing,
    RoomFull,
    NotSpectating,
    OwnerCannotSpectate,
    RoomOwnerOnly,
    InvalidTransferTarget,
    InvalidKickTarget,
    CollectorUnauthorized,
    CollectorForbidden,
    CollectorStandby,
    IdentityChanged,
    InvalidMatch,
    SimulationForbidden,
    InvalidSimulationRoster,
    ReviewForbidden,
    ReviewClosed,
    ClaimForbidden,
    ClaimClosed,
    ReactionClosed,
    ReactionCooldown,
    Draft(DraftError),
    Database(sqlx::Error),
}

impl From<sqlx::Error> for StoreError {
    fn from(error: sqlx::Error) -> Self {
        if matches!(&error, sqlx::Error::Database(error) if error.message().contains("room_game_account_conflict"))
        {
            return Self::RiotIdTaken;
        }
        Self::Database(error)
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time after Unix epoch")
        .as_millis() as i64
}

#[derive(Clone)]
pub struct Store(pub(crate) SqlitePool);

#[derive(FromRow)]
pub struct User {
    pub id: i64,
    pub friend_id: i64,
    pub nickname: String,
    pub avatar_updated_at: Option<i64>,
    pub lowest_damage_effect: String,
    pub is_admin: bool,
    pub is_super_admin: bool,
    pub riot_id: Option<String>,
    pub tag_line: Option<String>,
    pending_name: Option<String>,
    pending_tag: Option<String>,
    binding_error: Option<String>,
    #[sqlx(default)]
    account_status: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicUser {
    pub id: i64,
    pub friend_id: String,
    pub nickname: String,
    pub avatar_updated_at: Option<i64>,
    pub lowest_damage_effect: String,
    pub is_admin: bool,
    pub is_super_admin: bool,
    pub riot_id: Option<String>,
    pub pending_riot_id: Option<String>,
    pub binding_error: Option<String>,
    pub account_status: Option<String>,
    pub game_accounts: Vec<crate::game_accounts::GameAccount>,
}

impl User {
    pub fn public(&self) -> PublicUser {
        let riot_id = self
            .riot_id
            .as_deref()
            .zip(self.tag_line.as_deref())
            .map(|(name, tag)| format!("{name}#{tag}"));
        PublicUser {
            id: self.id,
            friend_id: self.friend_id.to_string(),
            nickname: self.nickname.clone(),
            avatar_updated_at: self.avatar_updated_at,
            lowest_damage_effect: self.lowest_damage_effect.clone(),
            is_admin: self.is_admin,
            is_super_admin: self.is_super_admin,
            riot_id,
            pending_riot_id: self
                .pending_name
                .as_deref()
                .zip(self.pending_tag.as_deref())
                .map(|(name, tag)| format!("{name}#{tag}")),
            binding_error: self.binding_error.clone(),
            account_status: self.account_status.clone(),
            game_accounts: vec![],
        }
    }
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendUser {
    pub id: i64,
    pub friend_id: String,
    pub nickname: String,
    pub avatar_updated_at: Option<i64>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub online: Option<bool>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    #[sqlx(default)]
    pub note: String,
    #[sqlx(default)]
    pub group_id: Option<i64>,
    #[sqlx(default)]
    pub status: Option<String>,
    #[sqlx(default)]
    pub message: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendOverview {
    pub friends: Vec<FriendUser>,
    pub incoming: Vec<FriendUser>,
    pub outgoing: Vec<FriendUser>,
    pub groups: Vec<crate::friends::FriendGroup>,
    pub status: String,
    pub message: String,
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct Member {
    id: i64,
    nickname: String,
    avatar_updated_at: Option<i64>,
    joined_at: i64,
    identity_verified: bool,
    #[serde(skip)]
    puuid: Option<String>,
    account_status: Option<String>,
    riot_id: Option<String>,
    #[serde(skip)]
    binding_error: Option<String>,
    #[sqlx(skip)]
    identity_issue: Option<String>,
    #[sqlx(skip)]
    in_lol_party: Option<bool>,
    #[sqlx(skip)]
    in_match: bool,
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct Spectator {
    id: i64,
    nickname: String,
    avatar_updated_at: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChampionSelection {
    champion_id: i64,
    attempt_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    code: String,
    owner_id: i64,
    capacity: i64,
    members: Vec<Member>,
    spectators: Vec<Spectator>,
    spectating: bool,
    draft: Option<DraftView>,
    latest_game: Option<LatestRoomGame>,
    damage_leaders: RoomDamageLeaders,
    gameflow: Option<ObservedGameflow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    champion_selection: Option<ChampionSelection>,
    can_kick_members: bool,
    farewell_queued: bool,
    farewell_active: bool,
}

#[derive(FromRow)]
pub(crate) struct RoomRow {
    pub id: i64,
    pub code: String,
    pub owner_id: i64,
    pub key: String,
}

pub(crate) async fn find_room(
    connection: &mut SqliteConnection,
    user_id: i64,
) -> Result<Option<RoomRow>, sqlx::Error> {
    sqlx::query_as("SELECT r.id, r.code, r.owner_id, r.room_key AS key FROM rooms r JOIN members m ON m.room_id = r.id WHERE m.user_id = ?")
        .bind(user_id).fetch_optional(connection).await
}

// Viewing does not grant the permissions that require a player seat.
pub(crate) async fn find_viewed_room(
    connection: &mut SqliteConnection,
    user_id: i64,
) -> Result<Option<RoomRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT r.id, r.code, r.owner_id, r.room_key AS key FROM rooms r WHERE r.id = COALESCE(
            (SELECT room_id FROM members WHERE user_id=?1),
            (SELECT room_id FROM room_spectators WHERE user_id=?1))",
    )
    .bind(user_id)
    .fetch_optional(connection)
    .await
}

pub(crate) async fn find_owned_room(
    connection: &mut SqliteConnection,
    actor_id: i64,
    room_code: &str,
) -> Result<RoomRow, StoreError> {
    let room = find_viewed_room(connection, actor_id)
        .await?
        .filter(|room| room.code == room_code)
        .ok_or(StoreError::RoomMissing)?;
    if room.owner_id != actor_id {
        return Err(StoreError::RoomOwnerOnly);
    }
    Ok(room)
}

pub(crate) async fn add_member(
    connection: &mut SqliteConnection,
    user_id: i64,
    room_id: i64,
) -> Result<(), StoreError> {
    sqlx::query("INSERT INTO members (user_id, room_id, joined_at) VALUES (?, ?, ?)")
        .bind(user_id)
        .bind(room_id)
        .bind(now())
        .execute(connection)
        .await?;
    Ok(())
}

async fn insert_user(
    connection: &mut SqliteConnection,
    username: &str,
    nickname: &str,
    hash: &str,
) -> Result<User, StoreError> {
    let user = sqlx::query_as(
        "INSERT INTO users (username,nickname,password_hash,created_at,friend_id)
        VALUES (?,?,?,?,(SELECT next_id FROM friend_id_sequence))
        ON CONFLICT(username) DO NOTHING RETURNING *",
    )
    .bind(username)
    .bind(nickname)
    .bind(hash)
    .bind(now())
    .fetch_optional(&mut *connection)
    .await?
    .ok_or(StoreError::UsernameTaken)?;
    sqlx::query("UPDATE friend_id_sequence SET next_id=next_id+1")
        .execute(connection)
        .await?;
    Ok(user)
}

impl Store {
    pub async fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;
        sqlx::migrate!().run(&pool).await?;
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
        let mut retired_new_families = Vec::new();
        for card in crate::draft::CARDS.iter() {
            let enabled = !matches!(
                card.id.as_str(),
                "enchanter_push" | "enchanter_sustain" | "enchanter_backline" | "enchanter_control"
            );
            let inserted = sqlx::query("INSERT INTO hex_catalog(id,family,version,body,enabled,current,created_at) VALUES(?,?,1,?,?,1,?) ON CONFLICT DO NOTHING")
                .bind(&card.id).bind(&card.id).bind(serde_json::to_string(card)?).bind(enabled).bind(now()).execute(&mut *tx).await?;
            if inserted.rows_affected() > 0
                && matches!(
                    card.id.as_str(),
                    "v2_fun_08" | "v2_tactic_02" | "v2_tactic_13" | "v2_tactic_11" | "v2_tactic_19"
                )
            {
                retired_new_families.push(&card.id);
            }
        }
        // Publish only over untouched bundled v1 cards. Saved hands retain their old ID/body;
        // administrator edits (including disabled cards) always take precedence.
        for revision in crate::draft::BALANCE_REVISIONS.iter() {
            let predecessor = revision.replaces.as_deref().unwrap_or(&revision.family);
            let version: Option<i64> = sqlx::query_scalar("SELECT version FROM hex_catalog WHERE family=? AND id=? AND current=1 AND enabled=1")
                .bind(&revision.family).bind(predecessor).fetch_optional(&mut *tx).await?;
            let Some(version) = version else {
                continue;
            };
            sqlx::query("UPDATE hex_catalog SET current=0 WHERE family=? AND current=1")
                .bind(&revision.family)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO hex_catalog(id,family,version,body,enabled,current,created_at) VALUES(?,?,?,?,?,1,?)")
                .bind(&revision.card.id).bind(&revision.family).bind(version+1).bind(serde_json::to_string(&revision.card)?).bind(revision.enabled).bind(now()).execute(&mut *tx).await?;
        }
        for family in retired_new_families {
            sqlx::query("UPDATE hex_catalog SET enabled=0 WHERE family=? AND current=1")
                .bind(family)
                .execute(&mut *tx)
                .await?;
        }
        // Relabel catalog versions without changing IDs, rules, or draw status.
        let prior_categories: Vec<String> = sqlx::query_scalar(
            "SELECT body FROM hex_catalog WHERE json_extract(body,'$.category') IS NOT '增伤'",
        )
        .fetch_all(&mut *tx)
        .await?;
        for body in prior_categories {
            let card: crate::draft::Card = serde_json::from_str(&body)?;
            let category = card
                .rule
                .as_ref()
                .map(crate::hex_rules::Rule::category)
                .or_else(|| {
                    crate::draft::LEGACY_CARDS
                        .iter()
                        .find(|legacy| legacy.id == card.id)
                        .map(|legacy| legacy.category.as_str())
                });
            if let Some(category) = category.filter(|category| *category != card.category) {
                sqlx::query("UPDATE hex_catalog SET body=json_set(body,'$.category',?) WHERE id=?")
                    .bind(category)
                    .bind(&card.id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        // Publish a new ID so dealt hands and saved results keep their rules.
        // Carry forward administrator settings, including cards paused in the draw pool.
        let current_cards: Vec<(String, i64, String, bool)> =
            sqlx::query_as("SELECT family,version,body,enabled FROM hex_catalog WHERE current=1")
                .fetch_all(&mut *tx)
                .await?;
        for (family, version, body, enabled) in current_cards {
            let mut card: crate::draft::Card = serde_json::from_str(&body)?;
            if matches!(
                crate::adventure::variant(&card),
                Some("softTarget" | "consorts" | "loveHate" | "rebelHunt")
            ) || card
                .rule
                .as_ref()
                .is_some_and(crate::hex_rules::Rule::requires_enchanter)
            {
                assert!(crate::hex_rules::normalize_card(&mut card));
                let normalized = serde_json::to_string(&card)?;
                if normalized != body {
                    sqlx::query("UPDATE hex_catalog SET body=? WHERE id=?")
                        .bind(normalized)
                        .bind(&card.id)
                        .execute(&mut *tx)
                        .await?;
                }
            }
            if family == "v2_tactic_17"
                && card.id.ends_with("_balance_20261213")
                && card.name == "高手"
            {
                sqlx::query(
                    "UPDATE hex_catalog SET body=json_set(body,'$.name','连贯节奏') WHERE id=?",
                )
                .bind(&card.id)
                .execute(&mut *tx)
                .await?;
            }
            let Some(rule) = card.rule.as_ref() else {
                continue;
            };
            if card.halve_on_high_death_share || !rule.converts_taken_damage() {
                continue;
            }
            let old_id = card.id;
            card.id = format!("{old_id}_death_share");
            card.halve_on_high_death_share = true;
            assert!(crate::hex_rules::normalize_card(&mut card));
            sqlx::query("UPDATE hex_catalog SET current=0 WHERE id=?")
                .bind(old_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO hex_catalog(id,family,version,body,enabled,current,created_at) VALUES(?,?,?,?,?,1,?)")
                .bind(&card.id).bind(family).bind(version + 1).bind(serde_json::to_string(&card)?).bind(enabled).bind(now()).execute(&mut *tx).await?;
        }
        let healing: Option<(String,i64,String,bool)> = sqlx::query_as("SELECT id,version,body,enabled FROM hex_catalog WHERE family='enchanter_heal_damage' AND current=1")
            .fetch_optional(&mut *tx).await?;
        if let Some((old_id, version, body, enabled)) = healing {
            let mut card: crate::draft::Card = serde_json::from_str(&body)?;
            if matches!(&card.rule, Some(crate::hex_rules::Rule::Milestone { variant }) if variant == "enchanterHealDamage")
            {
                card.id = format!("{old_id}_additive");
                card.rule = Some(crate::hex_rules::Rule::Milestone {
                    variant: "enchanterHealBonus".into(),
                });
                assert!(crate::hex_rules::normalize_card(&mut card));
                sqlx::query("UPDATE hex_catalog SET current=0 WHERE id=?")
                    .bind(old_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("INSERT INTO hex_catalog(id,family,version,body,enabled,current,created_at) VALUES(?,'enchanter_heal_damage',?,?,?,1,?)")
                    .bind(&card.id).bind(version+1).bind(serde_json::to_string(&card)?).bind(enabled).bind(now()).execute(&mut *tx).await?;
            }
        }
        tx.commit().await?;
        Ok(Self(pool))
    }

    pub async fn register(
        &self,
        username: &str,
        nickname: &str,
        hash: &str,
    ) -> Result<User, StoreError> {
        let mut tx = self.room_write().await?;
        let user = insert_user(&mut tx, username, nickname, hash).await?;
        tx.commit().await?;
        Ok(user)
    }

    pub async fn save_registration_invite(
        &self,
        code_hash: &str,
        expires_at: i64,
    ) -> Result<bool, StoreError> {
        let inserted = sqlx::query("INSERT INTO registration_invites (code_hash, expires_at) VALUES (?, ?) ON CONFLICT(code_hash) DO NOTHING")
            .bind(code_hash).bind(expires_at).execute(&self.0).await?;
        Ok(inserted.rows_affected() == 1)
    }

    pub async fn registration_invite_active(&self, code_hash: &str) -> Result<bool, StoreError> {
        Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM registration_invites WHERE code_hash=? AND used_at IS NULL AND expires_at>?)")
            .bind(code_hash).bind(now()).fetch_one(&self.0).await?)
    }

    #[cfg(test)]
    pub async fn register_with_invite(
        &self,
        username: &str,
        nickname: &str,
        hash: &str,
        code_hash: &str,
    ) -> Result<User, StoreError> {
        self.register_account(username, nickname, hash, Some(code_hash), None, None)
            .await
    }

    pub async fn register_account(
        &self,
        username: &str,
        nickname: &str,
        hash: &str,
        invite: Option<&str>,
        email: Option<&str>,
        game: Option<(&str, &str)>,
    ) -> Result<User, StoreError> {
        let mut tx = self.room_write().await?;
        if let Some(code_hash) = invite {
            let used_at = now();
            let consumed = sqlx::query("UPDATE registration_invites SET used_at=? WHERE code_hash=? AND used_at IS NULL AND expires_at>?")
                .bind(used_at).bind(code_hash).bind(used_at).execute(&mut *tx).await?;
            if consumed.rows_affected() != 1 {
                return Err(StoreError::InvalidRegistrationInvite);
            }
        }
        let user = insert_user(&mut tx, username, nickname, hash).await?;
        if let Some(email) = email {
            if sqlx::query("UPDATE OR IGNORE users SET verified_email=? WHERE id=?")
                .bind(email)
                .bind(user.id)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                != 1
            {
                return Err(StoreError::EmailTaken);
            }
        }
        if let Some((name, tag)) = game {
            let id=sqlx::query_scalar("INSERT INTO user_game_accounts(user_id,riot_id,tag_line,request_id) VALUES(?,?,?,lower(hex(randomblob(16)))) RETURNING id")
                .bind(user.id).bind(name).bind(tag).fetch_one(&mut *tx).await?;
            crate::game_accounts::select_saved(&mut tx, user.id, id, None, name, tag).await?;
        }
        tx.commit().await?;
        Ok(user)
    }

    pub async fn password_hash(&self, username: &str) -> Result<Option<(i64, String)>, StoreError> {
        Ok(
            sqlx::query_as("SELECT id, password_hash FROM users WHERE username = ? AND disabled=0")
                .bind(username)
                .fetch_optional(&self.0)
                .await?,
        )
    }

    #[cfg(test)]
    pub async fn add_session(
        &self,
        token_hash: &str,
        user_id: i64,
        expires_at: i64,
    ) -> Result<(), StoreError> {
        self.add_verified_session(token_hash, user_id, expires_at, None)
            .await
    }

    pub async fn add_verified_session(
        &self,
        token_hash: &str,
        user_id: i64,
        expires_at: i64,
        verified_hash: Option<&str>,
    ) -> Result<(), StoreError> {
        let mut tx = self.0.begin().await?;
        let updated = sqlx::query("UPDATE users SET last_login_at=?1 WHERE id=?2 AND disabled=0 AND (?3 IS NULL OR password_hash=?3)")
            .bind(now())
            .bind(user_id)
            .bind(verified_hash)
            .execute(&mut *tx)
            .await?;
        if updated.rows_affected() != 1 {
            return Err(StoreError::SessionExpired);
        }
        sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
            .bind(now())
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?, ?, ?)")
            .bind(token_hash)
            .bind(user_id)
            .bind(expires_at)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn session_user(&self, token_hash: Option<&str>) -> Result<Option<User>, StoreError> {
        let Some(token_hash) = token_hash else {
            return Ok(None);
        };
        Ok(sqlx::query_as("SELECT u.id,u.friend_id,u.nickname,u.avatar_updated_at,u.lowest_damage_effect,u.is_admin,u.is_super_admin,u.riot_id,u.tag_line,u.pending_name,u.pending_tag,u.binding_error,u.account_status FROM users u JOIN sessions s ON s.user_id = u.id WHERE s.token_hash = ? AND s.expires_at > ? AND u.disabled=0")
            .bind(token_hash).bind(now()).fetch_optional(&self.0).await?)
    }

    pub async fn touch_presence(&self, hash: &str) -> Result<(), StoreError> {
        sqlx::query("UPDATE sessions SET last_seen_at=? WHERE token_hash=? AND expires_at>? AND last_seen_at<?")
            .bind(now()).bind(hash).bind(now()).bind(now() - 15_000).execute(&self.0).await?;
        Ok(())
    }

    pub async fn has_incoming_friend_requests(&self, user_id: i64) -> Result<bool, StoreError> {
        Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM friendships f JOIN users sender ON sender.id=f.requested_by
            WHERE (f.user_low=?1 OR f.user_high=?1) AND f.requested_by<>?1 AND f.accepted_at IS NULL AND sender.disabled=0)")
            .bind(user_id).fetch_one(&self.0).await?)
    }

    pub async fn friend_overview(&self, user_id: i64) -> Result<FriendOverview, StoreError> {
        let friends = sqlx::query_as(
            "SELECT u.id,CAST(u.friend_id AS TEXT) AS friend_id,u.nickname,u.avatar_updated_at,
             COALESCE(p.note,'') AS note,p.group_id,u.friend_status AS status,u.friend_message AS message,
             EXISTS(SELECT 1 FROM sessions s WHERE s.user_id=u.id AND s.expires_at>?2 AND s.last_seen_at>?3) AS online,
             CASE
               WHEN EXISTS(SELECT 1 FROM collectors c WHERE c.user_id=u.id AND c.heartbeat_at>?4 AND c.lcu_status='ready' AND json_extract(c.gameflow,'$.phase') IN ('InProgress','InGame','Reconnect')) THEN 'playing'
               WHEN EXISTS(SELECT 1 FROM collectors c WHERE c.user_id=u.id AND c.heartbeat_at>?4 AND c.lcu_status='ready' AND json_extract(c.gameflow,'$.phase')='ChampSelect') THEN 'selecting'
               WHEN EXISTS(SELECT 1 FROM collectors c WHERE c.user_id=u.id AND c.heartbeat_at>?4 AND c.lcu_status='ready' AND json_extract(c.gameflow,'$.phase') IN ('Matchmaking','ReadyCheck')) THEN 'queueing'
               WHEN EXISTS(SELECT 1 FROM members m WHERE m.user_id=u.id) THEN 'inRoom'
               WHEN EXISTS(SELECT 1 FROM room_spectators s WHERE s.user_id=u.id) THEN 'spectating'
               ELSE 'online' END AS activity
             FROM friendships f JOIN users u ON u.id=CASE WHEN f.user_low=?1 THEN f.user_high ELSE f.user_low END
             LEFT JOIN friend_preferences p ON p.owner_id=?1 AND p.friend_id=u.id
             WHERE (f.user_low=?1 OR f.user_high=?1) AND f.accepted_at IS NOT NULL AND u.disabled=0
             ORDER BY online DESC,u.nickname COLLATE NOCASE,u.friend_id",
        ).bind(user_id).bind(now()).bind(now() - 90_000).bind(now() - 30_000).fetch_all(&self.0).await?;
        let incoming = sqlx::query_as(
            "SELECT u.id,CAST(u.friend_id AS TEXT) AS friend_id,u.nickname,u.avatar_updated_at
             FROM friendships f JOIN users u ON u.id=f.requested_by
             WHERE (f.user_low=? OR f.user_high=?) AND f.accepted_at IS NULL AND f.requested_by<>? AND u.disabled=0
             ORDER BY f.created_at DESC",
        ).bind(user_id).bind(user_id).bind(user_id).fetch_all(&self.0).await?;
        let outgoing = sqlx::query_as(
            "SELECT u.id,CAST(u.friend_id AS TEXT) AS friend_id,u.nickname,u.avatar_updated_at
             FROM friendships f JOIN users u ON u.id=CASE WHEN f.user_low=? THEN f.user_high ELSE f.user_low END
             WHERE (f.user_low=? OR f.user_high=?) AND f.accepted_at IS NULL AND f.requested_by=? AND u.disabled=0
             ORDER BY f.created_at DESC",
        ).bind(user_id).bind(user_id).bind(user_id).bind(user_id).fetch_all(&self.0).await?;
        let groups =
            sqlx::query_as("SELECT id,name FROM friend_groups WHERE owner_id=? ORDER BY id")
                .bind(user_id)
                .fetch_all(&self.0)
                .await?;
        let (status, message): (String, String) =
            sqlx::query_as("SELECT friend_status,friend_message FROM users WHERE id=?")
                .bind(user_id)
                .fetch_one(&self.0)
                .await?;
        Ok(FriendOverview {
            friends,
            incoming,
            outgoing,
            groups,
            status,
            message,
        })
    }

    pub async fn search_friends(
        &self,
        user_id: i64,
        query: &str,
    ) -> Result<Vec<FriendUser>, StoreError> {
        let exact_id = query.parse::<i64>().ok().filter(|id| *id >= 0);
        Ok(sqlx::query_as(
            "SELECT id,CAST(friend_id AS TEXT) AS friend_id,nickname,avatar_updated_at FROM users
             WHERE id<>? AND disabled=0 AND (friend_id=? OR instr(lower(nickname),lower(?))>0)
             ORDER BY (friend_id=?) DESC,(lower(nickname)=lower(?)) DESC,length(nickname),friend_id LIMIT 20",
        ).bind(user_id).bind(exact_id).bind(query).bind(exact_id).bind(query)
            .fetch_all(&self.0).await?)
    }

    async fn user_by_friend_id(
        connection: &mut SqliteConnection,
        friend_id: i64,
    ) -> Result<i64, StoreError> {
        sqlx::query_scalar("SELECT id FROM users WHERE friend_id=? AND disabled=0")
            .bind(friend_id)
            .fetch_optional(connection)
            .await?
            .ok_or(StoreError::FriendNotFound)
    }

    pub async fn request_friend(
        &self,
        user_id: i64,
        friend_id: i64,
    ) -> Result<FriendOverview, StoreError> {
        let mut tx = self.room_write().await?;
        let target_id = Self::user_by_friend_id(&mut tx, friend_id).await?;
        if target_id == user_id {
            return Err(StoreError::FriendSelf);
        }
        let (low, high) = if user_id < target_id {
            (user_id, target_id)
        } else {
            (target_id, user_id)
        };
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM friendships WHERE user_low=? AND user_high=?)",
        )
        .bind(low)
        .bind(high)
        .fetch_one(&mut *tx)
        .await?;
        if exists {
            return Err(StoreError::FriendRelationshipExists);
        }
        sqlx::query(
            "INSERT INTO friendships(user_low,user_high,requested_by,created_at) VALUES(?,?,?,?)",
        )
        .bind(low)
        .bind(high)
        .bind(user_id)
        .bind(now())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.friend_overview(user_id).await
    }

    pub async fn respond_friend(
        &self,
        user_id: i64,
        friend_id: i64,
        accept: bool,
    ) -> Result<FriendOverview, StoreError> {
        let mut tx = self.room_write().await?;
        let target_id = Self::user_by_friend_id(&mut tx, friend_id).await?;
        let (low, high) = if user_id < target_id {
            (user_id, target_id)
        } else {
            (target_id, user_id)
        };
        let result = if accept {
            sqlx::query("UPDATE friendships SET accepted_at=? WHERE user_low=? AND user_high=? AND requested_by=? AND accepted_at IS NULL")
                .bind(now()).bind(low).bind(high).bind(target_id).execute(&mut *tx).await?
        } else {
            sqlx::query("DELETE FROM friendships WHERE user_low=? AND user_high=? AND requested_by=? AND accepted_at IS NULL")
                .bind(low).bind(high).bind(target_id).execute(&mut *tx).await?
        };
        if result.rows_affected() != 1 {
            return Err(StoreError::FriendRequestMissing);
        }
        tx.commit().await?;
        self.friend_overview(user_id).await
    }

    pub async fn remove_friend(
        &self,
        user_id: i64,
        friend_id: i64,
    ) -> Result<FriendOverview, StoreError> {
        let mut tx = self.room_write().await?;
        let target_id = Self::user_by_friend_id(&mut tx, friend_id).await?;
        let (low, high) = if user_id < target_id {
            (user_id, target_id)
        } else {
            (target_id, user_id)
        };
        let deleted = sqlx::query("DELETE FROM friendships WHERE user_low=? AND user_high=?")
            .bind(low)
            .bind(high)
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() != 1 {
            return Err(StoreError::FriendRequestMissing);
        }
        sqlx::query("DELETE FROM friend_preferences WHERE (owner_id=?1 AND friend_id=?2) OR (owner_id=?2 AND friend_id=?1)")
            .bind(user_id).bind(target_id).execute(&mut *tx).await?;
        sqlx::query("UPDATE room_invitations SET status='declined' WHERE status='pending' AND ((sender_id=?1 AND recipient_id=?2) OR (sender_id=?2 AND recipient_id=?1))")
            .bind(user_id).bind(target_id).execute(&mut *tx).await?;
        tx.commit().await?;
        self.friend_overview(user_id).await
    }

    pub async fn delete_session(&self, token_hash: Option<&str>) -> Result<(), StoreError> {
        if let Some(token_hash) = token_hash {
            sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
                .bind(token_hash)
                .execute(&self.0)
                .await?;
        }
        Ok(())
    }

    pub async fn request_identity(
        &self,
        token_hash: &str,
        name: &str,
        tag: &str,
    ) -> Result<User, StoreError> {
        let mut tx = self.room_write().await?;
        let user_id: i64 =
            sqlx::query_scalar("SELECT user_id FROM sessions WHERE token_hash=? AND expires_at>?")
                .bind(token_hash)
                .bind(now())
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(StoreError::SessionExpired)?;
        let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM user_game_accounts WHERE user_id=? AND lower(riot_id)=lower(?) AND lower(tag_line)=lower(?) ORDER BY id LIMIT 1")
            .bind(user_id).bind(name).bind(tag).fetch_optional(&mut *tx).await?;
        let id = match existing {
            Some(id) => {
                sqlx::query("UPDATE user_game_accounts SET lookup_error=NULL,request_id=CASE WHEN puuid IS NULL THEN lower(hex(randomblob(16))) ELSE NULL END WHERE id=?")
                    .bind(id).execute(&mut *tx).await?;
                id
            }
            None => sqlx::query_scalar("INSERT INTO user_game_accounts(user_id,riot_id,tag_line,request_id) VALUES(?,?,?,lower(hex(randomblob(16)))) RETURNING id")
                .bind(user_id).bind(name).bind(tag).fetch_one(&mut *tx).await?,
        };
        let needs_selection: bool =
            sqlx::query_scalar("SELECT riot_id IS NULL AND puuid IS NULL FROM users WHERE id=?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;
        if needs_selection {
            let puuid: Option<String> =
                sqlx::query_scalar("SELECT puuid FROM user_game_accounts WHERE id=?")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            match crate::game_accounts::select_saved(
                &mut tx,
                user_id,
                id,
                puuid.as_deref(),
                name,
                tag,
            )
            .await
            {
                Err(StoreError::RiotIdTaken) => {
                    sqlx::query("UPDATE users SET account_status='roomConflict' WHERE id=?")
                        .bind(user_id)
                        .execute(&mut *tx)
                        .await?;
                }
                other => other?,
            }
        } else {
            sqlx::query("UPDATE users SET binding_error=NULL,pending_request=(SELECT request_id FROM user_game_accounts WHERE id=?)
                WHERE id=? AND puuid IS NULL AND lower(riot_id)=lower(?) AND lower(tag_line)=lower(?)")
                .bind(id).bind(user_id).bind(name).bind(tag).execute(&mut *tx).await?;
        }
        let user = sqlx::query_as("SELECT * FROM users WHERE id=?")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(user)
    }

    pub async fn room_for(&self, user_id: i64) -> Result<Option<Room>, StoreError> {
        let mut tx = self.0.begin().await?;
        let Some(room) = find_viewed_room(&mut tx, user_id).await? else {
            tx.commit().await?;
            return Ok(None);
        };
        let mut members: Vec<Member> = sqlx::query_as("SELECT u.id, u.nickname, u.avatar_updated_at, m.joined_at, u.puuid IS NOT NULL AS identity_verified, u.puuid,u.account_status,u.riot_id||'#'||u.tag_line AS riot_id,u.binding_error FROM members m JOIN users u ON u.id = m.user_id WHERE m.room_id = ? ORDER BY m.id")
            .bind(room.id).fetch_all(&mut *tx).await?;
        let spectators: Vec<Spectator> = sqlx::query_as(
            "SELECT u.id, u.nickname, u.avatar_updated_at FROM room_spectators s
             JOIN users u ON u.id=s.user_id WHERE s.room_id=? ORDER BY s.joined_at, s.user_id",
        )
        .bind(room.id)
        .fetch_all(&mut *tx)
        .await?;
        let spectating = spectators.iter().any(|spectator| spectator.id == user_id);
        let draft = DraftView::load(&mut tx, room.id, user_id).await?;
        let farewell_queued = sqlx::query_scalar("SELECT farewell_queued FROM rooms WHERE id=?")
            .bind(room.id)
            .fetch_one(&mut *tx)
            .await?;
        let latest_game = latest_room_game(&mut tx, &room.key).await?;
        let damage_leaders = room_damage_leaders(&mut tx, &room.key).await?;
        let gameflow = Gameflow::load(&mut tx, room.id).await?;
        let farewell_active = if let Some(game_id) = gameflow
            .as_ref()
            .filter(|flow| flow.phase.has_started())
            .and_then(|flow| flow.game_id.as_deref())
        {
            sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM room_farewell_games WHERE room_id=? AND game_id=?)",
            )
            .bind(room.id)
            .bind(game_id)
            .fetch_one(&mut *tx)
            .await?
        } else {
            false
        };
        if let Some((flow, party)) = gameflow
            .as_ref()
            .and_then(|flow| Some((flow, flow.party_puuids.as_ref()?)))
        {
            let source_is_present = members.iter().any(|member| {
                member.id == flow.source_id
                    && member
                        .puuid
                        .as_ref()
                        .is_some_and(|puuid| party.contains(puuid))
            });
            if source_is_present {
                for member in &mut members {
                    member.in_lol_party = member
                        .puuid
                        .as_ref()
                        .map(|puuid| member.account_status.is_none() && party.contains(puuid));
                }
            }
        }
        let duplicates: Vec<i64> = members
            .iter()
            .filter(|member| {
                members.iter().any(|other| {
                    member.id != other.id
                        && (member.puuid.is_some() && member.puuid == other.puuid
                            || member
                                .riot_id
                                .as_ref()
                                .zip(other.riot_id.as_ref())
                                .is_some_and(|(a, b)| a.to_lowercase() == b.to_lowercase()))
                })
            })
            .map(|member| member.id)
            .collect();
        for member in &mut members {
            member.identity_issue = match member.account_status.as_deref() {
                _ if duplicates.contains(&member.id) => Some("duplicate"),
                Some("roomConflict") => Some("duplicate"),
                Some("unknownCurrent" | "awaitingClient") => Some("clientMismatch"),
                _ if member.riot_id.is_none() => Some("missing"),
                _ if member.binding_error.as_deref() == Some("notFound") => Some("notFound"),
                _ if !member.identity_verified => Some("unconfirmed"),
                _ if member.in_lol_party == Some(false) => Some("notInParty"),
                _ => None,
            }
            .map(str::to_owned);
        }
        let champion_selection = gameflow
            .as_ref()
            // Keep the guide visible through the short transition from champion
            // select into the match. The collector carries the selected roster
            // in GameStart/InProgress as well, so users do not miss the prompt.
            .filter(|flow| {
                !spectating
                    && matches!(
                        flow.phase,
                        GamePhase::ChampSelect
                            | GamePhase::GameStart
                            | GamePhase::InProgress
                            | GamePhase::InGame
                            | GamePhase::Reconnect
                    )
            })
            .and_then(|flow| {
                let viewer = members.iter().find(|member| {
                    // The party roster can lag behind champion select. The collector's
                    // champion map is direct evidence for this account, so do not hide
                    // the selection guide just because party membership is not synced yet.
                    member.id == user_id
                        && member.identity_verified
                        && member.account_status.is_none()
                })?;
                Some(ChampionSelection {
                    champion_id: *flow.champions.get(viewer.puuid.as_ref()?)?,
                    attempt_id: flow.champ_select_id.clone(),
                })
            });
        if gameflow
            .as_ref()
            .is_some_and(|flow| matches!(flow.phase, GamePhase::InProgress | GamePhase::InGame))
        {
            for member in &mut members {
                member.in_match = member.identity_verified
                    && member.account_status.is_none()
                    && draft
                        .as_ref()
                        .is_some_and(|draft| draft.has_active_player(member.id));
            }
        }
        tx.commit().await?;
        Ok(Some(Room {
            code: room.code,
            owner_id: room.owner_id,
            capacity: CAPACITY,
            members,
            spectators,
            spectating,
            draft,
            latest_game,
            damage_leaders,
            gameflow,
            champion_selection,
            can_kick_members: room.owner_id == user_id,
            farewell_queued,
            farewell_active,
        }))
    }

    pub(crate) async fn room_write(&self) -> Result<sqlx::Transaction<'_, Sqlite>, sqlx::Error> {
        // Acquire the write lock before reading membership or capacity.
        self.0.begin_with("BEGIN IMMEDIATE").await
    }

    pub async fn create_room(&self, user_id: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        if find_viewed_room(&mut tx, user_id).await?.is_none() {
            let room_id = loop {
                let code: String = (0..6)
                    .map(|_| ROOM_CODE_CHARS[rand::random_range(0..ROOM_CODE_CHARS.len())] as char)
                    .collect();
                let room_id = sqlx::query_scalar("INSERT INTO rooms (code, owner_id, room_key) VALUES (?, ?, lower(hex(randomblob(16)))) ON CONFLICT(code) DO NOTHING RETURNING id")
                    .bind(code).bind(user_id).fetch_optional(&mut *tx).await?;
                if let Some(room_id) = room_id {
                    break room_id;
                }
            };
            add_member(&mut tx, user_id, room_id).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn join_room(&self, user_id: i64, code: &str) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        if let Some(room) = find_viewed_room(&mut tx, user_id).await? {
            if room.code != code {
                return Err(StoreError::AlreadyInRoom);
            }
            tx.commit().await?;
            return Ok(());
        }

        let room_id = sqlx::query_scalar("SELECT id FROM rooms WHERE code = ?")
            .bind(code)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM members WHERE room_id = ?")
            .bind(room_id)
            .fetch_one(&mut *tx)
            .await?;
        if count < CAPACITY {
            add_member(&mut tx, user_id, room_id).await?;
        } else {
            sqlx::query("INSERT INTO room_spectators (user_id,room_id,joined_at) VALUES (?,?,?)")
                .bind(user_id)
                .bind(room_id)
                .bind(now())
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn take_room_seat(&self, user_id: i64, code: &str) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_viewed_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        if room.code != code {
            return Err(StoreError::RoomMissing);
        }
        // Retry safely if the first request took the seat but its response was lost.
        if find_room(&mut tx, user_id).await?.is_some() {
            return Ok(());
        }
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM members WHERE room_id=?")
            .bind(room.id)
            .fetch_one(&mut *tx)
            .await?;
        if count >= CAPACITY {
            return Err(StoreError::RoomFull);
        }
        let removed = sqlx::query("DELETE FROM room_spectators WHERE user_id=? AND room_id=?")
            .bind(user_id)
            .bind(room.id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if removed != 1 {
            return Err(StoreError::NotSpectating);
        }
        let promoted_at = now();
        sqlx::query("INSERT INTO members (user_id,room_id,joined_at,promoted_at) VALUES (?,?,?,?)")
            .bind(user_id)
            .bind(room.id)
            .bind(promoted_at)
            .bind(promoted_at)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn move_to_spectators(&self, user_id: i64, code: &str) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_viewed_room(&mut tx, user_id)
            .await?
            .filter(|room| room.code == code)
            .ok_or(StoreError::RoomMissing)?;
        if room.owner_id == user_id {
            return Err(StoreError::OwnerCannotSpectate);
        }
        let removed = sqlx::query("DELETE FROM members WHERE user_id=? AND room_id=?")
            .bind(user_id)
            .bind(room.id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if removed == 1 {
            sqlx::query("INSERT INTO room_spectators (user_id,room_id,joined_at) VALUES (?,?,?)")
                .bind(user_id)
                .bind(room.id)
                .bind(now())
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn transfer_owner(
        &self,
        actor_id: i64,
        room_code: &str,
        target_id: i64,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_owned_room(&mut tx, actor_id, room_code).await?;
        if target_id == actor_id {
            return Err(StoreError::InvalidTransferTarget);
        }
        let updated = sqlx::query(
            "UPDATE rooms SET owner_id=?1 WHERE id=?2
             AND EXISTS (SELECT 1 FROM members WHERE room_id=?2 AND user_id=?1)",
        )
        .bind(target_id)
        .bind(room.id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if updated != 1 {
            return Err(StoreError::InvalidTransferTarget);
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn kick_member(
        &self,
        actor_id: i64,
        room_code: &str,
        target_id: i64,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_owned_room(&mut tx, actor_id, room_code).await?;
        if target_id == actor_id {
            return Err(StoreError::InvalidKickTarget);
        }
        let removed = sqlx::query("DELETE FROM members WHERE room_id=? AND user_id=?")
            .bind(room.id)
            .bind(target_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if removed == 0 {
            let spectators_removed =
                sqlx::query("DELETE FROM room_spectators WHERE room_id=? AND user_id=?")
                    .bind(room.id)
                    .bind(target_id)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
            if spectators_removed == 0 {
                return Err(StoreError::InvalidKickTarget);
            }
        }
        // Keep selected hands and saved game snapshots: removing someone from
        // the lobby must not erase their participation in a game already played.
        tx.commit().await?;
        Ok(())
    }

    pub async fn leave_room(&self, user_id: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        sqlx::query("DELETE FROM room_spectators WHERE user_id=?")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        if let Some(room) = find_room(&mut tx, user_id).await? {
            sqlx::query("DELETE FROM members WHERE user_id = ?")
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
            if room.owner_id == user_id {
                let next: Option<i64> = sqlx::query_scalar(
                    "SELECT user_id FROM members WHERE room_id = ? ORDER BY id LIMIT 1",
                )
                .bind(room.id)
                .fetch_optional(&mut *tx)
                .await?;
                if let Some(next) = next {
                    sqlx::query("UPDATE rooms SET owner_id = ? WHERE id = ?")
                        .bind(next)
                        .bind(room.id)
                        .execute(&mut *tx)
                        .await?;
                } else {
                    sqlx::query("DELETE FROM rooms WHERE id = ?")
                        .bind(room.id)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
        tx.commit().await?;
        Ok(())
    }
}
