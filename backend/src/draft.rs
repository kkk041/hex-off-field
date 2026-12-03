use std::{sync::LazyLock, time::Duration};

use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteConnection};

use crate::store::{Store, StoreError, find_room, now};

const ROUND_MS: i64 = 60_000;
const SLOTS: usize = 3;

#[derive(Deserialize, Serialize)]
struct Card {
    id: String,
    category: String,
    name: String,
    effect: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

static CARDS: LazyLock<Vec<Card>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("hex_cards.json").trim_start_matches('\u{feff}'))
        .expect("valid bundled hex card catalog")
});

#[derive(Debug)]
pub enum DraftError {
    OwnerOnly,
    NotDealt,
    Active,
    Stale,
    Closed,
    Refreshed,
    InvalidSlot,
}

impl From<DraftError> for StoreError {
    fn from(error: DraftError) -> Self {
        Self::Draft(error)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartDraft {
    room_code: String,
    previous_round_id: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardAction {
    round_id: i64,
    slot: usize,
    card_id: String,
}

#[derive(FromRow)]
struct Round {
    id: i64,
    deadline_at: i64,
    participants: i64,
    locked: i64,
}

#[derive(FromRow)]
struct Hand {
    cards: String,
    refreshed: i64,
    selected_slot: Option<i64>,
    automatic: bool,
}

#[derive(Serialize)]
struct OptionView {
    card: &'static Card,
    refreshed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftView {
    id: i64,
    deadline_at: i64,
    server_now: i64,
    participants: i64,
    locked: i64,
    options: Vec<OptionView>,
    selected_slot: Option<i64>,
    automatic: bool,
}

impl Hand {
    fn ids(&self) -> Result<[String; 2 * SLOTS], sqlx::Error> {
        serde_json::from_str(&self.cards).map_err(|err| sqlx::Error::Decode(Box::new(err)))
    }

    fn refreshed(&self, slot: usize) -> bool {
        self.refreshed & (1 << slot) != 0
    }

    fn index(&self, slot: usize) -> usize {
        slot + if self.refreshed(slot) { SLOTS } else { 0 }
    }
}

async fn latest_round(
    connection: &mut SqliteConnection,
    room_id: i64,
) -> Result<Option<Round>, sqlx::Error> {
    sqlx::query_as(
        "SELECT r.id, r.deadline_at,
            (SELECT COUNT(*) FROM hex_hands WHERE round_id = r.id) AS participants,
            (SELECT COUNT(*) FROM hex_hands WHERE round_id = r.id AND selected_slot IS NOT NULL) AS locked
         FROM hex_rounds r WHERE r.room_id = ? ORDER BY r.id DESC LIMIT 1"
    ).bind(room_id).fetch_optional(connection).await
}

async fn load_hand(
    connection: &mut SqliteConnection,
    round_id: i64,
    user_id: i64,
) -> Result<Option<Hand>, sqlx::Error> {
    sqlx::query_as(
        "SELECT cards, refreshed, selected_slot, automatic FROM hex_hands WHERE round_id = ? AND user_id = ?"
    ).bind(round_id).bind(user_id).fetch_optional(connection).await
}

impl DraftView {
    pub async fn load(
        connection: &mut SqliteConnection,
        room_id: i64,
        user_id: i64,
    ) -> Result<Option<Self>, sqlx::Error> {
        let Some(round) = latest_round(connection, room_id).await? else {
            return Ok(None);
        };
        let hand = load_hand(connection, round.id, user_id).await?;
        let mut options = Vec::new();
        if let Some(hand) = &hand {
            let ids = hand.ids()?;
            for slot in 0..SLOTS {
                let card = CARDS
                    .iter()
                    .find(|card| card.id == ids[hand.index(slot)])
                    .ok_or_else(|| {
                        sqlx::Error::Protocol("Unknown hex card in saved hand".into())
                    })?;
                options.push(OptionView {
                    card,
                    refreshed: hand.refreshed(slot),
                });
            }
        }
        Ok(Some(Self {
            id: round.id,
            deadline_at: round.deadline_at,
            server_now: now(),
            participants: round.participants,
            locked: round.locked,
            options,
            selected_slot: hand.as_ref().and_then(|hand| hand.selected_slot),
            automatic: hand.is_some_and(|hand| hand.automatic),
        }))
    }
}

impl Store {
    pub async fn start_draft(&self, user_id: i64, request: StartDraft) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        if request.room_code != room.code {
            return Err(DraftError::Stale.into());
        }
        if room.owner_id != user_id {
            return Err(DraftError::OwnerOnly.into());
        }
        let current = latest_round(&mut tx, room.id).await?;
        if current.as_ref().map(|round| round.id) != request.previous_round_id {
            return Err(DraftError::Stale.into());
        }
        if let Some(round) = current {
            if round.locked != round.participants {
                return Err(DraftError::Active.into());
            }
        }

        let members: Vec<i64> = sqlx::query_scalar("SELECT user_id FROM members WHERE room_id = ?")
            .bind(room.id)
            .fetch_all(&mut *tx)
            .await?;
        let round_id: i64 = sqlx::query_scalar(
            "INSERT INTO hex_rounds (room_id, deadline_at) VALUES (?, ?) RETURNING id",
        )
        .bind(room.id)
        .bind(now() + ROUND_MS)
        .fetch_one(&mut *tx)
        .await?;
        for member in members {
            // The last three cards are reserved replacements, one for each visible slot.
            let mut card_pool: Vec<_> = CARDS.iter().map(|card| card.id.as_str()).collect();
            card_pool.shuffle(&mut rand::rng());
            let hand =
                serde_json::to_string(&card_pool[..2 * SLOTS]).expect("serializable card IDs");
            sqlx::query("INSERT INTO hex_hands (round_id, user_id, cards) VALUES (?, ?, ?)")
                .bind(round_id)
                .bind(member)
                .bind(hand)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn update_draft(
        &self,
        user_id: i64,
        request: CardAction,
        pick: bool,
    ) -> Result<(), StoreError> {
        let CardAction {
            round_id,
            slot,
            card_id,
        } = request;
        if slot >= SLOTS {
            return Err(DraftError::InvalidSlot.into());
        }
        let mut tx = self.room_write().await?;
        let room = find_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        let round = latest_round(&mut tx, room.id)
            .await?
            .ok_or(DraftError::Stale)?;
        if round.id != round_id {
            return Err(DraftError::Stale.into());
        }
        let hand = load_hand(&mut tx, round_id, user_id)
            .await?
            .ok_or(DraftError::NotDealt)?;
        if hand.selected_slot.is_some() || now() >= round.deadline_at {
            return Err(DraftError::Closed.into());
        }
        if hand.ids()?[hand.index(slot)] != card_id {
            return Err(DraftError::Stale.into());
        }
        let (query, value) = if pick {
            (
                "UPDATE hex_hands SET selected_slot = ? WHERE round_id = ? AND user_id = ?",
                slot as i64,
            )
        } else {
            if hand.refreshed(slot) {
                return Err(DraftError::Refreshed.into());
            }
            (
                "UPDATE hex_hands SET refreshed = refreshed | ? WHERE round_id = ? AND user_id = ?",
                1 << slot,
            )
        };
        sqlx::query(query)
            .bind(value)
            .bind(round_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

pub async fn settle_on_deadline(store: Store) {
    let mut ticker = tokio::time::interval(Duration::from_millis(500));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        ticker.tick().await;
        if let Err(error) = settle_expired(&store).await {
            eprintln!("海克斯补选失败: {error}");
        }
    }
}

pub(crate) async fn settle_expired(store: &Store) -> Result<(), sqlx::Error> {
    let deadline = now();
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM hex_hands h JOIN hex_rounds r ON r.id = h.round_id
         WHERE h.selected_slot IS NULL AND r.deadline_at <= ?)",
    )
    .bind(deadline)
    .fetch_one(&store.0)
    .await?;
    if pending {
        // Select a visible slot. Each slot resolves to its latest card via the refresh mask.
        sqlx::query(
            "UPDATE hex_hands SET selected_slot = (random() & 9223372036854775807) % 3, automatic = 1
             WHERE selected_slot IS NULL AND round_id IN (SELECT id FROM hex_rounds WHERE deadline_at <= ?)"
        ).bind(deadline).execute(&store.0).await?;
    }
    Ok(())
}
