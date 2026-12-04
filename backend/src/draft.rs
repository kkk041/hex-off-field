use std::{sync::LazyLock, time::Duration};

use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteConnection};

use crate::store::{Store, StoreError, find_room, now};

const ROUND_MS: i64 = 60_000;
const SLOTS: usize = 3;

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Card {
    pub id: String,
    category: String,
    pub name: String,
    effect: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

pub(crate) static CARDS: LazyLock<Vec<Card>> = LazyLock::new(|| {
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
    InvalidTarget,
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
    target_user_id: Option<i64>,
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

#[derive(FromRow)]
pub(crate) struct LockedHand {
    pub user_id: i64,
    pub card_id: String,
    pub automatic: bool,
    pub target_user_id: Option<i64>,
    pub puuid_at_deal: Option<String>,
}

const SELECT_LOCKED: &str = "SELECT h.user_id, json_extract(h.cards, '$[' || (
    h.selected_slot + CASE WHEN h.refreshed & (1 << h.selected_slot) != 0 THEN 3 ELSE 0 END
    ) || ']') AS card_id, h.automatic, h.target_user_id, h.puuid_at_deal
    FROM hex_hands h";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelectionView {
    user_id: i64,
    card: &'static Card,
    automatic: bool,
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
    selections: Vec<SelectionView>,
    dealt_user_ids: Vec<i64>,
    selected_slot: Option<i64>,
    automatic: bool,
}

pub(crate) fn catalog_card(id: &str) -> Result<&'static Card, sqlx::Error> {
    CARDS
        .iter()
        .find(|card| card.id == id)
        .ok_or_else(|| sqlx::Error::Protocol("Unknown hex card in saved hand".into()))
}

pub(crate) async fn match_round(
    connection: &mut SqliteConnection,
    room_id: i64,
    started_at: i64,
) -> Result<Option<(i64, Vec<LockedHand>)>, sqlx::Error> {
    let round_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM hex_rounds WHERE room_id = ? AND deadline_at - 60000 <= ? ORDER BY id DESC LIMIT 1"
    ).bind(room_id).bind(started_at).fetch_optional(&mut *connection).await?;
    let Some(round_id) = round_id else {
        return Ok(None);
    };
    let unavailable: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM room_match WHERE hex_round_id = ?)
         OR EXISTS(SELECT 1 FROM hex_hands WHERE round_id = ? AND (locked_at IS NULL OR locked_at > ?))"
    ).bind(round_id).bind(round_id).bind(started_at).fetch_one(&mut *connection).await?;
    if unavailable {
        return Ok(None);
    }
    Ok(Some((round_id, locked_hands(connection, round_id).await?)))
}

async fn locked_hands(
    connection: &mut SqliteConnection,
    round_id: i64,
) -> Result<Vec<LockedHand>, sqlx::Error> {
    sqlx::query_as(&format!(
        "{SELECT_LOCKED} WHERE h.round_id = ? AND h.selected_slot IS NOT NULL ORDER BY h.user_id"
    ))
    .bind(round_id)
    .fetch_all(connection)
    .await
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

pub(crate) async fn simulation_hands(
    connection: &mut SqliteConnection,
    room_id: i64,
    round_id: i64,
) -> Result<Vec<LockedHand>, StoreError> {
    let round = latest_round(connection, room_id)
        .await?
        .ok_or(DraftError::Stale)?;
    if round.id != round_id {
        return Err(DraftError::Stale.into());
    }
    if round.locked != round.participants {
        return Err(DraftError::Active.into());
    }
    Ok(locked_hands(connection, round_id).await?)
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
                let card = catalog_card(&ids[hand.index(slot)])?;
                options.push(OptionView {
                    card,
                    refreshed: hand.refreshed(slot),
                });
            }
        }
        let locked_hands: Vec<LockedHand> = sqlx::query_as(&format!(
            "{SELECT_LOCKED} JOIN members m ON h.user_id = m.user_id
             WHERE h.round_id = ? AND m.room_id = ? AND h.selected_slot IS NOT NULL ORDER BY m.id"
        ))
        .bind(round.id)
        .bind(room_id)
        .fetch_all(&mut *connection)
        .await?;
        let dealt_user_ids = sqlx::query_scalar("SELECT user_id FROM hex_hands WHERE round_id = ?")
            .bind(round.id)
            .fetch_all(connection)
            .await?;
        let selections = locked_hands
            .into_iter()
            .map(|hand| {
                Ok(SelectionView {
                    user_id: hand.user_id,
                    card: catalog_card(&hand.card_id)?,
                    automatic: hand.automatic,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?;
        Ok(Some(Self {
            id: round.id,
            deadline_at: round.deadline_at,
            server_now: now(),
            participants: round.participants,
            locked: round.locked,
            options,
            selections,
            dealt_user_ids,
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
            sqlx::query(
                "INSERT INTO hex_hands (round_id, user_id, cards, puuid_at_deal)
                VALUES (?, ?, ?, (SELECT puuid FROM users WHERE id = ?))",
            )
            .bind(round_id)
            .bind(member)
            .bind(hand)
            .bind(member)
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
            target_user_id,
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
        let locked_at = now();
        if hand.selected_slot.is_some() || locked_at >= round.deadline_at {
            return Err(DraftError::Closed.into());
        }
        if hand.ids()?[hand.index(slot)] != card_id {
            return Err(DraftError::Stale.into());
        }
        if pick {
            if let Some(target) = target_user_id {
                let valid: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM hex_hands h JOIN members m ON m.user_id = h.user_id
                     WHERE h.round_id = ? AND h.user_id = ? AND m.room_id = ?)"
                ).bind(round_id).bind(target).bind(room.id).fetch_one(&mut *tx).await?;
                if user_id == target || !valid || !matches!(card_id.as_str(), "fun_002" | "fun_003")
                {
                    return Err(DraftError::InvalidTarget.into());
                }
            }
            sqlx::query(
                "UPDATE hex_hands SET selected_slot = ?, locked_at = ?, target_user_id = ?,
                puuid_at_deal = COALESCE(puuid_at_deal, (SELECT puuid FROM users WHERE id = ?))
                WHERE round_id = ? AND user_id = ?",
            )
            .bind(slot as i64)
            .bind(locked_at)
            .bind(target_user_id)
            .bind(user_id)
            .bind(round_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        } else {
            if hand.refreshed(slot) {
                return Err(DraftError::Refreshed.into());
            }
            sqlx::query(
                "UPDATE hex_hands SET refreshed = refreshed | ? WHERE round_id = ? AND user_id = ?",
            )
            .bind(1_i64 << slot)
            .bind(round_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        }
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
            "UPDATE hex_hands SET selected_slot = (random() & 9223372036854775807) % 3, automatic = 1,
             locked_at = (SELECT deadline_at FROM hex_rounds WHERE id = round_id)
             WHERE selected_slot IS NULL AND round_id IN (SELECT id FROM hex_rounds WHERE deadline_at <= ?)"
        ).bind(deadline).execute(&store.0).await?;
    }
    Ok(())
}
