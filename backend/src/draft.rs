use std::{sync::LazyLock, time::Duration};

use rand::seq::{IndexedRandom, SliceRandom};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteConnection};

use crate::{
    city::{self, City},
    collector::{GamePhase, Gameflow},
    store::{Store, StoreError, find_room, now},
};

const ROUND_MS: i64 = 60_000;
const BINDING_RESPONSE_MS: i64 = 30_000;
const BINDING_PICK_MS: i64 = 30_000;
const TARGET_PICK_RETRY_MS: i64 = 30_000;
const REFRESHABLE_SLOTS: usize = 3;
const FUN_SLOT: usize = REFRESHABLE_SLOTS;
const FUN_INDEX: usize = 2 * REFRESHABLE_SLOTS;

pub(crate) fn visible_slots(card_count: usize) -> std::ops::Range<usize> {
    0..(REFRESHABLE_SLOTS + usize::from(card_count > FUN_INDEX))
}

pub(crate) fn card_index(slot: usize, refreshed: i64) -> usize {
    if slot == FUN_SLOT {
        FUN_INDEX
    } else if refreshed & (1 << slot) != 0 {
        slot + REFRESHABLE_SLOTS
    } else {
        slot
    }
}
pub(crate) const REBEL_HUNT_ID: &str = "rebel_hunt";
pub(crate) static REBEL_HUNT: LazyLock<Card> = LazyLock::new(|| {
    let mut card = Card {
        id: REBEL_HUNT_ID.into(),
        category: "趣味".into(),
        name: "讨伐反贼".into(),
        effect: String::new(),
        detail: None,
        halve_on_high_death_share: false,
        rule: Some(crate::hex_rules::Rule::PostGame {
            variant: "rebelHunt".into(),
        }),
    };
    assert!(crate::hex_rules::normalize_card(&mut card));
    card
});

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Card {
    pub id: String,
    pub category: String,
    pub name: String,
    pub effect: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<crate::hex_rules::Rule>,
    #[serde(
        default,
        rename = "halveOnHighDeathShare",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub halve_on_high_death_share: bool,
}
impl Card {
    pub(crate) fn unique_key(&self) -> Option<&str> {
        self.rule.as_ref().and_then(|r| r.unique_key())
    }
    pub(crate) fn requires_target(&self) -> bool {
        self.rule.as_ref().is_some_and(|r| r.requires_target())
    }
}

pub(crate) static CARDS: LazyLock<Vec<Card>> = LazyLock::new(|| {
    let mut cards: Vec<Card> =
        serde_json::from_str(include_str!("hex_cards.json")).expect("valid catalog");
    for card in &mut cards {
        assert!(crate::hex_rules::normalize_card(card));
    }
    cards
});
#[derive(Deserialize)]
pub(crate) struct BundledRevision {
    pub family: String,
    pub card: Card,
    #[serde(default)]
    pub replaces: Option<String>,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
}
fn enabled_by_default() -> bool {
    true
}
pub(crate) static BALANCE_REVISIONS: LazyLock<Vec<BundledRevision>> = LazyLock::new(|| {
    let mut revisions: Vec<BundledRevision> =
        serde_json::from_str(include_str!("hex_cards_revisions.json"))
            .expect("valid balance revisions");
    for revision in &mut revisions {
        assert!(crate::hex_rules::normalize_card(&mut revision.card));
    }
    revisions
});
pub(crate) static LEGACY_CARDS: LazyLock<Vec<Card>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("hex_cards_legacy.json").trim_start_matches('\u{feff}'))
        .expect("valid legacy catalog")
});

pub(crate) fn catalog_status(family: &str, enabled: Option<bool>) -> &'static str {
    match enabled {
        Some(true) => "enabled",
        Some(false)
            if matches!(
                family,
                "v2_convert_08"
                    | "v2_tactic_20"
                    | "v2_team_01"
                    | "v2_team_03"
                    | "v2_team_06"
                    | "v2_team_07"
                    | "v2_team_08"
                    | "v2_team_09"
            ) || LEGACY_CARDS.iter().any(|card| card.id == family) =>
        {
            "retired"
        }
        Some(false) => "disabled",
        None if family == REBEL_HUNT_ID => "enabled",
        None => "retired",
    }
}

#[derive(Debug)]
pub enum DraftError {
    OwnerOnly,
    NotDealt,
    Active,
    Stale,
    Closed,
    Refreshed,
    FixedSlot,
    InvalidSlot,
    InvalidTarget,
    InvalidPrediction,
    CatalogSmall,
    UniqueTaken,
    GameStarted,
    TargetPickRetry,
    PartyUnavailable,
    InvitePending,
    InviteTooLate,
    InviteUnavailable,
    InviteRecipientOnly,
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
    #[serde(default)]
    pub(crate) simulation: bool,
    #[serde(default)]
    manual: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardAction {
    choice: Option<i64>,
    round_id: i64,
    slot: usize,
    card_id: String,
    target_user_id: Option<i64>,
    predicted_damage: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BindingResponse {
    round_id: i64,
    invite_id: i64,
    accept: bool,
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct BindingInvite {
    id: i64,
    sender_id: i64,
    target_id: i64,
    declined: bool,
    expired: bool,
    expires_at: i64,
    #[serde(skip)]
    slot: i64,
    #[serde(skip)]
    card_id: String,
}

#[derive(FromRow)]
struct Round {
    id: i64,
    little_k: bool,
    city_solo_user_id: Option<i64>,
    reduced_city_bonus: bool,
    isolated_city: bool,
    shared_city: Option<String>,
    chaos_cap_enabled: bool,
    rebel_user_id: Option<i64>,
    rebel_issuer_user_id: Option<i64>,
    simulation: bool,
    deadline_at: i64,
    original_deadline_at: Option<i64>,
    target_pick_retry_used: bool,
    party_confirmed: bool,
    party_started: bool,
    twin_bound_at: Option<i64>,
    city_music_at: Option<i64>,
    participants: i64,
    locked: i64,
    settled: bool,
}

#[derive(FromRow)]
struct Hand {
    cards: String,
    puuid_at_deal: Option<String>,
    refreshed: i64,
    selected_slot: Option<i64>,
    binding_card_id: Option<String>,
    automatic: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OptionView {
    card: Card,
    refreshed: bool,
    refreshable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_half_damage: Option<i64>,
}

#[derive(Clone, Deserialize, FromRow, Serialize)]
pub(crate) struct LockedHand {
    pub user_id: i64,
    pub card_id: String,
    pub automatic: bool,
    pub target_user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicted_damage: Option<i64>,
    #[serde(skip)]
    pub puuid_at_deal: Option<String>,
    #[sqlx(default)]
    pub card_json: Option<String>,
}

const SELECT_LOCKED: &str = "SELECT h.user_id, COALESCE(h.transferred_card_id, h.binding_card_id, json_extract(h.cards, '$[' || (
    CASE WHEN h.selected_slot = 3 THEN 6
         ELSE h.selected_slot + CASE WHEN h.refreshed & (1 << h.selected_slot) != 0 THEN 3 ELSE 0 END END
    ) || ']')) AS card_id, h.automatic, h.target_user_id, h.predicted_damage, h.puuid_at_deal
    FROM hex_hands h";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelectionView {
    user_id: i64,
    card: Card,
    automatic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    target_user_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    predicted_damage: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftView {
    adventure: serde_json::Value,
    id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    city: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    city_solo_user_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    city_solo_bonus_percent: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    city_damage_cap_percent: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rebel_user_id: Option<i64>,
    rebel_issuer_user_id: Option<i64>,
    simulation: bool,
    deadline_at: i64,
    server_now: i64,
    participants: i64,
    locked: i64,
    settled: bool,
    #[serde(skip)]
    party_started_with_confirmed_roster: bool,
    prepared: bool,
    options: Vec<OptionView>,
    selections: Vec<SelectionView>,
    dealt_user_ids: Vec<i64>,
    binding_invite: Option<BindingInvite>,
    #[serde(skip_serializing_if = "Option::is_none")]
    twin_bound_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    city_music_at: Option<i64>,
    selected_slot: Option<i64>,
    automatic: bool,
}

pub(crate) fn catalog_card(id: &str) -> Result<&'static Card, sqlx::Error> {
    CARDS
        .iter()
        .chain(BALANCE_REVISIONS.iter().map(|r| &r.card))
        .chain(LEGACY_CARDS.iter())
        .chain(std::iter::once(&*REBEL_HUNT))
        .find(|card| card.id == id)
        .ok_or_else(|| sqlx::Error::Protocol("Unknown hex card in saved hand".into()))
}

pub(crate) async fn saved_card(
    connection: &mut SqliteConnection,
    id: &str,
) -> Result<Card, sqlx::Error> {
    if let Some(body) = sqlx::query_scalar::<_, String>("SELECT body FROM hex_catalog WHERE id = ?")
        .bind(id)
        .fetch_optional(connection)
        .await?
    {
        return serde_json::from_str(&body).map_err(|e| sqlx::Error::Decode(Box::new(e)));
    }
    catalog_card(id).cloned()
}
impl LockedHand {
    pub(crate) fn needs_previous_damage(&self) -> Result<bool, sqlx::Error> {
        Ok(matches!(self.card_id.as_str(), "fun_004" | "fun_009")
            || self
                .card()?
                .rule
                .as_ref()
                .is_some_and(crate::hex_rules::Rule::uses_previous_half))
    }

    pub(crate) fn card(&self) -> Result<Card, sqlx::Error> {
        match &self.card_json {
            Some(body) => serde_json::from_str(body).map_err(|e| sqlx::Error::Decode(Box::new(e))),
            None => catalog_card(&self.card_id).cloned(),
        }
    }
}

async fn hydrate(
    connection: &mut SqliteConnection,
    hands: &mut [LockedHand],
) -> Result<(), sqlx::Error> {
    for hand in hands {
        hand.card_json = Some(
            serde_json::to_string(&saved_card(connection, &hand.card_id).await?)
                .expect("card JSON"),
        );
    }
    Ok(())
}

pub(crate) struct MatchedRound {
    pub id: i64,
    pub hands: Vec<LockedHand>,
    pub city: Option<City>,
}

pub(crate) async fn match_round(
    connection: &mut SqliteConnection,
    room_id: i64,
    started_at: i64,
) -> Result<Option<MatchedRound>, sqlx::Error> {
    let round: Option<(i64, i64, bool, Option<i64>, bool, bool, Option<String>, bool, bool)> = sqlx::query_as(
        "SELECT id, deadline_at, little_k, city_solo_user_id, reduced_city_bonus, isolated_city, COALESCE(finale_city, event_city, CASE WHEN burst_city=1 THEN 'quickRefine' ELSE shared_city END) AS shared_city, chaos_cap_enabled, cancelled FROM hex_rounds WHERE room_id = ? AND simulation=0 AND COALESCE(original_deadline_at, deadline_at) - 60000 - CASE WHEN event_city='onePiece' THEN 12000 ELSE 0 END <= ? ORDER BY id DESC LIMIT 1"
    ).bind(room_id).bind(started_at).fetch_optional(&mut *connection).await?;
    let Some((
        round_id,
        deadline_at,
        little_k,
        solo,
        reduced,
        isolated,
        shared,
        chaos_cap_enabled,
        false,
    )) = round
    else {
        return Ok(None);
    };
    // LCU's match timestamp can precede the end of the visible selection timer.
    // Honor that existing timer, including automatic picks at its deadline.
    // The round must still have been dealt before this match began.
    let lock_cutoff = started_at.max(deadline_at);
    let unavailable: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM room_match WHERE hex_round_id = ?)
         OR EXISTS(SELECT 1 FROM hex_hands WHERE round_id = ? AND (locked_at IS NULL OR locked_at > ?))"
    ).bind(round_id).bind(round_id).bind(lock_cutoff).fetch_one(&mut *connection).await?;
    if unavailable {
        return Ok(None);
    }
    let hands = locked_hands(connection, round_id).await?;
    let city = City::for_round(
        little_k,
        solo,
        hands.len() as i64,
        reduced,
        isolated,
        shared.as_deref(),
        chaos_cap_enabled,
    );
    Ok(Some(MatchedRound {
        id: round_id,
        hands,
        city,
    }))
}

pub(crate) async fn locked_hands(
    connection: &mut SqliteConnection,
    round_id: i64,
) -> Result<Vec<LockedHand>, sqlx::Error> {
    let mut hands = sqlx::query_as(&format!(
        "{SELECT_LOCKED} WHERE h.round_id = ? AND (h.selected_slot IS NOT NULL OR h.binding_card_id IS NOT NULL) ORDER BY h.user_id"
    ))
    .bind(round_id)
    .fetch_all(&mut *connection)
    .await?;
    hydrate(connection, &mut hands).await?;
    Ok(hands)
}

impl Hand {
    fn is_locked(&self) -> bool {
        self.selected_slot.is_some() || self.binding_card_id.is_some()
    }

    fn ids(&self) -> Result<Vec<String>, sqlx::Error> {
        serde_json::from_str(&self.cards).map_err(|err| sqlx::Error::Decode(Box::new(err)))
    }

    fn refreshed(&self, slot: usize) -> bool {
        self.refreshed & (1 << slot) != 0
    }

    fn index(&self, slot: usize) -> usize {
        card_index(slot, self.refreshed)
    }
}

