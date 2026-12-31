use std::{collections::{BTreeMap, HashSet}, sync::LazyLock};

use serde::Deserialize;

use crate::{
    draft::Card,
    hex_interactions::fixed_roll,
    hex_rules::{DeathShare, Rule, death_share_note},
    match_review::ReviewStatus,
    matches::{DAMAGE, MatchReport},
    settlement::{Entrant, ResultRow},
};

#[derive(Deserialize)]
struct GenderTable {
    female: HashSet<i64>,
    male: HashSet<i64>,
}

static GENDERS: LazyLock<GenderTable> = LazyLock::new(|| {
    serde_json::from_str(include_str!("champion_gender.json")).expect("valid champion genders")
});

pub(crate) fn description(rule: &Rule) -> Option<(&'static str, &'static str)> {
    Some(match rule {
        Rule::Milestone { variant } => match variant.as_str() {
            "femaleKillsEnemy" => (
                "每击杀一名敌方女性英雄加1.2%。敌方没有女性英雄时，群雄争霸直接加12%。",
                "同一英雄可重复计数，无上限。千珏计为女性英雄。只看敌方五人的阵容，群雄争霸和击杀加成不叠加。",
            ),
            "femaleKills" => (
                "本局每亲手击杀敌方女性英雄1次，结算伤害增加原始伤害的1.2%，可无限叠加。",
                "同一个英雄可以重复计数，击杀3次就加3.6%。千珏算女性英雄。双方都没有女性英雄时，触发「群雄争霸」，伤害加10%。",
            ),
            "changeDigit" => (
                "随机挑一位原伤数字翻倍或减半。",
                "每局抽一次，个位也会被抽中。减半向下取整，翻倍超过9时直接写入两位。",
            ),
            "roomAverage" => (
                "取另外四位队友的原始伤害平均值，替代你的伤害。",
                "需要五名房间成员在同一队。平均值向下取整，好友互动仍可影响结算。",
            ),
            "roomAverageFlexible" => (
                "同队开黑满3人时，用其他房间队友的原始伤害平均值替代你的伤害。",
                "3人取另外2人，4人取另外3人，5人取另外4人。平均值向下取整，好友互动仍可影响结算。",
            ),
            "slowCookThreeStages" => (
                "每满1分钟加伤。前10分钟每分钟0.5%，接着10分钟每分钟1.0%，之后每分钟1.2%。",
                "按原始伤害分段累计。10分钟加5%，20分钟加15%，25分钟加21%。",
            ),
            "slowCookTiered" => (
                "前10分钟不加伤。之后每满1分钟加1.0%，20分钟后每满1分钟加1.2%。",
                "按原始伤害分段累计。20:00加10%，21:00加11.2%，25:00加16%。",
            ),
            "slowCook" => (
                "每打满一分钟，伤害加0.8%。",
                "按整分钟累计，基于原始伤害计算。",
            ),
            "quickDraw" => (
                "起始加伤25%，每打满一分钟少0.8个百分点。",
                "按原始伤害计算。加成可以降为负数，变成扣伤害。",
            ),
            "scars" => (
                "用承受伤害的80%替代你的原始伤害。",
                "基于赛后总承伤，向下取整，好友互动仍可影响结算。",
            ),
            "enchanterHealDamage" => (
                "仅限软辅。用本局总治疗量等额替代原始伤害。",
                "适用英雄和暖流回响相同。总治疗包含自疗和对队友治疗，缺数据时沿用原始伤害。好友互动和城邦照常结算。",
            ),
            "enchanterHealBonus" => (
                "仅限软辅。本局总治疗量等额加到原始伤害上。",
                "适用英雄和暖流回响相同。总治疗包含自疗和对队友治疗。结算伤害＝原始伤害＋总治疗量，缺少治疗数据时不加分。好友互动和城邦照常结算。",
            ),
            "scars60" => (
                "用本局总承伤的60%替代你的原始伤害。",
                "结果向下取整。缺少承伤数据时沿用原始伤害，好友互动仍可影响结算。",
            ),
            "slapThreeQuarters" => (
                "每有1点控制得分，伤害加0.75%。",
                "按赛后控制得分计算。例如20点控制得分加15%原始伤害。",
            ),
            "slapQuarter" => (
                "每有1点控制得分，伤害加0.25%。",
                "直接按赛后面板显示的控制得分计算。比如100点，就加25%原始伤害。",
            ),
            "slap" => (
                "每有1点控制得分，伤害加0.1%。",
                "直接按赛后面板显示的控制得分计算。比如100点，就加10%原始伤害。",
            ),
            _ => return None,
        },
        Rule::PostGame { variant } => match variant.as_str() {
            "damagePrediction" => (
                "赛前猜伤害，赛后误差不超过5,000且房主确认达标，自身加18%，同队房间队友各扣18%。",
                "选牌时输入预估伤害，锁定后不可修改。正常输出，不得故意控分。以原始对英雄伤害核对，增减量各按本人的原始伤害计算。",
            ),
            "television" => (
                "若你垫底，从第一名转走其伤害的10%。",
                "全房唯一。按个人牌效和伤害互动后的当时分数判定一次，并列垫底也能触发。第一名并列时随机选一位，全员同分时不触发。",
            ),
            "hatred" => (
                "指定一名队友，使其局外海克斯失效，自己扣10%原伤。",
                "全房唯一。目标实际同队参赛且带了海克斯才生效，选定后全房可见。超时不会自动选择此牌。",
            ),
            "scratch" => (
                "随机一人退出本局伤害排名，保留奖励资格。",
                "全房唯一。从同队房间成员中抽，持牌人也可能被抽到。至少两人时生效。",
            ),
            "rebelHunt" => (
                "结算伤害高于反贼，退出本局伤害排名并保留领奖资格。打平或落后，自身伤害扣10%。",
                "房主确认上局臣子未达标，且反贼参加本轮选牌时，除反贼本人外全员获得此牌，包括上局皇帝。占用趣味位，不能刷新。以扣罚前的结算伤害比较，反贼未同队参赛时不生效。",
            ),
            "imperialBrand" => (
                "指定一名队友打上臣子烙印。臣子需要在第二件成装买骑士之誓，达成加5%伤害，否则扣8%。",
                "全房唯一，锁定即生效。鞋子、散件、消耗品和撤销的购买不计。赛后由房主确认，达标给臣子加5%伤害，否则扣8%。按臣子的结算伤害计算，加扣分向下取整。若臣子未达标，且继续参加同一房间的下一场对局，就会被打上「反贼」标签，供众人群起讨伐。",
            ),
            _ => return None,
        },
        _ => return None,
    })
}

