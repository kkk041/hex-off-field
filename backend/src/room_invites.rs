use serde::Serialize;
use sqlx::{FromRow, SqliteConnection};
use crate::store::{Store, StoreError, CAPACITY, add_member, find_room, find_viewed_room, now};

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct RoomInvitation {
    pub id: i64,
    pub room_code: String,
    pub sender_name: String,
    pub expires_at: i64,
    pub member_count: i64,
}

async fn are_friends(connection: &mut SqliteConnection, sender: i64, recipient: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM friendships f JOIN users u ON u.id=?2 WHERE f.user_low=min(?1,?2) AND f.user_high=max(?1,?2) AND f.accepted_at IS NOT NULL AND u.disabled=0)")
        .bind(sender).bind(recipient).fetch_one(connection).await
}

impl Store {
    pub async fn room_invitations(&self, user_id: i64) -> Result<Vec<RoomInvitation>, StoreError> {
        Ok(sqlx::query_as("SELECT i.id,r.code AS room_code,u.nickname AS sender_name,i.expires_at,
                (SELECT COUNT(*) FROM members WHERE room_id=r.id) AS member_count
            FROM room_invitations i JOIN rooms r ON r.id=i.room_id JOIN users u ON u.id=i.sender_id
            JOIN members m ON m.user_id=i.sender_id AND m.room_id=i.room_id
            JOIN friendships f ON f.user_low=min(i.sender_id,i.recipient_id) AND f.user_high=max(i.sender_id,i.recipient_id)
            WHERE i.recipient_id=? AND i.status='pending' AND i.expires_at>? AND f.accepted_at IS NOT NULL AND u.disabled=0
            ORDER BY i.created_at DESC,i.id DESC LIMIT 20")
            .bind(user_id).bind(now()).fetch_all(&self.0).await?)
    }

    pub async fn invite_to_room(&self, sender: i64, friend_id: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_room(&mut tx, sender).await?.ok_or(StoreError::RoomMissing)?;
        let recipient: i64 = sqlx::query_scalar("SELECT id FROM users WHERE friend_id=? AND disabled=0")
            .bind(friend_id).fetch_optional(&mut *tx).await?.ok_or(StoreError::FriendNotFound)?;
        if !are_friends(&mut tx, sender, recipient).await? { return Err(StoreError::RoomInviteForbidden); }
        if find_viewed_room(&mut tx, recipient).await?.is_some_and(|viewed| viewed.id == room.id) {
            return Err(StoreError::RoomInviteAlreadyJoined);
        }
        let timestamp = now();
        sqlx::query("UPDATE room_invitations SET status='expired' WHERE room_id=? AND sender_id=? AND recipient_id=? AND status='pending' AND expires_at<=?")
            .bind(room.id).bind(sender).bind(recipient).bind(timestamp).execute(&mut *tx).await?;
        // Retries reuse the pending invitation without extending its lifetime.
        sqlx::query("INSERT INTO room_invitations(room_id,sender_id,recipient_id,created_at,expires_at) VALUES (?,?,?,?,?) ON CONFLICT DO NOTHING")
            .bind(room.id).bind(sender).bind(recipient).bind(timestamp).bind(timestamp + 300_000).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn respond_room_invitation(&self, user_id: i64, invitation_id: i64, accept: bool) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let (room_id, sender, expires, status): (i64,i64,i64,String) = sqlx::query_as(
            "SELECT room_id,sender_id,expires_at,status FROM room_invitations WHERE id=? AND recipient_id=?")
            .bind(invitation_id).bind(user_id).fetch_optional(&mut *tx).await?.ok_or(StoreError::RoomInviteExpired)?;
        let current = find_viewed_room(&mut tx, user_id).await?;
        if (status == "accepted" && accept && current.as_ref().is_some_and(|room| room.id == room_id)) || (status == "declined" && !accept) {
            return Ok(());
        }
        if status != "pending" || expires <= now() { return Err(StoreError::RoomInviteExpired); }
        if accept {
            if !find_room(&mut tx, sender).await?.is_some_and(|room| room.id == room_id)
                || !are_friends(&mut tx, sender, user_id).await? {
                return Err(StoreError::RoomInviteExpired);
            }
            if let Some(room) = current {
                if room.id != room_id { return Err(StoreError::AlreadyInRoom); }
            } else {
                let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM members WHERE room_id=?")
                    .bind(room_id).fetch_one(&mut *tx).await?;
                if count < CAPACITY {
                    add_member(&mut tx, user_id, room_id).await?;
                } else {
                    sqlx::query("INSERT INTO room_spectators(user_id,room_id,joined_at) VALUES (?,?,?)")
                        .bind(user_id).bind(room_id).bind(now()).execute(&mut *tx).await?;
                }
            }
        }
        sqlx::query("UPDATE room_invitations SET status=? WHERE id=?")
            .bind(if accept { "accepted" } else { "declined" }).bind(invitation_id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}
