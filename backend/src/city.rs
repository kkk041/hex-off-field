use serde::{Deserialize, Serialize};

use crate::{
    draft::Card,
    hex_rules::Rule,
    matches::MatchReport,
    settlement::{Entrant, ResultRow},
};

pub(crate) const LITTLE_K_ID: &str = "littleK";
pub(crate) const DORM_VS_SOLO_ID: &str = "dormVsSolo";
pub(crate) const HEARTSTEEL_ID: &str = "heartsteel";
pub(crate) const QUICK_REFINE_ID: &str = "quickRefine";
// Old burst_city rows resolve to quickRefine. New deals store the rule version in event_city.
pub(crate) const QUICK_REFINE_STREAK_ID: &str = "quickRefineStreak";
pub(crate) const CHAOS_ID: &str = "chaos";
pub(crate) const PERFECT_FAREWELL_ID: &str = "perfectFarewell";
pub(crate) const TOTAL_MADNESS_ID: &str = "totalMadness";
pub(crate) const BRASS_BLAST_ID: &str = "brassBlast";
// This is the League in-game augment ID. It is read from playerAugment1..6
// in the post-game client report and is never dealt as an external hex card.
pub(crate) const BRASS_BLAST_AUGMENT_ID: i64 = 3071;
pub(crate) const BRASS_BLAST_CARD_ID: &str = "v16_city_brass_blast";
const CHAOS_CAP_PERCENT: i64 = 50;

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize, sqlx::FromRow)]
#[serde(deny_unknown_fields)]
pub(crate) struct CitySettings {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probability: Option<u8>,
    #[serde(
        default,
        rename = "damageCapEnabled",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub damage_cap_enabled: bool,
}

pub(crate) async fn settings<'e>(
    executor: impl sqlx::Executor<'e, Database = sqlx::Sqlite>,
    id: &str,
) -> Result<CitySettings, sqlx::Error> {
    sqlx::query_as(
        "SELECT enabled, CASE WHEN id<>'rebellion' THEN probability END AS probability,
                    damage_cap_enabled FROM city_settings WHERE id=?",
    )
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
    Isolated(i64, i64),
    Heartsteel,
    Chaos,
    ChaosUncapped,
    // Keep the original enum value for saved review contexts.
    QuickRefine,
    QuickRefineUnavailable,
    QuickRefineStreak,
    PerfectFarewell,
    TotalMadness,
    BrassBlast,
    Adventure(crate::adventure::Event),
}

impl City {
    pub(crate) fn for_round(
        little_k: bool,
        solo_user_id: Option<i64>,
        participants: i64,
        reduced: bool,
        isolated: bool,
        shared: Option<&str>,
        chaos_cap_enabled: bool,
    ) -> Option<Self> {
        match shared {
            Some(id) if crate::adventure::Event::parse(id).is_some() => {
                return crate::adventure::Event::parse(id).map(Self::Adventure);
            }
            Some(PERFECT_FAREWELL_ID) => return Some(Self::PerfectFarewell),
            Some(TOTAL_MADNESS_ID) => return Some(Self::TotalMadness),
            Some(BRASS_BLAST_ID) => return Some(Self::BrassBlast),
            Some(QUICK_REFINE_ID) => return Some(Self::QuickRefineUnavailable),
            Some(QUICK_REFINE_STREAK_ID) => return Some(Self::QuickRefineStreak),
            Some(HEARTSTEEL_ID) => return Some(Self::Heartsteel),
            Some(CHAOS_ID) => return Some(Self::chaos(chaos_cap_enabled)),
            _ => {}
        }
        match (little_k, solo_user_id, reduced, isolated) {
            (true, _, _, _) => Some(Self::LittleK),
            (false, Some(id), _, true) => Some(Self::Isolated(id, participants)),
            (false, Some(id), true, false) => Some(Self::DormVsSoloReduced(id, participants)),
            (false, Some(id), false, false) => Some(Self::DormVsSolo(id, participants)),
            _ => None,
        }
    }