async fn latest_round(
    connection: &mut SqliteConnection,
    room_id: i64,
) -> Result<Option<Round>, sqlx::Error> {
    sqlx::query_as(
        "SELECT r.id, r.deadline_at, r.little_k, r.city_solo_user_id, r.original_deadline_at, r.target_pick_retry_used, r.party_confirmed, r.party_started, r.reduced_city_bonus, r.isolated_city, COALESCE(r.finale_city, r.event_city, CASE WHEN r.burst_city=1 THEN 'quickRefine' ELSE r.shared_city END) AS shared_city, r.chaos_cap_enabled, r.rebel_user_id, r.rebel_issuer_user_id, r.simulation,
            (SELECT MAX(locked_at) FROM hex_hands WHERE round_id = r.id AND binding_card_id IS NOT NULL) AS twin_bound_at, r.city_music_at,
            (SELECT COUNT(*) FROM hex_hands WHERE round_id = r.id) AS participants,
            (SELECT COUNT(*) FROM hex_hands WHERE round_id = r.id AND (selected_slot IS NOT NULL OR binding_card_id IS NOT NULL)) AS locked,
            EXISTS(SELECT 1 FROM room_match WHERE hex_round_id = r.id) AS settled
         FROM hex_rounds r WHERE r.id = (SELECT max(id) FROM hex_rounds WHERE room_id = ?) AND r.cancelled = 0"
    ).bind(room_id).fetch_optional(connection).await
}

pub(crate) async fn simulation_hands(
    connection: &mut SqliteConnection,
    room_id: i64,
    round_id: i64,
) -> Result<(Vec<LockedHand>, Option<City>), StoreError> {
    let round = latest_round(connection, room_id)
        .await?
        .ok_or(DraftError::Stale)?;
    if round.id != round_id || !round.simulation || round.settled {
        return Err(DraftError::Stale.into());
    }
    if round.locked != round.participants {
        return Err(DraftError::Active.into());
    }
    Ok((
        locked_hands(connection, round_id).await?,
        City::for_round(
            round.little_k,
            round.city_solo_user_id,
            round.participants,
            round.reduced_city_bonus,
            round.isolated_city,
            round.shared_city.as_deref(),
            round.chaos_cap_enabled,
        ),
    ))
}

async fn load_hand(
    connection: &mut SqliteConnection,
    round_id: i64,
    user_id: i64,
) -> Result<Option<Hand>, sqlx::Error> {
    sqlx::query_as(
        "SELECT cards, puuid_at_deal, refreshed, selected_slot, binding_card_id, automatic FROM hex_hands WHERE round_id = ? AND user_id = ?"
    ).bind(round_id).bind(user_id).fetch_optional(connection).await
}

async fn load_binding_invite(
    connection: &mut SqliteConnection,
    round_id: i64,
) -> Result<Option<BindingInvite>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, sender_id, target_id, declined, slot, card_id,
                COALESCE(expires_at, 0) AS expires_at, COALESCE(expires_at <= ?, 1) AS expired
         FROM hex_binding_invites WHERE round_id = ?",
    )
    .bind(now())
    .bind(round_id)
    .fetch_optional(connection)
    .await
}

async fn check_target_timing(
    connection: &mut SqliteConnection,
    room_id: i64,
) -> Result<(), StoreError> {
    let started = Gameflow::load(connection, room_id)
        .await?
        .is_some_and(|flow| flow.phase.has_started());
    if started {
        return Err(DraftError::GameStarted.into());
    }
    Ok(())
}

async fn lock_selection(
    connection: &mut SqliteConnection,
    round_id: i64,
    user_id: i64,
    slot: usize,
    target_user_id: Option<i64>,
    predicted_damage: Option<i64>,
    locked_at: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE hex_hands SET selected_slot = ?, locked_at = ?, target_user_id = ?, predicted_damage = ?,
         puuid_at_deal = COALESCE(puuid_at_deal, (SELECT puuid FROM users WHERE id = ?))
         WHERE round_id = ? AND user_id = ?",
    )
    .bind(slot as i64)
    .bind(locked_at)
    .bind(target_user_id)
    .bind(predicted_damage)
    .bind(user_id)
    .bind(round_id)
    .bind(user_id)
    .execute(connection)
    .await?;
    Ok(())
}

impl DraftView {
    pub(crate) fn has_active_player(&self, user_id: i64) -> bool {
        self.party_started_with_confirmed_roster && self.dealt_user_ids.contains(&user_id)
    }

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
            for slot in visible_slots(ids.len()) {
                let card = saved_card(connection, &ids[hand.index(slot)]).await?;
                options.push(OptionView {
                    previous_half_damage: None,
                    refreshable: slot < REFRESHABLE_SLOTS
                        && crate::adventure::variant(&card) != Some("loveHate"),
                    card,
                    refreshed: hand.refreshed(slot),
                });
            }
        }
        if !round.settled
            && hand
                .as_ref()
                .is_some_and(|hand| hand.selected_slot.is_none() && hand.binding_card_id.is_none())
        {
            if let Some(option) = options.iter_mut().find(|option| {
                option
                    .card
                    .rule
                    .as_ref()
                    .is_some_and(crate::hex_rules::Rule::uses_previous_half)
            }) {
                let puuid = match hand.as_ref().and_then(|hand| hand.puuid_at_deal.clone()) {
                    Some(puuid) => Some(puuid),
                    None => {
                        sqlx::query_scalar::<_, Option<String>>(
                            "SELECT puuid FROM users WHERE id=?",
                        )
                        .bind(user_id)
                        .fetch_one(&mut *connection)
                        .await?
                    }
                };
                if let Some(puuid) = puuid {
                    let cutoff = round.original_deadline_at.unwrap_or(round.deadline_at) - ROUND_MS;
                    option.previous_half_damage =
                        crate::matches::previous_damage(connection, &puuid, cutoff)
                            .await?
                            .map(|damage| damage / 2);
                }
            }
        }
        let mut locked_hands: Vec<LockedHand> = sqlx::query_as(&format!(
            "{SELECT_LOCKED} JOIN members m ON h.user_id = m.user_id
             WHERE h.round_id = ? AND m.room_id = ?
               AND (h.selected_slot IS NOT NULL OR h.binding_card_id IS NOT NULL) ORDER BY m.id"
        ))
        .bind(round.id)
        .bind(room_id)
        .fetch_all(&mut *connection)
        .await?;
        hydrate(connection, &mut locked_hands).await?;
        let dealt_user_ids = sqlx::query_scalar("SELECT user_id FROM hex_hands WHERE round_id = ?")
            .bind(round.id)
            .fetch_all(&mut *connection)
            .await?;
        let can_supervise = if locked_hands
            .iter()
            .any(|hand| hand.predicted_damage.is_some())
        {
            sqlx::query_scalar::<_, bool>("SELECT owner_id=? FROM rooms WHERE id=?")
                .bind(user_id)
                .bind(room_id)
                .fetch_one(&mut *connection)
                .await?
        } else {
            false
        };
        let selections = locked_hands
            .into_iter()
            .map(|hand| {
                Ok(SelectionView {
                    user_id: hand.user_id,
                    card: hand.card()?,
                    automatic: hand.automatic,
                    target_user_id: hand.target_user_id.filter(|_| {
                        hand.user_id == user_id
                            || hand
                                .card()
                                .ok()
                                .as_ref()
                                .and_then(crate::adventure::variant)
                                != Some("undercover")
                    }),
                    predicted_damage: hand
                        .predicted_damage
                        .filter(|_| hand.user_id == user_id || can_supervise),
                })
            })
            .collect::<Result<_, sqlx::Error>>()?;
        let server_now = now();
        let binding_invite = if round.deadline_at > server_now {
            load_binding_invite(connection, round.id).await?
        } else {
            None
        };
        let city = City::for_round(
            round.little_k,
            round.city_solo_user_id,
            round.participants,
            round.reduced_city_bonus,
            round.isolated_city,
            round.shared_city.as_deref(),
            round.chaos_cap_enabled,
        );
        let adventure =
            crate::adventure::view(connection, round.id, user_id, !round.settled).await?;
        Ok(Some(Self {
            adventure,
            id: round.id,
            city: city.map(City::id),
            city_solo_user_id: city.and_then(City::solo_user_id),
            city_solo_bonus_percent: city.and_then(City::solo_bonus_percent),
            city_damage_cap_percent: city.and_then(City::damage_cap_percent),
            rebel_user_id: round.rebel_user_id,
            rebel_issuer_user_id: round.rebel_issuer_user_id,
            simulation: round.simulation,
            deadline_at: round.deadline_at,
            server_now,
            participants: round.participants,
            locked: round.locked,
            settled: round.settled,
            prepared: !round.simulation && !round.party_started && !round.settled,
            party_started_with_confirmed_roster: round.party_confirmed
                && round.party_started
                && !round.simulation
                && !round.settled,
            options,
            selections,
            dealt_user_ids,
            binding_invite,
            twin_bound_at: round.twin_bound_at.filter(|_| !round.settled),
            city_music_at: round.city_music_at.filter(|_| {
                !round.settled
                    && matches!(
                        city,
                        Some(
                            City::LittleK
                                | City::Heartsteel
                                | City::TotalMadness
                                | City::Adventure(_)
                        )
                    )
            }),
            selected_slot: hand.as_ref().and_then(|hand| hand.selected_slot),
            automatic: hand.is_some_and(|hand| hand.automatic),
        }))
    }
}

async fn draft_members(
    connection: &mut SqliteConnection,
    room_id: i64,
    party: Option<&[String]>,
) -> Result<Vec<i64>, sqlx::Error> {
    let party = party.map(|party| serde_json::to_string(party).expect("serializable roster"));
    sqlx::query_scalar(
        "SELECT u.id FROM members m JOIN users u ON u.id=m.user_id
         WHERE m.room_id=? AND u.disabled=0 AND u.account_status IS NULL AND u.binding_error IS NULL
         AND (? IS NULL OR u.puuid IN (SELECT value FROM json_each(?))) ORDER BY u.id",
    )
    .bind(room_id)
    .bind(&party)
    .bind(&party)
    .fetch_all(connection)
    .await
}

async fn previous_rebel(
    connection: &mut SqliteConnection,
    room_id: i64,
) -> Result<Option<(i64, i64)>, sqlx::Error> {
    sqlx::query_as(
        "WITH previous AS (
            SELECT rm.hex_round_id, rm.hex_result, rm.member_snapshot, rm.platform_id, rm.game_id
            FROM rooms room JOIN room_match rm ON rm.room_key=room.room_key
            JOIN match g USING (platform_id, game_id)
            WHERE room.id=? AND rm.platform_id<>'SIMULATION'
            ORDER BY g.started_at + g.duration_seconds * 1000 DESC, rm.rowid DESC LIMIT 1
        )
        SELECT h.target_user_id, h.user_id FROM previous p
        JOIN json_each(p.hex_result, '$.players') result
        JOIN match_player mp ON mp.platform_id=p.platform_id AND mp.game_id=p.game_id
            AND mp.participant_id=json_extract(result.value, '$.participantId')
        JOIN json_each(p.member_snapshot) member ON json_extract(member.value, '$.puuid')=mp.puuid
        JOIN hex_hands h ON h.round_id=p.hex_round_id AND h.user_id=json_extract(member.value, '$.userId')
        WHERE json_extract(result.value, '$.card.rule.variant')='imperialBrand'
            AND json_extract(result.value, '$.manualReview')='rejected'
            AND h.target_user_id IS NOT NULL
        LIMIT 1",
    ).bind(room_id).fetch_optional(connection).await
}

