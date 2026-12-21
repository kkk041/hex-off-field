//! Effects on agreed post-match penalties/rewards, after all damage is final.
use std::collections::BTreeMap;

use crate::{
    city::{self, City, CityComparison},
    hex_rules::Rule,
    matches::MatchReport,
    settlement::{Entrant, ResultRow},
};
use serde::Serialize;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Outcome {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub late_bonus: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub penalty_sources: Vec<i64>,
    pub extra_penalty: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub double_penalty: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reward_access: Option<&'static str>,
    pub notes: Vec<String>,
}

fn is_false(value: &bool) -> bool {
    !value
}

pub(crate) fn note(row: &mut ResultRow, message: String) {
    row.post_game
        .get_or_insert_with(Outcome::default)
        .notes
        .push(message);
}

// Gregorian civil date from UTC milliseconds, explicitly fixed to Asia/Shanghai.
pub(crate) fn start_date(timestamp: i64) -> (i64, i64, i64) {
    let days = timestamp
        .div_euclid(1000)
        .saturating_add(8 * 3600)
        .div_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    (year, month, day)
}

fn is_twin(card: Option<&crate::draft::Card>) -> bool {
    card.and_then(|card| card.rule.as_ref()).is_some_and(Rule::requires_consent)
}

fn apply_twin(entrants: &[Entrant<'_>], rows: &mut [ResultRow]) -> Option<(usize, usize)> {
    let mut holders = rows.iter().enumerate()
        .filter_map(|(i, row)| is_twin(row.card.as_ref()).then_some(i));
    let holder = holders.next()?;
    let partner = holders.next();
    if holders.next().is_some() {
        return None;
    }
    let target_id = |i: usize| entrants[i].hand.and_then(|hand| hand.target_user_id);
    let team = entrants[holder].player.team_id;
    let target = entrants.iter().enumerate().position(|(i, entrant)| {
        i != holder && Some(entrant.user_id) == target_id(holder) && entrant.player.team_id == team
    });
    let Some(target) = target else {
        note(&mut rows[holder], "绑定队友未同队参赛，本局按各自伤害结算。".into());
        if let Some(partner) = partner {
            note(&mut rows[partner], "绑定队友未同队参赛，本局按各自伤害结算。".into());
        }
        return None;
    };
    // New bindings equip both players. Old rounds may have only the inviter's card.
    if partner.is_some() && (partner != Some(target) || target_id(target) != Some(entrants[holder].user_id)) {
        return None;
    }
    if rows[target].card_disabled && entrants[target].hand.is_some_and(|hand| {
        hand.card().is_ok_and(|card| is_twin(Some(&card)))
    }) {
        note(&mut rows[holder], "绑定队友的双生花已失效，本局按各自伤害结算。".into());
        return None;
    }

    let a = rows[holder].adjusted_damage;
    let b = rows[target].adjusted_damage;
    let average = ((i128::from(a) + i128::from(b)) / 2) as i64;
    let message = format!(
        "{} · {}和{}取平均（{a} + {b}）÷ 2，双方结算伤害均为 {average}。",
        rows[holder].card.as_ref().expect("twin holder has a card").name,
        rows[holder].nickname,
        rows[target].nickname
    );
    for i in [holder, target] {
        let row = &mut rows[i];
        if i != holder && row.adjusted_damage > average { crate::adventure::penalty(row, entrants[holder].user_id); }
        row.adjusted_damage = average;
        if row.display_damage.is_some() {
            row.display_damage = Some(average.to_string().chars().rev().collect());
        }
        note(row, message.clone());
    }
    Some((holder, target))
}

fn apply_rebel_hunt(entrants: &[Entrant<'_>], rows: &mut [ResultRow]) {
    let comparisons = rows.iter().enumerate().filter_map(|(index, row)| {
        if row.card_disabled || row.card.as_ref()?.id != crate::draft::REBEL_HUNT_ID { return None; }
        let target = entrants[index].hand.and_then(|hand| hand.target_user_id).and_then(|target| {
            entrants.iter().enumerate().position(|(other, entrant)| {
                other != index && entrant.user_id == target && entrant.player.team_id == entrants[index].player.team_id
            })
        });
        Some((index, target.map(|target| (target, rows[target].adjusted_damage))))
    }).collect::<Vec<_>>();
    let mut failed_hunters = BTreeMap::<usize, i64>::new();
    for (index, target) in comparisons {
        let row = &mut rows[index];
        let Some((target, target_damage)) = target else {
            note(row, "反贼未同队参赛，讨伐未生效。".into());
            continue;
        };
        let own_damage = row.adjusted_damage;
        let target_name = &entrants[target].nickname;
        if own_damage > target_damage {
            row.excluded_from_ranking = true;
            note(row, format!("讨伐成功 · {own_damage} 比 {target_name} 的 {target_damage} 高，退出伤害排名。"));
            if let Some(outcome) = &mut row.post_game {
                outcome.reward_access = Some("restored");
            }
        } else {
            *failed_hunters.entry(target).or_default() += 1;
            row.adjusted_damage -= own_damage / 10;
            if row.display_damage.is_some() {
                row.display_damage = Some(row.adjusted_damage.to_string().chars().rev().collect());
            }
            note(row, format!("讨伐失败 · {own_damage} 未超过 {target_name} 的 {target_damage}，扣除 {} 伤害。", own_damage / 10));
        }
    }
    for (target, count) in failed_hunters { crate::adventure::story(&mut rows[target], "failedHunters", serde_json::json!(count)); }
}

pub(crate) fn apply(report: &MatchReport, entrants: &[Entrant<'_>], rows: &mut [ResultRow], city: Option<City>, decisions: &BTreeMap<i64, bool>, extras: &crate::round_effects::RoundExtras) -> Option<CityComparison> {
    let twin = if report.game_duration >= 300 { apply_twin(entrants, rows) } else { None };
    crate::new_hex::apply_imperial_brand(entrants, rows, decisions);
    if report.game_duration < 300 {
        return city.and_then(|city| city::award(city, report, entrants, rows));
    }
    crate::round_effects::repay(extras, entrants, rows);
    crate::adventure::settle(report, entrants, rows, city, &extras.adventure);
    let city_comparison = city.and_then(|city| city::award(city, report, entrants, rows));
    if rows.iter().any(|row| !row.card_disabled && row.card.as_ref().is_some_and(|card| card.id == crate::draft::REBEL_HUNT_ID)) {
        if let Some((rebel, emperor)) = extras.adventure.rebel.zip(extras.adventure.emperor) {
            if let Some(index) = entrants.iter().position(|entrant| entrant.user_id == rebel) {
                crate::adventure::story(&mut rows[index], "rebelAgainst", serde_json::json!(emperor));
            }
        }
    }
    apply_rebel_hunt(entrants, rows);
    if let Some(city) = city.filter(|city| city.finale_id().is_some()) {
        city::apply_finale(city, entrants, rows, &extras.farewell);
    }
    if let Some((holder, partner)) = twin {
        let team = entrants[holder].player.team_id;
        let minimum = entrants.iter().zip(rows.iter())
            .filter(|(entrant, row)| entrant.player.team_id == team && !row.excluded_from_ranking)
            .map(|(_, row)| row.rank_key()).min();
        if [holder, partner].iter().all(|&index| !rows[index].excluded_from_ranking && Some(rows[index].rank_key()) == minimum) {
            for index in [holder, partner] {
                rows[index].post_game.as_mut().unwrap().double_penalty = true;
            }
        }
    }
    for variant in ["duel", "dateTail"] {
        let holders: Vec<_> = rows.iter().enumerate().filter_map(|(i,r)|
            matches!(r.card.as_ref().and_then(|c|c.rule.as_ref()), Some(Rule::PostGame{variant:v}) if v==variant).then_some(i)).collect();
        if holders.len() > 1 {
            for i in holders {
                note(
                    &mut rows[i],
                    "本局出现重复的全房唯一牌，未执行赛后互动。".into(),
                );
            }
            continue;
        }
        let Some(&holder) = holders.first() else {
            continue;
        };
        if rows[holder].excluded_from_ranking && variant == "duel" {
            note(&mut rows[holder], "本局退出伤害对比，擂台邀约未生效。".into());
            continue;
        }
        let team = entrants[holder].player.team_id;
        let members: Vec<_> = entrants
            .iter()
            .enumerate()
            .filter_map(|(i, e)| (e.player.team_id == team && !rows[i].excluded_from_ranking).then_some(i))
            .collect();
        if members.len() < 2 {
            note(
                &mut rows[holder],
                "本局不足两位同队房间成员，赛后互动未生效。".into(),
            );
            continue;
        }
        let minimum = members
            .iter()
            .map(|&i| rows[i].rank_key())
            .min()
            .unwrap();
        if variant == "duel" {
            let target = entrants[holder]
                .hand
                .and_then(|h| h.target_user_id)
                .and_then(|id| {
                    members
                        .iter()
                        .copied()
                        .find(|&i| i != holder && entrants[i].user_id == id)
                });
            let Some(target) = target else {
                note(
                    &mut rows[holder],
                    "擂台邀约：没有有效的赛前指定对手，或对手未同队参赛，本局不加罚。".into(),
                );
                continue;
            };
            let (a, b) = (rows[holder].adjusted_damage, rows[target].adjusted_damage);
            let comparison = format!(
                "擂台邀约：{} {a} 对比 {} {b}",
                rows[holder].nickname, rows[target].nickname
            );
            let order = rows[holder].rank_key().cmp(&rows[target].rank_key());
            if order.is_eq() {
                note(&mut rows[holder], format!("{comparison}，平局，不加罚。"));
                note(&mut rows[target], format!("{comparison}，平局，不加罚。"));
                continue;
            }
            let loser = if order.is_lt() { holder } else { target };
            let text = format!(
                "{comparison}，{}承担一次约定的额外惩罚。",
                rows[loser].nickname
            );
            note(&mut rows[holder], text.clone());
            note(&mut rows[target], text);
            rows[loser].post_game.as_mut().unwrap().extra_penalty = true;
            if rows[loser].rank_key() == minimum {
                rows[loser].post_game.as_mut().unwrap().reward_access = Some("restored");
                note(
                    &mut rows[loser],
                    "败者同时为本局最低，可参与赛后奖励；基础惩罚与额外惩罚仍照常承担。".into(),
                );
            }
        } else {
            let (year, month, day) = start_date(report.started_at);
            let digit = day % 10;
            let affected: Vec<_> = members
                .iter()
                .copied()
                .filter(|&i| {
                    rows[i].rank_key() > minimum && rows[i].adjusted_damage % 10 == digit
                })
                .collect();
            let protected: Vec<_> = members
                .iter()
                .copied()
                .filter(|&i| {
                    rows[i].rank_key() == minimum && rows[i].adjusted_damage % 10 == digit
                })
                .collect();
            let names = affected
                .iter()
                .map(|&i| rows[i].nickname.clone())
                .collect::<Vec<_>>()
                .join("、");
            note(
                &mut rows[holder],
                format!(
                    "尾数通缉：北京时间开局日期 {year}-{month:02}-{day:02}，目标尾数 {digit}；{}。",
                    if affected.is_empty() {
                        "无人失去奖励资格".to_owned()
                    } else {
                        format!("{names}失去本局奖励资格")
                    }
                ),
            );
            for i in affected {
                rows[i]
                    .post_game
                    .get_or_insert_with(Outcome::default)
                    .reward_access = Some("blocked");
                let damage = rows[i].adjusted_damage;
                note(
                    &mut rows[i],
                    format!(
                        "尾数通缉：最终伤害 {damage} 的尾数为 {digit}，失去本局奖励资格；伤害分数不变。"
                    ),
                );
            }
            for i in protected {
                note(
                    &mut rows[i],
                    "尾数通缉：尾数命中，但本局伤害最低，奖励资格不受此牌剥夺。".into(),
                );
            }
        }
    }
    crate::adventure::regent_bonus(entrants, rows, &extras.adventure);
    city_comparison
}
