use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, SqliteConnection};

use crate::{
    collector::room_collector,
    draft::match_round,
    history::{MatchDetail, PlayerCard, PublicPlayer},
    match_review::{ReviewContext, ReviewRequest},
    settlement::{Entrant, settle_with_extras},
    round_effects::{self, Claim, RoundExtras},
    store::{Store, StoreError, find_room, find_viewed_room, now},
};

pub(crate) const DAMAGE: &str = "totalDamageDealtToChampions";
pub(crate) const SIMULATION_PLATFORM: &str = "SIMULATION";
// The client scoreboard plus verified event stats can exceed 128 fields per player.
const ROOM_PLAYER_STAT_LIMIT: usize = 160;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchReport {
    pub room_code: String,
    pub platform_id: String,
    pub game_id: String,
    pub started_at: i64,
    pub game_duration: i64,
    pub game_mode: String,
    pub map_id: i64,
    pub queue_id: Option<i64>,
    pub winning_team_id: Option<i64>,
    pub team_towers: Option<[i64; 2]>,
    pub players: Vec<Player>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    pub(crate) participant_id: i64,
    pub(crate) puuid: String,
    pub(crate) game_name: String,
    pub(crate) champion_id: i64,
    pub(crate) team_id: i64,
    pub(crate) stats: BTreeMap<String, i64>,
}

impl MatchReport {
    pub fn valid(&self) -> bool {
        let plausible_end = self
            .game_duration
            .checked_mul(1000)
            .and_then(|ms| self.started_at.checked_add(ms))
            .is_some_and(|end| end <= now() + 300_000);
        if self.platform_id.is_empty()
            || self.platform_id.len() > 24
            || !self
                .platform_id
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
            || self.game_id.parse::<u64>().is_err()
            || self.game_id.len() > 20
            || !self.game_id.bytes().all(|byte| byte.is_ascii_digit())
            || self.game_id.starts_with('0')
            || self.game_mode.is_empty()
            || self.game_mode.len() > 48
            || self.started_at <= 0
            || !(1..=86_400).contains(&self.game_duration)
            || !plausible_end
            || self.map_id <= 0
            || self.queue_id.is_some_and(|id| id < 0)
            || self
                .team_towers
                .is_some_and(|towers| towers.iter().any(|&value| value < 0))
            || self
                .winning_team_id
                .is_some_and(|team| !matches!(team, 100 | 200))
            || self.players.len() != 10
        {
            return false;
        }
        let mut participant_ids = HashSet::new();
        let mut puuids = HashSet::new();
        let mut blue_count = 0;
        for player in &self.players {
            if !(1..=10).contains(&player.participant_id)
                || !participant_ids.insert(player.participant_id)
                || !crate::collector::valid_puuid(&player.puuid)
                || !puuids.insert(&player.puuid)
                || player.game_name.trim().is_empty()
                || player.game_name.chars().count() > 128
                || player.champion_id <= 0
                || !matches!(player.team_id, 100 | 200)
                || !player.stats.contains_key(DAMAGE)
                || player.stats.len() > ROOM_PLAYER_STAT_LIMIT
                || player
                    .stats
                    .iter()
                    .any(|(key, value)| key.is_empty() || key.len() > 80 || *value < 0)
            {
                return false;
            }
            blue_count += usize::from(player.team_id == 100);
        }
        blue_count == 5
    }
}

#[derive(FromRow, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemberSnapshot {
    pub user_id: i64,
    pub nickname: String,
    pub riot_id: String,
    pub puuid: String,
}