pub(crate) async fn deal_round(
    connection: &mut SqliteConnection,
    room_id: i64,
    mut members: Vec<i64>,
    replace_round: Option<i64>,
    simulation: bool,
) -> Result<i64, StoreError> {
    // Reopening keeps the city draw and uses the current rules for the new hand.
    let previous: Option<(i64, bool, Option<i64>, Option<String>, bool)> = sqlx::query_as(
        "SELECT r.id, r.little_k, r.city_solo_user_id, COALESCE(r.finale_city, r.event_city, CASE WHEN r.burst_city=1 THEN 'quickRefine' ELSE r.shared_city END), r.chaos_cap_enabled FROM hex_rounds r WHERE r.room_id=?
          AND r.id=(SELECT max(id) FROM hex_rounds WHERE room_id=r.room_id)
          AND r.simulation=? AND r.party_started=0 AND r.cancelled=0 AND NOT EXISTS(SELECT 1 FROM room_match WHERE hex_round_id=r.id)",
    ).bind(room_id).bind(simulation).fetch_optional(&mut *connection).await?;
    let mut adventure =
        crate::adventure::prepare(connection, room_id, &members, simulation).await?;
    let participants = members.len() as i64;
    let solo = if participants >= 4 {
        members.choose(&mut rand::rng()).copied()
    } else {
        None
    };
    let hunt_allowed: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT 1 FROM room_card_blocks WHERE room_id=? AND family='rebel_hunt')",
    )
    .bind(room_id)
    .fetch_one(&mut *connection)
    .await?;
    let rebel = if hunt_allowed && !simulation && members.len() >= 2 {
        previous_rebel(connection, room_id)
            .await?
            .filter(|(target, _)| members.contains(target))
    } else {
        None
    };
    adventure.pending_hunt = rebel.is_some();
    if let Some((target, issuer)) = rebel {
        adventure.rebellion_ready &=
            adventure.rebel == Some(target) && adventure.emperor == Some(issuer);
        adventure.rebel = Some(target);
        adventure.emperor = Some(issuer);
    }
    let can_hunt = |user_id| rebel.is_some_and(|(target, _)| user_id != target);
    let farewell_queued = if simulation {
        sqlx::query_scalar::<_, bool>(
            "UPDATE rooms SET farewell_queued=0 WHERE id=? AND farewell_queued=1 RETURNING 1",
        )
        .bind(room_id)
        .fetch_optional(&mut *connection)
        .await?
        .unwrap_or(false)
    } else {
        sqlx::query_scalar("SELECT farewell_queued FROM rooms WHERE id=?")
            .bind(room_id)
            .fetch_one(&mut *connection)
            .await?
    };
    let continuing_farewell = previous
        .as_ref()
        .is_some_and(|(_, _, _, shared, _)| shared.as_deref() == Some(city::PERFECT_FAREWELL_ID));
    let rebellion = crate::adventure::Event::Rebellion;
    let linked = adventure.rebellion_ready && rebellion.eligible(participants)
        && city::settings(&mut *connection, rebellion.id()).await?.enabled
        && !sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM room_city_rules WHERE room_id=? AND city='rebellion' AND enabled=0)")
            .bind(room_id).fetch_one(&mut *connection).await?;
    // A finale or guaranteed story takes precedence without consuming a queued test.
    let forced = if simulation || farewell_queued || continuing_farewell || linked {
        None
    } else {
        consume_test_draw(connection, room_id, solo, participants).await?
    };
    let city = if farewell_queued || continuing_farewell {
        Some(City::PerfectFarewell)
    } else if linked {
        Some(City::Adventure(rebellion))
    } else if forced.is_some() {
        forced
    } else if let Some((previous_id, little_k, solo, shared, chaos_cap_enabled)) = previous.clone()
    {
        let solo = if solo.is_some() {
            let previous_members: Vec<i64> = sqlx::query_scalar(
                "SELECT user_id FROM hex_hands WHERE round_id=? ORDER BY user_id",
            )
            .bind(previous_id)
            .fetch_all(&mut *connection)
            .await?;
            members.sort_unstable();
            solo.filter(|_| members == previous_members)
        } else {
            None
        };
        City::for_round(
            little_k,
            solo,
            participants,
            false,
            true,
            shared.as_deref(),
            chaos_cap_enabled,
        )
    } else {
        city::draw(
            &mut *connection,
            room_id,
            rand::random_range(0..100),
            solo,
            participants,
        )
        .await?
    };
    // Retired rules can still appear on an existing round, but must not carry into a new deal.
    let city = city.filter(|city| *city != City::QuickRefineUnavailable);
    // A personal rematch cannot rotate into another player's hand.
    let has_cold_palace = members
        .iter()
        .any(|&id| adventure.earned(id) == Some("loveHate"));
    let city = city.filter(|city| {
        !has_cold_palace || *city != City::Adventure(crate::adventure::Event::Shuffle)
    });
    // These two cities replace individual rankings. Give the guaranteed rematch priority.
    let city = city.filter(|city| {
        rebel.is_none()
            || !matches!(
                city,
                City::LittleK
                    | City::Isolated(..)
                    | City::Adventure(crate::adventure::Event::Shuffle)
            )
    });
    let city = city.filter(|city| match city {
        City::Adventure(crate::adventure::Event::Emperor) => adventure
            .previous
            .iter()
            .any(|(id, p)| p.top && members.contains(id)),
        City::Adventure(crate::adventure::Event::Rebellion) => linked,
        _ => true,
    });
    let opened_at = now();
    let city_music_at = if matches!(
        city,
        Some(City::LittleK | City::Heartsteel | City::TotalMadness | City::Adventure(_))
    ) {
        if forced.is_none()
            && previous
                .as_ref()
                .is_some_and(|(_, little_k, _, shared, _)| {
                    if city == Some(City::LittleK) {
                        *little_k
                    } else {
                        shared.as_deref() == city.map(City::id)
                    }
                })
        {
            // Roster changes may deal a new hand without drawing a new city.
            sqlx::query_scalar::<_, Option<i64>>("SELECT city_music_at FROM hex_rounds WHERE id=?")
                .bind(previous.as_ref().unwrap().0)
                .fetch_one(&mut *connection)
                .await?
        } else {
            Some(opened_at)
        }
    } else {
        None
    };
    let round_id: i64 = sqlx::query_scalar(
        "INSERT INTO hex_rounds (room_id, deadline_at, little_k, city_solo_user_id, isolated_city, shared_city, chaos_cap_enabled, rebel_user_id, rebel_issuer_user_id, simulation, finale_city, city_music_at, event_city) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(room_id)
    .bind(opened_at + ROUND_MS + if city == Some(City::Adventure(crate::adventure::Event::OnePiece)) { 12_000 } else { 0 })
    .bind(city == Some(City::LittleK))
    .bind(city.and_then(City::solo_user_id))
    .bind(matches!(city, Some(City::Isolated(..))))
    .bind(city.and_then(City::shared_id))
    .bind(city.and_then(City::damage_cap_percent).is_some())
    .bind(rebel.map(|(target, _)| target))
    .bind(rebel.map(|(_, issuer)| issuer))
    .bind(simulation)
    .bind(city.and_then(City::finale_id))
    .bind(city_music_at)
    .bind(match city {
        Some(City::Adventure(event)) => Some(event.id()),
        Some(City::QuickRefineStreak) => Some(city::QUICK_REFINE_STREAK_ID),
        Some(City::BrassBlast) => Some(city::BRASS_BLAST_ID),
        _ => None,
    })
    .fetch_one(&mut *connection)
    .await?;
    if city == Some(City::Adventure(crate::adventure::Event::Emperor)) {
        adventure.emperor = adventure
            .previous
            .iter()
            .find(|(_, p)| p.top)
            .map(|(id, _)| *id);
    }
    adventure.round_id = round_id;
    adventure.started_at = opened_at;
    adventure.share_contested_treasure =
        city == Some(City::Adventure(crate::adventure::Event::OnePiece));
    adventure.deadline_at = opened_at
        + ROUND_MS
        + if city == Some(City::Adventure(crate::adventure::Event::OnePiece)) {
            12_000
        } else {
            0
        };
    crate::adventure::save(connection, &adventure).await?;
    let bodies: Vec<String> = sqlx::query_scalar(
        "SELECT body FROM hex_catalog WHERE enabled=1 AND current=1 AND family NOT IN
            (SELECT family FROM room_card_blocks WHERE room_id=?) ORDER BY id",
    )
    .bind(room_id)
    .fetch_all(&mut *connection)
    .await?;
    let mut pool: Vec<Card> = bodies
        .iter()
        .map(|body| serde_json::from_str(body).map_err(|e| sqlx::Error::Decode(Box::new(e))))
        .collect::<Result<_, _>>()?;
    if let Some(city) = city {
        pool.retain(|card| city.allows_card(card));
    }
    let win_streak_card = pool
        .iter()
        .find(|card| crate::round_effects::variant(Some(card)) == Some("winStreak"));
    let loss_streak_card = pool
        .iter()
        .find(|card| crate::round_effects::variant(Some(card)) == Some("lossStreak"));
    let multiplayer = members.len() >= 2;
    let mut earned_cards = std::collections::HashMap::new();
    if !simulation && multiplayer && (win_streak_card.is_some() || loss_streak_card.is_some()) {
        let room_key: String = sqlx::query_scalar("SELECT room_key FROM rooms WHERE id=?")
            .bind(room_id)
            .fetch_one(&mut *connection)
            .await?;
        let cutoff = now();
        for &member in &members {
            for (card, top, required) in [(loss_streak_card, false, 3), (win_streak_card, true, 5)]
            {
                let Some(card) = card else { continue };
                let streak =
                    crate::round_effects::load_streak(connection, member, cutoff, top, &room_key)
                        .await?;
                if streak >= required {
                    earned_cards.insert(member, card);
                    break;
                }
            }
        }
    }
    for &member in &members {
        if let Some(kind) = adventure.earned(member) {
            if let Some(card) = pool
                .iter()
                .find(|card| crate::adventure::variant(card) == Some(kind))
            {
                earned_cards.insert(member, card);
            }
        }
    }
    let damage_pool: Vec<_> = pool
        .iter()
        .filter(|card| {
            card.category == "增伤"
                && !matches!(
                    crate::round_effects::variant(Some(card)),
                    Some("lossStreak" | "winStreak")
                )
        })
        .collect();
    let fun_pool: Vec<_> = pool
        .iter()
        .filter(|card| {
            card.category == "趣味"
                && !matches!(
                    crate::adventure::variant(card),
                    Some("loveHate" | "usurp" | "eradicate" | "amnesty")
                )
                && (crate::adventure::variant(card) != Some("regent")
                    || adventure
                        .previous
                        .iter()
                        .any(|(id, p)| p.top && members.contains(id)))
                && (crate::adventure::variant(card) != Some("consorts") || members.len() >= 3)
        })
        .collect();
    if damage_pool
        .iter()
        .filter(|card| card.unique_key().is_none())
        .count()
        < FUN_INDEX
    {
        return Err(DraftError::CatalogSmall.into());
    }
    let mut reserved = std::collections::HashSet::new();
    if let Some(previous_round) = replace_round {
        let restart_interactions = matches!(city, Some(City::Adventure(_)))
            || sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM adventure_choices WHERE round_id=?)",
            )
            .bind(previous_round)
            .fetch_one(&mut *connection)
            .await?;
        let previous_hands: Vec<(i64, String, Option<i64>, Option<String>, bool)> = sqlx::query_as(
            "SELECT h.user_id,h.cards,h.target_user_id,h.binding_card_id,h.puuid_at_deal IS NOT u.puuid
             FROM hex_hands h JOIN users u ON u.id=h.user_id WHERE h.round_id=?",
        ).bind(previous_round).fetch_all(&mut *connection).await?;
        let mut retained = Vec::new();
        for (member, cards, target, bound, identity_changed) in previous_hands {
            if restart_interactions
                || identity_changed
                || !members.contains(&member)
                || target.is_some_and(|target| !members.contains(&target))
            {
                continue;
            }
            // Keep existing offers and locks, including reserved replacements.
            let ids: Vec<String> = serde_json::from_str(&cards)
                .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
            let has_hunt = ids.iter().any(|id| id == REBEL_HUNT_ID);
            let should_have_hunt = can_hunt(member);
            if has_hunt != should_have_hunt
                || has_hunt
                    && rebel.is_some_and(|(rebel, _)| target.is_some_and(|target| target != rebel))
            {
                continue;
            }
            let mut previous_cards = Vec::new();
            for id in ids.iter().chain(bound.iter()) {
                previous_cards.push(saved_card(connection, id).await?);
            }
            if city.is_some_and(|city| previous_cards.iter().any(|card| !city.allows_card(card))) {
                continue;
            }
            if earned_cards
                .get(&member)
                .is_some_and(|card| crate::adventure::variant(card) == Some("loveHate"))
                != (previous_cards.first().and_then(crate::adventure::variant) == Some("loveHate"))
            {
                continue;
            }
            let earned_loss = earned_cards
                .get(&member)
                .filter(|card| crate::round_effects::variant(Some(card)) == Some("lossStreak"));
            let saved_loss_slots: Vec<_> = previous_cards
                .iter()
                .enumerate()
                .filter(|(_, card)| crate::round_effects::variant(Some(card)) == Some("lossStreak"))
                .map(|(slot, _)| slot)
                .collect();
            let expected_loss_slots: &[_] = if earned_loss.is_some() { &[0] } else { &[] };
            if saved_loss_slots != expected_loss_slots {
                continue;
            }
            reserved.extend(
                previous_cards
                    .iter()
                    .filter_map(Card::unique_key)
                    .map(str::to_owned),
            );
            sqlx::query("UPDATE hex_hands SET round_id=? WHERE round_id=? AND user_id=?")
                .bind(round_id)
                .bind(previous_round)
                .bind(member)
                .execute(&mut *connection)
                .await?;
            sqlx::query("UPDATE hex_pick_events SET round_id=? WHERE round_id=? AND user_id=?")
                .bind(round_id)
                .bind(previous_round)
                .bind(member)
                .execute(&mut *connection)
                .await?;
            retained.push(member);
        }
        sqlx::query(
            "UPDATE hex_binding_invites SET round_id=? WHERE round_id=?
                     AND sender_id IN (SELECT user_id FROM hex_hands WHERE round_id=?)
                     AND target_id IN (SELECT user_id FROM hex_hands WHERE round_id=?)",
        )
        .bind(round_id)
        .bind(previous_round)
        .bind(round_id)
        .bind(round_id)
        .execute(&mut *connection)
        .await?;
        // Keep the manual pick window when champion select updates the roster.
        if let Some(invite) = load_binding_invite(connection, round_id).await? {
            if !invite.declined && !invite.expired {
                let required_deadline = invite.expires_at + BINDING_PICK_MS;
                sqlx::query(
                    "UPDATE hex_rounds SET original_deadline_at=deadline_at, deadline_at=?
                             WHERE id=? AND deadline_at<?",
                )
                .bind(required_deadline)
                .bind(round_id)
                .bind(required_deadline)
                .execute(&mut *connection)
                .await?;
            }
        }
        members.retain(|member| !retained.contains(member));
        sqlx::query("DELETE FROM hex_rounds WHERE id=?")
            .bind(previous_round)
            .execute(&mut *connection)
            .await?;
    }
    members.shuffle(&mut rand::rng());
    let healing_card: Option<String> = sqlx::query_scalar(
        "SELECT id FROM hex_catalog WHERE family='enchanter_heal_damage' AND current=1 AND family NOT IN
          (SELECT family FROM room_card_blocks WHERE room_id=?)",
    ).bind(room_id).fetch_optional(&mut *connection).await?;
    for member in members {
        // Keep unique effects reserved across every offer and replacement in the round.
        let earned_card = earned_cards.get(&member);
        let force_healing: bool = sqlx::query_scalar(
            "SELECT username='admin' AND force_healing_card=1 FROM users WHERE id=?",
        )
        .bind(member)
        .fetch_one(&mut *connection)
        .await?;
        let healing = healing_card.as_deref().filter(|_| {
            force_healing && city != Some(City::Adventure(crate::adventure::Event::Shuffle))
        });
        let mut available_damage = damage_pool.clone();
        available_damage.retain(|card| Some(card.id.as_str()) != healing);
        available_damage.shuffle(&mut rand::rng());
        let mut dealt: Vec<_> = available_damage
            .into_iter()
            .filter(|card| reserve_card(card, multiplayer, &mut reserved))
            .take(FUN_INDEX - usize::from(earned_card.is_some()) - usize::from(healing.is_some()))
            .map(|card| card.id.as_str())
            .collect();
        if let Some(card) = healing {
            dealt.insert(0, card);
        }
        if let Some(card) = earned_card {
            dealt.insert(0, card.id.as_str());
        }
        let fun = if can_hunt(member) {
            REBEL_HUNT_ID
        } else {
            let mut available_fun = fun_pool.clone();
            available_fun.retain(|card| {
                crate::adventure::variant(card) != Some("regent")
                    || adventure
                        .previous
                        .iter()
                        .any(|(id, p)| *id != member && p.top && adventure.members.contains(id))
            });
            available_fun.shuffle(&mut rand::rng());
            available_fun
                .into_iter()
                .find(|card| reserve_card(card, multiplayer, &mut reserved))
                .map(|card| card.id.as_str())
                .ok_or(DraftError::CatalogSmall)?
        };
        dealt.push(fun);
        let hand = serde_json::to_string(&dealt).expect("serializable card IDs");
        sqlx::query(
            "INSERT INTO hex_hands (round_id, user_id, cards, puuid_at_deal)
        VALUES (?, ?, ?, (SELECT puuid FROM users WHERE id = ?))",
        )
        .bind(round_id)
        .bind(member)
        .bind(hand)
        .bind(member)
        .execute(&mut *connection)
        .await?;
    }
    Ok(round_id)
}

