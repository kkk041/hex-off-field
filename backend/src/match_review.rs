use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    city::City,
    draft::LockedHand,
    hex_rules::Rule,
    matches::{MatchReport, Player},
    settlement::Entrant,
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ReviewStatus {
    Pending,
    Approved,
    Rejected,
    Ineligible,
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
    ) -> Self {
        Self {
            team_towers: report.team_towers,
            decisions: decisions.clone(),
            city,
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
) -> Option<(ReviewStatus, i64, String)> {
    let rate = rule.manual_rate()?;
    let Rule::Milestone { variant } = rule else {
        return None;
    };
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
    } else if report.game_duration < 480 {
        Some("对局不足8分钟，挑战未完成。")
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
