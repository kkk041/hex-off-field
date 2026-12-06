use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, SqliteConnection};

use crate::{
    collector::collector_owner,
    draft::match_round,
    history::{GameKey, PlayerCard, PublicPlayer},
    settlement::{Entrant, settle},
    store::{Store, StoreError, find_room, now},
};

pub(crate) const DAMAGE: &str = "totalDamageDealtToChampions";
pub(crate) const SIMULATION_PLATFORM: &str = "SIMULATION";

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
                || player.stats.len() > 128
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
}

const ROOM_GAMES: &str =
    "SELECT g.platform_id, g.game_id, g.started_at, g.duration_seconds AS duration,
    g.queue_id, g.game_mode, g.winning_team_id, r.owner_player_team_id AS room_team_id, r.member_snapshot, r.hex_result
    FROM room_match r JOIN match g USING (platform_id, game_id) WHERE r.room_key = ?";

// Simulations are generated at the moment they end.
const ROOM_GAME_ORDER: &str = "ORDER BY CASE WHEN g.platform_id = 'SIMULATION'
    THEN g.started_at + g.duration_seconds * 1000 ELSE g.started_at END DESC, g.game_id DESC";

fn decode<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, sqlx::Error> {
    serde_json::from_str(raw).map_err(|error| sqlx::Error::Decode(Box::new(error)))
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

pub(crate) async fn latest_room_game(
    connection: &mut SqliteConnection,
    room_key: &str,
) -> Result<Option<GameKey>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT g.platform_id, g.game_id FROM room_match r JOIN match g USING (platform_id, game_id)
         WHERE r.room_key = ? {ROOM_GAME_ORDER} LIMIT 1"
    ))
    .bind(room_key)
    .fetch_optional(connection)
    .await
}

impl Store {
    pub async fn room_games(&self, user_id: i64) -> Result<Vec<RoomGame>, StoreError> {
        let mut tx = self.0.begin().await?;
        let room = find_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        Ok(
            sqlx::query_as(&format!("{ROOM_GAMES} {ROOM_GAME_ORDER} LIMIT 50"))
                .bind(room.key)
                .fetch_all(&mut *tx)
                .await?,
        )
    }

    pub async fn room_game(
        &self,
        user_id: i64,
        platform: &str,
        game_id: &str,
    ) -> Result<Option<RoomGameDetail>, StoreError> {
        let mut tx = self.0.begin().await?;
        let room = find_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        let game: Option<RoomGame> = sqlx::query_as(&format!(
            "{ROOM_GAMES} AND r.platform_id = ? AND r.game_id = ?"
        ))
        .bind(room.key)
        .bind(platform)
        .bind(game_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(game) = game else { return Ok(None) };
        let members: Vec<MemberSnapshot> = decode(&game.member_snapshot)?;
        let own = members.iter().find(|member| member.user_id == user_id);
        let rows: Vec<SavedPlayer> = sqlx::query_as(
            "SELECT participant_id, puuid, game_name, champion_id, team_id, stats_json
             FROM match_player WHERE platform_id = ? AND game_id = ? ORDER BY participant_id",
        )
        .bind(platform)
        .bind(game_id)
        .fetch_all(&mut *tx)
        .await?;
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
        let settlement = game.hex_result.as_deref().map(decode).transpose()?;
        Ok(Some(RoomGameDetail {
            game,
            player,
            players,
            settlement,
        }))
    }

    pub async fn report_match(
        &self,
        hash: &str,
        mut report: MatchReport,
    ) -> Result<ReportReceipt, StoreError> {
        if report.platform_id == SIMULATION_PLATFORM {
            return Err(StoreError::InvalidMatch);
        }
        let mut tx = self.room_write().await?;
        let owner = collector_owner(&mut tx, hash).await?;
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
            report.players = players
                .into_iter()
                .map(|row| {
                    Ok(Player {
                        participant_id: row.participant_id,
                        puuid: row.puuid,
                        game_name: row.game_name,
                        champion_id: row.champion_id,
                        team_id: row.team_id,
                        stats: decode(&row.stats_json)?,
                    })
                })
                .collect::<Result<_, sqlx::Error>>()?;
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
             WHERE m.room_id = ? AND p.platform_id = ? AND p.game_id = ? AND p.team_id = ? ORDER BY m.id",
        ).bind(owner.room_id).bind(&report.platform_id).bind(&report.game_id).bind(owner_team)
            .fetch_all(&mut *tx).await?;
        let mut round_id = None;
        let mut hex_result = None;
        if report.queue_id == Some(2400) && report.map_id == 12 && report.game_mode == "KIWI" {
            if let Some((id, hands)) =
                match_round(&mut tx, owner.room_id, report.started_at).await?
            {
                // Keep the identity that was locked with the card if a player rebinds later.
                for hand in &hands {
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
                let mut entrants = Vec::new();
                for member in &members {
                    let Some(player) = report
                        .players
                        .iter()
                        .find(|p| p.puuid == member.puuid && p.team_id == owner_team)
                    else {
                        continue;
                    };
                    let hand = hands.iter().find(|h| h.user_id == member.user_id);
                    let previous_damage = if hand
                        .is_some_and(|hand| matches!(hand.card_id.as_str(), "fun_004" | "fun_009"))
                    {
                        sqlx::query_scalar(
                            "SELECT damage FROM (
                                SELECT g.started_at, p.champion_damage AS damage
                                FROM match_player p JOIN match g USING (platform_id, game_id)
                                WHERE p.puuid = ? AND g.started_at < ? AND g.platform_id != 'SIMULATION'
                                UNION ALL
                                SELECT h.started_at, CAST(json_extract(p.value, '$.stats.totalDamageDealtToChampions') AS INTEGER)
                                FROM official_history h, json_each(h.details, '$.players') p
                                WHERE h.started_at < ? AND json_extract(p.value, '$.puuid') = ?
                            ) WHERE damage IS NOT NULL ORDER BY started_at DESC LIMIT 1"
                        ).bind(&member.puuid).bind(report.started_at).bind(report.started_at).bind(&member.puuid)
                         .fetch_optional(&mut *tx).await?
                    } else {
                        None
                    };
                    entrants.push(Entrant {
                        player,
                        nickname: member.nickname.clone(),
                        hand,
                        user_id: member.user_id,
                        previous_damage,
                    });
                }
                if entrants.iter().any(|entrant| entrant.hand.is_some()) {
                    let settled = settle(&report, &entrants)?;
                    round_id = Some(id);
                    hex_result =
                        Some(serde_json::to_string(&settled).expect("serializable settlement"));
                }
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
        tx.commit().await?;
        Ok(ReportReceipt { duplicate: false })
    }
}