fn reserve_card(
    card: &Card,
    multiplayer: bool,
    reserved: &mut std::collections::HashSet<String>,
) -> bool {
    if !multiplayer
        && card
            .rule
            .as_ref()
            .is_some_and(|rule| crate::adventure::description(rule).is_some())
        && card.category == "趣味"
    {
        return false;
    }
    card.unique_key().is_none_or(|key| {
        (multiplayer || matches!(key, "underdog" | "previousHalf" | "noItemsEight"))
            && reserved.insert(key.to_owned())
    })
}

async fn consume_test_draw(
    connection: &mut SqliteConnection,
    room_id: i64,
    solo: Option<i64>,
    participants: i64,
) -> Result<Option<City>, sqlx::Error> {
    let id: Option<String> = sqlx::query_scalar(
        "DELETE FROM city_test_draws WHERE room_id=? AND (city_id='heartsteel' OR (city_id='onePiece' AND ?) OR (city_id='dormVsSolo' AND ?)) RETURNING city_id",
    )
    .bind(room_id)
    .bind(participants >= 3)
    .bind(solo.is_some())
    .fetch_optional(connection)
    .await?;
    Ok(match id.as_deref() {
        Some(city::HEARTSTEEL_ID) => Some(City::Heartsteel),
        Some("onePiece") => Some(City::Adventure(crate::adventure::Event::OnePiece)),
        Some(city::DORM_VS_SOLO_ID) => solo.map(|id| City::Isolated(id, participants)),
        _ => None,
    })
}

pub(crate) async fn mark_party_round_started(
    connection: &mut SqliteConnection,
    room_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE hex_rounds SET party_started=1 WHERE party_started=0 AND cancelled=0
                 AND id=(SELECT max(h.id) FROM hex_rounds h WHERE h.room_id=?)",
    )
    .bind(room_id)
    .execute(connection)
    .await?;
    Ok(())
}

pub(crate) async fn cancel_interrupted_draft(
    connection: &mut SqliteConnection,
    room_id: i64,
    flow: &Gameflow,
) -> Result<(), sqlx::Error> {
    let returned_to_queue = matches!(
        flow.phase,
        GamePhase::None | GamePhase::Lobby | GamePhase::Matchmaking | GamePhase::ReadyCheck
    );
    if !returned_to_queue && flow.champ_select_id.is_none() {
        return Ok(());
    }
    let cancelled: Option<(i64, i64, Option<String>)> = sqlx::query_as(
        "UPDATE hex_rounds SET cancelled=1
         WHERE id=(SELECT max(h.id) FROM hex_rounds h WHERE h.room_id=?)
           AND (party_confirmed=1 OR champ_select_id IS NOT NULL) AND party_started=0 AND cancelled=0
           AND NOT EXISTS(SELECT 1 FROM room_match WHERE hex_round_id=hex_rounds.id)
           AND (? OR champ_select_id <> ?) RETURNING id, room_id, finale_city",
    )
    .bind(room_id)
    .bind(returned_to_queue)
    .bind(&flow.champ_select_id)
    .fetch_optional(&mut *connection)
    .await?;
    if let Some((round_id, room_id, finale)) = cancelled {
        sqlx::query("DELETE FROM hex_pick_events WHERE round_id=?")
            .bind(round_id)
            .execute(&mut *connection)
            .await?;
        if finale.as_deref() == Some(city::PERFECT_FAREWELL_ID) {
            sqlx::query("UPDATE rooms SET farewell_queued=1 WHERE id=?")
                .bind(room_id)
                .execute(connection)
                .await?;
        }
    }
    Ok(())
}

pub(crate) async fn sync_party_draft(
    connection: &mut SqliteConnection,
    room_id: i64,
    source_id: i64,
    flow: &Gameflow,
    party: &[String],
) -> Result<(), StoreError> {
    let selecting = matches!(flow.phase, GamePhase::ChampSelect);
    let unused: Option<(i64, Option<String>)> = sqlx::query_as(
        "SELECT r.id,r.champ_select_id FROM hex_rounds r
         WHERE r.id=(SELECT max(id) FROM hex_rounds WHERE room_id=?)
         AND r.simulation=0 AND r.party_started=0 AND r.cancelled=0 AND (? OR r.party_confirmed=0)
         AND NOT EXISTS(SELECT 1 FROM room_match WHERE hex_round_id=r.id)",
    )
    .bind(room_id)
    .bind(selecting)
    .fetch_optional(&mut *connection)
    .await?;
    // After champion select, a round can still be waiting for its result to arrive.
    if !selecting && unused.is_none() {
        return Ok(());
    }
    let members = draft_members(connection, room_id, Some(party)).await?;
    if !members.contains(&source_id) {
        return Ok(());
    }

    let attempt = flow.champ_select_id.as_deref().or_else(|| {
        unused
            .as_ref()
            .and_then(|(_, previous)| previous.as_deref())
    });
    let round_id = if let Some((old_round_id, _)) = &unused {
        let old_round_id = *old_round_id;
        let dealt: Vec<i64> =
            sqlx::query_scalar("SELECT user_id FROM hex_hands WHERE round_id=? ORDER BY user_id")
                .bind(old_round_id)
                .fetch_all(&mut *connection)
                .await?;
        let test_draw_pending = selecting && sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM city_test_draws WHERE room_id=? AND (city_id='heartsteel' OR (city_id='onePiece' AND ?) OR (city_id='dormVsSolo' AND ?)))",
        ).bind(room_id).bind(members.len() >= 3).bind(members.len() >= 4).fetch_one(&mut *connection).await?;
        let identity_changed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM hex_hands h JOIN users u ON u.id=h.user_id WHERE h.round_id=? AND h.puuid_at_deal IS NOT u.puuid)")
            .bind(old_round_id).fetch_one(&mut *connection).await?;
        if members == dealt && !identity_changed && !test_draw_pending {
            old_round_id
        } else {
            deal_round(connection, room_id, members, Some(old_round_id), false).await?
        }
    } else {
        deal_round(connection, room_id, members, None, false).await?
    };
    if selecting {
        sqlx::query(
            "UPDATE hex_rounds SET party_confirmed=1, champ_select_id=? WHERE id=?
                     AND (party_confirmed=0 OR champ_select_id IS NOT ?)",
        )
        .bind(attempt)
        .bind(round_id)
        .bind(attempt)
        .execute(connection)
        .await?;
    }
    Ok(())
}

async fn bind_farewell_game(
    connection: &mut SqliteConnection,
    room_id: i64,
    game_id: &str,
    queued_only: bool,
) -> Result<bool, sqlx::Error> {
    // Keep the assignment tied to the observed game even when its result arrives late.
    let assigned = sqlx::query(
        "INSERT OR IGNORE INTO room_farewell_games (room_id, game_id)
         SELECT id, ?2 FROM rooms WHERE id=?1 AND (NOT ?3 OR farewell_queued=1)
         AND NOT EXISTS(SELECT 1 FROM room_match WHERE room_key=rooms.room_key AND game_id=?2)",
    )
    .bind(room_id)
    .bind(game_id)
    .bind(queued_only)
    .execute(&mut *connection)
    .await?;
    if assigned.rows_affected() == 0 {
        return Ok(false);
    }
    sqlx::query("UPDATE rooms SET farewell_queued=0 WHERE id=? AND farewell_queued=1")
        .bind(room_id)
        .execute(connection)
        .await?;
    Ok(true)
}

pub(crate) async fn bind_queued_farewell(
    connection: &mut SqliteConnection,
    room_id: i64,
    game_id: &str,
) -> Result<(), sqlx::Error> {
    bind_farewell_game(connection, room_id, game_id, true).await?;
    Ok(())
}