    pub(crate) fn solo_bonus_percent(self) -> Option<i64> {
        match self {
            Self::DormVsSolo(_, 4) => Some(25),
            Self::DormVsSolo(_, 5) => Some(35),
            Self::DormVsSoloReduced(_, 4) => Some(20),
            Self::DormVsSoloReduced(_, 5) => Some(30),
            Self::Isolated(_, 4) => Some(15),
            Self::Isolated(_, 5) => Some(25),
            _ => None,
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::LittleK => LITTLE_K_ID,
            Self::Heartsteel => HEARTSTEEL_ID,
            Self::QuickRefine | Self::QuickRefineUnavailable | Self::QuickRefineStreak => {
                QUICK_REFINE_ID
            }
            Self::PerfectFarewell => PERFECT_FAREWELL_ID,
            Self::TotalMadness => TOTAL_MADNESS_ID,
            Self::BrassBlast => BRASS_BLAST_ID,
            Self::Adventure(event) => event.id(),
            Self::Chaos | Self::ChaosUncapped => CHAOS_ID,
            Self::DormVsSolo(..) | Self::DormVsSoloReduced(..) | Self::Isolated(..) => {
                DORM_VS_SOLO_ID
            }
        }
    }

    pub(crate) fn shared_id(self) -> Option<&'static str> {
        matches!(self, Self::Heartsteel | Self::Chaos | Self::ChaosUncapped).then(|| self.id())
    }

    pub(crate) fn finale_id(self) -> Option<&'static str> {
        matches!(self, Self::PerfectFarewell | Self::TotalMadness).then(|| self.id())
    }

    fn chaos(cap_enabled: bool) -> Self {
        if cap_enabled {
            Self::Chaos
        } else {
            Self::ChaosUncapped
        }
    }

    pub(crate) fn damage_cap_percent(self) -> Option<i64> {
        (self == Self::Chaos).then_some(CHAOS_CAP_PERCENT)
    }

    pub(crate) fn solo_user_id(self) -> Option<i64> {
        match self {
            Self::Adventure(_)
            | Self::LittleK
            | Self::Heartsteel
            | Self::Chaos
            | Self::ChaosUncapped
            | Self::QuickRefine
            | Self::QuickRefineUnavailable
            | Self::QuickRefineStreak
            | Self::PerfectFarewell
            | Self::TotalMadness
            | Self::BrassBlast => None,
            Self::DormVsSolo(id, _) | Self::DormVsSoloReduced(id, _) | Self::Isolated(id, _) => {
                Some(id)
            }
        }
    }

    pub(crate) fn allows_card(self, card: &Card) -> bool {
        if card.id == BRASS_BLAST_CARD_ID {
            return false;
        }
        if let Self::Adventure(event) = self {
            let kind = crate::adventure::variant(card);
            if event == crate::adventure::Event::Shuffle {
                return !card.requires_target()
                    && !matches!(card.rule, Some(Rule::PostGame { .. }))
                    && !card.rule.as_ref().is_some_and(|rule| {
                        rule.requires_enchanter() || rule.uses_previous_half()
                    })
                    && !matches!(
                        kind,
                        Some(
                            "damageLoan" | "lossStreak" | "winStreak" | "oldEnemies" | "softTarget"
                        )
                    );
            }
            if matches!(
                event,
                crate::adventure::Event::Emperor | crate::adventure::Event::Rebellion
            ) && matches!(
                kind,
                Some("twin" | "scratch" | "imperialBrand" | "consorts" | "regent" | "amnesty")
            ) {
                return false;
            }
        }
        match (self, &card.rule) {
            // Removing someone from the comparison also removes them from Little K's kill ranking.
            (Self::LittleK, Some(Rule::PostGame { variant })) => variant != "scratch",
            (Self::Isolated(..), Some(Rule::Interaction { variant })) => !matches!(
                variant.as_str(),
                "mercy" | "mercyUncapped" | "pressure" | "pressureRatio"
            ),
            (Self::Isolated(..), Some(Rule::PostGame { variant })) => !matches!(
                variant.as_str(),
                "twin" | "duel" | "dateTail" | "scratch" | "television"
            ),
            (Self::Isolated(..), Some(Rule::Milestone { variant })) => {
                !matches!(variant.as_str(), "roomAverage" | "roomAverageFlexible")
            }
            (Self::Heartsteel, Some(Rule::Milestone { variant })) => {
                !matches!(variant.as_str(), "noItemsEight" | "noItemsSix")
            }
            (Self::Heartsteel, Some(Rule::PostGame { variant })) => variant != "imperialBrand",
            (Self::Chaos | Self::ChaosUncapped, Some(Rule::PostGame { variant })) => {
                !matches!(variant.as_str(), "twin" | "scratch" | "television")
            }
            (Self::Chaos | Self::ChaosUncapped, Some(Rule::Interaction { variant })) => !matches!(
                variant.as_str(),
                "mercy" | "mercyUncapped" | "pressure" | "pressureRatio"
            ),
            _ => true,
        }
    }
}

