use std::collections::BTreeMap;

use rand::{
    Rng,
    seq::{IndexedRandom, SliceRandom},
};
use serde::Deserialize;

use crate::{
    city::{City, FarewellMatches, farewell_history},
    draft::{Card, DraftError, LockedHand, simulation_hands},
    hex_rules::REMAINING_GOLD,
    history::GameKey,
    matches::{
        DAMAGE, MatchReport, MemberSnapshot, Player, SIMULATION_PLATFORM, attach_room_game,
        save_scoreboard,
    },
    round_effects::RoundExtras,
    settlement::{Entrant, settle_with_extras},
    store::{CAPACITY, Store, StoreError, find_room, now},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulateMatch {
    room_code: String,
    round_id: i64,
    teammates: usize,
}

impl Store {
    pub async fn simulate_match(
        &self,
        user_id: i64,
        request: SimulateMatch,
    ) -> Result<GameKey, StoreError> {
        let mut tx = self.room_write().await?;
        let room = find_room(&mut tx, user_id)
            .await?
            .ok_or(StoreError::RoomMissing)?;
        if room.owner_id != user_id {
            return Err(StoreError::SimulationForbidden);
        }
        if room.code != request.room_code {
            return Err(DraftError::Stale.into());
        }
        let (mut hands, city) = simulation_hands(&mut tx, room.id, request.round_id).await?;
        let roster: Vec<(i64, String)> = sqlx::query_as(
            "SELECT u.id, u.nickname FROM members m JOIN users u ON m.user_id = u.id
             WHERE m.room_id = ? ORDER BY m.id",
        )
        .bind(room.id)
        .fetch_all(&mut *tx)
        .await?;
        if request.teammates > (CAPACITY as usize).saturating_sub(roster.len()) {
            return Err(StoreError::InvalidSimulationRoster);
        }
        if !roster
            .iter()
            .all(|(id, _)| hands.iter().any(|hand| hand.user_id == *id))
        {
            return Err(DraftError::Stale.into());
        }
        let mut members: Vec<_> = roster
            .into_iter()
            .map(|(id, nickname)| MemberSnapshot {
                user_id: id,
                riot_id: nickname.clone(),
                nickname,
                puuid: format!("sim-user-{id}"),
            })
            .collect();
        let active_cards: Vec<String> = sqlx::query_scalar(
            "SELECT body FROM hex_catalog WHERE current=1 AND enabled=1 ORDER BY id",
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut unique: std::collections::HashSet<String> = hands
            .iter()
            .filter_map(|h| h.card().ok()?.unique_key().map(str::to_owned))
            .collect();
        for index in 1..=request.teammates {
            let user_id = -(index as i64);
            let nickname = format!("模拟队友 {index}");
            members.push(MemberSnapshot {
                user_id,
                riot_id: nickname.clone(),
                nickname,
                puuid: format!("sim-bot-{index}"),
            });
            let candidates: Vec<_> = active_cards
                .iter()
                .filter(|body| {
                    serde_json::from_str::<Card>(body).is_ok_and(|c| {
                        !c.requires_target()
                            && !matches!(crate::round_effects::variant(Some(&c)), Some("lossStreak" | "winStreak"))
                            && !c.rule.as_ref().is_some_and(crate::hex_rules::Rule::uses_damage_prediction)
                            && city.is_none_or(|city| city.allows_card(&c))
                            && c.unique_key().is_none_or(|key| !unique.contains(key))
                    })
                })
                .collect();
            let body = candidates
                .choose(&mut rand::rng())
                .expect("nonempty card catalog");
            let card: Card =
                serde_json::from_str(body).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
            if let Some(key) = card.unique_key() {
                unique.insert(key.to_owned());
            }
            hands.push(LockedHand {
                user_id,
                card_id: card.id.clone(),
                automatic: true,
                target_user_id: None,
                predicted_damage: None,
                puuid_at_deal: None,
                card_json: Some(body.to_string()),
            });
        }
        let previous: BTreeMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
            "SELECT p.puuid, p.champion_damage FROM match_player p
             WHERE p.platform_id = ? AND p.game_id = (
                 SELECT g.game_id FROM room_match r JOIN match g USING (platform_id, game_id)
                 WHERE r.room_key = ? AND g.platform_id = ?
                 ORDER BY g.started_at + g.duration_seconds * 1000 DESC, r.rowid DESC LIMIT 1
             )",
        )
        .bind(SIMULATION_PLATFORM)
        .bind(&room.key)
        .bind(SIMULATION_PLATFORM)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();

        let mut report = random_report(room.code, &members);
        while !save_scoreboard(&mut tx, &report).await? {
            report.game_id = rand::random_range(1..=u64::MAX).to_string();
        }
        let entrants: Vec<_> = members
            .iter()
            .zip(&report.players)
            .map(|(member, player)| Entrant {
                player,
                nickname: member.nickname.clone(),
                hand: hands.iter().find(|hand| hand.user_id == member.user_id),
                user_id: member.user_id,
                previous_damage: previous.get(&member.puuid).copied(),
            })
            .collect();
        let mut extras = RoundExtras::default();
        extras.adventure = crate::adventure::load(&mut tx, request.round_id).await?;
        if city == Some(City::PerfectFarewell) {
            extras.farewell = farewell_history(&mut tx, &room.key, FarewellMatches::Simulated).await?;
        }
        let settled = settle_with_extras(&report, &entrants, &Default::default(), city, &extras)?;
        let result = serde_json::to_string(&settled).expect("serializable settlement");
        attach_room_game(
            &mut tx,
            &room.key,
            &report,
            100,
            &members,
            Some(request.round_id),
            Some(&result),
        )
        .await?;
        tx.commit().await?;
        Ok(GameKey {
            platform_id: report.platform_id,
            game_id: report.game_id,
        })
    }
}

fn random_report(room_code: String, members: &[MemberSnapshot]) -> MatchReport {
    let mut rng = rand::rng();
    let duration = rng.random_range(660..=1680);
    let winning_side = rng.random_range(0..2);
    let first_blood = rng.random_range(0..10);
    let first_tower = rng.random_range(0..10);
    let mut towers = [rng.random_range(1..=3); 2];
    towers[winning_side] = 4;
    let mut champions = [
        12, 16, 21, 22, 25, 32, 37, 53, 54, 67, 81, 86, 89, 99, 103, 111, 117, 157, 222, 238,
    ];
    champions.shuffle(&mut rng);
    let mut equipment = [
        3006, 3020, 3031, 3040, 3072, 3075, 3078, 3083, 3089, 3100, 3107, 3110, 3137, 3157, 3165,
        3504, 223084,
    ];
    let kills: [i64; 10] = std::array::from_fn(|_| rng.random_range(2..=duration / 75));
    let mut deaths = [0; 10];
    let mut kills_against = [[0; 10]; 10];
    // Each generated kill also counts as an opposing player's death.
    for (index, count) in kills.iter().enumerate() {
        let enemy_side = 1 - index / 5;
        for _ in 0..*count {
            let victim = enemy_side * 5 + rng.random_range(0..5);
            deaths[victim] += 1;
            kills_against[index][victim] += 1;
        }
    }
    let players = (0..10)
        .map(|index| {
            let side = index / 5;
            let member = members.get(index);
            let game_name = member.map_or_else(
                || {
                    if side == 0 {
                        format!("蓝方路人 {}", index + 1)
                    } else {
                        format!("红方对手 {}", index - 4)
                    }
                },
                |member| member.nickname.clone(),
            );
            let damage =
                (rng.random_range(14..=52) * duration + rng.random_range(0..duration)) as i64;
            let team_kills: i64 = kills[side * 5..side * 5 + 5].iter().sum();
            let kills = kills[index];
            let multi = rng.random_range(1..=kills.min(5));
            let mut stats = BTreeMap::from([
                (DAMAGE.to_owned(), damage),
                (
                    "totalDamageDealt".to_owned(),
                    damage * rng.random_range(2..=4),
                ),
                (
                    "totalDamageTaken".to_owned(),
                    rng.random_range(15..=50) * duration,
                ),
                ("totalHeal".to_owned(), rng.random_range(1..=22) * duration),
                ("totalUnitsHealed".to_owned(), rng.random_range(1..=19)),
                ("kills".to_owned(), kills),
                ("hexKillBreakdownVerified".to_owned(), 1),
                ("deaths".to_owned(), deaths[index]),
                (
                    "assists".to_owned(),
                    rng.random_range(1..=team_kills - kills),
                ),
                (
                    "goldEarned".to_owned(),
                    rng.random_range(10..=18) * duration,
                ),
                (REMAINING_GOLD.to_owned(), rng.random_range(0..=5000)),
                (
                    "totalMinionsKilled".to_owned(),
                    rng.random_range(3..=duration / 12),
                ),
                (
                    "damageDealtToTurrets".to_owned(),
                    rng.random_range(0..=4500),
                ),
                (
                    "damageSelfMitigated".to_owned(),
                    rng.random_range(6..=40) * duration,
                ),
                ("timeCCingOthers".to_owned(), rng.random_range(5..=230)),
                (
                    "largestCriticalStrike".to_owned(),
                    rng.random_range(0..=1700),
                ),
                (
                    "longestTimeSpentLiving".to_owned(),
                    rng.random_range(40..=duration),
                ),
                ("largestMultiKill".to_owned(), multi),
                (
                    "largestKillingSpree".to_owned(),
                    rng.random_range(multi..=kills),
                ),
                ("champLevel".to_owned(), rng.random_range(12..=18)),
                ("firstBloodKill".to_owned(), i64::from(index == first_blood)),
                (
                    "firstBloodAssist".to_owned(),
                    i64::from(index == (first_blood / 5) * 5 + (first_blood + 1) % 5),
                ),
                ("firstTowerKill".to_owned(), i64::from(index == first_tower)),
                (
                    "firstTowerAssist".to_owned(),
                    i64::from(index == (first_tower / 5) * 5 + (first_tower + 1) % 5),
                ),
                ("gameEndedInSurrender".to_owned(), 0),
            ]);
            for (offset, key) in ["doubleKills", "tripleKills", "quadraKills", "pentaKills"]
                .into_iter()
                .enumerate()
            {
                stats.insert(key.to_owned(), i64::from(multi == offset as i64 + 2));
            }
            for (victim, &count) in kills_against[index].iter().enumerate().filter(|(_, count)| **count > 0) {
                stats.insert(format!("hexKillsAgainst{}", victim + 1), count);
            }
            equipment.shuffle(&mut rng);
            let occupied_slots = rng.random_range(3..=6);
            for (slot, &item) in equipment[..6].iter().enumerate() {
                stats.insert(format!("item{slot}"), if slot < occupied_slots { item } else { 0 });
            }
            Player {
                participant_id: index as i64 + 1,
                puuid: member.map_or_else(
                    || format!("sim-player-{}", index + 1),
                    |member| member.puuid.clone(),
                ),
                game_name,
                champion_id: champions[index],
                team_id: (side as i64 + 1) * 100,
                stats,
            }
        })
        .collect();
    MatchReport {
        room_code,
        platform_id: SIMULATION_PLATFORM.to_owned(),
        game_id: rng.random_range(1..=u64::MAX).to_string(),
        started_at: now() - duration * 1000,
        game_duration: duration,
        game_mode: "KIWI".to_owned(),
        map_id: 12,
        queue_id: Some(2400),
        winning_team_id: Some((winning_side as i64 + 1) * 100),
        team_towers: Some(towers),
        players,
    }
}
