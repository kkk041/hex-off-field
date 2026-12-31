use std::{collections::BTreeMap, sync::LazyLock};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{
    city::{City, CityAdjustment, CityAward, CityComparison},
    draft::{Card, LEGACY_CARDS as CARDS, LockedHand},
    match_review::{self, ReviewContext, ReviewStatus},
    matches::{DAMAGE, MatchReport, Player},
};

static CHAMPION_TAGS: LazyLock<BTreeMap<i64, Vec<String>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("champion_tags.json")).expect("valid champion tags")
});

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultRow {
    pub participant_id: i64,
    pub nickname: String,
    pub card: Option<Card>,
    pub applied_card: Option<Card>,
    pub automatic: bool,
    pub original_damage: i64,
    pub adjusted_damage: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) healing_replacement: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) city_award: Option<CityAward>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pre_city_damage: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) city_adjustment: Option<CityAdjustment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_damage: Option<String>,
    pub reason: Option<String>,
    pub team_effects: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) excluded_from_ranking: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) card_disabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) manual_review: Option<ReviewStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) damage_prediction: Option<match_review::DamagePrediction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) post_game: Option<crate::post_game::Outcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) claim_vote: Option<crate::round_effects::ClaimView>,
    #[serde(skip_serializing)]
    pub(crate) loan_borrowed: bool,
}

impl ResultRow {
    pub(crate) fn rank_key(&self) -> (bool, i64) {
        (self.city_award.is_some(), self.adjusted_damage)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settlement {
    pub version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) city: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) city_comparison: Option<CityComparison>,
    pub players: Vec<ResultRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    review_context: Option<ReviewContext>,
}

pub(crate) struct Entrant<'a> {
    pub player: &'a Player,
    pub nickname: String,
    pub hand: Option<&'a LockedHand>,
    pub user_id: i64,
    pub previous_damage: Option<i64>,
}

impl Player {
    fn stat(&self, name: &str) -> Option<f64> {
        self.stats.get(name).map(|&value| value as f64)
    }

    fn damage(&self) -> f64 {
        self.stats[DAMAGE] as f64
    }
}

fn sum(players: &[&Player], field: &str) -> Option<f64> {
    players
        .iter()
        .try_fold(0.0, |total, player| Some(total + player.stat(field)?))
}

fn maximum(players: &[&Player], field: &str) -> Option<f64> {
    players
        .iter()
        .try_fold(0.0_f64, |max, player| Some(max.max(player.stat(field)?)))
}

fn multiplier(condition: bool, bonus: f64) -> f64 {
    if condition { bonus } else { 1.0 }
}

fn enough_damage(player: &Player, duration: i64) -> bool {
    let raw = player.damage();
    raw >= (duration * 22).max(12000) as f64
        || raw >= 4000.0
            && player
                .stat("timeCCingOthers")
                .is_some_and(|seconds| seconds >= 90.0)
}

struct Rules<'a> {
    report: &'a MatchReport,
    player: &'a Player,
    allies: Vec<&'a Player>,
    enemies: Vec<&'a Player>,
}

#[derive(Default)]
struct Effect {
    flat: f64,
    multiplier: Option<f64>,
    replacement: Option<f64>,
    team_multiplier: Option<f64>,
    target_multiplier: Option<f64>,
    transfer: f64,
}

