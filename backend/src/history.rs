use std::{collections::BTreeMap, collections::HashSet};

use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use crate::{
    collector::valid_puuid,
    store::{Store, StoreError},
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryMatch {
    pub platform_id: String,
    pub game_id: String,
    pub started_at: i64,
    pub duration: i64,
    pub queue_id: i64,
    pub game_mode: String,
    pub players: Vec<HistoryPlayer>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPlayer {
    pub participant_id: i64,
    pub team_id: i64,
    pub puuid: String,
    pub riot_id: String,
    pub champion_id: i64,
    pub spells: Vec<i64>,
    pub win: Option<bool>,
    pub stats: BTreeMap<String, i64>,
}

impl HistoryMatch {
    pub fn valid(&self) -> bool {
        let mut ids = HashSet::new();
        valid_key(&self.platform_id, &self.game_id)
            && self.started_at > 0
            && self.duration > 0
            && (1..=32).contains(&self.players.len())
            && self.game_mode.len() <= 48
            && self.players.iter().all(|p| {
                p.participant_id > 0
                    && ids.insert(p.participant_id)
                    && p.champion_id >= 0
                    && (p.puuid.is_empty() || valid_puuid(&p.puuid))
                    && p.riot_id.chars().count() <= 100
                    && p.spells.len() <= 2
                    && p.stats.len() <= 160
                    && p.stats.keys().all(|key| key.len() <= 80 && !key.is_empty())
            })
    }
}

pub fn valid_key(platform: &str, game_id: &str) -> bool {
    !platform.is_empty()
        && platform.len() <= 24
        && platform
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && !game_id.is_empty()
        && game_id.len() <= 20
        && game_id.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct GameKey {
    pub platform_id: String,
    pub game_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub platform_id: String,
    pub game_id: String,
    pub started_at: i64,
    pub duration: i64,
    pub queue_id: i64,
    pub game_mode: String,
    pub player: PlayerCard,
    pub teams: BTreeMap<i64, Vec<i64>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerCard {
    pub champion_id: i64,
    pub win: Option<bool>,
    pub stats: BTreeMap<String, i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchDetail {
    #[serde(flatten)]
    pub summary: Summary,
    pub players: Vec<PublicPlayer>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicPlayer {
    pub participant_id: i64,
    pub team_id: i64,
    pub riot_id: String,
    pub champion_id: i64,
    pub spells: Vec<i64>,
    pub win: Option<bool>,
    pub stats: BTreeMap<String, i64>,
    pub own: bool,
}

impl HistoryMatch {
    fn summary(&self, puuid: &str) -> Result<Summary, StoreError> {
        let own = self
            .players
            .iter()
            .find(|p| p.puuid == puuid)
            .ok_or(StoreError::InvalidMatch)?;
        let mut teams: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for p in &self.players {
            teams.entry(p.team_id).or_default().push(p.champion_id);
        }
        Ok(Summary {
            platform_id: self.platform_id.clone(),
            game_id: self.game_id.clone(),
            started_at: self.started_at,
            duration: self.duration,
            queue_id: self.queue_id,
            game_mode: self.game_mode.clone(),
            teams,
            player: PlayerCard {
                champion_id: own.champion_id,
                win: own.win,
                stats: own.stats.clone(),
            },
        })
    }
}

async fn history_owner(
    connection: &mut SqliteConnection,
    hash: &str,
) -> Result<(i64, String), StoreError> {
    sqlx::query_as("SELECT c.user_id, c.puuid FROM collectors c JOIN users u ON u.id = c.user_id AND u.puuid = c.puuid AND u.account_status IS NULL AND u.disabled=0 WHERE c.token_hash = ?")
        .bind(hash).fetch_optional(connection).await?.ok_or(StoreError::CollectorUnauthorized)
}

fn read_match(raw: &str) -> Result<HistoryMatch, StoreError> {
    serde_json::from_str(raw)
        .map_err(|error| StoreError::Database(sqlx::Error::Decode(Box::new(error))))
}

pub(crate) fn cutoff() -> i64 {
    crate::store::now() - 30 * 86_400_000
}

impl Store {
    pub async fn prune_matches(&self, before: i64) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        for sql in [
            "DELETE FROM official_history WHERE started_at < ?",
            "DELETE FROM match_claim_votes WHERE (platform_id,game_id) IN (SELECT platform_id,game_id FROM match WHERE started_at < ?)",
            "DELETE FROM room_match WHERE (platform_id,game_id) IN (SELECT platform_id,game_id FROM match WHERE started_at < ?)",
            "DELETE FROM match_player WHERE (platform_id,game_id) IN (SELECT platform_id,game_id FROM match WHERE started_at < ?)",
            "DELETE FROM match WHERE started_at < ?",
        ] {
            sqlx::query(sql).bind(before).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn history_keys(&self, hash: &str) -> Result<Vec<GameKey>, StoreError> {
        let mut conn = self.0.acquire().await?;
        let (id, puuid) = history_owner(&mut conn, hash).await?;
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT platform_id, game_id FROM official_history WHERE user_id = ? AND puuid = ? AND started_at >= (unixepoch('now') - 2592000) * 1000",
        )
        .bind(id)
        .bind(puuid)
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(platform_id, game_id)| GameKey {
                platform_id,
                game_id,
            })
            .collect())
    }

    pub async fn save_history(&self, hash: &str, game: HistoryMatch) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let (id, puuid) = history_owner(&mut tx, hash).await?;
        if game.players.iter().filter(|p| p.puuid == puuid).count() != 1 {
            return Err(StoreError::InvalidMatch);
        }
        if game.started_at < cutoff() { return Ok(()); }
        let raw = serde_json::to_string(&game)
            .map_err(|error| StoreError::Database(sqlx::Error::Decode(Box::new(error))))?;
        sqlx::query("INSERT INTO official_history VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT(user_id, puuid, platform_id, game_id) DO UPDATE SET started_at = excluded.started_at, details = excluded.details")
            .bind(id).bind(&puuid).bind(&game.platform_id).bind(&game.game_id).bind(game.started_at).bind(raw).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn history(&self, id: i64) -> Result<Vec<Summary>, StoreError> {
        let rows: Vec<(String, String)> = sqlx::query_as("SELECT h.puuid, h.details FROM official_history h JOIN users u ON u.id = h.user_id AND u.puuid = h.puuid WHERE h.user_id = ? AND h.started_at >= (unixepoch('now') - 2592000) * 1000 ORDER BY h.started_at DESC, h.game_id DESC LIMIT 50")
            .bind(id).fetch_all(&self.0).await?;
        rows.iter()
            .map(|(puuid, raw)| read_match(raw)?.summary(puuid))
            .collect()
    }

    pub(crate) async fn history_page(
        &self,
        id: i64,
        page: i64,
        page_size: i64,
        queue: Option<i64>,
    ) -> Result<serde_json::Value, StoreError> {
        let mut tx = self.0.begin().await?;
        let total:i64=sqlx::query_scalar("SELECT count(*) FROM official_history h JOIN users u ON u.id=h.user_id AND u.puuid=h.puuid WHERE h.user_id=? AND h.started_at >= (unixepoch('now') - 2592000) * 1000 AND (? IS NULL OR json_extract(h.details,'$.queueId')=?)").bind(id).bind(queue).bind(queue).fetch_one(&mut *tx).await?;
        let page = page
            .max(1)
            .min(((total + page_size - 1) / page_size).max(1));
        let rows:Vec<(String,String)>=sqlx::query_as("SELECT h.puuid,h.details FROM official_history h JOIN users u ON u.id=h.user_id AND u.puuid=h.puuid WHERE h.user_id=? AND h.started_at >= (unixepoch('now') - 2592000) * 1000 AND (? IS NULL OR json_extract(h.details,'$.queueId')=?) ORDER BY h.started_at DESC,h.game_id DESC LIMIT ? OFFSET ?").bind(id).bind(queue).bind(queue).bind(page_size).bind((page-1)*page_size).fetch_all(&mut *tx).await?;
        let filters:Vec<(i64,String)>=sqlx::query_as("SELECT DISTINCT CAST(json_extract(h.details,'$.queueId') AS INTEGER),json_extract(h.details,'$.gameMode') FROM official_history h JOIN users u ON u.id=h.user_id AND u.puuid=h.puuid WHERE h.user_id=? AND h.started_at >= (unixepoch('now') - 2592000) * 1000 ORDER BY 1").bind(id).fetch_all(&mut *tx).await?;
        tx.commit().await?;
        let items = rows
            .iter()
            .map(|(puuid, raw)| read_match(raw)?.summary(puuid))
            .collect::<Result<Vec<_>, StoreError>>()?;
        Ok(
            serde_json::json!({"items":items,"total":total,"page":page,"pageSize":page_size,"queues":filters.into_iter().map(|(queue_id,game_mode)|serde_json::json!({"queueId":queue_id,"gameMode":game_mode})).collect::<Vec<_>>()}),
        )
    }

    pub async fn history_detail(
        &self,
        id: i64,
        platform: &str,
        game_id: &str,
    ) -> Result<Option<MatchDetail>, StoreError> {
        let row: Option<(String, String)> = sqlx::query_as("SELECT h.puuid, h.details FROM official_history h JOIN users u ON u.id = h.user_id AND u.puuid = h.puuid WHERE h.user_id = ? AND h.started_at >= (unixepoch('now') - 2592000) * 1000 AND h.platform_id = ? AND h.game_id = ?")
            .bind(id).bind(platform).bind(game_id).fetch_optional(&self.0).await?;
        let Some((puuid, raw)) = row else {
            return Ok(None);
        };
        let game = read_match(&raw)?;
        let summary = game.summary(&puuid)?;
        let players = game
            .players
            .into_iter()
            .map(|p| PublicPlayer {
                participant_id: p.participant_id,
                team_id: p.team_id,
                riot_id: p.riot_id,
                champion_id: p.champion_id,
                spells: p.spells,
                win: p.win,
                stats: p.stats,
                own: p.puuid == puuid,
            })
            .collect();
        Ok(Some(MatchDetail { summary, players }))
    }
}

#[tokio::test]
async fn retention_keeps_boundary_and_recent_games() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("retention.sqlite")).await.unwrap();
    for date in [999, 1000, 1001] {
        sqlx::query("INSERT INTO match(platform_id,game_id,started_at,duration_seconds,game_mode,map_id) VALUES('HN1',?,?,900,'ARAM',12)")
            .bind(date.to_string()).bind(date).execute(&store.0).await.unwrap();
    }
    store.prune_matches(1000).await.unwrap();
    let dates:Vec<i64> = sqlx::query_scalar("SELECT started_at FROM match ORDER BY started_at").fetch_all(&store.0).await.unwrap();
    assert_eq!(dates, vec![1000,1001]);
}