fn add_bonus(raw: i64, per_mille: i128) -> i64 {
    (i128::from(raw) + i128::from(raw) * per_mille / 1000).clamp(0, i128::from(i64::MAX)) as i64
}

fn female_kills(report: &MatchReport, own: &Entrant<'_>, raw: i64, enemy_only: bool) -> (i64, String) {
    let mut roster = report.players.iter().filter(|p| !enemy_only || p.team_id != own.player.team_id);
    if roster.clone().count() != (if enemy_only { 5 } else { 10 })
        || roster.clone().any(|p| {
            !GENDERS.male.contains(&p.champion_id) && !GENDERS.female.contains(&p.champion_id)
        })
    {
        return (raw, "英雄性别资料不全，本局未判定。".into());
    }
    if roster.all(|p| GENDERS.male.contains(&p.champion_id)) {
        if enemy_only {
            return (add_bonus(raw, 120), "群雄争霸 · 敌方无女性英雄，伤害加12%。".into());
        }
        return (
            add_bonus(raw, 100),
            "彩蛋「群雄争霸」触发。全局无女性英雄，伤害加10%。".into(),
        );
    }
    let stats = &own.player.stats;
    let mut total = 0i128;
    let mut kills = 0i128;
    for enemy in report
        .players
        .iter()
        .filter(|p| p.team_id != own.player.team_id)
    {
        let count = i128::from(
            *stats
                .get(&format!("hexKillsAgainst{}", enemy.participant_id))
                .unwrap_or(&0),
        );
        total += count;
        if GENDERS.female.contains(&enemy.champion_id) {
            kills += count;
        }
    }
    // A verified zero-kill scoreboard needs no timeline evidence.
    if stats.get("kills").copied().map(i128::from) != Some(total)
        || (total != 0 && stats.get("hexKillBreakdownVerified") != Some(&1))
    {
        return (raw, "本局击杀明细不全，未追加伤害。".into());
    }
    (
        add_bonus(raw, kills * 12),
        format!("亲手击杀敌方女性英雄 {kills} 次，每次增加原始伤害的1.2%。"),
    )
}