#[derive(Serialize)]
pub struct ReportReceipt {
    pub duplicate: bool,
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomGame {
    room_code: String,
    #[serde(skip)]
    room_key: String,
    platform_id: String,
    game_id: String,
    room_team_id: i64,
    started_at: i64,
    duration: i64,
    queue_id: Option<i64>,
    game_mode: String,
    #[serde(skip)]
    winning_team_id: Option<i64>,
    #[serde(skip)]
    member_snapshot: String,
    #[serde(skip)]
    hex_result: Option<String>,
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomGameSummary {
    platform_id: String,
    game_id: String,
    room_team_id: i64,
    started_at: i64,
    duration: i64,
    queue_id: Option<i64>,
    game_mode: String,
    champion_id: i64,
    win: Option<bool>,
    room_code: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct RoomGamesPage {
    items: Vec<RoomGameSummary>,
    total: i64,
    page: i64,
}

#[derive(Serialize)]
pub(crate) struct MatchHistoryPage {
    #[serde(flatten)]
    games: RoomGamesPage,
    queues: Vec<HistoryQueue>,
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryQueue {
    queue_id: i64,
    game_mode: String,
}

#[derive(FromRow)]
struct SavedPlayer {
    participant_id: i64,
    puuid: String,
    game_name: String,
    champion_id: i64,
    team_id: i64,
    stats_json: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomGameDetail {
    #[serde(flatten)]
    game: RoomGame,
    player: Option<PlayerCard>,
    players: Vec<PublicPlayer>,
    settlement: Option<Value>,
    can_review: bool,
    room_members: Vec<PublicMatchMember>,
    reactions: Vec<MatchReaction>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PublicMatchMember {
    nickname: String,
    riot_id: String,
    own: bool,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum MatchHistoryDetail {
    Room(Box<RoomGameDetail>),
    Personal(MatchDetail),
}

const ROOM_GAMES: &str =
    "SELECT r.room_code, r.room_key, g.platform_id, g.game_id, g.started_at, g.duration_seconds AS duration,
    g.queue_id, g.game_mode, g.winning_team_id, r.owner_player_team_id AS room_team_id, r.member_snapshot, r.hex_result
    FROM room_match r JOIN match g USING (platform_id, game_id)";

// Match membership is based on the saved roster. Account changes or leaving a room
// do not change access to games the user already played.
const MATCH_HISTORY: &str = "
    WITH room_games AS (
        SELECT g.platform_id, g.game_id, g.started_at, g.duration_seconds AS duration,
               g.queue_id, g.game_mode, p.champion_id, g.winning_team_id = p.team_id AS win,
               r.owner_player_team_id AS room_team_id, r.room_code,
               row_number() OVER (PARTITION BY g.platform_id, g.game_id
                                  ORDER BY r.hex_result IS NOT NULL DESC, r.rowid DESC) AS choice
        FROM room_match r JOIN match g USING (platform_id, game_id)
        JOIN json_each(r.member_snapshot) m
        JOIN match_player p ON p.platform_id=g.platform_id AND p.game_id=g.game_id
                            AND p.puuid=json_extract(m.value,'$.puuid')
        WHERE json_extract(m.value,'$.userId')=?1
    ), games AS (
        SELECT platform_id, game_id, started_at, duration, queue_id, game_mode,
               champion_id, win, room_team_id, room_code
        FROM room_games WHERE choice=1
        UNION ALL
        SELECT h.platform_id, h.game_id, h.started_at, json_extract(h.details,'$.duration'),
               json_extract(h.details,'$.queueId'), json_extract(h.details,'$.gameMode'),
               json_extract(p.value,'$.championId'), json_extract(p.value,'$.win'),
               json_extract(p.value,'$.teamId'), NULL
        FROM official_history h JOIN users u ON u.id=h.user_id AND u.puuid=h.puuid
        JOIN json_each(h.details,'$.players') p
        WHERE h.user_id=?1 AND json_extract(p.value,'$.puuid')=h.puuid
          AND NOT EXISTS (SELECT 1 FROM room_games r WHERE r.platform_id=h.platform_id AND r.game_id=h.game_id)
    )";

const MY_ROOM_GAMES: &str = "FROM room_match r
    JOIN match g USING (platform_id, game_id)
    JOIN match_player p USING (platform_id, game_id)
    WHERE r.room_key = ? AND EXISTS (
        SELECT 1 FROM json_each(r.member_snapshot) member
        WHERE json_extract(member.value, '$.userId') = ?
          AND json_extract(member.value, '$.puuid') = p.puuid
    )";

// Simulations are generated at the moment they end.
const ROOM_GAME_ORDER: &str = "ORDER BY CASE WHEN g.platform_id = 'SIMULATION'
    THEN g.started_at + g.duration_seconds * 1000 ELSE g.started_at END DESC, g.game_id DESC";

fn decode<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, sqlx::Error> {
    serde_json::from_str(raw).map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

pub(crate) async fn previous_damage(
    connection: &mut SqliteConnection,
    puuid: &str,
    started_at: i64,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT damage FROM (
            SELECT g.started_at, p.champion_damage AS damage
            FROM match_player p JOIN match g USING (platform_id, game_id)
            WHERE p.puuid = ? AND g.started_at < ? AND g.platform_id <> ?
            UNION ALL
            SELECT h.started_at, json_extract(p.value, '$.stats.totalDamageDealtToChampions')
            FROM official_history h, json_each(h.details, '$.players') p
            WHERE h.started_at < ? AND json_extract(p.value, '$.puuid') = ?
        ) WHERE typeof(damage) = 'integer' AND damage >= 0
        ORDER BY started_at DESC, damage DESC LIMIT 1",
    )
    .bind(puuid)
    .bind(started_at)
    .bind(SIMULATION_PLATFORM)
    .bind(started_at)
    .bind(puuid)
    .fetch_optional(connection)
    .await
}

pub(crate) async fn save_scoreboard(
    connection: &mut SqliteConnection,
    report: &MatchReport,
) -> Result<bool, sqlx::Error> {
    let inserted =
        sqlx::query("INSERT INTO match VALUES (?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING")
            .bind(&report.platform_id)
            .bind(&report.game_id)
            .bind(report.started_at)
            .bind(report.game_duration)
            .bind(&report.game_mode)
            .bind(report.map_id)
            .bind(report.queue_id)
            .bind(report.winning_team_id)
            .execute(&mut *connection)
            .await?
            .rows_affected();
    if inserted == 1 {
        for player in &report.players {
            let stats =
                serde_json::to_string(&player.stats).expect("integer stats can be serialized");
            sqlx::query("INSERT INTO match_player VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
                .bind(&report.platform_id)
                .bind(&report.game_id)
                .bind(&player.puuid)
                .bind(player.participant_id)
                .bind(&player.game_name)
                .bind(player.champion_id)
                .bind(player.team_id)
                .bind(player.stats[DAMAGE])
                .bind(stats)
                .execute(&mut *connection)
                .await?;
        }
    }
    Ok(inserted == 1)
}

pub(crate) async fn attach_room_game(
    connection: &mut SqliteConnection,
    room_key: &str,
    report: &MatchReport,
    owner_team: i64,
    members: &[MemberSnapshot],
    round_id: Option<i64>,
    hex_result: Option<&str>,
) -> Result<(), sqlx::Error> {
    let snapshot = serde_json::to_string(members).expect("member snapshot can be serialized");
    sqlx::query("INSERT INTO room_match
        (room_key, room_code, platform_id, game_id, owner_player_team_id, member_snapshot, hex_round_id, hex_result)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(room_key)
        .bind(&report.room_code)
        .bind(&report.platform_id)
        .bind(&report.game_id)
        .bind(owner_team)
        .bind(snapshot)
        .bind(round_id)
        .bind(hex_result)
        .execute(connection)
        .await?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LatestRoomGame {
    platform_id: String,
    game_id: String,
    participants: BTreeMap<i64, i64>,
    reactions: Vec<MatchReaction>,
}

#[derive(Deserialize, sqlx::Type)]
#[serde(rename_all = "camelCase")]
#[sqlx(type_name = "TEXT", rename_all = "camelCase")]
enum ReactionKind { Rose, Egg, Seal, Pardon, Pan, Fireworks }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReactionRequest {
    room_code: String,
    target_user_id: i64,
    kind: ReactionKind,
    amount: i64,
}

impl ReactionRequest {
    pub(crate) fn valid_amount(&self) -> bool {
        matches!(self.amount, 1 | 10 | 20)
    }
}

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct MatchReaction {
    participant_id: i64,
    kind: String,
    count: i64,
    last_at: i64,
    sender_id: i64,
    sender: Option<String>,
}

async fn match_reactions(
    connection: &mut SqliteConnection, room_key: &str, platform: &str, game_id: &str,
) -> Result<Vec<MatchReaction>, sqlx::Error> {
    // SQLite takes the sender from the row with MAX(last_at). Keep polling payloads bounded per target and kind.
    sqlx::query_as(
        "SELECT participant_id, kind, SUM(amount) AS count, MAX(last_at) AS last_at, r.user_id AS sender_id, u.nickname AS sender
         FROM room_match_reactions r LEFT JOIN users u ON u.id=r.user_id
         WHERE room_key=? AND platform_id=? AND game_id=?
         GROUP BY participant_id, kind ORDER BY last_at DESC, kind",
    ).bind(room_key).bind(platform).bind(game_id).fetch_all(connection).await
}

pub(crate) async fn latest_room_game(
    connection: &mut SqliteConnection,
    room_key: &str,
) -> Result<Option<LatestRoomGame>, sqlx::Error> {
    let latest: Option<(String, String, String)> = sqlx::query_as(&format!(
        "SELECT platform_id, game_id, (
            SELECT json_group_object(json_extract(m.value,'$.userId'), p.participant_id)
            FROM json_each(latest.member_snapshot) m JOIN match_player p
              ON p.platform_id=latest.platform_id AND p.game_id=latest.game_id
             AND p.puuid=json_extract(m.value,'$.puuid') AND p.team_id=latest.owner_player_team_id
         ) AS participants FROM (
            SELECT g.platform_id, g.game_id, r.member_snapshot, r.owner_player_team_id
            FROM room_match r JOIN match g USING (platform_id, game_id)
            WHERE r.room_key = ? {ROOM_GAME_ORDER} LIMIT 1
         ) latest"
    ))
    .bind(room_key)
    .fetch_optional(&mut *connection).await?;
    let Some((platform_id, game_id, roster)) = latest else { return Ok(None) };
    let reactions = match_reactions(connection, room_key, &platform_id, &game_id).await?;
    Ok(Some(LatestRoomGame { platform_id, game_id, participants: decode(&roster)?, reactions }))
}

impl Store {
    pub(crate) async fn send_reaction(
        &self, user_id: i64, platform: &str, game_id: &str, request: ReactionRequest,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_viewed_room(&mut tx, user_id).await?.ok_or(StoreError::RoomMissing)?;
        if room.code != request.room_code || user_id == request.target_user_id
            || !find_room(&mut tx, request.target_user_id).await?.is_some_and(|target| target.key == room.key)
        {
            return Err(StoreError::ReactionClosed);
        }
        let latest = latest_room_game(&mut tx, &room.key).await?
            .filter(|game| game.platform_id == platform && game.game_id == game_id)
            .ok_or(StoreError::ReactionClosed)?;
        let participant = latest.participants.get(&request.target_user_id).ok_or(StoreError::ReactionClosed)?;
        let timestamp = now();
        let cooling: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM room_match_reactions WHERE room_key=? AND platform_id=?
             AND game_id=? AND user_id=? AND last_at>?)",
        ).bind(&room.key).bind(platform).bind(game_id).bind(user_id).bind(timestamp - 2000)
            .fetch_one(&mut *tx).await?;
        if cooling { return Err(StoreError::ReactionCooldown); }
        sqlx::query(
            "INSERT INTO room_match_reactions(room_key,platform_id,game_id,user_id,participant_id,kind,amount,last_at)
             VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(room_key,platform_id,game_id,user_id,participant_id,kind)
             DO UPDATE SET amount=amount+excluded.amount,last_at=excluded.last_at",
        ).bind(&room.key).bind(platform).bind(game_id).bind(user_id).bind(participant)
            .bind(request.kind).bind(request.amount).bind(timestamp).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[derive(Serialize)]
pub(crate) struct RoomDamageLeaders {
    highest: DamageLeaders,
    lowest: DamageLeaders,
}

#[derive(Default, Serialize)]
struct DamageLeaders {
    count: i64,
    players: Vec<String>,
}

impl DamageLeaders {
    fn consider(&mut self, nickname: &str, count: i64) {
        if count > self.count {
            self.count = count;
            self.players.clear();
        }
        if count > 0 && count == self.count {
            self.players.push(nickname.to_owned());
        }
    }
}

pub(crate) async fn room_damage_leaders(
    connection: &mut SqliteConnection,
    room_key: &str,
) -> Result<RoomDamageLeaders, sqlx::Error> {
    // Resolve settlement rows through the saved roster, independent of current membership.
    let totals: Vec<(String, i64, i64)> = sqlx::query_as(
        "WITH scores AS (
            SELECT r.platform_id, r.game_id,
                   json_extract(member.value, '$.userId') AS user_id,
                   json_extract(result.value, '$.adjustedDamage') AS damage,
                   COALESCE(json_type(result.value, '$.cityAward') = 'object', 0) AS city_priority
            FROM room_match r
            JOIN match_player p ON p.platform_id = r.platform_id AND p.game_id = r.game_id
                AND p.team_id = r.owner_player_team_id
            JOIN json_each(r.member_snapshot) member ON json_extract(member.value, '$.puuid') = p.puuid
            JOIN json_each(r.hex_result, '$.players') result
                ON json_extract(result.value, '$.participantId') = p.participant_id
            WHERE r.room_key = ? AND r.platform_id <> ?
              AND json_type(result.value, '$.adjustedDamage') = 'integer'
              AND COALESCE(json_extract(result.value, '$.excludedFromRanking'), 0) = 0
              AND json_type(r.hex_result, '$.reviewContext') IS NULL
        ), ranked AS (
            SELECT user_id, COUNT(*) OVER game AS players,
                   RANK() OVER (game ORDER BY city_priority DESC, damage DESC) AS highest,
                   RANK() OVER (game ORDER BY city_priority, damage) AS lowest
            FROM scores
            WINDOW game AS (PARTITION BY platform_id, game_id)
        )
        SELECT u.nickname, SUM(highest = 1), SUM(lowest = 1)
        FROM ranked JOIN users u ON u.id = ranked.user_id
        WHERE players >= 2
        GROUP BY u.id
        ORDER BY u.id",
    )
    .bind(room_key)
    .bind(SIMULATION_PLATFORM)
    .fetch_all(connection)
    .await?;

    let mut leaders = RoomDamageLeaders {
        highest: DamageLeaders::default(),
        lowest: DamageLeaders::default(),
    };
    for (nickname, highest, lowest) in totals {
        leaders.highest.consider(&nickname, highest);
        leaders.lowest.consider(&nickname, lowest);
    }
    Ok(leaders)
}

impl Store {
    pub async fn room_games(&self, user_id: i64) -> Result<Vec<RoomGameSummary>, StoreError> {
        Ok(self.room_game_list(user_id, 1, 50).await?.items)
    }

    pub(crate) async fn room_games_page(
        &self,
        user_id: i64,
        page: i64,
    ) -> Result<RoomGamesPage, StoreError> {
        self.room_game_list(user_id, page, 10).await
    }

    async fn room_game_list(
        &self,
        user_id: i64,
        page: i64,
        page_size: i64,
    ) -> Result<RoomGamesPage, StoreError> {
        let mut tx = self.0.begin().await?;
        let room = find_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) {MY_ROOM_GAMES}"))
            .bind(&room.key)
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
        let page = page.clamp(1, ((total + page_size - 1) / page_size).max(1));
        let items = sqlx::query_as(&format!(
            "SELECT g.platform_id, g.game_id, r.owner_player_team_id AS room_team_id,
                    g.started_at, g.duration_seconds AS duration, g.queue_id, g.game_mode,
                    p.champion_id, g.winning_team_id = p.team_id AS win, r.room_code
             {MY_ROOM_GAMES} {ROOM_GAME_ORDER}, g.platform_id LIMIT ? OFFSET ?"
        ))
        .bind(&room.key)
        .bind(user_id)
        .bind(page_size)
        .bind((page - 1) * page_size)
        .fetch_all(&mut *tx)
        .await?;
        Ok(RoomGamesPage { items, total, page })
    }

    pub(crate) async fn match_history_page(
        &self,
        user_id: i64,
        page: i64,
        queue: Option<i64>,
    ) -> Result<MatchHistoryPage, StoreError> {
        let mut tx = self.0.begin().await?;
        let total: i64 = sqlx::query_scalar(&format!(
            "{MATCH_HISTORY} SELECT count(*) FROM games WHERE (?2 IS NULL OR queue_id=?2)"
        )).bind(user_id).bind(queue).fetch_one(&mut *tx).await?;
        let page_size = 10;
        let page = page.clamp(1, ((total + page_size - 1) / page_size).max(1));
        let items = sqlx::query_as(&format!(
            "{MATCH_HISTORY} SELECT * FROM games WHERE (?2 IS NULL OR queue_id=?2)
             ORDER BY CASE WHEN platform_id='SIMULATION' THEN started_at + duration * 1000
                           ELSE started_at END DESC, game_id DESC, platform_id
             LIMIT ?3 OFFSET ?4"
        )).bind(user_id).bind(queue).bind(page_size).bind((page - 1) * page_size)
          .fetch_all(&mut *tx).await?;
        let queues = sqlx::query_as(&format!(
            "{MATCH_HISTORY} SELECT queue_id, min(game_mode) AS game_mode
             FROM games WHERE queue_id IS NOT NULL GROUP BY queue_id ORDER BY queue_id"
        )).bind(user_id).fetch_all(&mut *tx).await?;
        Ok(MatchHistoryPage { games: RoomGamesPage { items, total, page }, queues })
    }

    pub(crate) async fn match_history_detail(
        &self,
        user_id: i64,
        platform: &str,
        game_id: &str,
    ) -> Result<Option<MatchHistoryDetail>, StoreError> {
        let mut tx = self.0.begin().await?;
        let game: Option<RoomGame> = sqlx::query_as(&format!(
            "{ROOM_GAMES} WHERE r.platform_id=? AND r.game_id=? AND EXISTS (
                SELECT 1 FROM json_each(r.member_snapshot) m WHERE json_extract(m.value,'$.userId')=?
             ) ORDER BY r.hex_result IS NOT NULL DESC, r.rowid DESC LIMIT 1"
        )).bind(platform).bind(game_id).bind(user_id).fetch_optional(&mut *tx).await?;
        if let Some(game) = game {
            let owner = find_room(&mut tx, user_id).await?
                .is_some_and(|room| room.key == game.room_key && room.owner_id == user_id);
            let detail = Self::load_room_game(&mut tx, game, user_id, owner).await?;
            return Ok(Some(MatchHistoryDetail::Room(Box::new(detail))));
        }
        tx.commit().await?;
        Ok(self.history_detail(user_id, platform, game_id).await?.map(MatchHistoryDetail::Personal))
    }

    pub async fn room_game(
        &self,
        user_id: i64,
        platform: &str,
        game_id: &str,
    ) -> Result<Option<RoomGameDetail>, StoreError> {
        let mut tx = self.0.begin().await?;
        let room = find_viewed_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        let game: Option<RoomGame> = sqlx::query_as(&format!(
            "{ROOM_GAMES} WHERE r.room_key = ? AND r.platform_id = ? AND r.game_id = ?"
        ))
        .bind(&room.key)
        .bind(platform)
        .bind(game_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(game) = game else { return Ok(None) };
        Ok(Some(Self::load_room_game(&mut tx, game, user_id, room.owner_id == user_id).await?))
    }

    async fn load_room_game(
        connection: &mut SqliteConnection,
        game: RoomGame,
        user_id: i64,
        owner: bool,
    ) -> Result<RoomGameDetail, StoreError> {
        let members: Vec<MemberSnapshot> = decode(&game.member_snapshot)?;
        let own = members.iter().find(|member| member.user_id == user_id);
        let rows: Vec<SavedPlayer> = sqlx::query_as(
            "SELECT participant_id, puuid, game_name, champion_id, team_id, stats_json
             FROM match_player WHERE platform_id = ? AND game_id = ? ORDER BY participant_id",
        )
        .bind(&game.platform_id)
        .bind(&game.game_id)
        .fetch_all(&mut *connection)
        .await?;
        let participant_by_user: std::collections::BTreeMap<_, _> = members.iter().filter_map(|member| {
            rows.iter().find(|row| row.puuid == member.puuid).map(|row| (member.user_id, row.participant_id))
        }).collect();
        let players = rows
            .into_iter()
            .map(|row| {
                Ok(PublicPlayer {
                    participant_id: row.participant_id,
                    team_id: row.team_id,
                    riot_id: row.game_name,
                    champion_id: row.champion_id,
                    spells: Vec::new(),
                    win: game.winning_team_id.map(|team| team == row.team_id),
                    stats: decode(&row.stats_json)?,
                    own: own.is_some_and(|member| member.puuid == row.puuid),
                })
            })
            .collect::<Result<Vec<_>, sqlx::Error>>()?;
        let player = players
            .iter()
            .find(|player| player.own)
            .map(|player| PlayerCard {
                champion_id: player.champion_id,
                win: player.win,
                stats: player.stats.clone(),
            });
        let mut settlement: Option<Value> = game.hex_result.as_deref().map(decode).transpose()?;
        if settlement.as_ref().is_some_and(|s| s["city"] == "shuffle" && s["players"].as_array().is_some_and(|rows| rows.iter().any(|row| row["postGame"]["story"]["shuffleTransfer"].is_null()))) {
            let round: Option<i64> = sqlx::query_scalar("SELECT h.id FROM room_match r JOIN hex_rounds h ON h.id=r.hex_round_id WHERE r.room_key=? AND r.platform_id=? AND r.game_id=?")
                .bind(&game.room_key).bind(&game.platform_id).bind(&game.game_id).fetch_optional(&mut *connection).await?;
            if let Some(round) = round {
                let state = crate::adventure::load(connection, round).await?;
                if let Some(result_rows) = settlement.as_mut().and_then(|s| s["players"].as_array_mut()) {
                    for transfer in &state.transfers {
                        let Some(member) = members.iter().find(|m| m.user_id == transfer.user_id) else { continue };
                        let Some(&participant_id) = participant_by_user.get(&member.user_id) else { continue };
                        let Some(row) = result_rows.iter_mut().find(|r| r["participantId"] == participant_id) else { continue };
                        if !row["postGame"]["story"]["shuffleTransfer"].is_null() { continue; }
                        let mut transfer = transfer.clone();
                        transfer.nickname = member.nickname.clone();
                        if let Some(from) = members.iter().find(|m| m.user_id == transfer.from_user_id) { transfer.from_nickname = from.nickname.clone(); }
                        if let Some(to) = members.iter().find(|m| m.user_id == transfer.to_user_id) { transfer.to_nickname = to.nickname.clone(); }
                        row["postGame"]["story"]["shuffleTransfer"] = serde_json::to_value(transfer).expect("transfer metadata");
                    }
                }
            }
        }
        let has_context = settlement.as_mut().and_then(Value::as_object_mut)
            .and_then(|value| value.remove("reviewContext")).is_some();
        let can_review = has_context && owner;
        if let Some(rows) = settlement.as_mut().and_then(|value| value["players"].as_array_mut()) {
            for row in rows {
                if let Some(vote) = row.get_mut("claimVote") {
                    let can_vote = vote["pending"] == true && vote["voters"].as_array().is_some_and(|voters|
                        voters.iter().any(|voter| voter["userId"] == user_id && voter["approved"].is_null()));
                    vote["canVote"] = Value::Bool(can_vote);
                    vote["serverNow"] = Value::from(now());
                }
            }
        }
        let room_members = members.into_iter().map(|member| PublicMatchMember {
            nickname: member.nickname,
            riot_id: member.riot_id,
            own: member.user_id == user_id,
        }).collect();
        let reactions = match_reactions(connection, &game.room_key, &game.platform_id, &game.game_id).await?;
        Ok(RoomGameDetail {
            reactions,
            game,
            player,
            players,
            settlement,
            can_review,
            room_members,
        })
    }

    pub(crate) async fn review_match(
        &self,
        user_id: i64,
        platform: &str,
        game_id: &str,
        request: ReviewRequest,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_room(&mut tx, user_id).await?.ok_or(StoreError::RoomMissing)?;
        if room.owner_id != user_id {
            return Err(StoreError::ReviewForbidden);
        }
        let saved: Option<String> = sqlx::query_scalar(
            "SELECT hex_result FROM room_match WHERE room_key=? AND platform_id=? AND game_id=?",
        )
        .bind(&room.key).bind(platform).bind(game_id).fetch_optional(&mut *tx).await?.flatten();
        let Some(saved) = saved else { return Err(StoreError::ReviewClosed); };
        let mut settlement: Value = decode(&saved)?;
        let pending = settlement["players"].as_array().is_some_and(|rows| rows.iter().any(|row| {
            row["participantId"].as_i64() == Some(request.participant_id)
                && row["manualReview"].as_str() == Some("pending")
        }));
        if !pending {
            return Err(StoreError::ReviewClosed);
        }
        let mut context: ReviewContext = serde_json::from_value(settlement["reviewContext"].take())
            .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
        context.decisions.insert(request.participant_id, request.approved);
        replay_settlement(&mut tx, &room.key, &room.code, platform, game_id, &context).await?;
        tx.commit().await?;
        Ok(())
    }

    pub(crate) async fn claim_vote(&self, user_id: i64, platform: &str, game_id: &str, approved: bool) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let active: Option<(String, String, String)> = sqlx::query_as(
            "SELECT v.room_key, rm.room_code, rm.hex_result FROM match_claim_votes v
             JOIN room_match rm USING(room_key, platform_id, game_id)
             WHERE v.platform_id=? AND v.game_id=? AND v.deadline>?
               AND EXISTS(SELECT 1 FROM json_each(rm.member_snapshot) member WHERE json_extract(member.value,'$.userId')=?)
             ORDER BY v.deadline DESC LIMIT 1",
        ).bind(platform).bind(game_id).bind(now()).bind(user_id).fetch_optional(&mut *tx).await?;
        let Some((room_key, room_code, body)) = active else { return Err(StoreError::ClaimClosed); };
        let mut context = saved_review_context(&body)?;
        let Some(claim) = context.extras.claim.as_mut() else { return Err(StoreError::ClaimClosed); };
        if claim.closed || claim.deadline <= now() { return Err(StoreError::ClaimClosed); }
        let Some(vote) = claim.votes.get_mut(&user_id) else { return Err(StoreError::ClaimForbidden); };
        if vote.is_some() { return Err(StoreError::ClaimClosed); }
        *vote = Some(approved);
        if claim.votes.values().all(Option::is_some) { claim.closed = true; }
        replay_settlement(&mut tx, &room_key, &room_code, platform, game_id, &context).await?;
        if context.extras.claim.as_ref().is_some_and(|claim| claim.closed) {
            remove_claim(&mut tx, &room_key, platform, game_id).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub(crate) async fn finalize_due_claims(&self) -> Result<(), sqlx::Error> {
        let deadline = now();
        let keys: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT room_key, platform_id, game_id FROM match_claim_votes WHERE deadline<=? ORDER BY deadline LIMIT 10",
        ).bind(deadline).fetch_all(&self.0).await?;
        for (room_key, platform, game_id) in keys {
            let mut tx = self.room_write().await?;
            let active: Option<(String, String)> = sqlx::query_as(
                "SELECT rm.room_code, rm.hex_result FROM match_claim_votes v JOIN room_match rm USING(room_key,platform_id,game_id)
                 WHERE v.room_key=? AND v.platform_id=? AND v.game_id=? AND v.deadline<=?",
            ).bind(&room_key).bind(&platform).bind(&game_id).bind(deadline).fetch_optional(&mut *tx).await?;
            if let Some((room_code, body)) = active {
                let mut context = saved_review_context(&body)?;
                if let Some(claim) = context.extras.claim.as_mut() {
                    claim.closed = true;
                    replay_settlement(&mut tx, &room_key, &room_code, &platform, &game_id, &context).await?;
                }
            }
            remove_claim(&mut tx, &room_key, &platform, &game_id).await?;
            tx.commit().await?;
        }
        Ok(())
    }

    pub async fn report_match(
        &self,
        hash: &str,
        mut report: MatchReport,
    ) -> Result<ReportReceipt, StoreError> {
        if report.platform_id == SIMULATION_PLATFORM || report.started_at < crate::history::cutoff() {
            return Err(StoreError::InvalidMatch);
        }
        let mut tx = self.room_write().await?;
        let owner = room_collector(&mut tx, hash).await?;
        if owner.room_code != report.room_code {
            return Err(StoreError::CollectorForbidden);
        }
        if !report
            .players
            .iter()
            .any(|player| player.puuid == owner.puuid)
        {
            return Err(StoreError::InvalidMatch);
        }

        if !owner.is_owner {
            let player = report.players.iter().find(|player| player.puuid == owner.puuid)
                .ok_or(StoreError::InvalidMatch)?;
            let teammates: Vec<String> = sqlx::query_scalar(
                "SELECT u.puuid FROM members m JOIN users u ON u.id = m.user_id
                 WHERE m.room_id = ? AND m.joined_at <= ? AND u.puuid IS NOT NULL AND u.account_status IS NULL",
            ).bind(owner.room_id).bind(report.started_at).fetch_all(&mut *tx).await?;
            if !teammates.contains(&owner.puuid) || !report.players.iter().any(|other| {
                other.team_id == player.team_id && other.puuid != owner.puuid && teammates.contains(&other.puuid)
            }) {
                return Err(StoreError::CollectorForbidden);
            }
        }

        let attached = sqlx::query_scalar::<_, i64>(
            "SELECT 1 FROM room_match WHERE room_key = ? AND platform_id = ? AND game_id = ?",
        )
        .bind(&owner.room_key)
        .bind(&report.platform_id)
        .bind(&report.game_id)
        .fetch_optional(&mut *tx)
        .await?;
        if attached.is_some() {
            tx.commit().await?;
            return Ok(ReportReceipt { duplicate: true });
        }

        if crate::collector_coordination::is_coordinated(&mut tx, hash).await? {
            if let Some(source) = crate::collector_coordination::source(&mut tx, owner.room_id).await? {
                if source.token_hash != hash {
                    return Err(StoreError::CollectorStandby);
                }
            }
        }

        if !save_scoreboard(&mut tx, &report).await? {
            // Both rooms that share a match must use the same original scoreboard.
            let metadata: (i64, i64, String, i64, Option<i64>, Option<i64>) = sqlx::query_as(
                "SELECT started_at, duration_seconds, game_mode, map_id, queue_id, winning_team_id
                 FROM match WHERE platform_id = ? AND game_id = ?",
            )
            .bind(&report.platform_id)
            .bind(&report.game_id)
            .fetch_one(&mut *tx)
            .await?;
            (
                report.started_at,
                report.game_duration,
                report.game_mode,
                report.map_id,
                report.queue_id,
                report.winning_team_id,
            ) = metadata;
            let players: Vec<SavedPlayer> = sqlx::query_as(
                "SELECT participant_id, puuid, game_name, champion_id, team_id, stats_json
                 FROM match_player WHERE platform_id = ? AND game_id = ? ORDER BY participant_id",
            )
            .bind(&report.platform_id)
            .bind(&report.game_id)
            .fetch_all(&mut *tx)
            .await?;
            report.players = players.into_iter().map(Player::try_from).collect::<Result<_, _>>()?;
        }

        let owner_team: i64 = sqlx::query_scalar(
            "SELECT team_id FROM match_player WHERE platform_id = ? AND game_id = ? AND puuid = ?",
        )
        .bind(&report.platform_id)
        .bind(&report.game_id)
        .bind(&owner.puuid)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(StoreError::InvalidMatch)?;
        let mut members: Vec<MemberSnapshot> = sqlx::query_as(
            "SELECT u.id AS user_id, u.nickname, u.riot_id || '#' || u.tag_line AS riot_id, u.puuid
             FROM members m JOIN users u ON u.id = m.user_id JOIN match_player p ON p.puuid = u.puuid
             WHERE m.room_id = ? AND p.platform_id = ? AND p.game_id = ? AND p.team_id = ?
               AND u.account_status IS NULL
               AND (m.promoted_at IS NULL OR m.promoted_at <= ?) ORDER BY m.id",
        ).bind(owner.room_id).bind(&report.platform_id).bind(&report.game_id).bind(owner_team).bind(report.started_at)
            .fetch_all(&mut *tx).await?;
        let mut round_id = None;
        let mut hex_result = None;
        let mut claim_deadline = None;
        let assigned_farewell = sqlx::query(
            "DELETE FROM room_farewell_games WHERE room_id=? AND game_id=?",
        ).bind(owner.room_id).bind(&report.game_id).execute(&mut *tx).await?.rows_affected() > 0;
        let eligible_mode = report.queue_id == Some(2400) && report.map_id == 12 && report.game_mode == "KIWI";
        if assigned_farewell && !eligible_mode {
            sqlx::query("UPDATE rooms SET farewell_queued=1 WHERE id=?")
                .bind(owner.room_id).execute(&mut *tx).await?;
        }
        if eligible_mode {
            let round = match_round(&mut tx, owner.room_id, report.started_at).await?;
            if let Some(round) = &round {
                let spectators_at_start: Vec<i64> = sqlx::query_scalar(
                    "SELECT user_id FROM room_spectators WHERE room_id=?1 AND joined_at<=?2
                     UNION ALL SELECT user_id FROM members WHERE room_id=?1 AND promoted_at>?2",
                ).bind(owner.room_id).bind(report.started_at).fetch_all(&mut *tx).await?;
                // Keep the identity that was locked with the card if a player rebinds later.
                for hand in &round.hands {
                    if spectators_at_start.contains(&hand.user_id) {
                        continue;
                    }
                    let Some(puuid) = &hand.puuid_at_deal else {
                        continue;
                    };
                    if members
                        .iter()
                        .any(|member| member.user_id == hand.user_id && &member.puuid == puuid)
                    {
                        continue;
                    }
                    members
                        .retain(|member| member.user_id != hand.user_id && &member.puuid != puuid);
                    if let Some(player) = report
                        .players
                        .iter()
                        .find(|player| &player.puuid == puuid && player.team_id == owner_team)
                    {
                        let nickname: String =
                            sqlx::query_scalar("SELECT nickname FROM users WHERE id = ?")
                                .bind(hand.user_id)
                                .fetch_one(&mut *tx)
                                .await?;
                        members.push(MemberSnapshot {
                            user_id: hand.user_id,
                            nickname,
                            riot_id: player.game_name.clone(),
                            puuid: puuid.clone(),
                        });
                    }
                }
            }
            let mut entrants = Vec::new();
            let mut extras = RoundExtras::default();
            if let Some(round) = &round { extras.adventure = crate::adventure::load(&mut tx, round.id).await?; }
            for member in &members {
                let Some(player) = report.players.iter()
                    .find(|p| p.puuid == member.puuid && p.team_id == owner_team) else { continue };
                let hand = round.as_ref().and_then(|round| round.hands.iter().find(|h| h.user_id == member.user_id));
                let card = hand.map(|hand| hand.card()).transpose()?;
                let variant = round_effects::variant(card.as_ref());
                let previous_damage = if hand.map(|hand| hand.needs_previous_damage()).transpose()?.unwrap_or(false) {
                    previous_damage(&mut tx, &member.puuid, report.started_at).await?
                } else { None };
                if report.game_duration >= 300 {
                    if matches!(variant, Some("lossStreak" | "winStreak")) {
                        let top = variant == Some("winStreak");
                        let count = round_effects::load_streak(&mut tx, member.user_id, report.started_at, top, &owner.room_key).await?;
                        extras.history.insert(member.user_id, count);
                    }
                    if let Some(action) = round_effects::loan_action(&mut tx, member.user_id, &report, variant == Some("damageLoan")).await? {
                        extras.loans.insert(member.user_id, action);
                    }
                }
                entrants.push(Entrant { player, nickname: member.nickname.clone(), hand, user_id: member.user_id, previous_damage });
            }
            if report.game_duration >= 300 {
                if let Some(holder) = entrants.iter().find(|entrant| entrant.hand.and_then(|hand| hand.card().ok())
                    .as_ref().is_some_and(|card| round_effects::variant(Some(card)) == Some("claimCredit"))) {
                    extras.claim = Some(Claim::new(holder, &entrants));
                }
            }
            let city = if assigned_farewell {
                Some(crate::city::City::PerfectFarewell)
            } else {
                round.as_ref().and_then(|round| round.city)
            };
            let farewell = city == Some(crate::city::City::PerfectFarewell);
            if farewell || entrants.iter().any(|entrant| entrant.hand.is_some()) || !extras.loans.is_empty() {
                if farewell {
                    if report.game_duration >= 300 {
                        extras.farewell = crate::city::farewell_history(&mut tx, &owner.room_key, crate::city::FarewellMatches::RealBefore(report.started_at)).await?;
                    } else {
                        sqlx::query("UPDATE rooms SET farewell_queued=1 WHERE id=?")
                            .bind(owner.room_id).execute(&mut *tx).await?;
                    }
                }
                let settled = settle_with_extras(&report, &entrants, &Default::default(), city, &extras)?;
                round_effects::record_loans(&mut tx, &report, &members, &extras, &settled.players).await?;
                claim_deadline = settled.players.iter().find_map(|row| row.claim_vote.as_ref().filter(|vote| vote.pending).map(|vote| vote.deadline));
                round_id = round.as_ref().map(|round| round.id);
                hex_result = Some(serde_json::to_string(&settled).expect("serializable settlement"));
            }
        }
        attach_room_game(
            &mut tx,
            &owner.room_key,
            &report,
            owner_team,
            &members,
            round_id,
            hex_result.as_deref(),
        )
        .await?;
        if let Some(deadline) = claim_deadline {
            sqlx::query("INSERT INTO match_claim_votes(room_key,platform_id,game_id,deadline) VALUES(?,?,?,?)")
                .bind(&owner.room_key).bind(&report.platform_id).bind(&report.game_id).bind(deadline).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(ReportReceipt { duplicate: false })
    }
}

fn saved_review_context(body: &str) -> Result<ReviewContext, sqlx::Error> {
    let mut value: Value = decode(body)?;
    serde_json::from_value(value["reviewContext"].take()).map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

async fn remove_claim(connection: &mut SqliteConnection, room_key: &str, platform: &str, game_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM match_claim_votes WHERE room_key=? AND platform_id=? AND game_id=?")
        .bind(room_key).bind(platform).bind(game_id).execute(connection).await?;
    Ok(())
}

async fn replay_settlement(connection: &mut SqliteConnection, room_key: &str, room_code: &str, platform: &str, game_id: &str, context: &ReviewContext) -> Result<(), sqlx::Error> {
        let (started_at, game_duration, game_mode, map_id, queue_id, winning_team_id) =
            sqlx::query_as(
                "SELECT started_at,duration_seconds,game_mode,map_id,queue_id,winning_team_id
                 FROM match WHERE platform_id=? AND game_id=?",
            ).bind(platform).bind(game_id).fetch_one(&mut *connection).await?;
        let players = sqlx::query_as::<_, SavedPlayer>(
            "SELECT participant_id,puuid,game_name,champion_id,team_id,stats_json
             FROM match_player WHERE platform_id=? AND game_id=? ORDER BY participant_id",
        ).bind(platform).bind(game_id).fetch_all(&mut *connection).await?.into_iter()
            .map(Player::try_from).collect::<Result<_, _>>()?;
        let report = MatchReport {
            room_code: room_code.into(),
            platform_id: platform.into(),
            game_id: game_id.into(),
            started_at, game_duration, game_mode, map_id, queue_id, winning_team_id,
            team_towers: context.team_towers,
            players,
        };
        let entrants = context.entrants(&report.players)?;
        let result = settle_with_extras(&report, &entrants, &context.decisions, context.city, &context.extras)?;
        sqlx::query("UPDATE room_match SET hex_result=? WHERE room_key=? AND platform_id=? AND game_id=?")
            .bind(serde_json::to_string(&result).expect("serializable settlement"))
            .bind(room_key).bind(platform).bind(game_id)
            .execute(&mut *connection).await?;
    Ok(())
}

impl TryFrom<SavedPlayer> for Player {
    type Error = sqlx::Error;

    fn try_from(row: SavedPlayer) -> Result<Self, Self::Error> {
        Ok(Self {
            participant_id: row.participant_id,
            puuid: row.puuid,
            game_name: row.game_name,
            champion_id: row.champion_id,
            team_id: row.team_id,
            stats: decode(&row.stats_json)?,
        })
    }
}