impl Rules<'_> {
    fn won(&self) -> Option<bool> {
        self.report
            .winning_team_id
            .map(|team| team == self.player.team_id)
    }

    fn raw_totals(&self) -> (f64, f64) {
        (
            self.allies.iter().map(|p| p.damage()).sum(),
            self.enemies.iter().map(|p| p.damage()).sum(),
        )
    }

    fn contributes(&self) -> bool {
        let (allied, enemy) = self.raw_totals();
        allied > 0.0 && self.player.damage() / allied >= 0.18 && allied / (allied + enemy) >= 0.40
    }

    fn fought(&self) -> bool {
        let (allied, enemy) = self.raw_totals();
        allied >= enemy * 0.65 && sum(&self.allies, "deaths").is_some_and(|deaths| deaths <= 120.0)
    }

    fn roll(&self, salt: &str) -> u16 {
        let bytes = Sha256::digest(format!(
            "{}:{}:{}:{salt}",
            self.report.platform_id, self.report.game_id, self.player.participant_id
        ));
        u16::from_be_bytes([bytes[0], bytes[1]])
    }

    fn resolve_card<'a>(&self, card: &'a Card) -> &'a Card {
        let roll = self.roll(&card.id) as usize;
        match card.id.as_str() {
            "fun_008" => &CARDS[roll % 30],
            "fun_009" => &CARDS[40 + roll % 7],
            _ => card,
        }
    }

    fn effect(
        &self,
        card: &str,
        room: &[Entrant<'_>],
        own: &Entrant<'_>,
        target: Option<usize>,
    ) -> Option<Effect> {
        let stat = |key| self.player.stat(key);
        let (allied, enemy) = self.raw_totals();
        let raw = self.player.damage();
        let share = if allied > 0.0 { raw / allied } else { 0.0 };
        let damage_core = || {
            if share >= 0.28 {
                1.30
            } else if share <= 0.10 {
                0.75
            } else {
                1.0
            }
        };
        let mut result = Effect::default();
        let add = |value: f64, cap: f64| value.min(raw * cap.min(1.2));
        let death = || stat("deaths");
        let participation = || Some(stat("kills")? + stat("assists")?);
        let role = |tag| {
            CHAMPION_TAGS
                .get(&self.player.champion_id)
                .map(|tags| tags.iter().any(|value| value == tag))
        };
        let duration = self.report.game_duration;
        let factor = match card {
            "dmg_001" => {
                result.flat = add(stat("totalHeal")? * 0.40, 1.0);
                1.0
            }
            "dmg_002" => {
                result.flat = add(stat("totalDamageTaken")? * 0.20, 0.8);
                1.0
            }
            "dmg_003" => {
                let seconds = stat("timeCCingOthers")?;
                result.flat = add(
                    (seconds.min(180.0) + (seconds - 180.0).max(0.0) * 0.5) * 700.0,
                    1.0,
                );
                1.0
            }
            "dmg_004" => {
                result.flat = add(stat("damageSelfMitigated")? * 0.18, 0.7);
                1.0
            }
            "dmg_005" => {
                result.flat = add(stat("kills")? * 1200.0 + stat("assists")? * 700.0, 0.8);
                1.0
            }
            "dmg_006" => {
                result.flat = add(stat("largestCriticalStrike")? * 2.5, 0.6);
                1.0
            }
            "dmg_007" => {
                result.flat = add(
                    stat("totalHeal")?
                        * if stat("totalUnitsHealed")? >= 8.0 {
                            0.55
                        } else {
                            0.40
                        },
                    1.0,
                );
                1.0
            }
            "dmg_008" => {
                result.flat = add(stat("longestTimeSpentLiving")? * 1000.0 / 60.0, 0.5);
                1.0
            }
            "dmg_009" => {
                let count = stat("largestMultiKill")?;
                result.flat = add(
                    if count >= 4.0 {
                        9000.0
                    } else if count >= 3.0 {
                        4000.0
                    } else if count >= 2.0 {
                        1500.0
                    } else {
                        0.0
                    },
                    0.6,
                );
                1.0
            }
            "dmg_010" => {
                result.flat = add(stat("damageDealtToTurrets")? * 0.40, 0.5);
                1.0
            }
            "risk_001" => {
                if self.won()? {
                    1.8
                } else {
                    0.6
                }
            }
            "risk_002" => {
                if enough_damage(self.player, duration) {
                    0.7 + self.roll(card) as f64 / u16::MAX as f64 * 0.7
                } else {
                    0.85
                }
            }
            "risk_003" => (1.4 - death()? * 0.12).max(0.6),
            "risk_004" => {
                if sum(&self.allies, "deaths")? <= 45.0
                    && self
                        .allies
                        .iter()
                        .all(|p| p.damage() >= allied * 0.18 && enough_damage(p, duration))
                {
                    result.team_multiplier = Some(1.25);
                }
                1.0
            }
            "risk_005" => {
                if duration > 1200 {
                    1.25
                } else {
                    0.85
                }
            }
            "risk_006" => {
                let mut gold = room
                    .iter()
                    .map(|p| p.player.stat("goldEarned"))
                    .collect::<Option<Vec<_>>>()?;
                gold.sort_by(f64::total_cmp);
                let median = (gold[(gold.len() - 1) / 2] + gold[gold.len() / 2]) / 2.0;
                if stat("goldEarned")? >= median {
                    1.2
                } else {
                    0.9
                }
            }
            "risk_007" => {
                let kills = stat("kills")?;
                if kills >= 8.0 {
                    1.4
                } else if kills <= 2.0 {
                    0.75
                } else {
                    1.0
                }
            }
            "risk_008" => {
                let assists = stat("assists")?;
                if assists >= 12.0 {
                    1.35
                } else if assists <= 3.0 {
                    0.8
                } else {
                    1.0
                }
            }
            "risk_009" => {
                if !self.won()? && stat("gameEndedInSurrender")? != 0.0 {
                    0.7
                } else {
                    1.05
                }
            }
            "risk_010" => {
                if death()? >= 8.0 {
                    result.flat = -18000.0;
                }
                1.45
            }
            "duel_001" => {
                result.team_multiplier = (allied > enemy).then_some(1.12);
                1.0
            }
            "duel_002" => damage_core(),
            "duel_003" => {
                let rival = self
                    .enemies
                    .iter()
                    .filter(|p| p.champion_id == self.player.champion_id)
                    .map(|p| p.damage())
                    .max_by(f64::total_cmp);
                match rival {
                    Some(value) if raw > value => 1.30,
                    Some(value) if raw < value => 0.85,
                    Some(_) => 1.0,
                    None => damage_core(),
                }
            }
            "duel_004" => {
                let enemies = self
                    .enemies
                    .iter()
                    .map(|p| p.stat("deaths"))
                    .collect::<Option<Vec<_>>>()?;
                let deaths = death()?;
                multiplier(
                    participation()? >= 3.0 && enemies.iter().all(|&value| deaths <= value),
                    1.25,
                )
            }
            "duel_005" => multiplier(
                self.won()?
                    && stat("totalDamageTaken")? >= maximum(&self.enemies, "totalDamageTaken")?,
                1.25,
            ),
            "duel_006" => {
                result.team_multiplier = (sum(&self.allies, "timeCCingOthers")?
                    > sum(&self.enemies, "timeCCingOthers")?)
                .then_some(1.15);
                1.0
            }
            "duel_007" => {
                let [blue, red] = self.report.team_towers?;
                let towers = if self.player.team_id == 100 {
                    blue > red
                } else {
                    red > blue
                };
                result.team_multiplier = towers.then_some(1.15);
                1.0
            }
            "duel_008" => multiplier(
                stat("firstTowerKill")? > 0.0 || stat("firstTowerAssist")? > 0.0,
                1.20,
            ),
            "duel_009" => {
                if stat("firstBloodKill")? > 0.0 {
                    1.25
                } else if stat("firstBloodAssist")? > 0.0 {
                    1.12
                } else {
                    0.92
                }
            }
            "duel_010" => multiplier(!self.won()? && raw >= maximum(&self.enemies, DAMAGE)?, 1.35),
            "role_001" => multiplier(role("Support")?, 1.45),
            "role_002" => {
                if role("Tank")? {
                    1.0 + (stat("totalDamageTaken")? / 5000.0).floor().min(5.0) * 0.07
                } else {
                    1.0
                }
            }
            "role_003" => multiplier(role("Mage")?, 1.18),
            "role_004" => multiplier(role("Fighter")?, 1.10),
            "role_005" => multiplier(role("Assassin")?, 1.12),
            "role_006" => multiplier(duration > 1200 && share >= 0.25, 1.35),
            "role_007" => multiplier(duration <= 900, 1.25),
            "role_008" => {
                let level = stat("champLevel")?;
                if level >= 17.0 {
                    1.18
                } else if level <= 13.0 {
                    0.9
                } else {
                    1.0
                }
            }
            "role_009" => {
                let multi: f64 = ["doubleKills", "tripleKills", "quadraKills", "pentaKills"]
                    .iter()
                    .try_fold(0.0, |count, key| Some(count + stat(key)?))?;
                if stat("largestKillingSpree")? >= 5.0 {
                    1.25
                } else {
                    multiplier(multi >= 4.0, 1.15)
                }
            }
            "role_010" => multiplier(death()? == 0.0 && participation()? >= 10.0, 1.30),
            "fun_001" => [0.7, 1.0, 1.3][self.roll(card) as usize % 3],
            "fun_002" => {
                target?;
                result.transfer = raw * 0.25;
                0.75
            }
            "fun_003" => {
                target?;
                result.target_multiplier = Some(1.15);
                0.90
            }
            "fun_004" => {
                result.replacement = own.previous_damage.map(|value| value as f64 * 0.85);
                1.0
            }
            "fun_005" => {
                let average = enemy / self.enemies.len() as f64;
                result.replacement = Some(raw.max(average * 0.9));
                1.0
            }
            "fun_006" => {
                if death()? == 0.0 {
                    1.35
                } else {
                    0.75
                }
            }
            "fun_007" => {
                if stat("kills")? >= maximum(&self.allies, "kills")? {
                    1.30
                } else {
                    0.90
                }
            }
            "fun_010" => {
                let everyone = room.len() == 5
                    && room
                        .iter()
                        .all(|p| p.hand.is_some_and(|hand| hand.card_id == card));
                if everyone { 1.20 } else { 0.95 }
            }
            _ => return None,
        };
        result.multiplier = Some(factor);
        Some(result)
    }
}

