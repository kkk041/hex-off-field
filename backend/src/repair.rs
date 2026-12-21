//! Local maintenance only: preview or fill a missing settlement from saved facts.
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{
    draft::match_round,
    matches::{MatchReport, MemberSnapshot, Player, previous_damage},
    settlement::{Entrant, settle_with_extras},
    store::Store,
};

#[derive(FromRow)]
struct SavedGame {
    room_id: i64,
    room_key: String,
    owner_player_team_id: i64,
    member_snapshot: String,
    hex_round_id: Option<i64>,
    hex_result: Option<String>,
    started_at: i64,
    duration_seconds: i64,
    game_mode: String,
    map_id: i64,
    queue_id: Option<i64>,
    winning_team_id: Option<i64>,
}

pub async fn missing_settlement(
    store: &Store,
    room_code: &str,
    platform_id: &str,
    game_id: &str,
    apply: bool,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut tx = store
        .0
        .begin_with(if apply { "BEGIN IMMEDIATE" } else { "BEGIN" })
        .await?;
    let saved: SavedGame = sqlx::query_as(
        "SELECT r.id AS room_id, rm.room_key, rm.owner_player_team_id, rm.member_snapshot,
         rm.hex_round_id, rm.hex_result, g.started_at, g.duration_seconds, g.game_mode,
         g.map_id, g.queue_id, g.winning_team_id
         FROM room_match rm JOIN match g USING(platform_id, game_id)
         JOIN rooms r ON r.room_key=rm.room_key
         WHERE rm.room_code=? AND rm.platform_id=? AND rm.game_id=?",
    )
    .bind(room_code)
    .bind(platform_id)
    .bind(game_id)
    .fetch_one(&mut *tx)
    .await?;
    if saved.hex_result.is_some() || saved.hex_round_id.is_some() {
        return Err("This game already has a settlement; nothing was changed.".into());
    }
    if saved.queue_id != Some(2400) || saved.map_id != 12 || saved.game_mode != "KIWI" {
        return Err("This game does not support hex settlement.".into());
    }
    let records: Vec<(i64, String, String, i64, i64, String)> = sqlx::query_as(
        "SELECT participant_id,puuid,game_name,champion_id,team_id,stats_json
         FROM match_player WHERE platform_id=? AND game_id=? ORDER BY participant_id",
    )
    .bind(platform_id)
    .bind(game_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut players = Vec::new();
    for (participant_id, puuid, game_name, champion_id, team_id, stats) in records {
        players.push(Player {
            participant_id,
            puuid,
            game_name,
            champion_id,
            team_id,
            stats: serde_json::from_str(&stats)?,
        });
    }
    let report = MatchReport {
        room_code: room_code.into(),
        platform_id: platform_id.into(),
        game_id: game_id.into(),
        started_at: saved.started_at,
        game_duration: saved.duration_seconds,
        game_mode: saved.game_mode,
        map_id: saved.map_id,
        queue_id: saved.queue_id,
        winning_team_id: saved.winning_team_id,
        team_towers: None,
        players,
    };
    if !report.valid() {
        return Err("Stored scoreboard is incomplete; nothing was changed.".into());
    }
    let round = match_round(&mut tx, saved.room_id, report.started_at)
        .await?
        .ok_or("No eligible unused selection round; nothing was changed.")?;
    let members: Vec<MemberSnapshot> = serde_json::from_str(&saved.member_snapshot)?;
    if members.is_empty() || members.len() != round.hands.len() {
        return Err("Saved roster and selected hands differ; nothing was changed.".into());
    }
    let mut entrants = Vec::new();
    for member in &members {
        let hand = round.hands
            .iter()
            .find(|h| h.user_id == member.user_id)
            .ok_or("A saved participant has no selected card.")?;
        if hand.puuid_at_deal.as_deref() != Some(member.puuid.as_str())
            || hand.card()?.rule.is_none()
        {
            return Err(
                "Saved card identity is incomplete or uses legacy rules; nothing was changed."
                    .into(),
            );
        }
        let player = report
            .players
            .iter()
            .find(|p| p.puuid == member.puuid && p.team_id == saved.owner_player_team_id)
            .ok_or("A saved participant is not on the recorded team.")?;
        let prior = if hand.needs_previous_damage()? {
            previous_damage(&mut tx, &member.puuid, report.started_at).await?
        } else {
            None
        };
        entrants.push(Entrant {
            player,
            nickname: member.nickname.clone(),
            hand: Some(hand),
            user_id: member.user_id,
            previous_damage: prior,
        });
    }
    let mut extras = crate::round_effects::RoundExtras::default();
    extras.adventure = crate::adventure::load(&mut tx, round.id).await?;
    if round.city == Some(crate::city::City::PerfectFarewell) && report.game_duration >= 300 {
        extras.farewell = crate::city::farewell_history(&mut tx, &saved.room_key, crate::city::FarewellMatches::RealBefore(report.started_at)).await?;
    }
    let settlement = settle_with_extras(&report, &entrants, &Default::default(), round.city, &extras)
        .map_err(|e| format!("Settlement failed: {e:?}"))?;
    if apply {
        let changed = sqlx::query(
            "UPDATE room_match SET hex_round_id=?,hex_result=?
             WHERE room_key=? AND platform_id=? AND game_id=? AND hex_round_id IS NULL AND hex_result IS NULL",
        ).bind(round.id).bind(serde_json::to_string(&settlement)?).bind(&saved.room_key)
            .bind(platform_id).bind(game_id).execute(&mut *tx).await?.rows_affected();
        if changed != 1 {
            return Err("Game changed concurrently; repair was cancelled.".into());
        }
    }
    tx.commit().await?;
    Ok(json!({"applied":apply,"gameId":game_id,"roundId":round.id,"settlement":settlement}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        draft::deal_round,
        matches::{attach_room_game, save_scoreboard},
        store::now,
    };

    #[tokio::test]
    async fn repair_previews_then_fills_only_a_missing_settlement() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("repair.sqlite"))
            .await
            .unwrap();
        let owner = store.register("repair_host", "房主", "test").await.unwrap();
        store.create_room(owner.id).await.unwrap();
        let (code, key): (String, String) =
            sqlx::query_as("SELECT code,room_key FROM rooms WHERE owner_id=?")
                .bind(owner.id)
                .fetch_one(&store.0)
                .await
                .unwrap();
        let mut tx = store.room_write().await.unwrap();
        let room_id = sqlx::query_scalar("SELECT id FROM rooms WHERE owner_id=?")
            .bind(owner.id).fetch_one(&mut *tx).await.unwrap();
        sqlx::query("UPDATE city_settings SET enabled=0").execute(&mut *tx).await.unwrap();
        deal_round(&mut tx, room_id, vec![owner.id], None, false).await.unwrap();
        tx.commit().await.unwrap();
        let began = now() - 400_000;
        sqlx::query("UPDATE hex_rounds SET deadline_at=?")
            .bind(began + 20_000)
            .execute(&store.0)
            .await
            .unwrap();
        sqlx::query("UPDATE hex_hands SET cards=json_set(cards,'$[0]','v2_tactic_01'),refreshed=0,selected_slot=0,locked_at=?,puuid_at_deal='player-1'")
            .bind(began + 13_000).execute(&store.0).await.unwrap();
        let report = MatchReport {
            room_code: code.clone(),
            platform_id: "HN1".into(),
            game_id: "999123".into(),
            started_at: began,
            game_duration: 300,
            game_mode: "KIWI".into(),
            map_id: 12,
            queue_id: Some(2400),
            winning_team_id: Some(100),
            team_towers: None,
            players: (1..=10)
                .map(|id| Player {
                    participant_id: id,
                    puuid: format!("player-{id}"),
                    game_name: format!("player{id}#CN1"),
                    champion_id: 1,
                    team_id: if id <= 5 { 100 } else { 200 },
                    stats: [("totalDamageDealtToChampions".into(), 10000)].into(),
                })
                .collect(),
        };
        let members = vec![MemberSnapshot {
            user_id: owner.id,
            nickname: "房主".into(),
            riot_id: "player1#CN1".into(),
            puuid: "player-1".into(),
        }];
        let mut connection = store.0.acquire().await.unwrap();
        save_scoreboard(&mut connection, &report).await.unwrap();
        attach_room_game(&mut connection, &key, &report, 100, &members, None, None)
            .await
            .unwrap();
        drop(connection);
        let preview = missing_settlement(&store, &code, "HN1", "999123", false)
            .await
            .unwrap();
        assert_eq!(preview["settlement"]["players"][0]["adjustedDamage"], 10600);
        let empty: bool = sqlx::query_scalar("SELECT hex_result IS NULL FROM room_match")
            .fetch_one(&store.0)
            .await
            .unwrap();
        assert!(empty);
        let raw_before: Vec<String> =
            sqlx::query_scalar("SELECT stats_json FROM match_player ORDER BY participant_id")
                .fetch_all(&store.0)
                .await
                .unwrap();
        let applied = missing_settlement(&store, &code, "HN1", "999123", true)
            .await
            .unwrap();
        assert_eq!(applied["settlement"], preview["settlement"]);
        let raw_after: Vec<String> =
            sqlx::query_scalar("SELECT stats_json FROM match_player ORDER BY participant_id")
                .fetch_all(&store.0)
                .await
                .unwrap();
        assert_eq!(raw_before, raw_after);
        assert!(
            missing_settlement(&store, &code, "HN1", "999123", true)
                .await
                .is_err()
        );
    }
}