fn change_digit(report: &MatchReport, participant: i64, raw: i64) -> (i64, String) {
    let digits = raw.to_string();
    let index =
        (fixed_roll(report, participant, 0, "digitPosition") % digits.len() as u64) as usize;
    let digit = digits.as_bytes()[index] - b'0';
    let doubles = fixed_roll(report, participant, 0, "digitOp").is_multiple_of(2);
    let (sign, value) = if doubles {
        ("×", digit * 2)
    } else {
        ("÷", digit / 2)
    };
    let changed = format!("{}{value}{}", &digits[..index], &digits[index + 1..]);
    let adjusted = changed
        .parse::<i128>()
        .unwrap_or(i128::MAX)
        .min(i128::from(i64::MAX)) as i64;
    (
        adjusted,
        format!(
            "从左数第 {} 位，{digit} {sign} 2 变为 {value}，伤害 {raw} → {adjusted}。",
            index + 1
        ),
    )
}

pub(crate) fn personal(
    rule: &Rule,
    report: &MatchReport,
    own: &Entrant<'_>,
    room: &[Entrant<'_>],
    death_limit: Option<Option<&DeathShare>>,
) -> Option<(i64, String)> {
    description(rule)?;
    let raw = own.player.stats[DAMAGE];
    let minutes = i128::from(report.game_duration / 60);
    let Rule::Milestone { variant } = rule else {
        return Some((raw, "本牌在房间伤害结算时判定。".into()));
    };
    Some(match variant.as_str() {
        "femaleKills" | "femaleKillsEnemy" => female_kills(report, own, raw, variant == "femaleKillsEnemy"),
        "changeDigit" => change_digit(report, own.player.participant_id, raw),
        "roomAverage" | "roomAverageFlexible" => {
            let peers: Vec<_> = room
                .iter()
                .filter(|other| {
                    other.user_id != own.user_id && other.player.team_id == own.player.team_id
                })
                .collect();
            let count = peers.len();
            let flexible = variant == "roomAverageFlexible";
            let minimum = if flexible { 2 } else { 4 };
            if count < minimum || (!flexible && count != 4) {
                (raw, format!("这局同队房间成员不足 {} 人，继续使用原始伤害。", minimum + 1))
            } else {
                let sum: i128 = peers
                    .iter()
                    .map(|p| i128::from(p.player.stats[DAMAGE]))
                    .sum();
                let average = (sum / count as i128) as i64;
                (
                    average,
                    format!("另外 {count} 位同队房间队友的原始伤害合计 {sum}，平均 {average}（向下取整），替代原始伤害。"),
                )
            }
        }
        "slowCookThreeStages" => {
            let start = minutes.clamp(0, 10);
            let middle = (minutes - 10).clamp(0, 10);
            let end = (minutes - 20).max(0);
            let rate = start * 5 + middle * 10 + end * 12;
            (add_bonus(raw, rate), format!("{start} 分钟 × 0.5% ＋ {middle} 分钟 × 1.0% ＋ {end} 分钟 × 1.2% ＝ 原伤的 {}.{}%。", rate / 10, rate % 10))
        }
        "slowCookTiered" => {
            let first = (minutes - 10).clamp(0, 10);
            let second = (minutes - 20).max(0);
            let rate = first * 10 + second * 12;
            (add_bonus(raw, rate), format!("{first} 分钟 × 1.0% ＋ {second} 分钟 × 1.2% ＝ 原伤的 {}.{}%。", rate / 10, rate % 10))
        }
        "slowCook" => (
            add_bonus(raw, minutes * 8),
            format!("打满 {minutes} 分钟，每分钟加0.8%原伤。"),
        ),
        "quickDraw" => {
            let rate = 250 - minutes * 8;
            (
                add_bonus(raw, rate),
                format!(
                    "打满 {minutes} 分钟，伤害变化 {:+.1}%。",
                    rate as f64 / 10.0
                ),
            )
        }
        "enchanterHealDamage" => match rule.healing_replacement(own.player) {
            Some(healing) => (healing, format!("总治疗量 {healing} 等额替代原始伤害 {raw}。")),
            None => (raw, "本局未读到总治疗量，继续使用原始伤害。".into()),
        },
        "enchanterHealBonus" => match own.player.stats.get("totalHeal").copied().filter(|amount| *amount >= 0) {
            Some(healing) => (raw.saturating_add(healing), format!("原始伤害 {raw} ＋ 总治疗量 {healing}。")),
            None => (raw, "本局未读到总治疗量，治疗加成暂不计入。".into()),
        },
        "scars" | "scars60" => {
            let mut rate = if variant == "scars60" { 60 } else { 80 };
            if death_limit.flatten().is_some_and(DeathShare::halves_conversion) {
                rate /= 2;
            }
            match own.player.stats.get("totalDamageTaken") {
                Some(&taken) => {
                    let replacement = (i128::from(taken) * rate / 100) as i64;
                    let limit_note = death_limit
                        .map(|share| format!("{}。", death_share_note(share)))
                        .unwrap_or_default();
                    (replacement, format!("{limit_note}总承伤 {taken} × {rate}% = {replacement}，向下取整后替代原始伤害 {raw}。"))
                }
                None => (raw, "本局未读到承受伤害，继续使用原始伤害。".into()),
            }
        }
        "slapQuarter" | "slapThreeQuarters" => match own.player.stats.get("timeCCingOthers") {
            Some(&score) => {
                let (quarters, label) = if variant == "slapQuarter" { (1, "0.25%") } else { (3, "0.75%") };
                let bonus = (i128::from(raw) * i128::from(score)).saturating_mul(quarters) / 400;
                ((i128::from(raw) + bonus).clamp(0, i128::from(i64::MAX)) as i64,
                    format!("控制得分 {score}，每点加{label}原伤。"))
            }
            None => (raw, "本局未读到控制得分，未追加伤害。".into()),
        },
        "slap" => match own.player.stats.get("timeCCingOthers") {
            Some(&score) => (
                add_bonus(raw, i128::from(score)),
                format!("控制得分 {score}，每点加0.1%原伤。"),
            ),
            None => (raw, "本局未读到控制得分，未追加伤害。".into()),
        },
        _ => return None,
    })
}

fn variant(card: Option<&Card>, name: &str) -> bool {
    matches!(card.and_then(|c| c.rule.as_ref()), Some(Rule::PostGame { variant }) if variant == name)
}

pub(crate) fn hatred_target(
    cards: &[Option<Card>],
    entrants: &[Entrant<'_>],
) -> Option<(usize, usize)> {
    let source = cards
        .iter()
        .position(|card| variant(card.as_ref(), "hatred"))?;
    let holder = &entrants[source];
    let target = holder.hand?.target_user_id?;
    let target = entrants.iter().enumerate().position(|(index, other)| {
        index != source
            && other.user_id == target
            && other.player.team_id == holder.player.team_id
            && cards[index].is_some()
    })?;
    Some((source, target))
}

pub(crate) fn apply_rank_effects(
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
) {
    if let Some(holder) = rows
        .iter()
        .position(|row| variant(row.card.as_ref(), "scratch"))
    {
        let team = entrants[holder].player.team_id;
        let mut members: Vec<_> = (0..rows.len())
            .filter(|&i| entrants[i].player.team_id == team)
            .collect();
        members.sort_by_key(|&i| rows[i].participant_id);
        if members.len() >= 2 {
            let target = members[(fixed_roll(report, rows[holder].participant_id, 0, "scratch")
                % members.len() as u64) as usize];
            let name = rows[target].nickname.clone();
            rows[target].excluded_from_ranking = true;
            rows[target]
                .post_game
                .get_or_insert_with(Default::default)
                .reward_access = Some("restored");
            crate::post_game::note(
                &mut rows[target],
                "刮刮乐抽中了你，本局仍可参与奖励。".into(),
            );
            if holder != target {
                crate::post_game::note(&mut rows[holder], format!("刮刮乐抽中{name}。"));
            }
        }
    }

    if let Some(holder) = rows
        .iter()
        .position(|row| variant(row.card.as_ref(), "television"))
    {
        let team = entrants[holder].player.team_id;
        let peers: Vec<_> = (0..rows.len())
            .filter(|&i| {
                i != holder && !rows[i].excluded_from_ranking && entrants[i].player.team_id == team
            })
            .collect();
        let holder_damage = rows[holder].adjusted_damage;
        if rows[holder].excluded_from_ranking
            || peers
                .iter()
                .any(|&i| rows[i].adjusted_damage < holder_damage)
        {
            return;
        }
        let Some(top) = peers
            .iter()
            .map(|&i| rows[i].adjusted_damage)
            .max()
            .filter(|&top| top > holder_damage)
        else {
            return;
        };
        let mut leaders: Vec<_> = peers
            .into_iter()
            .filter(|&i| rows[i].adjusted_damage == top)
            .collect();
        leaders.sort_by_key(|&i| rows[i].participant_id);
        let target = leaders[(fixed_roll(report, rows[holder].participant_id, 0, "television")
            % leaders.len() as u64) as usize];
        let points = (top / 10).min(i64::MAX - holder_damage);
        rows[holder].adjusted_damage += points;
        rows[target].adjusted_damage -= points;
        if points > 0 { crate::adventure::penalty(&mut rows[target], entrants[holder].user_id); }
        if rows[target].display_damage.is_some() {
            rows[target].display_damage = Some(
                rows[target]
                    .adjusted_damage
                    .to_string()
                    .chars()
                    .rev()
                    .collect(),
            );
        }
        let source_name = rows[holder].nickname.clone();
        let target_name = rows[target].nickname.clone();
        crate::post_game::note(
            &mut rows[holder],
            format!("从当时第一名{target_name}转来 {points} 伤害。"),
        );
        crate::post_game::note(
            &mut rows[target],
            format!("电视机 · 向{source_name}转出 {points} 伤害。"),
        );
    }
}

pub(crate) fn apply_imperial_brand(
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
    decisions: &BTreeMap<i64, bool>,
) {
    let mut holders = rows.iter().enumerate()
        .filter_map(|(index, row)| variant(row.card.as_ref(), "imperialBrand").then_some(index));
    let Some(holder) = holders.next() else { return };
    if holders.next().is_some() {
        return;
    }
    let target_id = entrants[holder].hand.and_then(|hand| hand.target_user_id);
    let target = entrants.iter().enumerate().position(|(index, entrant)| {
        index != holder && Some(entrant.user_id) == target_id
            && entrant.player.team_id == entrants[holder].player.team_id
    });
    let Some(target) = target else {
        rows[holder].reason = Some("被指定的队友未在同一队参赛，臣子烙印未生效。".into());
        return;
    };

    let target_name = &entrants[target].nickname;
    let Some(&approved) = decisions.get(&rows[holder].participant_id) else {
        rows[holder].manual_review = Some(ReviewStatus::Pending);
        rows[holder].reason = Some(format!("请房主确认{target_name}的第二件成装是否为骑士之誓。"));
        return;
    };
    let row = &mut rows[target];
    let before = row.adjusted_damage;
    let rate = if approved { 5 } else { 8 };
    let amount = (i128::from(before) * rate / 100) as i64;
    let (status, message) = if approved {
        row.adjusted_damage = before.saturating_add(amount);
        let added = row.adjusted_damage - before;
        (ReviewStatus::Approved, format!("{target_name}遵旨，按 {before} × 5% 增加 {added} 伤害。"))
    } else {
        row.adjusted_damage = before - amount;
        (ReviewStatus::Rejected, format!("{target_name}被判为反贼，按 {before} × 8% 扣除 {amount} 伤害。"))
    };
    if row.display_damage.is_some() {
        row.display_damage = Some(row.adjusted_damage.to_string().chars().rev().collect());
    }
    crate::post_game::note(row, format!("臣子烙印 · {message}"));
    crate::adventure::story(row, if approved { "loyalTo" } else { "rebelAgainst" }, serde_json::json!(entrants[holder].user_id));
    if !approved && amount > 0 { crate::adventure::penalty(row, entrants[holder].user_id); }
    rows[holder].manual_review = Some(status);
    rows[holder].reason = Some(message);
}
