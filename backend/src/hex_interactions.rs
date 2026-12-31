use crate::{
    hex_rules::Rule,
    matches::MatchReport,
    settlement::{Entrant, ResultRow},
};
use sha2::{Digest, Sha256};

pub(crate) fn fixed_roll(report: &MatchReport, source: i64, target: i64, salt: &str) -> u64 {
    let digest = Sha256::digest(format!(
        "{}:{}:{source}:{target}:{salt}",
        report.platform_id, report.game_id
    ));
    u64::from_be_bytes(digest[..8].try_into().expect("eight digest bytes"))
}

fn variant(row: &ResultRow, name: &str) -> bool {
    row.card
        .as_ref()
        .is_some_and(|c| matches!(&c.rule,Some(Rule::Interaction{variant}) if variant==name))
}
fn explain(row: &mut ResultRow, note: String) {
    row.team_effects.push(note);
}
fn is_mercy(row: &ResultRow) -> bool {
    variant(row, "mercy") || variant(row, "mercyUncapped")
}
fn percent(raw: i64, n: i64) -> i64 {
    ((raw as i128 * n as i128) / 100) as i64
}

/// Allocate a shared cap fairly, without depending on report/entrant iteration order.
pub(crate) fn allocate(offers: &[(usize, i64)], capacity: i64, rows: &[ResultRow]) -> Vec<(usize, i64)> {
    let sum: i128 = offers.iter().map(|(_, n)| *n as i128).sum();
    if sum <= capacity as i128 {
        return offers.to_vec();
    }
    if sum == 0 || capacity <= 0 {
        return offers.iter().map(|(i, _)| (*i, 0)).collect();
    }
    let mut values: Vec<_> = offers
        .iter()
        .map(|(i, n)| {
            (
                *i,
                ((*n as i128 * capacity as i128) / sum) as i64,
                (*n as i128 * capacity as i128) % sum,
            )
        })
        .collect();
    let remaining = capacity - values.iter().map(|(_, n, _)| *n).sum::<i64>();
    values.sort_by_key(|(i, _, remainder)| (-*remainder, rows[*i].participant_id));
    for value in values.iter_mut().take(remaining as usize) {
        value.1 += 1;
    }
    values.into_iter().map(|(i, n, _)| (i, n)).collect()
}