#[cfg(test)]
pub(crate) fn settle(
    report: &MatchReport,
    entrants: &[Entrant<'_>],
) -> Result<Settlement, sqlx::Error> {
    settle_for_city(report, entrants, None)
}

pub(crate) fn settle_for_city(
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    city: Option<City>,
) -> Result<Settlement, sqlx::Error> {
    settle_with_reviews(report, entrants, &BTreeMap::new(), city)
}

pub(crate) fn settle_with_reviews(
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    decisions: &BTreeMap<i64, bool>,
    city: Option<City>,
) -> Result<Settlement, sqlx::Error> {
    settle_with_extras(report, entrants, decisions, city, &Default::default())
}

pub(crate) fn settle_with_extras(
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    decisions: &BTreeMap<i64, bool>,
    city: Option<City>,
    extras: &crate::round_effects::RoundExtras,
) -> Result<Settlement, sqlx::Error> {
    let mut cards: Vec<_> = entrants.iter()
        .map(|entrant| entrant.hand.map(LockedHand::card).transpose())
        .collect::<Result<_, _>>()?;
    let removed = crate::new_hex::hatred_target(&cards, entrants)
        .map(|(source, target)| (source, target, cards[target].take().expect("selected card")));
    let mut rows = Vec::with_capacity(entrants.len());
    let mut factors = vec![1.0; entrants.len()];
    let mut base = Vec::with_capacity(entrants.len());
    let mut penalties = Vec::with_capacity(entrants.len());
    let mut transfers = vec![0.0; entrants.len()];
    let mut team_effects = vec![Vec::new(); entrants.len()];
    for (index, (own, card)) in entrants.iter().zip(cards).enumerate() {
        let player = own.player;
        let rules = Rules {
            report,
            player,
            allies: report
                .players
                .iter()
                .filter(|p| p.team_id == player.team_id)
                .collect(),
            enemies: report
                .players
                .iter()
                .filter(|p| p.team_id != player.team_id)
                .collect(),
        };
        let raw = player.damage();
        let active = enough_damage(player, report.game_duration);
        let boosts_allowed = active && rules.contributes();
        let applied = card.as_ref().map(|card| rules.resolve_card(card));
        let mut reason = None;
        let mut starting = raw;
        let mut penalty = 0.0;
        if let Some(applied) = applied {
            let mut target = own
                .hand
                .and_then(|hand| hand.target_user_id)
                .and_then(|id| {
                    entrants
                        .iter()
                        .position(|entrant| entrant.user_id == id && id != own.user_id)
                });
            if target.is_none()
                && own.hand.is_some_and(|hand| hand.target_user_id.is_none())
                && matches!(applied.id.as_str(), "fun_002" | "fun_003")
                && entrants.len() > 1
            {
                let offset = rules.roll("target") as usize % (entrants.len() - 1);
                target = Some(if offset >= index { offset + 1 } else { offset });
            }
            if let Some(effect) = rules.effect(&applied.id, entrants, own, target) {
                let duel = applied.id.starts_with("duel_");
                let can_multiply = boosts_allowed && (!duel || rules.fought());
                let factor = effect.multiplier.unwrap_or(1.0);
                factors[index] *= if factor > 1.0 && !can_multiply {
                    1.0
                } else {
                    factor
                };
                if active {
                    starting += effect.flat.max(0.0);
                    if let Some(value) = effect.replacement {
                        starting = if boosts_allowed || value < raw {
                            value.min(raw * 2.5)
                        } else {
                            raw
                        };
                    }
                }
                penalty += effect.flat.min(0.0);
                if (effect.flat > 0.0 && !active)
                    || (factor > 1.0 || effect.team_multiplier.is_some()) && !can_multiply
                {
                    reason = Some("本局未达到加成条件");
                }
                if can_multiply {
                    if let Some(factor) = effect.team_multiplier {
                        for (recipient, teammate) in entrants.iter().enumerate() {
                            if enough_damage(teammate.player, report.game_duration) {
                                factors[recipient] *= factor;
                                if recipient != index {
                                    team_effects[recipient].push(applied.name.clone());
                                }
                            }
                        }
                    }
                }
                if let Some(target) = target {
                    let recipient = entrants[target].player;
                    let recipient_active = enough_damage(recipient, report.game_duration);
                    let transfer = if recipient_active {
                        effect
                            .transfer
                            .min(recipient.damage() * 1.2 - transfers[target])
                            .max(0.0)
                    } else {
                        0.0
                    };
                    transfers[target] += transfer;
                    if effect.transfer > 0.0 {
                        factors[index] *= (raw - transfer) / raw.max(1.0) / 0.75;
                    }
                    let target_bonus = effect
                        .target_multiplier
                        .filter(|_| active && recipient_active);
                    if let Some(factor) = target_bonus {
                        factors[target] *= factor;
                    }
                    if transfer > 0.0 || target_bonus.is_some() {
                        team_effects[target].push(applied.name.clone());
                    }
                }
            } else {
                reason = Some(if matches!(applied.id.as_str(), "fun_002" | "fun_003") {
                    "这局没有找到选中的队友"
                } else {
                    "这局缺少这张牌需要的数据"
                });
            }
        }
        base.push(starting);
        penalties.push(penalty);
        rows.push(ResultRow {
            participant_id: player.participant_id,
            nickname: own.nickname.clone(),
            card: card.clone(),
            applied_card: applied
                .filter(|effect| card.as_ref().is_some_and(|card| card.id != effect.id))
                .cloned(),
            automatic: own.hand.is_some_and(|hand| hand.automatic),
            original_damage: player.stats[DAMAGE],
            adjusted_damage: player.stats[DAMAGE],
            healing_replacement: card.as_ref().and_then(|card| card.rule.as_ref())
                .and_then(|rule| rule.healing_replacement(player)),
            city_award: None,
            pre_city_damage: None,
            city_adjustment: None,
            display_damage: None,
            reason: reason.map(str::to_owned),
            team_effects: Vec::new(),
            excluded_from_ranking: false,
            card_disabled: false,
            manual_review: None,
            damage_prediction: None,
            post_game: None,
            claim_vote: None,
            loan_borrowed: false,
        });
    }
    for (index, row) in rows.iter_mut().enumerate() {
        let raw = row.original_damage as f64;
        let surrendered = entrants[index].player.stat("gameEndedInSurrender") == Some(1.0)
            && report
                .winning_team_id
                .is_some_and(|team| team != entrants[index].player.team_id);
        let adjusted =
            (base[index] * factors[index].min(2.5) + penalties[index] + transfers[index])
                * if surrendered { 0.90 } else { 1.0 };
        row.adjusted_damage = adjusted.max(raw * 0.40).round() as i64;
        row.team_effects = std::mem::take(&mut team_effects[index]);
        if let Some((card, rule)) = row.card.as_ref().and_then(|card| Some((card, card.rule.as_ref()?))) {
            let own = &entrants[index];
            if rule.uses_damage_prediction() {
                row.damage_prediction = own.hand.and_then(|hand| hand.predicted_damage)
                    .map(match_review::DamagePrediction::new);
            }
            let (adjusted, explanation) = match match_review::evaluate(
                rule, report, own.player, row.original_damage, decisions.get(&row.participant_id).copied(),
                row.damage_prediction.as_ref(),
            ) {
                Some((status, adjusted, reason)) => {
                    row.manual_review = Some(status);
                    (adjusted, reason)
                }
                None => crate::hex_rules::evaluate(card, report, own, entrants),
            };
            row.adjusted_damage = adjusted;
            row.reason = Some(explanation);
            row.team_effects.clear();
        }
    }
    if let Some((source, target, card)) = &removed {
        let holder = &mut rows[*source];
        let deduction = holder.original_damage / 10;
        holder.adjusted_damage = holder.original_damage - deduction;
        holder.reason = Some(format!("使{}的「{}」失效，扣除自身原伤10%，共 {deduction}。", entrants[*target].nickname, card.name));
        let row = &mut rows[*target];
        row.adjusted_damage = row.original_damage;
        row.card_disabled = true;
        row.reason = Some(format!("「{}」被{}的「滔天恨意」移除。", card.name, entrants[*source].nickname));
    } else {
        for row in &mut rows {
            if matches!(row.card.as_ref().and_then(|card| card.rule.as_ref()), Some(crate::hex_rules::Rule::PostGame { variant }) if variant == "hatred") {
                row.reason = Some("指定队友未同队参赛或无牌可移除，本牌未生效。".into());
            }
        }
    }
    crate::round_effects::apply(extras, report, entrants, &mut rows);
    crate::hex_interactions::apply(report, entrants, &mut rows);
    match_review::deduct_prediction_damage(entrants, &mut rows);
    crate::new_hex::apply_rank_effects(report, entrants, &mut rows);
    let city_comparison = crate::post_game::apply(report, entrants, &mut rows, city, decisions, extras);
    if let Some((_, target, card)) = removed {
        rows[target].card = Some(card);
    }
    Ok(Settlement {
        city: city.map(City::id),
        city_comparison,
        version: if city.and_then(City::finale_id).is_some() {
            23
        } else if city == Some(City::ChaosUncapped) {
            21
        } else if city.and_then(City::shared_id).is_some() {
            20
        } else if matches!(city, Some(City::Isolated(..))) {
            19
        } else if matches!(city, Some(City::DormVsSoloReduced(..))) {
            18
        } else if matches!(city, Some(City::DormVsSolo(..))) {
            17
        } else if city.is_some() {
            16
        } else if rows.iter().filter_map(|row| row.card.as_ref()?.rule.as_ref())
            .any(|rule| crate::new_hex::description(rule).is_some()) {
            15
        } else if rows.iter().any(|row| row.manual_review.is_some()) {
            14
        } else if rows.iter().any(|row| {
            let rule = row.card.as_ref().and_then(|card| card.rule.as_ref());
            rule.is_some_and(crate::hex_rules::Rule::requires_consent)
                || matches!(rule, Some(crate::hex_rules::Rule::Interaction { variant }) if matches!(variant.as_str(), "theft" | "theft4"))
        }) {
            12
        } else if rows.iter().any(|row| {
            row.card.as_ref().and_then(|card| card.rule.as_ref())
                .is_some_and(crate::hex_rules::Rule::uses_previous_half)
        }) {
            11
        } else if rows.iter().any(|row| {
            row.card.as_ref().and_then(|card| card.rule.as_ref())
                .and_then(crate::hex_rules::Rule::strong_deduction_percent).is_some()
        }) {
            10
        } else if rows.iter().any(|r| r.card.as_ref().is_some_and(|c| c.id.ends_with("_buff_v9") || matches!(&c.rule, Some(crate::hex_rules::Rule::Fun { variant }) if matches!(variant.as_str(), "underdog" | "boxBuffed" | "fortuneBuffed")))) {9} else if rows.iter().any(|r|r.card.as_ref().is_some_and(|c|matches!(&c.rule,Some(crate::hex_rules::Rule::Conversion{cap, ..}) if *cap==0.0) || matches!(&c.rule,Some(crate::hex_rules::Rule::Fun{variant}) if matches!(variant.as_str(),"boxUncapped"|"roundUncapped")))) {8} else if rows.iter().any(|r|r.card.as_ref().is_some_and(|c|matches!(&c.rule,Some(crate::hex_rules::Rule::Conversion{absolute_cap:0,..})) || matches!(&c.rule,Some(crate::hex_rules::Rule::Fun{variant}) if variant=="boxRatio") || matches!(&c.rule,Some(crate::hex_rules::Rule::Interaction{variant}) if matches!(variant.as_str(),"mercyUncapped"|"pressureRatio")))) {7} else if rows.iter().any(|r|r.card.as_ref().is_some_and(|c|matches!(&c.rule,Some(crate::hex_rules::Rule::Milestone{variant}) if matches!(variant.as_str(), "warGod" | "warGod07" | "warGod08")) || matches!(&c.rule,Some(crate::hex_rules::Rule::Fun{variant}) if variant=="reverseDamage") || matches!(&c.rule,Some(crate::hex_rules::Rule::Interaction{variant}) if matches!(variant.as_str(),"selfDestruct"|"diveBomb")))) {6} else if rows.iter().any(|r|r.card.as_ref().is_some_and(|c|matches!(&c.rule,Some(crate::hex_rules::Rule::PostGame{..})))) {5} else if rows.iter().any(|r|r.card.as_ref().is_some_and(|c|matches!(&c.rule,Some(crate::hex_rules::Rule::Interaction{..})) || matches!(&c.rule,Some(crate::hex_rules::Rule::Fun{variant}) if variant=="reverseDisplay"))) {3} else if rows
            .iter()
            .any(|r| r.card.as_ref().is_some_and(|c| c.rule.is_some()))
        {
            2
        } else {
            1
        },
        review_context: rows.iter().any(|row| row.manual_review == Some(ReviewStatus::Pending)
            || row.claim_vote.as_ref().is_some_and(|vote| vote.pending))
            .then(|| ReviewContext::capture(report, entrants, decisions, city, extras)),
        players: rows,
    })
}