pub(crate) async fn draw<'e>(
    executor: impl sqlx::Executor<'e, Database = sqlx::Sqlite>,
    room_id: i64,
    roll: u8,
    solo_user_id: Option<i64>,
    participants: i64,
) -> Result<Option<City>, sqlx::Error> {
    let settings: Vec<(String, u8, bool)> = sqlx::query_as(
        "SELECT s.id, COALESCE(r.probability,s.probability), s.damage_cap_enabled FROM city_settings s
         LEFT JOIN room_city_rules r ON r.room_id=? AND r.city=s.id
         WHERE s.enabled=1 AND COALESCE(r.enabled,1)=1 AND s.id<>'rebellion' ORDER BY s.id",
    ).bind(room_id).fetch_all(executor).await?;
    let mut remaining = i64::from(roll);
    for (id, probability, damage_cap_enabled) in settings {
        remaining -= i64::from(probability);
        if remaining < 0 {
            return Ok(match id.as_str() {
                LITTLE_K_ID => Some(City::LittleK),
                DORM_VS_SOLO_ID => solo_user_id.map(|id| City::Isolated(id, participants)),
                TOTAL_MADNESS_ID => Some(City::TotalMadness),
                HEARTSTEEL_ID => Some(City::Heartsteel),
                BRASS_BLAST_ID => Some(City::BrassBlast),
                QUICK_REFINE_ID => Some(City::QuickRefineStreak),
                CHAOS_ID => Some(City::chaos(damage_cap_enabled)),
                _ => crate::adventure::Event::parse(&id)
                    .filter(|event| event.eligible(participants))
                    .map(City::Adventure),
            });
        }
    }
    Ok(None)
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

#[derive(Serialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub(crate) enum CityAdjustment {
    Adventure {
        text: String,
    },
    PerfectFarewell {
        previous_games: usize,
        previous_damage: i128,
    },
    TotalMadness {
        reversed_digits: String,
    },
    BrassBlast {
        selected: bool,
        percent: i64,
    },
    Heartsteel {
        equipped: Option<bool>,
        percent: i64,
    },
    QuickRefine {
        quick_kills: Option<i64>,
        percent: i64,
    },
    QuickRefineUnavailable,
    QuickRefineStreak {
        followup_kills: i64,
        death_triples: i64,
        percent: i64,
    },
    QuickRefineMissingTimeline,
    Chaos {
        kills: i64,
        deaths: i64,
        gain_percent: i64,
        loss_percent: i64,
        percent: i64,
    },
}