impl Store {
    pub(crate) async fn enable_farewell(
        &self,
        user_id: i64,
        room_code: &str,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        if room.code != room_code {
            return Err(DraftError::Stale.into());
        }
        if room.owner_id != user_id {
            return Err(DraftError::OwnerOnly.into());
        }
        let flow = Gameflow::load(&mut tx, room.id).await?;
        let phase = flow.as_ref().map(|flow| flow.phase);
        let assigned = if phase.is_some_and(GamePhase::is_playing) {
            if let Some(game_id) = flow.as_ref().and_then(|flow| flow.game_id.as_deref()) {
                let already_assigned: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM room_farewell_games WHERE room_id=? AND game_id=?)",
                ).bind(room.id).bind(game_id).fetch_one(&mut *tx).await?;
                already_assigned || bind_farewell_game(&mut tx, room.id, game_id, false).await?
            } else {
                false
            }
        } else if phase.is_some_and(GamePhase::has_started) {
            false
        } else {
            sqlx::query(
                "UPDATE hex_rounds SET finale_city=? WHERE id=(SELECT max(id) FROM hex_rounds WHERE room_id=?)
                 AND cancelled=0 AND (simulation=1 OR party_started=0)
                 AND NOT EXISTS(SELECT 1 FROM room_match WHERE hex_round_id=hex_rounds.id)",
            ).bind(city::PERFECT_FAREWELL_ID).bind(room.id).execute(&mut *tx).await?.rows_affected() > 0
        };
        if !assigned {
            sqlx::query("UPDATE rooms SET farewell_queued=1 WHERE id=?")
                .bind(room.id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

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
            let prepared = !round.simulation && !round.party_started && !round.settled;
            if round.locked != round.participants || (request.manual && prepared) {
                return Err(DraftError::Active.into());
            }
        }

        check_target_timing(&mut tx, room.id).await?;
        let observed = Gameflow::load(&mut tx, room.id).await?;
        let party = if request.simulation {
            None
        } else {
            let party = observed
                .as_ref()
                .and_then(|flow| flow.party_puuids.as_deref());
            if party.is_none() && !request.manual {
                return Err(DraftError::PartyUnavailable.into());
            }
            party
        };
        let mut members = draft_members(&mut tx, room.id, party).await?;
        if !request.simulation && party.is_none() {
            let verified: Vec<i64> = sqlx::query_scalar("SELECT id FROM users WHERE puuid IS NOT NULL AND account_status IS NULL AND binding_error IS NULL")
                .fetch_all(&mut *tx).await?;
            members.retain(|id| verified.contains(id));
        }
        if !members.contains(&user_id) {
            return Err(DraftError::PartyUnavailable.into());
        }
        let round_id = deal_round(&mut tx, room.id, members, None, request.simulation).await?;
        if let Some(flow) = observed
            .as_ref()
            .filter(|flow| !request.simulation && matches!(flow.phase, GamePhase::ChampSelect))
        {
            sqlx::query("UPDATE hex_rounds SET party_confirmed=?, champ_select_id=? WHERE id=?")
                .bind(party.is_some())
                .bind(&flow.champ_select_id)
                .bind(round_id)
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
            choice,
            round_id,
            slot,
            card_id,
            target_user_id,
            predicted_damage,
        } = request;
        if slot > FUN_SLOT {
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
        if round.shared_city.as_deref() == Some("onePiece")
            && round
                .city_music_at
                .is_some_and(|at| locked_at < at + 12_000)
        {
            return Err(DraftError::Active.into());
        }
        if hand.is_locked() || locked_at >= round.deadline_at {
            return Err(DraftError::Closed.into());
        }
        let ids = hand.ids()?;
        if !visible_slots(ids.len()).contains(&slot) {
            return Err(DraftError::InvalidSlot.into());
        }
        if !pick && slot == FUN_SLOT {
            return Err(DraftError::FixedSlot.into());
        }
        if ids[hand.index(slot)] != card_id {
            return Err(DraftError::Stale.into());
        }
        if !pick
            && crate::adventure::variant(&saved_card(&mut tx, &card_id).await?) == Some("loveHate")
        {
            return Err(DraftError::FixedSlot.into());
        }
        if pick {
            let card = saved_card(&mut tx, &card_id).await?;
            let requires_prediction = card
                .rule
                .as_ref()
                .is_some_and(crate::hex_rules::Rule::uses_damage_prediction);
            if requires_prediction {
                if !predicted_damage.is_some_and(|damage| {
                    (0..=crate::match_review::MAX_PREDICTED_DAMAGE).contains(&damage)
                }) {
                    return Err(DraftError::InvalidPrediction.into());
                }
                if round.party_started || round.settled {
                    return Err(DraftError::GameStarted.into());
                }
                check_target_timing(&mut tx, room.id).await?;
            } else if predicted_damage.is_some() {
                return Err(DraftError::InvalidPrediction.into());
            }
            let is_rebel_hunt = card_id == REBEL_HUNT_ID;
            crate::adventure::validate_pick(
                &mut tx,
                round_id,
                user_id,
                &card,
                target_user_id,
                choice,
            )
            .await?;
            let target_user_id = if is_rebel_hunt {
                let rebel = round
                    .rebel_user_id
                    .filter(|id| *id != user_id)
                    .ok_or(DraftError::InvalidTarget)?;
                if target_user_id.is_some_and(|id| id != rebel) {
                    return Err(DraftError::InvalidTarget.into());
                }
                Some(rebel)
            } else {
                target_user_id
            };
            if card.requires_target() && target_user_id.is_none() {
                return Err(DraftError::InvalidTarget.into());
            }
            if let Some(key) = card.unique_key() {
                for other in locked_hands(&mut tx, round_id).await? {
                    if other.user_id != user_id && other.card()?.unique_key() == Some(key) {
                        return Err(DraftError::UniqueTaken.into());
                    }
                }
            }
            if let Some(target) = target_user_id {
                let valid: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM hex_hands h JOIN members m ON m.user_id = h.user_id
                     WHERE h.round_id = ? AND h.user_id = ? AND m.room_id = ?)"
                ).bind(round_id).bind(target).bind(room.id).fetch_one(&mut *tx).await?;
                if user_id == target
                    || !valid
                    || !(is_rebel_hunt
                        || card.requires_target()
                        || matches!(card_id.as_str(), "fun_002" | "fun_003"))
                {
                    return Err(DraftError::InvalidTarget.into());
                }
            }
            if card.requires_target() {
                match check_target_timing(&mut tx, room.id).await {
                    Err(StoreError::Draft(DraftError::GameStarted))
                        if !round.target_pick_retry_used
                            && round.deadline_at < locked_at + TARGET_PICK_RETRY_MS =>
                    {
                        sqlx::query(
                            "UPDATE hex_rounds SET deadline_at=?,
                            original_deadline_at=COALESCE(original_deadline_at, deadline_at),
                            target_pick_retry_used=1 WHERE id=?",
                        )
                        .bind(locked_at + TARGET_PICK_RETRY_MS)
                        .bind(round_id)
                        .execute(&mut *tx)
                        .await?;
                        tx.commit().await?;
                        return Err(DraftError::TargetPickRetry.into());
                    }
                    result => result?,
                }
            }
            if card
                .rule
                .as_ref()
                .is_some_and(crate::hex_rules::Rule::requires_consent)
            {
                let target = target_user_id.ok_or(DraftError::InvalidTarget)?;
                let expires_at = locked_at + BINDING_RESPONSE_MS;
                let required_deadline = expires_at + BINDING_PICK_MS;
                if round.deadline_at < required_deadline {
                    if round.original_deadline_at.is_some() {
                        return Err(DraftError::InviteTooLate.into());
                    }
                    sqlx::query("UPDATE hex_rounds SET original_deadline_at=deadline_at, deadline_at=? WHERE id=?")
                        .bind(required_deadline)
                        .bind(round_id)
                        .execute(&mut *tx)
                        .await?;
                }
                let inserted = sqlx::query(
                    "INSERT INTO hex_binding_invites (round_id, sender_id, target_id, slot, card_id, expires_at)
                     VALUES (?, ?, ?, ?, ?, ?)
                     ON CONFLICT(round_id) DO UPDATE SET id=excluded.id,
                         sender_id=excluded.sender_id, target_id=excluded.target_id,
                         slot=excluded.slot, card_id=excluded.card_id, expires_at=excluded.expires_at, declined=0
                     WHERE hex_binding_invites.declined=1 OR COALESCE(hex_binding_invites.expires_at, 0)<=?",
                )
                .bind(round_id).bind(user_id).bind(target).bind(slot as i64).bind(&card_id)
                .bind(expires_at).bind(locked_at)
                .execute(&mut *tx).await?.rows_affected();
                if inserted == 0 {
                    return Err(DraftError::InvitePending.into());
                }
            } else {
                lock_selection(
                    &mut tx,
                    round_id,
                    user_id,
                    slot,
                    target_user_id,
                    predicted_damage,
                    locked_at,
                )
                .await?;
                sqlx::query("DELETE FROM hex_binding_invites WHERE round_id=? AND sender_id=?")
                    .bind(round_id)
                    .bind(user_id)
                    .execute(&mut *tx)
                    .await?;
            }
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
            sqlx::query(
                "DELETE FROM hex_binding_invites WHERE round_id=? AND sender_id=? AND slot=?",
            )
            .bind(round_id)
            .bind(user_id)
            .bind(slot as i64)
            .execute(&mut *tx)
            .await?;
        }
        crate::adventure::shuffle(&mut tx, round_id).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn respond_to_binding(
        &self,
        user_id: i64,
        response: BindingResponse,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        let round = latest_round(&mut tx, room.id)
            .await?
            .ok_or(DraftError::InviteUnavailable)?;
        let locked_at = now();
        if round.id != response.round_id || locked_at >= round.deadline_at {
            return Err(DraftError::InviteUnavailable.into());
        }
        let invite = load_binding_invite(&mut tx, round.id)
            .await?
            .filter(|invite| invite.id == response.invite_id && !invite.declined && !invite.expired)
            .ok_or(DraftError::InviteUnavailable)?;
        if invite.target_id != user_id {
            return Err(DraftError::InviteRecipientOnly.into());
        }
        if response.accept {
            check_target_timing(&mut tx, room.id).await?;
            let hand = load_hand(&mut tx, round.id, invite.sender_id)
                .await?
                .ok_or(DraftError::InviteUnavailable)?;
            let slot = invite.slot as usize;
            if hand.is_locked() || hand.ids()?.get(hand.index(slot)) != Some(&invite.card_id) {
                return Err(DraftError::InviteUnavailable.into());
            }
            let recipient = sqlx::query(
                "UPDATE hex_hands SET binding_card_id = ?, locked_at = ?, target_user_id = ?, predicted_damage = NULL, automatic = 0,
                 puuid_at_deal = COALESCE(puuid_at_deal, (SELECT puuid FROM users WHERE id = ?))
                 WHERE round_id = ? AND user_id = ? AND binding_card_id IS NULL",
            )
            .bind(&invite.card_id)
            .bind(locked_at)
            .bind(invite.sender_id)
            .bind(user_id)
            .bind(round.id)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
            if recipient.rows_affected() != 1 {
                return Err(DraftError::InviteUnavailable.into());
            }
            lock_selection(
                &mut tx,
                round.id,
                invite.sender_id,
                slot,
                Some(user_id),
                None,
                locked_at,
            )
            .await?;
            sqlx::query("DELETE FROM hex_binding_invites WHERE id=?")
                .bind(invite.id)
                .execute(&mut *tx)
                .await?;
        } else {
            // Older invitations share the round timer. Give them the same manual pick window.
            if round.deadline_at < locked_at + BINDING_PICK_MS {
                sqlx::query("UPDATE hex_rounds SET original_deadline_at=COALESCE(original_deadline_at, deadline_at), deadline_at=? WHERE id=?")
                    .bind(locked_at + BINDING_PICK_MS)
                    .bind(round.id)
                    .execute(&mut *tx)
                    .await?;
            }
            sqlx::query("UPDATE hex_binding_invites SET declined=1 WHERE id=?")
                .bind(invite.id)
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
        if let Err(error) = crate::adventure::publish_due_tasks(&store).await {
            eprintln!("生死簿任务发放失败: {error:?}");
        }
        if let Err(error) = store.finalize_due_claims().await {
            eprintln!("邀功小子结算失败: {error}");
        }
    }
}

fn card_id_safe_to_auto_pick(card: &Card) -> bool {
    !matches!(
        crate::adventure::variant(card),
        Some("amnesty" | "redPacket")
    )
}

