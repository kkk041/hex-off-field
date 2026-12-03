use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::{
    collector::collector_owner,
    store::{Store, StoreError, now},
};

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
    pub players: Vec<Player>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    participant_id: i64,
    puuid: String,
    game_name: String,
    champion_id: i64,
    team_id: i64,
    stats: BTreeMap<String, i64>,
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
                || !player.stats.contains_key("totalDamageDealtToChampions")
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

#[derive(FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemberSnapshot {
    user_id: i64,
    nickname: String,
    riot_id: String,
    puuid: String,
}

#[derive(Serialize)]
pub struct ReportReceipt {
    pub duplicate: bool,
}

impl Store {
    pub async fn report_match(
        &self,
        hash: &str,
        report: MatchReport,
    ) -> Result<ReportReceipt, StoreError> {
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
                .execute(&mut *tx)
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
                    .bind(player.stats["totalDamageDealtToChampions"])
                    .bind(stats)
                    .execute(&mut *tx)
                    .await?;
            }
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
        let members: Vec<MemberSnapshot> = sqlx::query_as(
            "SELECT u.id AS user_id, u.nickname, u.riot_id || '#' || u.tag_line AS riot_id, u.puuid
             FROM members m JOIN users u ON u.id = m.user_id JOIN match_player p ON p.puuid = u.puuid
             WHERE m.room_id = ? AND p.platform_id = ? AND p.game_id = ? AND p.team_id = ? ORDER BY m.id",
        ).bind(owner.room_id).bind(&report.platform_id).bind(&report.game_id).bind(owner_team)
            .fetch_all(&mut *tx).await?;
        let snapshot = serde_json::to_string(&members).expect("member snapshot can be serialized");
        sqlx::query("INSERT INTO room_match VALUES (?, ?, ?, ?, ?, ?)")
            .bind(owner.room_key)
            .bind(owner.room_code)
            .bind(&report.platform_id)
            .bind(&report.game_id)
            .bind(owner_team)
            .bind(snapshot)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(ReportReceipt { duplicate: false })
    }
}
