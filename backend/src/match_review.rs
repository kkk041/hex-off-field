use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    city::City,
    draft::LockedHand,
    hex_rules::Rule,
    matches::{MatchReport, Player},
    settlement::{Entrant, ResultRow},
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ReviewStatus {
    Pending,
    Approved,
    Rejected,
    Ineligible,
}

pub(crate) const MAX_PREDICTED_DAMAGE: i64 = 9_007_199_254_735_991;
const PREDICTION_MARGIN: i64 = 5_000;
const PREDICTION_RATE: i64 = 18;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DamagePrediction {
    expected: i64,
    lower: i64,
    upper: i64,
}

impl DamagePrediction {
    pub(crate) fn new(expected: i64) -> Self {
        Self {
            expected,
            lower: expected.saturating_sub(PREDICTION_MARGIN).max(0),
            upper: expected.saturating_add(PREDICTION_MARGIN),
        }
    }

    fn contains(&self, raw: i64) -> bool {
        (self.lower..=self.upper).contains(&raw)
    }
}

fn prediction_amount(raw: i64) -> i64 {
    (i128::from(raw.max(0)) * i128::from(PREDICTION_RATE) / 100) as i64
}

pub(crate) fn deduct_prediction_damage(entrants: &[Entrant<'_>], rows: &mut [ResultRow]) {
    let approved: Vec<_> = entrants.iter().zip(rows.iter()).enumerate()
        .filter(|(_, (_, row))| row.damage_prediction.is_some() && row.manual_review == Some(ReviewStatus::Approved))
        .map(|(index, (entrant, row))| (index, entrant.player.team_id, row.nickname.clone()))
        .collect();
    for (index, (entrant, row)) in entrants.iter().zip(rows).enumerate() {
        let amount = prediction_amount(row.original_damage);
        let mut deducted = 0i64;
        for (source, team_id, holder_name) in &approved {
            if index == *source || entrant.player.team_id != *team_id {
                continue;
            }
            deducted = deducted.saturating_add(amount);
            if amount > 0 && row.adjusted_damage > 0 { crate::adventure::penalty(row, entrants[*source].user_id); }
            row.team_effects.push(format!("土块：{holder_name}达标，按你的原伤扣除 {amount}（{PREDICTION_RATE}%）。"));
        }
        if deducted > 0 {
            if deducted > row.adjusted_damage {
                row.team_effects.push("土块：累计扣分超过当前伤害，结算伤害最低记为 0。".into());
            }
            row.adjusted_damage = row.adjusted_damage.saturating_sub(deducted).max(0);
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReviewRequest {
    pub participant_id: i64,
    pub approved: bool,
}

// Snapshot the selected cards and inputs that aren't already in the saved scoreboard.
#[derive(Serialize, Deserialize)]
pub(crate) struct ReviewContext {
    pub team_towers: Option<[i64; 2]>,
    pub decisions: BTreeMap<i64, bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<City>,
    #[serde(default)]
    pub extras: crate::round_effects::RoundExtras,
    entrants: Vec<ReviewEntrant>,
}

#[derive(Serialize, Deserialize)]
struct ReviewEntrant {
    participant_id: i64,
    nickname: String,
    hand: Option<LockedHand>,
    user_id: i64,
    previous_damage: Option<i64>,
}

impl ReviewContext {
    pub fn capture(
        report: &MatchReport,
        entrants: &[Entrant<'_>],
        decisions: &BTreeMap<i64, bool>,
        city: Option<City>,
        extras: &crate::round_effects::RoundExtras,
    ) -> Self {
        Self {
            team_towers: report.team_towers,
            decisions: decisions.clone(),
            city,
            extras: extras.clone(),
            entrants: entrants
                .iter()
                .map(|entrant| ReviewEntrant {
                    participant_id: entrant.player.participant_id,
                    nickname: entrant.nickname.clone(),
                    hand: entrant.hand.cloned(),
                    user_id: entrant.user_id,
                    previous_damage: entrant.previous_damage,
                })
                .collect(),
        }
    }

    pub fn entrants<'a>(&'a self, players: &'a [Player]) -> Result<Vec<Entrant<'a>>, sqlx::Error> {
        self.entrants
            .iter()
            .map(|entrant| {
                let player = players
                    .iter()
                    .find(|player| player.participant_id == entrant.participant_id)
                    .ok_or(sqlx::Error::RowNotFound)?;
                Ok(Entrant {
                    player,
                    nickname: entrant.nickname.clone(),
                    hand: entrant.hand.as_ref(),
                    user_id: entrant.user_id,
                    previous_damage: entrant.previous_damage,
                })
            })
            .collect()
    }
}

pub(crate) fn evaluate(
    rule: &Rule,
    report: &MatchReport,
    player: &Player,
    raw: i64,
    decision: Option<bool>,
    prediction: Option<&DamagePrediction>,
) -> Option<(ReviewStatus, i64, String)> {
    if rule.uses_damage_prediction() {
        return Some(match prediction {
            None => (ReviewStatus::Ineligible, raw, "赛前未锁定预估伤害。".into()),
            Some(prediction) if !prediction.contains(raw) => (
                ReviewStatus::Ineligible, raw, "原始对英雄伤害超出预估区间。".into(),
            ),
            Some(_) => match decision {
                None => (ReviewStatus::Pending, raw, "伤害已落在预估区间内，等待房主确认本局没有故意控分。".into()),
                Some(false) => (ReviewStatus::Rejected, raw, "房主判定未达标，土块不生效。".into()),
                Some(true) => {
                    let bonus = prediction_amount(raw);
                    (ReviewStatus::Approved, raw.saturating_add(bonus),
                        format!("房主确认达标。自身原伤 {raw} × {PREDICTION_RATE}% 增加 {bonus}，同队参赛的房间队友各按自己的原伤扣 {PREDICTION_RATE}%。"))
                }
            },
        });
    }
    let rate = rule.manual_rate()?;
    let Rule::Milestone { variant } = rule else {
        return None;
    };
    let minimum = if variant == "noItemsSix" { (360, "对局不足6分钟，挑战未完成。") } else { (480, "对局不足8分钟，挑战未完成。") };
    let ineligible = if variant == "fiveItems" {
        let items = (0..6)
            .map(|slot| player.stats.get(&format!("item{slot}")))
            .collect::<Option<Vec<_>>>();
        match items {
            None => Some("这局的装备栏数据不全。"),
            Some(items) if items.iter().all(|&&item| item > 0) => {
                Some("结束时六个装备格都占满了。")
            }
            _ => None,
        }
    } else if report.game_duration < minimum.0 {
        Some(minimum.1)
    } else {
        None
    };
    Some(if let Some(reason) = ineligible {
        (ReviewStatus::Ineligible, raw, reason.into())
    } else {
        match decision {
            None => (ReviewStatus::Pending, raw, "等待房主确认挑战结果。".into()),
            Some(false) => (
                ReviewStatus::Rejected,
                raw,
                "房主确认未达标，本局不加伤害。".into(),
            ),
            Some(true) => {
                let bonus = (i128::from(raw) * i128::from(rate) / 100) as i64;
                let adjusted = raw.saturating_add(bonus);
                (
                    ReviewStatus::Approved,
                    adjusted,
                    format!("房主确认达标。原始伤害 {raw} × {rate}% 加 {bonus}，合计 {adjusted}。"),
                )
            }
        }
    })
}