pub(crate) fn award(
    city: City,
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
) -> Option<CityComparison> {
    let duration = report.game_duration;
    match city {
        City::LittleK => {
            award_little_k(duration, entrants, rows);
            None
        }
        City::DormVsSolo(solo, participants)
        | City::DormVsSoloReduced(solo, participants)
        | City::Isolated(solo, participants)
            if duration >= 300 =>
        {
            award_dorm_vs_solo(
                solo,
                participants,
                city.solo_bonus_percent()?,
                entrants,
                rows,
            )
        }
        City::Heartsteel
        | City::Chaos
        | City::ChaosUncapped
        | City::QuickRefine
        | City::QuickRefineUnavailable
        | City::QuickRefineStreak
        | City::BrassBlast
            if duration >= 300 =>
        {
            apply_damage_city(city, report, entrants, rows);
            None
        }
        _ => None,
    }
}

pub(crate) fn apply_finale(
    city: City,
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
    history: &std::collections::BTreeMap<i64, FarewellHistory>,
) {
    for (entrant, row) in entrants.iter().zip(rows) {
        let before = row.adjusted_damage;
        let (damage, adjustment) = match city {
            City::PerfectFarewell => {
                let prior = history.get(&entrant.user_id).copied().unwrap_or_default();
                let count = prior.games as i128 + 1;
                let current = i128::from(row.original_damage);
                let average = (prior.damage + current + count / 2) / count;
                (
                    average as i64,
                    CityAdjustment::PerfectFarewell {
                        previous_games: prior.games,
                        previous_damage: prior.damage,
                    },
                )
            }
            City::TotalMadness => {
                let (damage, reversed_digits) = crate::hex_interactions::reverse_score(before);
                (damage, CityAdjustment::TotalMadness { reversed_digits })
            }
            _ => return,
        };
        row.pre_city_damage = Some(if city == City::PerfectFarewell {
            row.original_damage
        } else {
            before
        });
        row.city_adjustment = Some(adjustment);
        row.adjusted_damage = damage;
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
pub(crate) struct FarewellHistory {
    games: usize,
    damage: i128,
}

pub(crate) enum FarewellMatches {
    RealBefore(i64),
    Simulated,
}

pub(crate) async fn farewell_history(
    connection: &mut sqlx::SqliteConnection,
    room_key: &str,
    matches: FarewellMatches,
) -> Result<std::collections::BTreeMap<i64, FarewellHistory>, sqlx::Error> {
    let real_before = match matches {
        FarewellMatches::RealBefore(started_at) => Some(started_at),
        FarewellMatches::Simulated => None,
    };
    // The simulated result is attached to the room after this read, so all its saved matches are prior matches.
    let scores: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT json_extract(member.value,'$.userId'), p.champion_damage
         FROM room_match r JOIN match g USING(platform_id,game_id)
         JOIN json_each(r.member_snapshot) member
         JOIN match_player p ON p.platform_id=r.platform_id AND p.game_id=r.game_id
             AND p.team_id=r.owner_player_team_id AND p.puuid=json_extract(member.value,'$.puuid')
         WHERE r.room_key=?1 AND ((?2 IS NULL AND r.platform_id=?3)
                                  OR (?2 IS NOT NULL AND r.platform_id<>?3 AND g.started_at<?2))
           AND g.duration_seconds>=300 AND json_type(r.hex_result,'$.reviewContext') IS NULL",
    )
    .bind(room_key)
    .bind(real_before)
    .bind(crate::matches::SIMULATION_PLATFORM)
    .fetch_all(connection)
    .await?;
    let mut history: std::collections::BTreeMap<i64, FarewellHistory> = Default::default();
    for (user_id, damage) in scores {
        let score = history.entry(user_id).or_default();
        score.games += 1;
        score.damage += i128::from(damage);
    }
    Ok(history)
}

fn quick_refine_streak(
    stats: &std::collections::BTreeMap<String, i64>,
) -> Option<(i64, CityAdjustment)> {
    let followup_kills = *stats.get("hexFollowupKills10s")?;
    let death_triples = *stats.get("hexDeathTriples60s")?;
    let kills = *stats.get("kills")?;
    let deaths = *stats.get("deaths")?;
    if stats.get("hexTimelineVerified") != Some(&1)
        || kills < 0
        || deaths < 0
        || !(0..=(kills - 1).max(0)).contains(&followup_kills)
        || !(0..=deaths / 3).contains(&death_triples)
    {
        return None;
    }
    let percent = followup_kills
        .checked_mul(2)?
        .checked_sub(death_triples.checked_mul(5)?)?;
    Some((
        percent,
        CityAdjustment::QuickRefineStreak {
            followup_kills,
            death_triples,
            percent,
        },
    ))
}

fn apply_damage_city(
    city: City,
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
) {
    let Some(team) = entrants.first().map(|entrant| entrant.player.team_id) else {
        return;
    };
    let chaos_totals = matches!(city, City::Chaos | City::ChaosUncapped)
        .then(|| team_kill_totals(report, team))
        .flatten();
    for (entrant, row) in entrants.iter().zip(rows) {
        if entrant.player.team_id != team || row.excluded_from_ranking {
            continue;
        }
        let (percent, adjustment) = if city == City::BrassBlast {
            let selected = (1..=6).any(|slot| {
                entrant.player.stats.get(&format!("playerAugment{slot}"))
                    == Some(&BRASS_BLAST_AUGMENT_ID)
            });
            let percent = i64::from(selected) * 10;
            (percent, CityAdjustment::BrassBlast { selected, percent })
        } else if city == City::Heartsteel {
            let slots = (0..6).map(|slot| entrant.player.stats.get(&format!("item{slot}")));
            let equipped = if slots
                .clone()
                .any(|item| matches!(item, Some(3084 | 223084)))
            {
                Some(true)
            } else if slots.clone().all(|item| item.is_some()) {
                Some(false)
            } else {
                None
            };
            let percent = if equipped == Some(true) { 10 } else { 0 };
            (percent, CityAdjustment::Heartsteel { equipped, percent })
        } else if city == City::QuickRefineStreak {
            quick_refine_streak(&entrant.player.stats)
                .unwrap_or((0, CityAdjustment::QuickRefineMissingTimeline))
        } else if city == City::QuickRefineUnavailable {
            (0, CityAdjustment::QuickRefineUnavailable)
        } else if city == City::QuickRefine {
            let stats = &entrant.player.stats;
            let quick_kills = stats.get("hexQuickKills").copied().filter(|&count| {
                stats.get("hexTimelineVerified") == Some(&1)
                    && stats
                        .get("kills")
                        .is_some_and(|&kills| (0..=kills.saturating_sub(1).max(0)).contains(&count))
            });
            let percent = quick_kills.unwrap_or(0).saturating_mul(3);
            (
                percent,
                CityAdjustment::QuickRefine {
                    quick_kills,
                    percent,
                },
            )
        } else {
            let Some((kills, deaths)) = chaos_totals else {
                return;
            };
            let roll_total = |count, kind| {
                (0..count)
                    .map(|event| {
                        1 + (crate::hex_interactions::fixed_roll(
                            report,
                            row.participant_id,
                            event,
                            kind,
                        ) % 5) as i64
                    })
                    .sum::<i64>()
            };
            let gain_percent = roll_total(kills, "chaos-kill");
            let loss_percent = roll_total(deaths, "chaos-death");
            let net_percent = gain_percent - loss_percent;
            let percent = city
                .damage_cap_percent()
                .map_or(net_percent, |cap| net_percent.clamp(-cap, cap));
            (
                percent,
                CityAdjustment::Chaos {
                    kills,
                    deaths,
                    gain_percent,
                    loss_percent,
                    percent,
                },
            )
        };
        row.pre_city_damage = Some(row.adjusted_damage);
        row.city_adjustment = Some(adjustment);
        row.adjusted_damage = ((i128::from(row.adjusted_damage) * (100 + i128::from(percent)) + 50)
            / 100)
            .clamp(0, i128::from(i64::MAX)) as i64;
    }
}

fn team_kill_totals(report: &MatchReport, team: i64) -> Option<(i64, i64)> {
    let players = report
        .players
        .iter()
        .filter(|player| player.team_id == team);
    if players.clone().count() != 5 {
        return None;
    }
    let (mut kills, mut deaths) = (0_i64, 0_i64);
    for player in players {
        kills = kills.checked_add(*player.stats.get("kills")?)?;
        deaths = deaths.checked_add(*player.stats.get("deaths")?)?;
    }
    // Bound the per-event rolls even if a malformed report supplies huge counters.
    (kills <= 2_000 && deaths <= 2_000).then_some((kills, deaths))
}

fn award_dorm_vs_solo(
    solo_user_id: i64,
    participants: i64,
    solo_bonus_percent: i64,
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
) -> Option<CityComparison> {
    // Only the full draft roster can compete. Entrants without a dealt hand joined later.
    if entrants.len() as i64 != participants || rows.iter().any(|row| row.excluded_from_ranking) {
        return None;
    }
    let solo = entrants
        .iter()
        .position(|entrant| entrant.user_id == solo_user_id)?;
    let team = entrants[solo].player.team_id;
    if entrants
        .iter()
        .any(|entrant| entrant.player.team_id != team || entrant.hand.is_none())
    {
        return None;
    }
    let dorm_total: i128 = rows
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != solo)
        .map(|(_, row)| i128::from(row.adjusted_damage))
        .sum();
    let dorm_size = i128::from(participants - 1);
    let dorm_damage = ((dorm_total + dorm_size / 2) / dorm_size) as i64;
    let solo_multiplier = i128::from(100 + solo_bonus_percent);
    let solo_damage = ((i128::from(rows[solo].adjusted_damage) * solo_multiplier + 50) / 100)
        .min(i128::from(i64::MAX)) as i64;
    for (index, row) in rows.iter_mut().enumerate() {
        row.pre_city_damage = Some(row.adjusted_damage);
        row.adjusted_damage = if index == solo {
            solo_damage
        } else {
            dorm_damage
        };
    }
    Some(CityComparison {
        solo_participant_id: rows[solo].participant_id,
        dorm_damage,
        solo_damage,
        solo_bonus_percent,
    })
}

