use serde::Serialize;
use sqlx::FromRow;
use crate::store::{Store, StoreError};

#[derive(FromRow, Serialize)]
pub struct FriendGroup {
    pub id: i64,
    pub name: String,
}

impl Store {
    pub async fn set_friend_status(&self, user_id: i64, status: &str, message: &str) -> Result<(), StoreError> {
        if !["online", "away", "busy"].contains(&status) || !valid_text(message, 60, true) {
            return Err(StoreError::InvalidFriendSettings);
        }
        sqlx::query("UPDATE users SET friend_status=?,friend_message=? WHERE id=?")
            .bind(status).bind(message.trim()).bind(user_id).execute(&self.0).await?;
        Ok(())
    }

    pub async fn save_friend_group(&self, owner: i64, id: Option<i64>, name: Option<&str>) -> Result<(), StoreError> {
        if name.is_some_and(|value| !valid_text(value, 20, false)) || (id.is_none() && name.is_none()) {
            return Err(StoreError::InvalidFriendSettings);
        }
        let mut tx = self.room_write().await?;
        if let Some(id) = id {
            let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM friend_groups WHERE id=? AND owner_id=?)")
                .bind(id).bind(owner).fetch_one(&mut *tx).await?;
            if !exists { return Err(StoreError::InvalidFriendSettings); }
            if let Some(name) = name {
                let taken: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM friend_groups WHERE owner_id=? AND name=? AND id<>?)")
                    .bind(owner).bind(name.trim()).bind(id).fetch_one(&mut *tx).await?;
                if taken { return Err(StoreError::InvalidFriendSettings); }
                sqlx::query("UPDATE friend_groups SET name=? WHERE id=? AND owner_id=?")
                    .bind(name.trim()).bind(id).bind(owner).execute(&mut *tx).await?;
            } else {
                sqlx::query("DELETE FROM friend_groups WHERE id=? AND owner_id=?")
                    .bind(id).bind(owner).execute(&mut *tx).await?;
            }
        } else if let Some(name) = name {
            let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM friend_groups WHERE owner_id=?")
                .bind(owner).fetch_one(&mut *tx).await?;
            if count >= 20 { return Err(StoreError::InvalidFriendSettings); }
            sqlx::query("INSERT INTO friend_groups(owner_id,name) VALUES (?,?) ON CONFLICT DO NOTHING")
                .bind(owner).bind(name.trim()).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn save_friend_preference(&self, owner: i64, friend_id: i64, note: &str, group_id: Option<i64>) -> Result<(), StoreError> {
        if !valid_text(note, 40, true) { return Err(StoreError::InvalidFriendSettings); }
        let mut tx = self.room_write().await?;
        let target: Option<i64> = sqlx::query_scalar("SELECT u.id FROM users u JOIN friendships f ON f.user_low=min(?1,u.id) AND f.user_high=max(?1,u.id) WHERE u.friend_id=?2 AND f.accepted_at IS NOT NULL AND u.disabled=0")
            .bind(owner).bind(friend_id).fetch_optional(&mut *tx).await?;
        let target = target.ok_or(StoreError::FriendNotFound)?;
        if let Some(group_id) = group_id {
            let valid: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM friend_groups WHERE owner_id=? AND id=?)")
                .bind(owner).bind(group_id).fetch_one(&mut *tx).await?;
            if !valid { return Err(StoreError::InvalidFriendSettings); }
        }
        sqlx::query("INSERT INTO friend_preferences(owner_id,friend_id,note,group_id) VALUES (?,?,?,?) ON CONFLICT(owner_id,friend_id) DO UPDATE SET note=excluded.note,group_id=excluded.group_id")
            .bind(owner).bind(target).bind(note.trim()).bind(group_id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

fn valid_text(value: &str, limit: usize, empty: bool) -> bool {
    (empty || !value.trim().is_empty()) && value.chars().count() <= limit && !value.chars().any(char::is_control)
}