fn apply_theft(entrants: &[Entrant<'_>], rows: &mut [ResultRow], fixed_scores: &[bool]) {
    let thieves: Vec<_> = (0..rows.len()).filter(|&i| variant(&rows[i], "theft") || variant(&rows[i], "theft4")).collect();
    if thieves.is_empty() {
        return;
    }
    let mut changes = vec![0i128; rows.len()];
    for target in 0..rows.len() {
        if fixed_scores[target] {
            continue;
        }
        let offers: Vec<_> = thieves.iter().copied().filter(|&source| {
            source != target && entrants[source].player.team_id == entrants[target].player.team_id
        }).map(|source| {
            let rate = if variant(&rows[source], "theft4") { 4 } else { 3 };
            (source, percent(rows[target].original_damage, rate))
        }).collect();
        for (source, taken) in allocate(&offers, rows[target].adjusted_damage, rows) {
            if taken == 0 {
                continue;
            }
            changes[source] += i128::from(taken);
            changes[target] -= i128::from(taken);
            crate::adventure::penalty(&mut rows[target], entrants[source].user_id);
            let owner = rows[source].nickname.clone();
            let teammate = rows[target].nickname.clone();
            explain(&mut rows[source], format!("梁上君子 · 从{teammate}取得 {taken} 伤害"));
            explain(&mut rows[target], format!("梁上君子 · 被{owner}取走 {taken} 伤害"));
        }
    }
    for (row, change) in rows.iter_mut().zip(changes) {
        row.adjusted_damage = (i128::from(row.adjusted_damage) + change)
            .clamp(0, i128::from(i64::MAX)) as i64;
    }
}

fn apply_blood_swap(
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
    fixed_scores: &[bool],
) {
    let Some(holder) = rows.iter().position(|row| variant(row, "bloodSwap")) else {
        return;
    };
    let team = entrants[holder].player.team_id;
    let mut peers: Vec<_> = (0..rows.len())
        .filter(|&i| i != holder && entrants[i].player.team_id == team && !fixed_scores[i])
        .collect();
    if peers.is_empty() {
        explain(&mut rows[holder], "血浓于水：没有可交换的同队房间队友。".into());
        return;
    }
    peers.sort_by_key(|&i| rows[i].participant_id);
    let roll = fixed_roll(report, rows[holder].participant_id, 0, "bloodSwap");
    let peer = peers[(roll % peers.len() as u64) as usize];
    let offered = percent(rows[holder].original_damage, 10);
    let received = percent(rows[peer].original_damage, 10);
    // Only the net difference moves. Keep the exchange zero-sum even if earlier effects left a score at zero.
    let max_gain = rows[peer].adjusted_damage.min(i64::MAX - rows[holder].adjusted_damage);
    let max_loss = rows[holder].adjusted_damage.min(i64::MAX - rows[peer].adjusted_damage);
    let delta = (received - offered).clamp(-max_loss, max_gain);
    rows[holder].adjusted_damage += delta;
    rows[peer].adjusted_damage -= delta;
    if delta > 0 { crate::adventure::penalty(&mut rows[peer], entrants[holder].user_id); }
    if delta < 0 { crate::adventure::penalty(&mut rows[holder], entrants[peer].user_id); }
    let holder_name = rows[holder].nickname.clone();
    let peer_name = rows[peer].nickname.clone();
    explain(&mut rows[holder], format!(
        "血浓于水：与{peer_name}交换。自己原伤的10%为 {offered}，对方为 {received}，实际净变化 {delta:+}。"
    ));
    explain(&mut rows[peer], format!(
        "血浓于水：与{holder_name}交换。自己原伤的10%为 {received}，对方为 {offered}，实际净变化 {:+}。",
        -delta,
    ));
}

pub(crate) fn apply(report: &MatchReport, entrants: &[Entrant<'_>], rows: &mut [ResultRow]) {
    if report.game_duration < 300 {
        return;
    }
    let fixed_scores: Vec<_> = entrants
        .iter()
        .zip(rows.iter())
        .map(|(entrant, row)| {
            entrant.previous_damage.is_some()
                && row.card.as_ref().and_then(|card| card.rule.as_ref())
                    .is_some_and(Rule::uses_previous_half)
        })
        .collect();
    // All targets/ranks are frozen from raw damage before any interactions.
    let mut donations = vec![0i64; rows.len()];
    let mut receipts = vec![0i64; rows.len()];
    let mut penalties = vec![0i64; rows.len()];
    let mut bomb_penalties = vec![0i64; rows.len()];
    for source in 0..rows.len() {
        let self_destruct = variant(&rows[source], "selfDestruct");
        let dive = variant(&rows[source], "diveBomb");
        if !self_destruct && !dive {
            continue;
        }
        let mut peers: Vec<_> = (0..rows.len())
            .filter(|&i| {
                i != source && entrants[i].player.team_id == entrants[source].player.team_id
            })
            .collect();
        peers.sort_by_key(|&i| rows[i].participant_id);
        let source_id = rows[source].participant_id;
        let source_name = rows[source].nickname.clone();
        let label = if dive { "俯冲轰炸" } else { "自爆" };
        if self_destruct {
            if peers.is_empty() {
                explain(&mut rows[source], "自爆：没有同队房间成员，未触发".into());
                continue;
            }
            let target = peers
                [fixed_roll(report, source_id, 0, "selfDestruct-target") as usize % peers.len()];
            peers = vec![target];
            let name = rows[target].nickname.clone();
            explain(&mut rows[source], format!("自爆：随机选中{name}"));
        }
        peers.push(source);
        for target in peers {
            if fixed_scores[target] {
                continue;
            }
            let rate = if dive && target == source {
                10
            } else {
                5 + (fixed_roll(report, source_id, rows[target].participant_id, label) % 6) as i64
            };
            let amount = percent(rows[target].original_damage, rate);
            bomb_penalties[target] = bomb_penalties[target].saturating_add(amount);
            if source != target && amount > 0 && rows[target].adjusted_damage > 0 { crate::adventure::penalty(&mut rows[target], entrants[source].user_id); }
            let target_name = rows[target].nickname.clone();
            explain(
                &mut rows[target],
                format!("{label}：来自{source_name}，扣除原伤{rate}%＝{amount}"),
            );
            if target != source {
                explain(
                    &mut rows[source],
                    format!("{label}：{target_name}扣除原伤{rate}%＝{amount}"),
                );
            }
        }
    }
    for side in [100, 200] {
        let mut members: Vec<_> = (0..rows.len())
            .filter(|i| entrants[*i].player.team_id == side)
            .collect();
        members.sort_by_key(|i| {
            (
                std::cmp::Reverse(rows[*i].original_damage),
                rows[*i].participant_id,
            )
        });
        if members.len() < 2 {
            for &i in &members {
                if is_mercy(&rows[i])
                    || variant(&rows[i], "pressure")
                    || variant(&rows[i], "pressureRatio")
                {
                    explain(
                        &mut rows[i],
                        "互动效果：同队房间成员人数不足，未触发".into(),
                    );
                }
            }
            continue;
        }
        let lowest = members
            .iter()
            .map(|i| rows[*i].original_damage)
            .min()
            .unwrap();
        let targets: Vec<_> = members
            .iter()
            .copied()
            .filter(|i| rows[*i].original_damage == lowest && !fixed_scores[*i])
            .collect();
        let donors: Vec<_> = members
            .iter()
            .copied()
            .filter(|i| is_mercy(&rows[*i]) && rows[*i].original_damage > lowest)
            .collect();
        let mut requested = vec![Vec::new(); rows.len()];
        let mut unlimited = vec![Vec::new(); rows.len()];
        for &donor in &donors {
            let uncapped = variant(&rows[donor], "mercyUncapped");
            let raw_offer = percent(rows[donor].original_damage, 8);
            let amount = if uncapped {
                raw_offer
            } else {
                raw_offer.min(4000)
            };
            let mut ordered_targets = targets.clone();
            ordered_targets.sort_by_key(|i| rows[*i].participant_id);
            for (position, &target) in ordered_targets.iter().enumerate() {
                let offer = amount / targets.len() as i64
                    + i64::from((position as i64) < amount % targets.len() as i64);
                if uncapped {
                    unlimited[target].push((donor, offer));
                } else {
                    requested[target].push((donor, offer));
                }
            }
        }
        for &target in &targets {
            // Existing personal bonuses share the 15% allowance with incoming gifts.
            let personal_bonus =
                (rows[target].adjusted_damage - rows[target].original_damage).max(0);
            let capacity = (percent(rows[target].original_damage, 15) - personal_bonus)
                .max(0)
                .min(4000);
            let mut portions = allocate(&requested[target], capacity, rows);
            // Old gifts retain their historical shared cap. New gifts transfer
            // the complete 8% independently, including to a zero-damage player.
            portions.extend_from_slice(&unlimited[target]);
            for (donor, amount) in portions.into_iter().filter(|(_, n)| *n > 0) {
                donations[donor] = donations[donor].saturating_add(amount);
                receipts[target] = receipts[target].saturating_add(amount);
                let donor_name = rows[donor].nickname.clone();
                let target_name = rows[target].nickname.clone();
                explain(
                    &mut rows[donor],
                    format!("强者的余温：赠予{target_name} {amount}，本人扣除相同分数"),
                );
                explain(
                    &mut rows[target],
                    format!("强者的余温：收到{donor_name} {amount}"),
                );
            }
        }
        for &donor in &members {
            if is_mercy(&rows[donor]) && donations[donor] == 0 {
                let note = if variant(&rows[donor], "mercyUncapped") {
                    "强者的余温：本人垫底、并列垫底，或8%不足1点；没有转移分数"
                } else {
                    "强者的余温：本人垫底、并列垫底，或受赠额度已满；没有转移分数"
                };
                explain(&mut rows[donor], note.into());
            }
        }
        let first = members[0];
        let ranking_clear = members.len() >= 4
            && members
                .iter()
                .filter(|i| rows[**i].original_damage == rows[first].original_damage)
                .count()
                == 1
            && [members.get(2), members.get(3)]
                .into_iter()
                .flatten()
                .all(|target| {
                    members
                        .iter()
                        .filter(|i| rows[**i].original_damage == rows[*target].original_damage)
                        .count()
                        == 1
                });
        for &source in &members {
            if !variant(&rows[source], "pressure") && !variant(&rows[source], "pressureRatio") {
                continue;
            }
            if source != first || !ranking_clear {
                explain(
                    &mut rows[source],
                    "榜首威压：未独占榜首、人数不足4人，或第3/4名并列；未触发".into(),
                );
                continue;
            }
            for &target in &members[2..4] {
                if fixed_scores[target] {
                    continue;
                }
                let ratio_only = variant(&rows[source], "pressureRatio");
                let deduction = percent(rows[target].original_damage, 10);
                let amount = if ratio_only {
                    deduction
                } else {
                    deduction.min(4000)
                };
                penalties[target] = amount;
                if amount > 0 && rows[target].adjusted_damage > 0 { crate::adventure::penalty(&mut rows[target], entrants[source].user_id); }
                let name = rows[target].nickname.clone();
                explain(&mut rows[source], format!("榜首威压：{name}扣除{amount}"));
                explain(
                    &mut rows[target],
                    if ratio_only {
                        format!("榜首威压：被榜首扣除{amount}（按原伤10%，无固定点数上限）")
                    } else {
                        format!("榜首威压：被榜首扣除{amount}（按原伤10%，最多4000）")
                    },
                );
            }
        }
    }
    for (i, row) in rows.iter_mut().enumerate() {
        row.adjusted_damage = row
            .adjusted_damage
            .saturating_sub(donations[i])
            .saturating_add(receipts[i])
            .saturating_sub(penalties[i])
            .saturating_sub(bomb_penalties[i])
            .max(0);
        if donations[i] > 0 || receipts[i] > 0 || penalties[i] > 0 || bomb_penalties[i] > 0 {
            let prior = row.reason.take().unwrap_or_default();
            row.reason = Some(format!(
                "个人牌效：{prior}；互动：赠出{}，收到{}，扣除{}；最终结算{}",
                donations[i],
                receipts[i],
                penalties[i].saturating_add(bomb_penalties[i]),
                row.adjusted_damage
            ));
        }
    }
    apply_theft(entrants, rows, &fixed_scores);
    apply_blood_swap(report, entrants, rows, &fixed_scores);
    for row in rows.iter_mut() {
        if row
            .card
            .as_ref()
            .is_some_and(|c| matches!(&c.rule,Some(Rule::Fun{variant}) if variant=="reverseDamage"))
        {
            let before = row.adjusted_damage;
            let (damage, digits) = reverse_score(before);
            row.adjusted_damage = damage;
            row.display_damage = None;
            let note = format!(
                "两极反转：互动后伤害{before}→倒序{digits}→最终结算{}，参与真实排名",
                row.adjusted_damage
            );
            let prior = row.reason.take().unwrap_or_default();
            row.reason = Some(format!("{prior}；{note}"));
            explain(row, note);
        }
        if row.card.as_ref().is_some_and(
            |c| matches!(&c.rule,Some(Rule::Fun{variant}) if variant=="reverseDisplay"),
        ) {
            row.display_damage = Some(row.adjusted_damage.to_string().chars().rev().collect());
        }
    }
}

pub(crate) fn reverse_score(damage: i64) -> (i64, String) {
    let digits: String = damage.to_string().chars().rev().collect();
    let score = digits.parse::<i128>().unwrap_or(i128::MAX).min(i128::from(i64::MAX)) as i64;
    (score, digits)
}