fn award_little_k(duration: i64, entrants: &[Entrant<'_>], rows: &mut [ResultRow]) {
    let mut candidates = Vec::new();
    for (index, (entrant, row)) in entrants.iter().zip(rows.iter()).enumerate() {
        if row.excluded_from_ranking {
            continue;
        }
        let stats = &entrant.player.stats;
        let Some(&kills) = stats.get("kills") else {
            return;
        };
        let reached_at = stats.get("hexLastKillAtMs").copied().filter(|timestamp| {
            stats.get("hexTimelineVerified") == Some(&1)
                && (0..=(duration + 10) * 1000).contains(timestamp)
        });
        candidates.push((index, kills, reached_at));
    }
    let Some(max_kills) = candidates.iter().map(|&(_, kills, _)| kills).max() else {
        return;
    };
    candidates.retain(|&(_, kills, _)| kills == max_kills);
    let tied_kills = candidates.len() > 1;
    let earliest =
        (tied_kills && max_kills > 0 && candidates.iter().all(|entry| entry.2.is_some()))
            .then(|| candidates.iter().filter_map(|entry| entry.2).min())
            .flatten();
    let decided_at = earliest.filter(|&time| {
        candidates
            .iter()
            .filter(|entry| entry.2 == Some(time))
            .count()
            == 1
    });
    if let Some(time) = earliest {
        candidates.retain(|entry| entry.2 == Some(time));
    }
    let winner = candidates
        .into_iter()
        .map(|entry| entry.0)
        .max_by_key(|&index| {
            let row = &rows[index];
            (row.adjusted_damage, std::cmp::Reverse(row.participant_id))
        })
        .expect("at least one eligible city candidate");
    rows[winner].city_award = Some(CityAward {
        kills: max_kills,
        reached_at_ms: decided_at,
        tied_kills,
    });
}
