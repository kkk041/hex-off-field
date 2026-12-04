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
    draft::{DraftError, DraftView},
    history::GameKey,
};

pub(crate) const CAPACITY: i64 = 5;
pub const ROOM_CODE_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Debug)]
pub enum StoreError {
    UsernameTaken,
    RiotIdTaken,
    SessionExpired,
    AlreadyInRoom,
    RoomMissing,
    RoomFull,
    CollectorUnauthorized,
    CollectorForbidden,
    IdentityChanged,
    InvalidMatch,
    SimulationForbidden,
    InvalidSimulationRoster,
    Draft(DraftError),
    Database(sqlx::Error),
}

impl From<sqlx::Error> for StoreError {
    fn from(error: sqlx::Error) -> Self {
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
    pub nickname: String,
    pub riot_id: Option<String>,
    pub tag_line: Option<String>,
    pending_name: Option<String>,
    pending_tag: Option<String>,
    binding_error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicUser {
    pub id: i64,
    pub nickname: String,
    pub riot_id: Option<String>,
    pub pending_riot_id: Option<String>,
    pub binding_error: Option<String>,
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
            nickname: self.nickname.clone(),
            riot_id,
            pending_riot_id: self
                .pending_name
                .as_deref()
                .zip(self.pending_tag.as_deref())
                .map(|(name, tag)| format!("{name}#{tag}")),
            binding_error: self.binding_error.clone(),
        }
    }
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct Member {
    id: i64,
    nickname: String,
    joined_at: i64,
    identity_verified: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    code: String,
    owner_id: i64,
    capacity: i64,
    members: Vec<Member>,
    draft: Option<DraftView>,
    latest_game: Option<GameKey>,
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

async fn add_member(
    connection: &mut SqliteConnection,
    user_id: i64,
    room_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO members (user_id, room_id, joined_at) VALUES (?, ?, ?)")
        .bind(user_id)
        .bind(room_id)
        .bind(now())
        .execute(connection)
        .await?;
    Ok(())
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
        Ok(Self(pool))
    }

    pub async fn register(
        &self,
        username: &str,
        nickname: &str,
        hash: &str,
    ) -> Result<User, StoreError> {
        sqlx::query_as("INSERT INTO users (username, nickname, password_hash) VALUES (?, ?, ?) ON CONFLICT(username) DO NOTHING RETURNING *")
            .bind(username).bind(nickname).bind(hash).fetch_optional(&self.0).await?
            .ok_or(StoreError::UsernameTaken)
    }

    pub async fn password_hash(&self, username: &str) -> Result<Option<(i64, String)>, StoreError> {
        Ok(
            sqlx::query_as("SELECT id, password_hash FROM users WHERE username = ?")
                .bind(username)
                .fetch_optional(&self.0)
                .await?,
        )
    }

    pub async fn add_session(
        &self,
        token_hash: &str,
        user_id: i64,
        expires_at: i64,
    ) -> Result<(), StoreError> {
        let mut tx = self.0.begin().await?;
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
        Ok(sqlx::query_as("SELECT u.* FROM users u JOIN sessions s ON s.user_id = u.id WHERE s.token_hash = ? AND s.expires_at > ?")
            .bind(token_hash).bind(now()).fetch_optional(&self.0).await?)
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
        sqlx::query_as("UPDATE users SET pending_name = ?, pending_tag = ?, pending_request = lower(hex(randomblob(16))), binding_error = NULL WHERE id = (SELECT user_id FROM sessions WHERE token_hash = ? AND expires_at > ?) RETURNING *")
            .bind(name).bind(tag).bind(token_hash).bind(now()).fetch_optional(&self.0).await?
            .ok_or(StoreError::SessionExpired)
    }

    pub async fn room_for(&self, user_id: i64) -> Result<Option<Room>, StoreError> {
        let mut tx = self.0.begin().await?;
        let Some(room) = find_room(&mut tx, user_id).await? else {
            tx.commit().await?;
            return Ok(None);
        };
        let members = sqlx::query_as("SELECT u.id, u.nickname, m.joined_at, u.puuid IS NOT NULL AS identity_verified FROM members m JOIN users u ON u.id = m.user_id WHERE m.room_id = ? ORDER BY m.id")
            .bind(room.id).fetch_all(&mut *tx).await?;
        let draft = DraftView::load(&mut tx, room.id, user_id).await?;
        let latest_game = crate::matches::latest_room_game(&mut tx, &room.key).await?;
        tx.commit().await?;
        Ok(Some(Room {
            code: room.code,
            owner_id: room.owner_id,
            capacity: CAPACITY,
            members,
            draft,
            latest_game,
        }))
    }

    pub(crate) async fn room_write(&self) -> Result<sqlx::Transaction<'_, Sqlite>, sqlx::Error> {
        // Acquire the write lock before reading membership or capacity.
        self.0.begin_with("BEGIN IMMEDIATE").await
    }

    pub async fn create_room(&self, user_id: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        if find_room(&mut tx, user_id).await?.is_none() {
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
        if let Some(room) = find_room(&mut tx, user_id).await? {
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
        if count >= CAPACITY {
            return Err(StoreError::RoomFull);
        }
        add_member(&mut tx, user_id, room_id).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn leave_room(&self, user_id: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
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