pub(crate) async fn settle_expired(store: &Store) -> Result<(), sqlx::Error> {
    let deadline = now();
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM hex_hands h JOIN hex_rounds r ON r.id = h.round_id
         WHERE r.cancelled=0 AND h.selected_slot IS NULL AND h.binding_card_id IS NULL AND r.deadline_at <= ?)",
    )
    .bind(deadline)
    .fetch_one(&store.0)
    .await?;
    if pending {
        let mut tx = store.room_write().await?;
        let expired: Vec<(i64,i64,String,i64,i64)> = sqlx::query_as("SELECT h.round_id,h.user_id,h.cards,h.refreshed,r.deadline_at FROM hex_hands h JOIN hex_rounds r ON r.id=h.round_id WHERE r.cancelled=0 AND h.selected_slot IS NULL AND h.binding_card_id IS NULL AND r.deadline_at<=? ORDER BY h.round_id,h.user_id")
            .bind(deadline).fetch_all(&mut *tx).await?;
        for (round_id, user_id, cards, refreshed, locked_at) in expired {
            let hand = Hand {
                cards,
                puuid_at_deal: None,
                refreshed,
                selected_slot: None,
                binding_card_id: None,
                automatic: false,
            };
            let ids = hand.ids()?;
            let used: std::collections::HashSet<String> = locked_hands(&mut tx, round_id)
                .await?
                .into_iter()
                .filter_map(|h| h.card().ok()?.unique_key().map(str::to_owned))
                .collect();
            let mut slots = Vec::new();
            for slot in visible_slots(ids.len()) {
                let card = saved_card(&mut tx, &ids[hand.index(slot)]).await?;
                if card.id != REBEL_HUNT_ID
                    && !card.requires_target()
                    && card_id_safe_to_auto_pick(&card)
                    && !card
                        .rule
                        .as_ref()
                        .is_some_and(crate::hex_rules::Rule::uses_damage_prediction)
                    && card.unique_key().is_none_or(|key| !used.contains(key))
                {
                    slots.push(slot);
                }
            }
            slots.shuffle(&mut rand::rng());
            let slot = *slots.first().ok_or_else(|| {
                sqlx::Error::Protocol("No valid card for automatic selection".into())
            })?;
            sqlx::query("UPDATE hex_hands SET selected_slot=?,automatic=1,locked_at=?,target_user_id=NULL,predicted_damage=NULL WHERE round_id=? AND user_id=? AND selected_slot IS NULL AND binding_card_id IS NULL")
                .bind(slot as i64).bind(locked_at).bind(round_id).bind(user_id).execute(&mut *tx).await?;
            crate::adventure::shuffle(&mut tx, round_id).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

#[cfg(test)]
mod unique_tests {
    use super::*;
    use std::collections::HashMap;

    #[tokio::test]
    async fn damage_prediction_requires_a_forecast_before_game_start_and_never_auto_picks() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("prediction.sqlite"))
            .await
            .unwrap();
        let mut users = Vec::new();
        for index in 0..3 {
            let name = format!("forecast_{index}");
            users.push(store.register(&name, &name, "test").await.unwrap().id);
        }
        let (host, picker, teammate) = (users[0], users[1], users[2]);
        store.create_room(host).await.unwrap();
        let (room_id, code): (i64, String) =
            sqlx::query_as("SELECT id, code FROM rooms WHERE owner_id=?")
                .bind(host)
                .fetch_one(&store.0)
                .await
                .unwrap();
        store.join_room(picker, &code).await.unwrap();
        store.join_room(teammate, &code).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        // Exercise prediction locking independently of timed openings and card transfers.
        sqlx::query("UPDATE city_settings SET enabled=0")
            .execute(&mut *tx)
            .await
            .unwrap();
        let round_id = deal_round(&mut tx, room_id, users, None, false)
            .await
            .unwrap();
        sqlx::query("UPDATE hex_hands SET cards=json_set(cards,'$[6]','damage_prediction') WHERE round_id=?")
            .bind(round_id).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
        let pick = |predicted_damage| CardAction {
            choice: None,
            round_id,
            slot: FUN_SLOT,
            card_id: "damage_prediction".into(),
            target_user_id: None,
            predicted_damage,
        };
        for forecast in [None, Some(-1)] {
            assert!(matches!(
                store.update_draft(picker, pick(forecast), true).await,
                Err(StoreError::Draft(DraftError::InvalidPrediction))
            ));
        }
        store
            .update_draft(picker, pick(Some(50_000)), true)
            .await
            .unwrap();
        assert!(matches!(
            store.update_draft(picker, pick(Some(55_000)), true).await,
            Err(StoreError::Draft(DraftError::Closed))
        ));
        let mut connection = store.0.acquire().await.unwrap();
        for (viewer, forecast) in [
            (host, Some(50_000)),
            (picker, Some(50_000)),
            (teammate, None),
        ] {
            let view = DraftView::load(&mut connection, room_id, viewer)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(view.selections[0].predicted_damage, forecast);
        }
        sqlx::query("UPDATE hex_rounds SET party_started=1 WHERE id=?")
            .bind(round_id)
            .execute(&mut *connection)
            .await
            .unwrap();
        assert!(matches!(
            store.update_draft(teammate, pick(Some(50_000)), true).await,
            Err(StoreError::Draft(DraftError::GameStarted))
        ));
        sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
            .bind(now() - 1)
            .bind(round_id)
            .execute(&mut *connection)
            .await
            .unwrap();
        settle_expired(&store).await.unwrap();
        let hands = locked_hands(&mut connection, round_id).await.unwrap();
        assert_eq!(hands.len(), 3);
        assert_eq!(
            hands
                .iter()
                .filter(|hand| hand.card_id == "damage_prediction")
                .count(),
            1
        );
        assert_eq!(
            hands
                .iter()
                .find(|hand| hand.user_id == picker)
                .unwrap()
                .predicted_damage,
            Some(50_000)
        );
    }

    #[tokio::test]
    async fn previous_half_preview_uses_the_viewers_previous_match_and_ignores_future_results() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("half-preview.sqlite"))
            .await
            .unwrap();
        let owner = store
            .register("half_owner", "Host", "test")
            .await
            .unwrap()
            .id;
        let guest = store
            .register("half_guest", "Guest", "test")
            .await
            .unwrap()
            .id;
        store.create_room(owner).await.unwrap();
        let (room_id, code): (i64, String) =
            sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
                .bind(owner)
                .fetch_one(&store.0)
                .await
                .unwrap();
        store.join_room(guest, &code).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        sqlx::query("UPDATE users SET puuid='preview-puuid' WHERE id=?")
            .bind(owner)
            .execute(&mut *tx)
            .await
            .unwrap();
        let round = deal_round(&mut tx, room_id, vec![owner, guest], None, false)
            .await
            .unwrap();
        let options = json!([
            "v11_fun_previous_half",
            "v2_tactic_01",
            "v2_tactic_03",
            "v2_fun_02",
            "v2_tactic_05",
            "v2_tactic_06"
        ])
        .to_string();
        sqlx::query("UPDATE hex_hands SET cards=? WHERE round_id=?")
            .bind(options)
            .bind(round)
            .execute(&mut *tx)
            .await
            .unwrap();
        let cutoff: i64 = sqlx::query_scalar("SELECT deadline_at-60000 FROM hex_rounds WHERE id=?")
            .bind(round)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        for (game, at, damage) in [("1", cutoff - 1, 65_001), ("2", cutoff + 1, 100_000)] {
            sqlx::query("INSERT INTO official_history VALUES(?,'preview-puuid','HN1',?,?,?)")
                .bind(owner).bind(game).bind(at)
                .bind(json!({"players":[{"puuid":"preview-puuid","stats":{"totalDamageDealtToChampions":damage}}]}).to_string())
                .execute(&mut *tx).await.unwrap();
        }
        let preview = DraftView::load(&mut tx, room_id, owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(preview.options[0].previous_half_damage, Some(32_500));
        assert!(preview.options[1].previous_half_damage.is_none());
        let guest_preview = DraftView::load(&mut tx, room_id, guest)
            .await
            .unwrap()
            .unwrap();
        assert!(guest_preview.options[0].previous_half_damage.is_none());
    }

    #[tokio::test]
    async fn streak_cards_are_dealt_only_to_eligible_players_in_the_same_room() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("streak-deal.sqlite"))
            .await
            .unwrap();
        let owner = store
            .register("streak_owner", "Host", "test")
            .await
            .unwrap()
            .id;
        let teammate = store
            .register("streak_mate", "Teammate", "test")
            .await
            .unwrap()
            .id;
        store.create_room(owner).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        let room_id = find_room(&mut tx, owner).await.unwrap().unwrap().id;
        sqlx::query("UPDATE city_settings SET enabled=0")
            .execute(&mut *tx)
            .await
            .unwrap();
        let snapshot = serde_json::json!([
            {"userId": owner, "puuid": "host"}, {"userId": teammate, "puuid": "mate"}
        ])
        .to_string();
        let result = r#"{"players":[{"participantId":1,"adjustedDamage":50000},{"participantId":2,"adjustedDamage":30000}]}"#;
        for game_no in 1..=5_i64 {
            let game = game_no.to_string();
            sqlx::query("INSERT INTO match VALUES('HN1',?,?,900,'ARAM',12,450,100)")
                .bind(&game)
                .bind(game_no)
                .execute(&mut *tx)
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO match_player VALUES('HN1',?,'host',1,'Host',22,100,50000,'{}'),
                ('HN1',?,'mate',2,'Teammate',23,100,30000,'{}')",
            )
            .bind(&game)
            .bind(&game)
            .execute(&mut *tx)
            .await
            .unwrap();
            sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot,hex_result)
                 SELECT room_key,code,'HN1',?,100,?,? FROM rooms WHERE id=?")
                .bind(&game).bind(&snapshot).bind(result).bind(room_id).execute(&mut *tx).await.unwrap();
            let round = deal_round(&mut tx, room_id, vec![owner, teammate], None, false)
                .await
                .unwrap();
            let host = load_hand(&mut tx, round, owner)
                .await
                .unwrap()
                .unwrap()
                .ids()
                .unwrap();
            let mate = load_hand(&mut tx, round, teammate)
                .await
                .unwrap()
                .unwrap()
                .ids()
                .unwrap();
            assert_eq!(host.len(), FUN_INDEX + 1);
            assert_eq!(host[0] == "win_streak", game_no == 5);
            assert!(!host[1..].iter().any(|id| id == "win_streak"));
            assert!(!mate.iter().any(|id| id == "win_streak"));
            assert_eq!(mate[0] == "loss_streak", game_no >= 3);
            assert!(!mate[1..].iter().any(|id| id == "loss_streak"));
            assert!(!host.iter().any(|id| id == "loss_streak"));
        }
        let simulated = deal_round(&mut tx, room_id, vec![owner, teammate], None, true)
            .await
            .unwrap();
        let simulated_mate = load_hand(&mut tx, simulated, teammate)
            .await
            .unwrap()
            .unwrap()
            .ids()
            .unwrap();
        assert!(!simulated_mate.iter().any(|id| id == "loss_streak"));

        let tie = result.replace("50000", "30000");
        sqlx::query("UPDATE room_match SET hex_result=? WHERE game_id='4'")
            .bind(tie)
            .execute(&mut *tx)
            .await
            .unwrap();
        let round = deal_round(&mut tx, room_id, vec![owner, teammate], None, false)
            .await
            .unwrap();
        let mate = load_hand(&mut tx, round, teammate)
            .await
            .unwrap()
            .unwrap()
            .ids()
            .unwrap();
        assert!(!mate.iter().any(|id| id == "loss_streak"));
        sqlx::query("UPDATE room_match SET hex_result=? WHERE game_id='4'")
            .bind(result)
            .execute(&mut *tx)
            .await
            .unwrap();

        sqlx::query("UPDATE rooms SET room_key='another-room' WHERE id=?")
            .bind(room_id)
            .execute(&mut *tx)
            .await
            .unwrap();
        let round = deal_round(&mut tx, room_id, vec![owner, teammate], None, false)
            .await
            .unwrap();
        let host = load_hand(&mut tx, round, owner)
            .await
            .unwrap()
            .unwrap()
            .ids()
            .unwrap();
        assert!(!host.iter().any(|id| id == "win_streak"));
        let mate = load_hand(&mut tx, round, teammate)
            .await
            .unwrap()
            .unwrap()
            .ids()
            .unwrap();
        assert!(!mate.iter().any(|id| id == "loss_streak"));
    }

    #[tokio::test]
    async fn cold_palace_guarantees_a_fixed_choice_even_without_the_emperor() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("cold.sqlite")).await.unwrap();
        let user = store.register("consort", "妃子", "test").await.unwrap().id;
        let friend = store.register("friend", "队友", "test").await.unwrap().id;
        store.create_room(user).await.unwrap();
        let (room, code): (i64, String) =
            sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
                .bind(user)
                .fetch_one(&store.0)
                .await
                .unwrap();
        store.join_room(friend, &code).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        sqlx::query("UPDATE city_settings SET enabled=(id='shuffle'),probability=100")
            .execute(&mut *tx)
            .await
            .unwrap();
        let roster = vec![user, friend];
        let initial = deal_round(&mut tx, room, roster.clone(), None, false)
            .await
            .unwrap();
        sqlx::query("INSERT INTO match VALUES('HN1','11',1,900,'ARAM',12,450,100)")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO match_player VALUES('HN1','11','consort',1,'妃子',22,100,10000,'{}')",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        let members = serde_json::json!([{"userId":user,"puuid":"consort"}]);
        let result = serde_json::json!({"players":[{"participantId":1,"postGame":{"story":{"coldPalace":999}}}]});
        sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot,hex_result) SELECT room_key,code,'HN1','11',100,?,? FROM rooms WHERE id=?")
            .bind(members.to_string()).bind(result.to_string()).bind(room).execute(&mut *tx).await.unwrap();
        let round_id = deal_round(&mut tx, room, roster, Some(initial), false)
            .await
            .unwrap();
        let view = DraftView::load(&mut tx, room, user).await.unwrap().unwrap();
        assert_eq!(view.options[0].card.id, "adventure_loveHate");
        assert!(!view.options[0].refreshable);
        let other = DraftView::load(&mut tx, room, friend)
            .await
            .unwrap()
            .unwrap();
        assert!(
            other
                .options
                .iter()
                .all(|o| o.card.id != "adventure_loveHate")
        );
        tx.commit().await.unwrap();
        let action = |slot: usize| CardAction {
            choice: None,
            round_id,
            slot,
            card_id: view.options[slot].card.id.clone(),
            target_user_id: None,
            predicted_damage: None,
        };
        assert!(matches!(
            store.update_draft(user, action(0), false).await,
            Err(StoreError::Draft(DraftError::FixedSlot))
        ));
        store.update_draft(user, action(1), true).await.unwrap();
    }

    #[tokio::test]
    async fn rebel_hunt_uses_only_the_latest_real_result_and_the_live_roster() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("rebel.sqlite")).await.unwrap();
        let owner = store
            .register("rebel_owner", "Host", "test")
            .await
            .unwrap()
            .id;
        let rebel = store
            .register("rebel_target", "Target", "test")
            .await
            .unwrap()
            .id;
        let hunter = store.register("hunter", "Hunter", "test").await.unwrap().id;
        store.create_room(owner).await.unwrap();
        let (room_id, code): (i64, String) =
            sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
                .bind(owner)
                .fetch_one(&store.0)
                .await
                .unwrap();
        store.join_room(rebel, &code).await.unwrap();
        store.join_room(hunter, &code).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        sqlx::query("UPDATE city_settings SET enabled=0")
            .execute(&mut *tx)
            .await
            .unwrap();
        let source = deal_round(&mut tx, room_id, vec![owner, rebel], None, false)
            .await
            .unwrap();
        sqlx::query("UPDATE hex_hands SET target_user_id=? WHERE user_id=? AND round_id=?")
            .bind(rebel)
            .bind(owner)
            .bind(source)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("INSERT INTO match VALUES('HN1','1',1,900,'ARAM',12,450,100),('SIMULATION','2',2,900,'ARAM',12,450,100),('HN1','3',3,900,'ARAM',12,450,100)")
            .execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO match_player VALUES('HN1','1','host',1,'Host',22,100,10000,'{}')")
            .execute(&mut *tx)
            .await
            .unwrap();
        let pending = json!({"players":[{"participantId":1,"card":{"rule":{"variant":"imperialBrand"}},"manualReview":"pending"}]});
        let snapshot = json!([{"userId":owner,"puuid":"host"}]);
        sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot,hex_round_id,hex_result) SELECT room_key,code,'HN1','1',100,?,?,? FROM rooms WHERE id=?")
            .bind(snapshot.to_string()).bind(source).bind(pending.to_string()).bind(room_id).execute(&mut *tx).await.unwrap();
        assert_eq!(previous_rebel(&mut tx, room_id).await.unwrap(), None);
        sqlx::query("UPDATE room_match SET hex_result=json_set(hex_result,'$.players[0].manualReview','approved')")
            .execute(&mut *tx).await.unwrap();
        assert_eq!(previous_rebel(&mut tx, room_id).await.unwrap(), None);
        sqlx::query("UPDATE room_match SET hex_result=json_set(hex_result,'$.players[0].manualReview','rejected')")
            .execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot) SELECT room_key,code,'SIMULATION','2',100,'[]' FROM rooms WHERE id=?")
            .bind(room_id).execute(&mut *tx).await.unwrap();
        assert_eq!(
            previous_rebel(&mut tx, room_id).await.unwrap(),
            Some((rebel, owner))
        );
        let solo = deal_round(&mut tx, room_id, vec![owner], None, false)
            .await
            .unwrap();
        assert_ne!(
            load_hand(&mut tx, solo, owner)
                .await
                .unwrap()
                .unwrap()
                .ids()
                .unwrap()[0],
            REBEL_HUNT_ID
        );
        let round_id = deal_round(&mut tx, room_id, vec![owner, rebel, hunter], None, false)
            .await
            .unwrap();
        let challenger = load_hand(&mut tx, round_id, hunter)
            .await
            .unwrap()
            .unwrap()
            .ids()
            .unwrap();
        assert_eq!(challenger[FUN_INDEX], REBEL_HUNT_ID);
        assert!(
            !challenger[..FUN_INDEX]
                .iter()
                .any(|card| card == REBEL_HUNT_ID)
        );
        let emperor_hand = load_hand(&mut tx, round_id, owner)
            .await
            .unwrap()
            .unwrap()
            .ids()
            .unwrap();
        assert_eq!(emperor_hand[FUN_INDEX], REBEL_HUNT_ID);
        let rebel_hand = load_hand(&mut tx, round_id, rebel)
            .await
            .unwrap()
            .unwrap()
            .ids()
            .unwrap();
        assert!(!rebel_hand.iter().any(|card| card == REBEL_HUNT_ID));
        tx.commit().await.unwrap();
        let pick = || CardAction {
            choice: None,
            round_id,
            slot: FUN_SLOT,
            card_id: REBEL_HUNT_ID.into(),
            target_user_id: None,
            predicted_damage: None,
        };
        store.update_draft(owner, pick(), true).await.unwrap();
        store.update_draft(hunter, pick(), true).await.unwrap();
        let mut conn = store.0.acquire().await.unwrap();
        let locked = locked_hands(&mut conn, round_id).await.unwrap();
        assert_eq!(locked.len(), 2);
        assert!(locked.iter().all(|hand| hand.target_user_id == Some(rebel)));
        sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot) SELECT room_key,code,'HN1','3',100,'[]' FROM rooms WHERE id=?")
            .bind(room_id).execute(&mut *conn).await.unwrap();
        assert_eq!(previous_rebel(&mut conn, room_id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn queued_city_waits_for_a_fourth_member_and_preserves_its_draw_on_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("city-test.sqlite"))
            .await
            .unwrap();
        let mut users = Vec::new();
        for index in 0..4 {
            let name = format!("city_player_{index}");
            users.push(store.register(&name, &name, "test").await.unwrap().id);
        }
        let owner = users[0];
        store.create_room(owner).await.unwrap();
        let (room_id, code): (i64, String) =
            sqlx::query_as("SELECT id, code FROM rooms WHERE owner_id=?")
                .bind(owner)
                .fetch_one(&store.0)
                .await
                .unwrap();
        for &user in &users[1..3] {
            store.join_room(user, &code).await.unwrap();
        }
        sqlx::query("UPDATE city_settings SET enabled=0")
            .execute(&store.0)
            .await
            .unwrap();
        sqlx::query("INSERT INTO city_test_draws (room_id) VALUES (?)")
            .bind(room_id)
            .execute(&store.0)
            .await
            .unwrap();

        let mut tx = store.room_write().await.unwrap();
        let members = draft_members(&mut tx, room_id, None).await.unwrap();
        deal_round(&mut tx, room_id, members, None, false)
            .await
            .unwrap();
        let three = DraftView::load(&mut tx, room_id, owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(three.participants, 3);
        assert_eq!(three.city_solo_user_id, None);
        tx.commit().await.unwrap();

        store.join_room(users[3], &code).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        let members = draft_members(&mut tx, room_id, None).await.unwrap();
        deal_round(&mut tx, room_id, members, None, false)
            .await
            .unwrap();
        let four = DraftView::load(&mut tx, room_id, owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(four.participants, 4);
        assert_eq!(four.city, Some(city::DORM_VS_SOLO_ID));
        assert_eq!(four.city_solo_bonus_percent, Some(15));
        assert!(users.contains(&four.city_solo_user_id.unwrap()));
        let pending: i64 =
            sqlx::query_scalar("SELECT count(*) FROM city_test_draws WHERE room_id=?")
                .bind(room_id)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        assert_eq!(pending, 0);
        sqlx::query("UPDATE hex_rounds SET isolated_city=0, reduced_city_bonus=1 WHERE id=?")
            .bind(four.id)
            .execute(&mut *tx)
            .await
            .unwrap();
        let legacy = DraftView::load(&mut tx, room_id, owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(legacy.city_solo_bonus_percent, Some(20));
        let members = draft_members(&mut tx, room_id, None).await.unwrap();
        deal_round(&mut tx, room_id, members, None, false)
            .await
            .unwrap();
        let reopened = DraftView::load(&mut tx, room_id, owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reopened.city_solo_user_id, four.city_solo_user_id);
        assert_eq!(reopened.city_solo_bonus_percent, Some(15));

        // A city forced during champion select must replace incompatible prepared cards,
        // including refresh slots, instead of simply changing the round's city.
        let blocked = [
            "v12_team_twin",
            "v3_team_pressure",
            "v15_average",
            "v15_scratch",
            "v5_team_duel",
            "v5_fun_date_tail",
        ];
        let solo_city = City::Isolated(owner, 4);
        for id in blocked {
            assert!(!solo_city.allows_card(&saved_card(&mut tx, id).await.unwrap()));
        }
        assert!(!City::LittleK.allows_card(&saved_card(&mut tx, "v15_scratch").await.unwrap()));
        assert!(solo_city.allows_card(&saved_card(&mut tx, "v12_team_theft").await.unwrap()));
        sqlx::query("UPDATE hex_rounds SET city_solo_user_id=NULL, isolated_city=0 WHERE id=?")
            .bind(reopened.id)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE hex_hands SET cards=? WHERE round_id=?")
            .bind(serde_json::to_string(&blocked).unwrap())
            .bind(reopened.id)
            .execute(&mut *tx)
            .await
            .unwrap();
        let mut party = Vec::new();
        for &user in &users {
            let puuid = format!("city-player-{user}");
            sqlx::query("UPDATE users SET puuid=? WHERE id=?")
                .bind(&puuid)
                .bind(user)
                .execute(&mut *tx)
                .await
                .unwrap();
            party.push(puuid);
        }
        sqlx::query("INSERT INTO city_test_draws (room_id) VALUES (?)")
            .bind(room_id)
            .execute(&mut *tx)
            .await
            .unwrap();
        let flow = Gameflow {
            champions: Default::default(),
            phase: GamePhase::ChampSelect,
            game_id: None,
            party_puuids: None,
            champ_select_id: Some("123".into()),
        };
        sync_party_draft(&mut tx, room_id, owner, &flow, &party)
            .await
            .unwrap();
        let new_round = latest_round(&mut tx, room_id).await.unwrap().unwrap();
        assert!(new_round.id > reopened.id && new_round.isolated_city);
        let hands: Vec<String> = sqlx::query_scalar("SELECT cards FROM hex_hands WHERE round_id=?")
            .bind(new_round.id)
            .fetch_all(&mut *tx)
            .await
            .unwrap();
        assert_eq!(hands.len(), 4);
        for cards in hands {
            let ids: Vec<String> = serde_json::from_str(&cards).unwrap();
            for id in ids {
                assert!(solo_city.allows_card(&saved_card(&mut tx, &id).await.unwrap()));
            }
        }
    }

    #[tokio::test]
    async fn queued_heartsteel_is_room_scoped_and_applies_to_one_real_draft() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("heartsteel-test.sqlite"))
            .await
            .unwrap();
        let owner = store
            .register("heartsteel_owner", "heartsteel_owner", "test")
            .await
            .unwrap()
            .id;
        let other = store
            .register("heartsteel_other", "heartsteel_other", "test")
            .await
            .unwrap()
            .id;
        store.create_room(owner).await.unwrap();
        store.create_room(other).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        let room_id = find_room(&mut tx, owner).await.unwrap().unwrap().id;
        let other_room_id = find_room(&mut tx, other).await.unwrap().unwrap().id;
        sqlx::query("UPDATE city_settings SET enabled=0")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("INSERT INTO city_test_draws (room_id, city_id) VALUES (?, 'heartsteel')")
            .bind(room_id)
            .execute(&mut *tx)
            .await
            .unwrap();

        deal_round(&mut tx, other_room_id, vec![other], None, false)
            .await
            .unwrap();
        assert!(
            latest_round(&mut tx, other_room_id)
                .await
                .unwrap()
                .unwrap()
                .shared_city
                .is_none()
        );
        deal_round(&mut tx, room_id, vec![owner], None, true)
            .await
            .unwrap();
        assert!(
            latest_round(&mut tx, room_id)
                .await
                .unwrap()
                .unwrap()
                .shared_city
                .is_none()
        );
        let forced = deal_round(&mut tx, room_id, vec![owner], None, false)
            .await
            .unwrap();
        assert_eq!(
            latest_round(&mut tx, room_id)
                .await
                .unwrap()
                .unwrap()
                .shared_city
                .as_deref(),
            Some(city::HEARTSTEEL_ID)
        );
        let triggered_at = latest_round(&mut tx, room_id)
            .await
            .unwrap()
            .unwrap()
            .city_music_at
            .unwrap();
        let reopened = deal_round(&mut tx, room_id, vec![owner], Some(forced), false)
            .await
            .unwrap();
        assert_eq!(
            latest_round(&mut tx, room_id)
                .await
                .unwrap()
                .unwrap()
                .city_music_at,
            Some(triggered_at)
        );
        assert_eq!(
            latest_round(&mut tx, room_id)
                .await
                .unwrap()
                .unwrap()
                .shared_city
                .as_deref(),
            Some(city::HEARTSTEEL_ID)
        );
        mark_party_round_started(&mut tx, owner).await.unwrap();
        let next = deal_round(&mut tx, room_id, vec![owner], None, false)
            .await
            .unwrap();
        assert!(next > reopened);
        assert!(
            latest_round(&mut tx, room_id)
                .await
                .unwrap()
                .unwrap()
                .shared_city
                .is_none()
        );
    }

    #[tokio::test]
    async fn little_k_music_timestamp_survives_redeal() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("little-k-music.sqlite"))
            .await
            .unwrap();
        let owner = store
            .register("little_k_host", "Host", "test")
            .await
            .unwrap()
            .id;
        store.create_room(owner).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        let room_id = find_room(&mut tx, owner).await.unwrap().unwrap().id;
        sqlx::query("UPDATE city_settings SET enabled=(id='littleK'), probability=100 WHERE id='littleK' OR enabled=1")
            .execute(&mut *tx).await.unwrap();
        let original = deal_round(&mut tx, room_id, vec![owner], None, false)
            .await
            .unwrap();
        let view = DraftView::load(&mut tx, room_id, owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(view.city, Some(city::LITTLE_K_ID));
        let timestamp = view.city_music_at.unwrap();
        deal_round(&mut tx, room_id, vec![owner], Some(original), false)
            .await
            .unwrap();
        let view = DraftView::load(&mut tx, room_id, owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(view.city_music_at, Some(timestamp));
    }

    #[tokio::test]
    async fn reopened_draft_keeps_only_the_new_quick_refine_rule() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("paused-city.sqlite"))
            .await
            .unwrap();
        let owner = store
            .register("quick_refine_host", "Host", "test")
            .await
            .unwrap()
            .id;
        store.create_room(owner).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        let room_id = find_room(&mut tx, owner).await.unwrap().unwrap().id;
        sqlx::query("UPDATE city_settings SET enabled=0")
            .execute(&mut *tx)
            .await
            .unwrap();
        let original = deal_round(&mut tx, room_id, vec![owner], None, false)
            .await
            .unwrap();
        sqlx::query("UPDATE hex_rounds SET burst_city=1 WHERE id=?")
            .bind(original)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert_eq!(
            latest_round(&mut tx, room_id)
                .await
                .unwrap()
                .unwrap()
                .shared_city
                .as_deref(),
            Some(city::QUICK_REFINE_ID)
        );

        let reopened = deal_round(&mut tx, room_id, vec![owner], Some(original), false)
            .await
            .unwrap();

        let round = latest_round(&mut tx, room_id).await.unwrap().unwrap();
        assert_eq!(round.id, reopened);
        assert!(round.shared_city.is_none());

        mark_party_round_started(&mut tx, room_id).await.unwrap();
        sqlx::query("UPDATE city_settings SET enabled=1, probability=100 WHERE id='quickRefine'")
            .execute(&mut *tx)
            .await
            .unwrap();
        let current = deal_round(&mut tx, room_id, vec![owner], None, false)
            .await
            .unwrap();
        let view = DraftView::load(&mut tx, room_id, owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(view.city, Some(city::QUICK_REFINE_ID));
        let redealt = deal_round(&mut tx, room_id, vec![owner], Some(current), false)
            .await
            .unwrap();
        let round = latest_round(&mut tx, room_id).await.unwrap().unwrap();
        assert_eq!(round.id, redealt);
        assert_eq!(
            round.shared_city.as_deref(),
            Some(city::QUICK_REFINE_STREAK_ID)
        );
        lock_selection(&mut tx, redealt, owner, 0, None, None, round.deadline_at)
            .await
            .unwrap();
        let matched = match_round(&mut tx, room_id, round.deadline_at)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(matched.city, Some(City::QuickRefineStreak));
    }

    #[tokio::test]
    async fn retired_objective_card_leaves_future_deals_but_preserves_existing_hands() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("retired.sqlite");
        let store = Store::open(&path).await.unwrap();
        // Recreate an installation with the previous active card and a saved hand.
        sqlx::query("DELETE FROM hex_catalog WHERE id='v2_convert_08_retired_v10'")
            .execute(&store.0)
            .await
            .unwrap();
        sqlx::query("UPDATE hex_catalog SET current=1 WHERE id='v2_convert_08_buff_v9'")
            .execute(&store.0)
            .await
            .unwrap();
        let user = store
            .register("retired_test", "测试", "test")
            .await
            .unwrap();
        store.create_room(user.id).await.unwrap();
        let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
            .bind(user.id)
            .fetch_one(&store.0)
            .await
            .unwrap();
        store
            .start_draft(
                user.id,
                StartDraft {
                    simulation: true,
                    manual: false,
                    room_code: code.clone(),
                    previous_round_id: None,
                },
            )
            .await
            .unwrap();
        let round_id: i64 = sqlx::query_scalar("SELECT max(id) FROM hex_rounds")
            .fetch_one(&store.0)
            .await
            .unwrap();
        let cards = serde_json::to_string(&[
            "v2_convert_08_buff_v9",
            "v2_tactic_01",
            "v2_tactic_02",
            "v2_tactic_03",
            "v2_tactic_04",
            "v2_tactic_05",
        ])
        .unwrap();
        sqlx::query("UPDATE hex_hands SET cards=?,selected_slot=0,locked_at=? WHERE round_id=?")
            .bind(&cards)
            .bind(now())
            .bind(round_id)
            .execute(&store.0)
            .await
            .unwrap();
        store.0.close().await;
        let store = Store::open(&path).await.unwrap();
        let active: i64 =
            sqlx::query_scalar("SELECT count(*) FROM hex_catalog WHERE current=1 AND enabled=1")
                .fetch_one(&store.0)
                .await
                .unwrap();
        assert_eq!(active, 86);
        let retired: (String, bool) = sqlx::query_as(
            "SELECT id,enabled FROM hex_catalog WHERE family='v2_convert_08' AND current=1",
        )
        .fetch_one(&store.0)
        .await
        .unwrap();
        assert_eq!(retired, ("v2_convert_08_retired_v10".into(), false));
        let saved: String = sqlx::query_scalar("SELECT cards FROM hex_hands WHERE round_id=?")
            .bind(round_id)
            .fetch_one(&store.0)
            .await
            .unwrap();
        assert_eq!(saved, cards);
        let mut connection = store.0.acquire().await.unwrap();
        let hands = locked_hands(&mut connection, round_id).await.unwrap();
        assert_eq!(hands[0].card_id, "v2_convert_08_buff_v9");
        assert_eq!(
            saved_card(&mut connection, &hands[0].card_id)
                .await
                .unwrap()
                .name,
            "目标打卡"
        );
        drop(connection);
        store
            .start_draft(
                user.id,
                StartDraft {
                    simulation: true,
                    manual: false,
                    room_code: code,
                    previous_round_id: Some(round_id),
                },
            )
            .await
            .unwrap();
        let future: String =
            sqlx::query_scalar("SELECT cards FROM hex_hands WHERE user_id=? AND round_id<>?")
                .bind(user.id)
                .bind(round_id)
                .fetch_one(&store.0)
                .await
                .unwrap();
        assert!(!future.contains("v2_convert_08"));
        // A later restart must not create versions repeatedly or re-enable it.
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM hex_catalog")
            .fetch_one(&store.0)
            .await
            .unwrap();
        store.0.close().await;
        let store = Store::open(&path).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hex_catalog")
                .fetch_one(&store.0)
                .await
                .unwrap(),
            count
        );
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM hex_catalog WHERE family='v2_convert_08' AND current=1 AND enabled=1").fetch_one(&store.0).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn match_round_honors_countdown_but_rejects_late_or_post_start_deals() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("countdown.sqlite"))
            .await
            .unwrap();
        let owner = store.register("timer", "房主", "test").await.unwrap();
        store.create_room(owner.id).await.unwrap();
        let room_id: i64 = sqlx::query_scalar("SELECT id FROM rooms WHERE owner_id=?")
            .bind(owner.id)
            .fetch_one(&store.0)
            .await
            .unwrap();
        let mut tx = store.room_write().await.unwrap();
        deal_round(&mut tx, room_id, vec![owner.id], None, false)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let began = now() - 200_000;
        let deadline = began + 20_000;
        sqlx::query("UPDATE hex_rounds SET deadline_at=?")
            .bind(deadline)
            .execute(&store.0)
            .await
            .unwrap();
        sqlx::query("UPDATE hex_hands SET selected_slot=0,locked_at=?")
            .bind(began + 13_212)
            .execute(&store.0)
            .await
            .unwrap();
        let mut connection = store.0.acquire().await.unwrap();
        assert!(
            match_round(&mut connection, room_id, began)
                .await
                .unwrap()
                .is_some()
        );
        sqlx::query("UPDATE hex_hands SET automatic=1,locked_at=?")
            .bind(deadline)
            .execute(&mut *connection)
            .await
            .unwrap();
        assert!(
            match_round(&mut connection, room_id, began)
                .await
                .unwrap()
                .is_some()
        );
        sqlx::query("UPDATE hex_hands SET locked_at=?")
            .bind(deadline + 1)
            .execute(&mut *connection)
            .await
            .unwrap();
        assert!(
            match_round(&mut connection, room_id, began)
                .await
                .unwrap()
                .is_none()
        );
        sqlx::query("UPDATE hex_rounds SET deadline_at=?")
            .bind(began + ROUND_MS + 1)
            .execute(&mut *connection)
            .await
            .unwrap();
        assert!(
            match_round(&mut connection, room_id, began)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn unique_cards_reserve_refreshes_validate_targets_and_serialize_competing_picks() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("unique.sqlite"))
            .await
            .unwrap();
        let mut users = Vec::new();
        for i in 0..4 {
            users.push(
                store
                    .register(&format!("unique_{i}"), &format!("玩家{i}"), "test")
                    .await
                    .unwrap()
                    .id,
            );
        }
        store.create_room(users[0]).await.unwrap();
        let room: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
            .bind(users[0])
            .fetch_one(&store.0)
            .await
            .unwrap();
        store.join_room(users[1], &room).await.unwrap();
        store.join_room(users[2], &room).await.unwrap();
        store
            .start_draft(
                users[0],
                StartDraft {
                    simulation: true,
                    manual: false,
                    room_code: room,
                    previous_round_id: None,
                },
            )
            .await
            .unwrap();
        let round: i64 = sqlx::query_scalar("SELECT max(id) FROM hex_rounds")
            .fetch_one(&store.0)
            .await
            .unwrap();
        let hands: Vec<String> = sqlx::query_scalar("SELECT cards FROM hex_hands WHERE round_id=?")
            .bind(round)
            .fetch_all(&store.0)
            .await
            .unwrap();
        let mut counts = HashMap::new();
        for hand in hands {
            let ids: Vec<String> = serde_json::from_str(&hand).unwrap();
            assert_eq!(ids.len(), 7);
            assert_eq!(
                ids.iter().collect::<std::collections::HashSet<_>>().len(),
                7
            );
            let mut connection = store.0.acquire().await.unwrap();
            for id in ids {
                if let Some(key) = saved_card(&mut connection, &id).await.unwrap().unique_key() {
                    *counts.entry(key.to_owned()).or_insert(0) += 1;
                }
            }
        }
        assert!(counts.values().all(|&n| n <= 1)); // Includes ALL reserved replacements.
        // Deliberately inject duplicate offers to exercise the server-side guard,
        // independently of normal dealing, which already prevents duplicates.
        let forced = serde_json::to_string(&[
            "v5_team_duel",
            "v5_fun_date_tail",
            "v2_tactic_01",
            "v2_tactic_02",
            "v2_tactic_03",
            "v2_tactic_04",
        ])
        .unwrap();
        sqlx::query("UPDATE hex_hands SET cards=? WHERE round_id=?")
            .bind(forced)
            .bind(round)
            .execute(&store.0)
            .await
            .unwrap();
        let pick = |target| CardAction {
            choice: None,
            round_id: round,
            slot: 0,
            card_id: "v5_team_duel".into(),
            target_user_id: target,
            predicted_damage: None,
        };
        for target in [None, Some(users[0]), Some(users[3])] {
            assert!(matches!(
                store.update_draft(users[0], pick(target), true).await,
                Err(StoreError::Draft(DraftError::InvalidTarget))
            ));
        }
        sqlx::query("UPDATE users SET puuid='unique-puuid' WHERE id=?")
            .bind(users[0])
            .execute(&store.0)
            .await
            .unwrap();
        sqlx::query("INSERT INTO collectors(user_id,token_hash,puuid,heartbeat_at,lcu_status,gameflow) VALUES(?,?,'unique-puuid',?,'ready',?)")
            .bind(users[0]).bind("e".repeat(64)).bind(now()).bind(r#"{"phase":"InProgress","gameId":"12345"}"#).execute(&store.0).await.unwrap();
        assert!(matches!(
            store
                .update_draft(users[0], pick(Some(users[1])), true)
                .await,
            Err(StoreError::Draft(DraftError::GameStarted))
        ));
        let short_deadline = now() + 2_000;
        sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
            .bind(short_deadline)
            .bind(round)
            .execute(&store.0)
            .await
            .unwrap();
        assert!(matches!(
            store
                .update_draft(users[0], pick(Some(users[1])), true)
                .await,
            Err(StoreError::Draft(DraftError::TargetPickRetry))
        ));
        let retry: (i64, i64, bool) = sqlx::query_as(
            "SELECT deadline_at,original_deadline_at,target_pick_retry_used FROM hex_rounds WHERE id=?",
        ).bind(round).fetch_one(&store.0).await.unwrap();
        assert!(retry.0 >= short_deadline + 27_000);
        assert_eq!((retry.1, retry.2), (short_deadline, true));
        assert!(matches!(
            store
                .update_draft(users[0], pick(Some(users[1])), true)
                .await,
            Err(StoreError::Draft(DraftError::GameStarted))
        ));
        let unchanged: i64 = sqlx::query_scalar("SELECT deadline_at FROM hex_rounds WHERE id=?")
            .bind(round)
            .fetch_one(&store.0)
            .await
            .unwrap();
        assert_eq!(unchanged, retry.0);
        sqlx::query("UPDATE collectors SET gameflow=NULL WHERE user_id=?")
            .bind(users[0])
            .execute(&store.0)
            .await
            .unwrap();
        let (a, b) = tokio::join!(
            store.update_draft(users[0], pick(Some(users[1])), true),
            store.update_draft(users[1], pick(Some(users[0])), true)
        );
        assert_ne!(a.is_ok(), b.is_ok());
        let (winner, other, error) = if a.is_ok() {
            (users[0], users[1], b)
        } else {
            (users[1], users[0], a)
        };
        assert!(matches!(
            error,
            Err(StoreError::Draft(DraftError::UniqueTaken))
        ));
        let target: i64 = sqlx::query_scalar(
            "SELECT target_user_id FROM hex_hands WHERE round_id=? AND user_id=?",
        )
        .bind(round)
        .bind(winner)
        .fetch_one(&store.0)
        .await
        .unwrap();
        assert_eq!(target, other);
        assert!(matches!(
            store.update_draft(winner, pick(Some(users[2])), true).await,
            Err(StoreError::Draft(DraftError::Closed))
        ));
        // Automatic picks never invent a duel target, and also respect uniqueness.
        sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
            .bind(now() - 1)
            .bind(round)
            .execute(&store.0)
            .await
            .unwrap();
        settle_expired(&store).await.unwrap();
        let mut connection = store.0.acquire().await.unwrap();
        let locked = locked_hands(&mut connection, round).await.unwrap();
        assert_eq!(locked.len(), 3);
        assert_eq!(
            locked
                .iter()
                .filter(|h| h.card_id == "v5_team_duel")
                .count(),
            1
        );
        assert!(
            locked
                .iter()
                .filter(|h| h.automatic)
                .all(|h| h.card_id != "v5_team_duel" && h.target_user_id.is_none())
        );
        assert!(
            locked
                .iter()
                .filter(|h| h.card_id == "v5_fun_date_tail")
                .count()
                <= 1
        );
    }

    #[tokio::test]
    async fn solo_drafts_do_not_deal_multiplayer_post_game_cards() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("solo.sqlite")).await.unwrap();
        let user = store.register("solo_unique", "单人", "test").await.unwrap();
        store.create_room(user.id).await.unwrap();
        let room = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
            .bind(user.id)
            .fetch_one(&store.0)
            .await
            .unwrap();
        store
            .start_draft(
                user.id,
                StartDraft {
                    simulation: true,
                    manual: false,
                    room_code: room,
                    previous_round_id: None,
                },
            )
            .await
            .unwrap();
        let hand: String = sqlx::query_scalar("SELECT cards FROM hex_hands WHERE user_id=?")
            .bind(user.id)
            .fetch_one(&store.0)
            .await
            .unwrap();
        let mut connection = store.0.acquire().await.unwrap();
        for id in serde_json::from_str::<Vec<String>>(&hand).unwrap() {
            let card = saved_card(&mut connection, &id).await.unwrap();
            let rule = card.rule.as_ref().expect("dealt card has a rule");
            // Damage prediction can award a personal bonus without a teammate.
            assert!(
                !matches!(rule, crate::hex_rules::Rule::PostGame { .. })
                    || rule.uses_damage_prediction(),
                "solo hand contains multiplayer card {id}"
            );
        }
    }

    #[tokio::test]
    async fn personal_unique_cards_reject_duplicate_picks_and_remain_unique_on_timeout() {
        for card_id in ["v9_fun_underdog", "v14_tactic_no_items_eight"] {
            assert_unique_personal_pick(card_id).await;
        }
    }

    async fn assert_unique_personal_pick(card_id: &str) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("unique-personal.sqlite"))
            .await
            .unwrap();
        let a = store.register("weak_a", "甲", "test").await.unwrap();
        let b = store.register("weak_b", "乙", "test").await.unwrap();
        store.create_room(a.id).await.unwrap();
        let code: String = sqlx::query_scalar("SELECT code FROM rooms WHERE owner_id=?")
            .bind(a.id)
            .fetch_one(&store.0)
            .await
            .unwrap();
        store.join_room(b.id, &code).await.unwrap();
        store
            .start_draft(
                a.id,
                StartDraft {
                    simulation: true,
                    manual: false,
                    room_code: code,
                    previous_round_id: None,
                },
            )
            .await
            .unwrap();
        let round_id: i64 = sqlx::query_scalar("SELECT max(id) FROM hex_rounds")
            .fetch_one(&store.0)
            .await
            .unwrap();
        let forced = serde_json::to_string(&[
            card_id,
            "v2_tactic_01",
            "v2_tactic_02",
            "v2_tactic_03",
            "v2_tactic_04",
            "v2_tactic_05",
        ])
        .unwrap();
        sqlx::query("UPDATE hex_hands SET cards=? WHERE round_id=?")
            .bind(forced)
            .bind(round_id)
            .execute(&store.0)
            .await
            .unwrap();
        let pick = || CardAction {
            choice: None,
            round_id,
            slot: 0,
            card_id: card_id.into(),
            target_user_id: None,
            predicted_damage: None,
        };
        let (first, second) = tokio::join!(
            store.update_draft(a.id, pick(), true),
            store.update_draft(b.id, pick(), true)
        );
        assert_ne!(first.is_ok(), second.is_ok());
        assert!(matches!(
            first.err().or_else(|| second.err()),
            Some(StoreError::Draft(DraftError::UniqueTaken))
        ));
        sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
            .bind(now() - 1)
            .bind(round_id)
            .execute(&store.0)
            .await
            .unwrap();
        settle_expired(&store).await.unwrap();
        let mut connection = store.0.acquire().await.unwrap();
        let locked = locked_hands(&mut connection, round_id).await.unwrap();
        assert_eq!(locked.len(), 2);
        assert_eq!(locked.iter().filter(|h| h.card_id == card_id).count(), 1);
    }
}
