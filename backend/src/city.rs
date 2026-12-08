use serde::{Deserialize, Serialize};

use crate::settlement::{Entrant, ResultRow};

pub(crate) const LITTLE_K_ID: &str = "littleK";
pub(crate) const DORM_VS_SOLO_ID: &str = "dormVsSolo";

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize, sqlx::FromRow)]
#[serde(deny_unknown_fields)]
pub(crate) struct CitySettings {
    pub enabled: bool,
    pub probability: u8,
}

pub(crate) async fn settings<'e>(
    executor: impl sqlx::Executor<'e, Database = sqlx::Sqlite>,
    id: &str,
) -> Result<CitySettings, sqlx::Error> {
    sqlx::query_as("SELECT enabled, probability FROM city_settings WHERE id=?")
        .bind(id)
        .fetch_one(executor)
        .await
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum City {
    LittleK,
    DormVsSolo(i64, i64),
    DormVsSoloReduced(i64, i64),
}

impl City {
    pub(crate) fn for_round(little_k: bool, solo_user_id: Option<i64>, participants: i64, reduced: bool) -> Option<Self> {
        match (little_k, solo_user_id, reduced) {
            (true, _, _) => Some(Self::LittleK),
            (false, Some(id), true) => Some(Self::DormVsSoloReduced(id, participants)),
            (false, Some(id), false) => Some(Self::DormVsSolo(id, participants)),
            _ => None,
        }
    }

    pub(crate) fn solo_bonus_percent(self) -> Option<i64> {
        match self {
            Self::DormVsSolo(_, 4) => Some(25),
            Self::DormVsSolo(_, 5) => Some(35),
            Self::DormVsSoloReduced(_, 4) => Some(20),
            Self::DormVsSoloReduced(_, 5) => Some(30),
            _ => None,
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::LittleK => LITTLE_K_ID,
            Self::DormVsSolo(..) | Self::DormVsSoloReduced(..) => DORM_VS_SOLO_ID,
        }
    }

    pub(crate) fn solo_user_id(self) -> Option<i64> {
        match self {
            Self::LittleK => None,
            Self::DormVsSolo(id, _) | Self::DormVsSoloReduced(id, _) => Some(id),
        }
    }
}

pub(crate) fn draw(roll: u8, little_k: CitySettings, dorm: CitySettings, solo_user_id: Option<i64>, participants: i64) -> Option<City> {
    if little_k.enabled && roll < little_k.probability {
        Some(City::LittleK)
    } else if dorm.enabled && roll >= 100 - dorm.probability {
        solo_user_id.map(|id| City::DormVsSoloReduced(id, participants))
    } else {
        None
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CityAward {
    kills: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    reached_at_ms: Option<i64>,
    tied_kills: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CityComparison {
    solo_participant_id: i64,
    dorm_damage: i64,
    solo_damage: i64,
    solo_bonus_percent: i64,
}

pub(crate) fn award(city: City, duration: i64, entrants: &[Entrant<'_>], rows: &mut [ResultRow]) -> Option<CityComparison> {
    match city {
        City::LittleK => {
            award_little_k(duration, entrants, rows);
            None
        }
        City::DormVsSolo(solo, participants) | City::DormVsSoloReduced(solo, participants) if duration >= 300 => {
            award_dorm_vs_solo(solo, participants, city.solo_bonus_percent()?, entrants, rows)
        }
        _ => None,
    }
}

fn award_dorm_vs_solo(solo_user_id: i64, participants: i64, solo_bonus_percent: i64, entrants: &[Entrant<'_>], rows: &mut [ResultRow]) -> Option<CityComparison> {
    // Only the full draft roster can compete. Entrants without a dealt hand joined later.
    if entrants.len() as i64 != participants || rows.iter().any(|row| row.excluded_from_ranking) {
        return None;
    }
    let solo = entrants.iter().position(|entrant| entrant.user_id == solo_user_id)?;
    let team = entrants[solo].player.team_id;
    if entrants.iter().any(|entrant| entrant.player.team_id != team || entrant.hand.is_none()) {
        return None;
    }
    let dorm_total: i128 = rows.iter().enumerate().filter(|(i, _)| *i != solo)
        .map(|(_, row)| i128::from(row.adjusted_damage)).sum();
    let dorm_size = i128::from(participants - 1);
    let dorm_damage = ((dorm_total + dorm_size / 2) / dorm_size) as i64;
    let solo_multiplier = i128::from(100 + solo_bonus_percent);
    let solo_damage = ((i128::from(rows[solo].adjusted_damage) * solo_multiplier + 50) / 100)
        .min(i128::from(i64::MAX)) as i64;
    for (index, row) in rows.iter_mut().enumerate() {
        row.pre_city_damage = Some(row.adjusted_damage);
        row.adjusted_damage = if index == solo { solo_damage } else { dorm_damage };
    }
    Some(CityComparison { solo_participant_id: rows[solo].participant_id, dorm_damage, solo_damage, solo_bonus_percent })
}

fn award_little_k(duration: i64, entrants: &[Entrant<'_>], rows: &mut [ResultRow]) {
    let mut candidates = Vec::new();
    for (index, (entrant, row)) in entrants.iter().zip(rows.iter()).enumerate() {
        if row.excluded_from_ranking {
            continue;
        }
        let stats = &entrant.player.stats;
        let Some(&kills) = stats.get("kills") else { return };
        let reached_at = stats.get("hexLastKillAtMs").copied().filter(|timestamp| {
            stats.get("hexTimelineVerified") == Some(&1) && (0..=(duration + 10) * 1000).contains(timestamp)
        });
        candidates.push((index, kills, reached_at));
    }
    let Some(max_kills) = candidates.iter().map(|&(_, kills, _)| kills).max() else { return };
    candidates.retain(|&(_, kills, _)| kills == max_kills);
    let tied_kills = candidates.len() > 1;
    let earliest = (tied_kills && max_kills > 0 && candidates.iter().all(|entry| entry.2.is_some()))
        .then(|| candidates.iter().filter_map(|entry| entry.2).min()).flatten();
    let decided_at = earliest.filter(|&time| candidates.iter().filter(|entry| entry.2 == Some(time)).count() == 1);
    if let Some(time) = earliest {
        candidates.retain(|entry| entry.2 == Some(time));
    }
    let winner = candidates.into_iter().map(|entry| entry.0).max_by_key(|&index| {
        let row = &rows[index];
        (row.adjusted_damage, std::cmp::Reverse(row.participant_id))
    }).expect("at least one eligible city candidate");
    rows[winner].city_award = Some(CityAward { kills: max_kills, reached_at_ms: decided_at, tied_kills });
}
