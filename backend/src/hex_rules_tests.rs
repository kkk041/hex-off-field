use crate::{
    draft::{CARDS, LockedHand},
    hex_rules::{REMAINING_GOLD, Rule, evaluate},
    matches::MatchReport,
    settlement::{Entrant, settle},
};
use serde_json::json;

fn report() -> MatchReport {
    let players:Vec<_>=(1..=10).map(|i|json!({"participantId":i,"puuid":format!("player-{i}"),"gameName":format!("玩家{i}"),"championId":22,"teamId":if i<=5{100}else{200},"stats":{
        "totalDamageDealtToChampions":10000,"totalHeal":8000,"totalDamageTaken":50000,"damageSelfMitigated":40000,
        "physicalDamageTaken":30000,"magicalDamageTaken":20000,"damageDealtToObjectives":4000,"damageDealtToTurrets":3000,"goldEarned":12000,
        "kills":6,"deaths":6,"assists":15,"timeCCingOthers":35,"goldSpent":11000,"remainingGold":1800,"turretKills":1,
        "physicalDamageDealtToChampions":5000,"magicDamageDealtToChampions":4000,"trueDamageDealtToChampions":1000,
        "longestTimeSpentLiving":200,"largestMultiKill":2,"largestKillingSpree":3,"champLevel":18
    }})).collect();
    serde_json::from_value(json!({"roomCode":"ABCDEF","platformId":"HN1","gameId":"123456","startedAt":1,"gameDuration":900,"gameMode":"ARAM","mapId":12,"winningTeamId":100,"players":players})).unwrap()
}

fn interaction_result(damage: [i64; 5], ids: [&str; 5]) -> crate::settlement::Settlement {
    let mut r = report();
    for (p, d) in r.players.iter_mut().zip(damage) {
        p.stats.insert(crate::matches::DAMAGE.into(), d);
    }
    let hands: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| LockedHand {
            user_id: i as i64 + 1,
            card_id: id.to_string(),
            automatic: false,
            target_user_id: None,
            predicted_damage: None,
            puuid_at_deal: None,
            card_json: None,
        })
        .collect();
    let entrants: Vec<_> = r.players[..5]
        .iter()
        .enumerate()
        .map(|(i, p)| Entrant {
            player: p,
            nickname: format!("玩家{}", i + 1),
            hand: Some(&hands[i]),
            user_id: i as i64 + 1,
            previous_damage: None,
        })
        .collect();
    settle(&r, &entrants).unwrap()
}

#[test]
fn mercy_is_conservative_capped_shared_and_never_donated_by_the_lowest() {
    let damage = [50000, 40000, 30000, 20000, 10000];
    let result = interaction_result(damage, ["v3_team_mercy"; 5]);
    assert_eq!(result.version, 3);
    assert_eq!(result.players[4].adjusted_damage, 11500);
    assert_eq!(
        result
            .players
            .iter()
            .map(|r| r.adjusted_damage)
            .sum::<i64>(),
        damage.iter().sum::<i64>()
    );
    assert!(
        result.players[..4]
            .iter()
            .all(|p| p.original_damage - p.adjusted_damage <= p.original_damage * 8 / 100)
    );
    let tied = interaction_result([50000, 40000, 30000, 10000, 10000], ["v3_team_mercy"; 5]);
    assert_eq!(tied.players[3].adjusted_damage, 11500);
    assert_eq!(tied.players[4].adjusted_damage, 11500);
    let no_gift = interaction_result([50000, 40000, 30000, 20000, 0], ["v3_team_mercy"; 5]);
    assert_eq!(
        no_gift
            .players
            .iter()
            .map(|r| r.adjusted_damage)
            .collect::<Vec<_>>(),
        vec![50000, 40000, 30000, 20000, 0]
    );
    let shared_cap = interaction_result(
        damage,
        [
            "v3_team_mercy",
            "v3_team_mercy",
            "v3_team_mercy",
            "v3_team_mercy",
            "v2_tactic_01",
        ],
    );
    assert_eq!(shared_cap.players[4].adjusted_damage, 11500); // 600 personal + 900 gift
}

#[test]
fn uncapped_mercy_transfers_full_eight_percent_from_every_donor() {
    let damage = [100000, 90000, 80000, 70000, 10000];
    let result = interaction_result(damage, ["v3_team_mercy_r2"; 5]);
    assert_eq!(result.version, 7);
    assert_eq!(
        result
            .players
            .iter()
            .map(|p| p.adjusted_damage)
            .collect::<Vec<_>>(),
        vec![92000, 82800, 73600, 64400, 37200]
    );
    assert_eq!(
        result
            .players
            .iter()
            .map(|p| p.adjusted_damage)
            .sum::<i64>(),
        damage.iter().sum::<i64>()
    );
    let boosted = interaction_result(
        damage,
        [
            "v3_team_mercy_r2",
            "v3_team_mercy_r2",
            "v3_team_mercy_r2",
            "v3_team_mercy_r2",
            "v2_tactic_01",
        ],
    );
    assert_eq!(boosted.players[4].adjusted_damage, 37800);
    let zero = interaction_result([100000, 90000, 80000, 70000, 0], ["v3_team_mercy_r2"; 5]);
    assert_eq!(zero.players[4].adjusted_damage, 27200);
    let tied = interaction_result(
        [100013, 90000, 80000, 10000, 10000],
        ["v3_team_mercy_r2"; 5],
    );
    assert_eq!(tied.players[3].adjusted_damage, 20801);
    assert_eq!(tied.players[4].adjusted_damage, 20800);
    let mixed = interaction_result(
        damage,
        [
            "v3_team_mercy",
            "v3_team_mercy_r2",
            "v3_fun_reverse",
            "v3_fun_reverse",
            "v2_tactic_01",
        ],
    );
    assert_eq!(mixed.players[4].adjusted_damage, 18700); // Old 900 cap plus new full 7200.
    assert_eq!(mixed.players[0].adjusted_damage, 99100);
    assert_eq!(mixed.players[1].adjusted_damage, 82800);
}

#[test]
fn all_current_conversion_revisions_drop_fixed_caps_but_keep_percent_limits() {
    let mut r = report();
    r.players[0]
        .stats
        .insert(crate::matches::DAMAGE.into(), 1_000_000);
    for rev in crate::draft::BALANCE_REVISIONS.iter().filter(|r| {
        r.replaces.is_some() && matches!(&r.card.rule, Some(Rule::Conversion{cap,..}) if *cap>0.0)
    }) {
        let Rule::Conversion {
            metric,
            rate,
            cap,
            absolute_cap,
        } = rev.card.rule.as_ref().unwrap()
        else {
            panic!()
        };
        assert_eq!(*absolute_cap, 0);
        r.players[0].stats.insert(metric.clone(), 1_000_000);
        let (value, note) = score(&r, &rev.card);
        let expected = 1_000_000 + (1_000_000.0 * rate.min(*cap)).floor() as i64;
        assert_eq!(value, expected);
        assert!(
            value > 1_008_000,
            "{} must exceed the old point ceiling",
            rev.card.name
        );
        assert!(note.contains("无固定点数上限"));
        let old = crate::draft::catalog_card(rev.replaces.as_deref().unwrap()).unwrap();
        assert!(score(&r, old).0 <= 1_008_000); // Saved r2 hands retain their old fixed caps.
    }
}

#[test]
fn uncapped_pressure_and_box_keep_proportions_at_high_damage() {
    let damage = [500000, 400000, 300000, 200000, 100000];
    let pressure = interaction_result(damage, ["v3_team_pressure_r2"; 5]);
    assert_eq!(pressure.players[2].adjusted_damage, 270000);
    assert_eq!(pressure.players[3].adjusted_damage, 180000);
    let mut r = report();
    r.players[0]
        .stats
        .insert(crate::matches::DAMAGE.into(), 100000);
    r.players[0].stats.insert("totalHeal".into(), 1_000_000);
    r.players[0]
        .stats
        .insert("damageSelfMitigated".into(), 1_000_000);
    let card = crate::draft::catalog_card("v2_fun_07_r2").unwrap();
    let mut conversions = 0;
    for id in 1..=24 {
        r.game_id = id.to_string();
        let (value, note) = score(&r, card);
        if note.contains("伤害加6%") {
            assert_eq!(value, 106000);
        } else {
            assert_eq!(value, 110000);
            conversions += 1;
        }
    }
    assert!(conversions > 0);
}

#[test]
fn conversion_without_extra_caps_exceeds_old_raw_damage_ceiling_and_keeps_history() {
    let mut r = report();
    r.players[0]
        .stats
        .insert(crate::matches::DAMAGE.into(), 10000);
    for revision in crate::draft::BALANCE_REVISIONS
        .iter()
        .filter(|r| matches!(&r.card.rule,Some(Rule::Conversion{cap,..}) if *cap==0.0))
    {
        let Rule::Conversion {
            metric,
            rate,
            cap,
            absolute_cap,
        } = revision.card.rule.as_ref().unwrap()
        else {
            panic!()
        };
        assert_eq!(*cap, 0.0);
        assert_eq!(*absolute_cap, 0);
        let source = if metric == "enchanterTotalHeal" {
            r.players[0].champion_id = 16;
            "totalHeal"
        } else {
            metric
        };
        r.players[0].stats.insert(source.into(), 1_000_000);
        let (score, note) = score(&r, &revision.card);
        assert_eq!(score, 10000 + (1_000_000.0 * rate).floor() as i64);
        assert!(
            score > 14000,
            "{} is still capped by raw damage",
            revision.card.name
        );
        assert!(note.contains("无原伤比例或固定点数封顶"));
    }
    let old = crate::draft::catalog_card("v2_convert_07_r3").unwrap();
    let new = crate::draft::catalog_card("v2_convert_07_r4").unwrap();
    r.players[0]
        .stats
        .insert("magicalDamageTaken".into(), 100000);
    r.players[0].stats.remove("magicDamageTaken");
    assert_eq!(score(&r, old).0, 11800);
    assert_eq!(score(&r, new).0, 25000);
    r.players[0].stats.remove("magicalDamageTaken");
    assert_eq!(score(&r, new).0, 10000);
    r.game_duration = 299;
    assert_eq!(score(&r, new).0, 10000);
}

#[test]
fn blind_box_and_rounding_have_no_hidden_percentage_clamp() {
    let mut r = report();
    r.players[0]
        .stats
        .insert(crate::matches::DAMAGE.into(), 1000);
    r.players[0].stats.insert("totalHeal".into(), 1_000_000);
    r.players[0]
        .stats
        .insert("damageSelfMitigated".into(), 1_000_000);
    let box_card = crate::draft::catalog_card("v2_fun_07_r3").unwrap();
    let mut branches = std::collections::HashSet::new();
    for i in 1..=30 {
        r.game_id = i.to_string();
        let (value, note) = score(&r, box_card);
        if note.contains("总治疗") {
            assert_eq!(value, 201000);
            branches.insert(0);
        } else if note.contains("缓和伤害") {
            assert_eq!(value, 81000);
            branches.insert(1);
        } else {
            assert_eq!(value, 1060);
            branches.insert(2);
        }
        assert_eq!(score(&r, box_card).0, value);
    }
    assert_eq!(branches.len(), 3);
    r.players[0].stats.insert(crate::matches::DAMAGE.into(), 1);
    let old = crate::draft::catalog_card("v2_fun_08").unwrap();
    let new = crate::draft::catalog_card("v2_fun_08_r2").unwrap();
    assert_eq!(score(&r, old).0, 1);
    assert_eq!(score(&r, new).0, 1000);
    r.players[0]
        .stats
        .insert(crate::matches::DAMAGE.into(), 12000);
    assert_eq!(score(&r, new).0, 12000);
    let result = interaction_result([1, 1001, 2001, 3001, 4001], ["v2_fun_08_r2"; 5]);
    assert_eq!(result.version, 8);
    assert_eq!(
        result
            .players
            .iter()
            .map(|p| p.adjusted_damage)
            .collect::<Vec<_>>(),
        vec![1000, 2000, 3000, 4000, 5000]
    );
}

#[test]
fn pressure_only_unique_first_and_clear_third_fourth_are_eligible() {
    let result = interaction_result([50000, 40000, 30000, 20000, 10000], ["v3_team_pressure"; 5]);
    assert_eq!(
        result
            .players
            .iter()
            .map(|p| p.adjusted_damage)
            .collect::<Vec<_>>(),
        vec![50000, 40000, 27000, 18000, 10000]
    );
    for damage in [
        [50000, 50000, 30000, 20000, 10000],
        [50000, 40000, 30000, 30000, 10000],
        [50000, 40000, 30000, 20000, 20000],
    ] {
        assert_eq!(
            interaction_result(damage, ["v3_team_pressure"; 5])
                .players
                .iter()
                .map(|p| p.adjusted_damage)
                .collect::<Vec<_>>(),
            damage.to_vec()
        );
    }
    let capped = interaction_result(
        [100000, 90000, 80000, 70000, 60000],
        ["v3_team_pressure"; 5],
    );
    assert_eq!(capped.players[2].adjusted_damage, 76000);
    assert_eq!(capped.players[3].adjusted_damage, 66000);
}

#[test]
fn reverse_is_display_only_and_preserves_leading_zeroes() {
    let result = interaction_result([123456, 12000, 10000, 9000, 8000], ["v3_fun_reverse"; 5]);
    assert_eq!(result.players[0].adjusted_damage, 123456);
    assert_eq!(result.players[0].display_damage.as_deref(), Some("654321"));
    assert_eq!(result.players[1].adjusted_damage, 12000);
    assert_eq!(result.players[1].display_damage.as_deref(), Some("00021"));
}

fn v6_result(r: &MatchReport, ids: &[&str], reverse_order: bool) -> crate::settlement::Settlement {
    let hands: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| LockedHand {
            user_id: i as i64 + 1,
            card_id: (*id).into(),
            automatic: false,
            target_user_id: None,
            predicted_damage: None,
            puuid_at_deal: None,
            card_json: None,
        })
        .collect();
    let mut entrants: Vec<_> = r
        .players
        .iter()
        .zip(&hands)
        .enumerate()
        .map(|(i, (player, hand))| Entrant {
            player,
            hand: Some(hand),
            nickname: format!("玩家{}", i + 1),
            user_id: i as i64 + 1,
            previous_damage: None,
        })
        .collect();
    if reverse_order {
        entrants.reverse();
    }
    settle(r, &entrants).unwrap()
}

#[test]
fn war_god_counts_kills_only_without_the_normal_bonus_cap() {
    let mut r = report();
    let card = crate::draft::catalog_card("v6_tactic_war_god").unwrap();
    let revised = crate::draft::catalog_card("v6_tactic_war_god_r2").unwrap();
    let latest = crate::draft::catalog_card("v6_tactic_war_god_r3").unwrap();
    for kills in [0, 1, 15, 50, 100, 250] {
        r.players[0].stats.insert("kills".into(), kills);
        r.players[0].stats.insert("assists".into(), 999);
        assert_eq!(score(&r, card).0, 10000 + 100 * kills);
        assert_eq!(score(&r, revised).0, 10000 + 70 * kills);
        assert_eq!(score(&r, latest).0, 10000 + 80 * kills);
    }
    r.players[0].stats.insert(crate::matches::DAMAGE.into(), 10001);
    r.players[0].stats.insert("kills".into(), 3);
    let (damage, reason) = score(&r, revised);
    assert_eq!(damage, 10211);
    assert!(reason.contains("2.1%"));
    r.players[0].stats.insert(crate::matches::DAMAGE.into(), 10000);
    r.players[0].stats.remove("kills");
    assert_eq!(score(&r, card).0, 10000);
    r.players[0].stats.insert("kills".into(), i64::MAX);
    r.players[0]
        .stats
        .insert(crate::matches::DAMAGE.into(), i64::MAX);
    assert_eq!(score(&r, card).0, i64::MAX);
    assert_eq!(score(&r, revised).0, i64::MAX);
    r.game_duration = 299;
    assert_eq!(score(&r, card).0, i64::MAX);
}

#[test]
fn reverse_damage_changes_real_score_after_interactions_and_before_post_game() {
    let result = interaction_result([123456, 12000, 10000, 9000, 0], ["v3_fun_reverse_r2"; 5]);
    assert_eq!(result.version, 6);
    assert_eq!(result.players[0].adjusted_damage, 654321);
    assert_eq!(result.players[1].adjusted_damage, 21);
    assert_eq!(result.players[2].adjusted_damage, 1);
    assert_eq!(result.players[4].adjusted_damage, 0);
    assert!(result.players.iter().all(|p| p.display_damage.is_none()));
    let mut r = report();
    r.players[0]
        .stats
        .insert(crate::matches::DAMAGE.into(), 123456);
    let ids = [
        "v3_fun_reverse_r2",
        "v6_team_dive_bomb",
        "v3_fun_reverse",
        "v3_fun_reverse",
        "v3_fun_reverse",
    ];
    let base = v6_result(&r, &ids, false);
    let note = base.players[0]
        .team_effects
        .iter()
        .find(|n| n.starts_with("俯冲轰炸：来自"))
        .unwrap();
    let deducted = note.rsplit('＝').next().unwrap().parse::<i64>().unwrap();
    let expected = (123456 - deducted)
        .to_string()
        .chars()
        .rev()
        .collect::<String>()
        .parse::<i64>()
        .unwrap();
    assert_eq!(base.players[0].adjusted_damage, expected);
    assert_eq!(base.players[0].original_damage, 123456);
    // A reversed score can now be the protected minimum for date-tail rules.
    r.started_at = 1796400000000; // Shanghai 2026-12-05.
    r.players[0]
        .stats
        .insert(crate::matches::DAMAGE.into(), 50000); // reversed = 5.
    let with_tail = v6_result(
        &r,
        &[
            "v3_fun_reverse_r2",
            "v5_fun_date_tail",
            "v3_fun_reverse",
            "v3_fun_reverse",
            "v3_fun_reverse",
        ],
        false,
    );
    assert_eq!(with_tail.players[0].adjusted_damage, 5);
    assert_ne!(
        with_tail.players[0]
            .post_game
            .as_ref()
            .unwrap()
            .reward_access,
        Some("blocked")
    );
}

#[test]
fn bombs_have_fixed_independent_rates_stable_targets_and_never_hit_enemies() {
    let r = report();
    let ids = [
        "v6_team_self_destruct",
        "v3_fun_reverse",
        "v3_fun_reverse",
        "v3_fun_reverse",
        "v3_fun_reverse",
        "v3_fun_reverse",
    ];
    let a = v6_result(&r, &ids, false);
    let b = v6_result(&r, &ids, true);
    assert!((9000..=9500).contains(&a.players[0].adjusted_damage));
    assert_eq!(
        a.players[..5]
            .iter()
            .filter(|p| p.adjusted_damage < 10000)
            .count(),
        2
    );
    assert_eq!(a.players[5].adjusted_damage, 10000);
    for row in &a.players {
        let peer = b
            .players
            .iter()
            .find(|p| p.participant_id == row.participant_id)
            .unwrap();
        assert_eq!(row.adjusted_damage, peer.adjusted_damage);
        assert_eq!(row.team_effects, peer.team_effects);
        assert_eq!((10000 - row.adjusted_damage) % 100, 0);
    }
    assert_eq!(
        v6_result(&r, &ids, false).players[0].adjusted_damage,
        a.players[0].adjusted_damage
    );
    let solo = v6_result(&r, &["v6_team_self_destruct"], false);
    assert_eq!(solo.players[0].adjusted_damage, 10000);
    let dive = v6_result(
        &r,
        &[
            "v6_team_dive_bomb",
            "v3_fun_reverse",
            "v3_fun_reverse",
            "v3_fun_reverse",
            "v3_fun_reverse",
            "v3_fun_reverse",
        ],
        false,
    );
    assert_eq!(dive.players[0].adjusted_damage, 9000);
    assert!(
        dive.players[1..5]
            .iter()
            .all(|p| (9000..=9500).contains(&p.adjusted_damage))
    );
    assert_eq!(dive.players[5].adjusted_damage, 10000);
}

#[test]
fn blood_swap_moves_only_the_difference_and_requires_an_eligible_room_teammate() {
    let mut game = report();
    for (player, damage) in game.players.iter_mut().zip([10_009, 24_019]) {
        player.stats.insert(crate::matches::DAMAGE.into(), damage);
    }
    let hand = LockedHand {
        user_id: 1, card_id: "blood_swap".into(), automatic: false,
        target_user_id: None, predicted_damage: None, puuid_at_deal: None, card_json: None,
    };
    let make_entrants = |indices: [usize; 3]| indices.map(|index| Entrant {
        player: &game.players[index], nickname: format!("玩家{index}"),
        hand: (index == 0).then_some(&hand), user_id: index as i64 + 1, previous_damage: None,
    });
    for order in [[0, 1, 5], [5, 1, 0]] {
        let result = settle(&game, &make_entrants(order)).unwrap();
        let scores = result.players.iter().map(|row| (row.participant_id, row.adjusted_damage))
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(scores, [(1, 11_410), (2, 22_618), (6, 10_000)].into());
        assert_eq!(result.players.iter().filter(|row| row.team_effects.iter().any(|note| note.contains("血浓于水"))).count(), 2);
    }
    let only_opponent = make_entrants([5, 0, 1]);
    let result = settle(&game, &only_opponent[..2]).unwrap();
    let holder = result.players.iter().find(|row| row.participant_id == 1).unwrap();
    assert_eq!(holder.adjusted_damage, 10_009);
    assert!(holder.team_effects[0].contains("没有可交换的同队房间队友"));
}

#[test]
fn multiple_bombs_add_raw_damage_deductions_without_compounding_or_rerolling() {
    let r = report();
    let ids = ["v6_team_dive_bomb"; 5];
    let result = v6_result(&r, &ids, false);
    for row in &result.players {
        assert!((5000..=7000).contains(&row.adjusted_damage));
        let total: i64 = row
            .team_effects
            .iter()
            .filter(|n| n.contains("：来自"))
            .map(|n| n.rsplit('＝').next().unwrap().parse::<i64>().unwrap())
            .sum();
        assert_eq!(row.adjusted_damage, 10000 - total);
        assert_eq!(row.team_effects.len(), 9); // Incoming 5 plus outgoing descriptions 4.
    }
}

#[test]
fn all_catalog_cards_use_available_metrics_and_obey_caps() {
    assert_eq!(CARDS.len(), 108);
    assert_eq!(CARDS.iter().filter(|c| c.category == "趣味").count(), 33);
    assert_eq!(
        CARDS
            .iter()
            .map(|c| &c.id)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        CARDS.len()
    );
    let r = report();
    let own = Entrant {
        player: &r.players[0],
        nickname: "玩家".into(),
        hand: None,
        user_id: 1,
        previous_damage: None,
    };
    for c in CARDS.iter() {
        assert!(c.rule.as_ref().unwrap().valid());
        let (value, explanation) = evaluate(c, &r, &own, std::slice::from_ref(&own));
        if crate::new_hex::description(c.rule.as_ref().unwrap()).is_some() {
            assert!(!explanation.is_empty(), "{}", c.name);
            continue;
        }
        assert!(!explanation.contains("缺少"), "{}: {}", c.name, explanation);
        let cap = if c.id == "v9_fun_underdog" {
            18000
        } else if matches!(c.rule, Some(Rule::Conversion { .. })) {
            14000
        } else {
            11500
        };
        let min = if c.id == "v10_fun_strong" { 7000 } else { 10000 };
        assert!((min..=cap).contains(&value), "{}: {}", c.name, value);
        assert_eq!(evaluate(c, &r, &own, std::slice::from_ref(&own)).0, value);
    }
}

#[test]
fn enchanter_boosts_require_the_eligible_hero_and_the_card_thresholds() {
    use crate::draft::catalog_card;

    for (id, field, below, expected) in [
        ("enchanter_escort", "assists", 19, 11_500),
        ("enchanter_control", "timeCCingOthers", 21, 11_500),
        ("enchanter_sustain", "totalHeal", 7999, 11_500),
        ("enchanter_backline", "deaths", 7, 11_200),
        ("enchanter_push", "damageDealtToTurrets", 399, 11_500),
    ] {
        let mut game = report();
        for ally in &mut game.players[1..5] {
            ally.stats.insert("kills".into(), 5);
        }
        game.players[0].champion_id = 117; // Lulu
        game.players[0].stats.extend([
            ("kills".into(), 4),
            ("assists".into(), 20),
            ("timeCCingOthers".into(), 22),
            ("totalHeal".into(), 8000),
            ("damageDealtToTurrets".into(), 400),
        ]);
        let card = catalog_card(id).unwrap();
        let score = |game: &MatchReport| {
            let own = Entrant {
                player: &game.players[0],
                nickname: "软辅".into(),
                hand: None,
                user_id: 1,
                previous_damage: None,
            };
            evaluate(card, game, &own, std::slice::from_ref(&own))
        };
        assert_eq!(score(&game).0, expected, "{id}");
        game.players[0].champion_id = 22;
        assert_eq!(score(&game).0, 10_000, "{id}");
        assert!(score(&game).1.contains("不在软辅名单"), "{id}");

        game.players[0].champion_id = 117;
        game.players[0].stats.insert(field.into(), below);
        assert_eq!(score(&game).0, 10_000, "{id}");
        game.players[0].stats.remove(field);
        assert_eq!(score(&game).0, 10_000, "{id}");
        assert!(score(&game).1.contains("缺少"), "{id}");
    }
}

#[test]
fn soft_support_specials_check_strict_thresholds_and_use_healing_as_replacement() {
    use crate::draft::catalog_card;
    let mut game = report();
    game.players[0].champion_id = 117;
    let score = |id, game: &MatchReport| {
        let own = Entrant {
            player: &game.players[0], nickname: "软辅".into(), hand: None,
            user_id: 1, previous_damage: None,
        };
        evaluate(catalog_card(id).unwrap(), game, &own, std::slice::from_ref(&own)).0
    };
    game.players[0].stats.insert("assists".into(), 25);
    assert_eq!(score("enchanter_escort_r2", &game), 10_000);
    game.players[0].stats.insert("assists".into(), 26);
    assert_eq!(score("enchanter_escort_r2", &game), 16_000);
    assert_eq!(score("enchanter_mortality", &game), 10_000);
    game.players[0].stats.insert("deaths".into(), 5);
    assert_eq!(score("enchanter_mortality", &game), 16_000);
    assert_eq!(score("enchanter_heal_damage", &game), 8_000);
    game.players[0].stats.remove("totalHeal");
    assert_eq!(score("enchanter_heal_damage", &game), 10_000);
    game.players[0].stats.insert("totalHeal".into(), 0);
    assert_eq!(score("enchanter_heal_damage", &game), 0);
    game.players[0].champion_id = 22;
    for id in ["enchanter_escort_r2", "enchanter_mortality", "enchanter_heal_damage"] {
        assert_eq!(score(id, &game), 10_000, "{id}");
    }
}

#[test]
fn remaining_gold_adds_the_recorded_balance_without_a_cap_or_fallback() {
    let card = crate::draft::catalog_card("v13_convert_remaining_gold").unwrap();
    let mut r = report();
    for (balance, expected) in [(Some(6000), 16000), (Some(0), 10000), (None, 10000)] {
        r.players[0].stats.remove(REMAINING_GOLD);
        if let Some(gold) = balance {
            r.players[0].stats.insert(REMAINING_GOLD.into(), gold);
        }
        let own = Entrant {
            player: &r.players[0],
            nickname: "玩家".into(),
            hand: None,
            user_id: 1,
            previous_damage: None,
        };
        let (damage, reason) = evaluate(card, &r, &own, std::slice::from_ref(&own));
        assert_eq!(damage, expected);
        assert_eq!(reason.contains("缺少"), balance.is_none());
    }
}

#[test]
fn female_kills_require_evidence_and_treat_kindred_as_female() {
    let card = crate::draft::catalog_card("v15_female_kills").unwrap();
    let mut game = report();
    for player in &mut game.players {
        player.champion_id = 86;
    }
    assert_eq!(score(&game, card).0, 11000);
    game.players[5].champion_id = 203;
    assert_eq!(score(&game, card).0, 10000);
    let stats = &mut game.players[0].stats;
    stats.extend([
        ("hexKillsAgainst6".into(), 3),
        ("hexKillsAgainst7".into(), 3),
        ("hexKillBreakdownVerified".into(), 1),
    ]);
    assert_eq!(score(&game, card).0, 10360);
}

#[test]
fn revisions_are_valid_and_paused_cards_keep_their_family() {
    let changes = &*crate::draft::BALANCE_REVISIONS;
    for (family, enabled) in [("v2_tactic_10", false), ("v2_tactic_15", false), ("v2_tactic_17", false),
        ("v15_female_kills", true), ("v15_slow_cook", true), ("v12_team_theft", true),
        ("v4_tactic_commander_banner", true), ("v2_tactic_06", true)] {
        let revision = changes.iter().rev().find(|r| r.family == family).unwrap();
        assert_eq!(revision.enabled, enabled);
        if !enabled {
            assert_eq!(crate::draft::catalog_status(family, Some(enabled)), "disabled");
        }
        assert!(!revision.card.effect.is_empty());
    }
}

#[tokio::test]
async fn december_catalog_reopens_without_overwriting_admin_settings() {
    use crate::store::Store;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("catalog.sqlite");
    let store = Store::open(&path).await.unwrap();
    let current = sqlx::query_as::<_, (String, bool)>(
        "SELECT id,enabled FROM hex_catalog WHERE current=1 AND family IN
         ('v2_tactic_10','v2_tactic_15','v2_tactic_17','v15_slow_cook','v15_female_kills',
          'v4_tactic_commander_banner','v12_team_theft','v2_tactic_06') ORDER BY id")
        .fetch_all(&store.0).await.unwrap();
    assert_eq!(current.len(), 8);
    assert_eq!(current.iter().filter(|(_, enabled)| !enabled).count(), 3);
    for (id, enabled) in current {
        assert_eq!(enabled, !id.ends_with("_paused"));
        assert!(crate::draft::catalog_card(&id).is_ok());
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM hex_catalog").fetch_one(&store.0).await.unwrap();
    sqlx::query("UPDATE hex_catalog SET enabled=1 WHERE id='v2_tactic_17_paused'").execute(&store.0).await.unwrap();
    store.0.close().await;
    let reopened = Store::open(&path).await.unwrap();
    let after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM hex_catalog").fetch_one(&reopened.0).await.unwrap();
    assert_eq!(count, after);
    let edited: bool = sqlx::query_scalar("SELECT enabled FROM hex_catalog WHERE current=1 AND family='v2_tactic_17'")
        .fetch_one(&reopened.0).await.unwrap();
    assert!(edited);
    let support: String = sqlx::query_scalar("SELECT body FROM hex_catalog WHERE current=1 AND family='enchanter_escort'")
        .fetch_one(&reopened.0).await.unwrap();
    assert!(support.contains("豹女") && support.contains("塔里克") && support.contains("洛"));
    reopened.0.close().await;
}

#[test]
fn december_rules_use_current_cards_and_keep_previous_scores() {
    let mut game = report();
    let score_for = |game: &MatchReport, id: &str| score(game, crate::draft::catalog_card(id).unwrap()).0;
    for (seconds, expected) in [(599,10450), (600,10500), (659,10500), (660,10600),
        (1199,11400), (1200,11500), (1259,11500), (1260,11620), (1500,12100)] {
        game.game_duration = seconds;
        assert_eq!(score_for(&game, "v15_slow_cook_r3"), expected);
    }
    assert_eq!(score_for(&game, "v15_slow_cook_r2"), 11600);
    for (seconds, expected) in [(24,10000), (25,11800)] {
        game.players[0].stats.insert("timeCCingOthers".into(), seconds);
        assert_eq!(score_for(&game, "v2_tactic_06_r4"), expected);
    }
    for champion in [76, 44, 497] {
        game.players[0].champion_id = champion;
        game.players[0].stats.insert("assists".into(), 26);
        assert_eq!(score_for(&game, "enchanter_escort_r2"), 16000);
    }
    game.players[0].champion_id = 22;
    assert_eq!(score_for(&game, "enchanter_escort_r2"), 10000);
    for enemy in &mut game.players[5..] { enemy.champion_id = 86; }
    assert_eq!(score_for(&game, "v15_female_kills_r2"), 11200);
    assert_eq!(score_for(&game, "v15_female_kills"), 10000);
    game.players[5].champion_id = 99999;
    assert_eq!(score_for(&game, "v15_female_kills_r2"), 10000);
    game.players[5].champion_id = 203;
    game.players[0].stats.extend([
        ("hexKillsAgainst6".into(), 3), ("hexKillsAgainst7".into(), 3),
        ("hexKillBreakdownVerified".into(), 1),
    ]);
    assert_eq!(score_for(&game, "v15_female_kills_r2"), 10360);
}

#[test]
fn commander_v3_uses_kill_leaders_not_damage_or_team_rank() {
    let mut game = report();
    let card = crate::draft::catalog_card("v4_tactic_commander_banner_r3").unwrap();
    game.players[5].stats.insert("kills".into(), 12);
    game.players[6].stats.insert("kills".into(), 10);
    game.players[7].stats.insert(crate::matches::DAMAGE.into(), 99999);
    game.players[0].stats.extend([
        ("hexKillsAgainst6".into(), 1), ("hexKillsAgainst7".into(), 1), ("hexKillsAgainst8".into(), 4),
        ("hexKillBreakdownVerified".into(), 1), ("hexDamageLeaderKills".into(), 4),
    ]);
    assert_eq!(score(&game, card).0, 10000);
    game.players[6].stats.insert("kills".into(), 12);
    game.players[1].stats.insert("hexKillsAgainst6".into(), 5);
    assert_eq!(score(&game, card).0, 11200);
    game.players[0].stats.insert("nexusKills".into(), 1);
    assert_eq!(score(&game, card).0, 13500);
    game.players[0].stats.remove("hexKillsAgainst7");
    assert_eq!(score(&game, card).0, 11200);
    game.players[0].stats.insert("hexKillsAgainst6".into(), 2);
    assert_eq!(score(&game, card).0, 13500);
    game.players[0].stats.remove("hexKillBreakdownVerified");
    assert_eq!(score(&game, card).0, 11200);
    game.winning_team_id = Some(200);
    assert_eq!(score(&game, card).0, 10000);
}

#[test]
fn theft_v2_uses_four_percent_per_person_and_conserves_damage() {
    let damage = [50_000, 40_003, 30_009, 20_000, 10_000];
    let result = interaction_result(damage, [
        "v12_team_theft_r2", "v3_fun_reverse", "v3_fun_reverse", "v3_fun_reverse", "v3_fun_reverse",
    ]);
    let scores: Vec<_> = result.players.iter().map(|row| row.adjusted_damage).collect();
    assert_eq!(scores, [54_000, 38_403, 28_809, 19_200, 9_600]);
    assert_eq!(scores.iter().sum::<i64>(), damage.iter().sum::<i64>());
}

#[test]
fn duration_damage_taken_and_control_use_the_requested_rates() {
    let mut game = report();
    game.game_duration = 15 * 60 + 59;
    for (id, expected) in [
        ("v15_slow_cook", 11200), ("v15_quick_draw", 11300),
        ("v15_scars", 40000), ("v15_scars_r2", 30000), ("v15_slap", 10350), ("v15_slap_r2", 10875),
    ] {
        assert_eq!(score(&game, crate::draft::catalog_card(id).unwrap()).0, expected);
    }
    let tiered = crate::draft::catalog_card("v15_slow_cook_r2").unwrap();
    for (seconds, expected) in [(600, 10000), (659, 10000), (660, 10100), (1200, 11000), (1259, 11000), (1260, 11120), (1500, 11600)] {
        game.game_duration = seconds;
        assert_eq!(score(&game, tiered).0, expected);
    }
    let slap = crate::draft::catalog_card("v15_slap_r3").unwrap();
    assert_eq!(score(&game, slap).0, 12625);
    game.players[0].stats.remove("timeCCingOthers");
    assert_eq!(score(&game, slap).0, 10000);
    game.game_duration = 32 * 60;
    let (damage, reason) = score(&game, crate::draft::catalog_card("v15_quick_draw").unwrap());
    assert_eq!(damage, 9940);
    assert!(reason.contains("-0.6%"));
}

#[test]
fn imperial_brand_rewards_or_penalizes_only_the_target_after_owner_review() {
    use crate::{match_review::ReviewStatus, settlement::settle_with_reviews};
    use std::collections::BTreeMap;

    let game = report();
    let hand = |user_id, card_id: &str, target_user_id| LockedHand {
        user_id, card_id: card_id.into(), automatic: false, target_user_id,
        predicted_damage: None,
        puuid_at_deal: None, card_json: None,
    };
    let holder = hand(1, "imperial_brand", Some(2));
    let target = hand(2, "v14_tactic_no_items_eight", None);
    let entrants = [&holder, &target].into_iter().zip(&game.players).map(|(hand, player)| Entrant {
        player, nickname: format!("队友{}", hand.user_id), hand: Some(hand),
        user_id: hand.user_id, previous_damage: None,
    }).collect::<Vec<_>>();

    let pending = settle(&game, &entrants).unwrap();
    assert_eq!(pending.players[0].manual_review, Some(ReviewStatus::Pending));
    assert_eq!(pending.players[1].manual_review, Some(ReviewStatus::Pending));
    assert_eq!(pending.players[1].adjusted_damage, 10_000);

    for (approved, status, expected) in [
        (true, ReviewStatus::Approved, 12_600),
        (false, ReviewStatus::Rejected, 11_040),
    ] {
        let settled = settle_with_reviews(&game, &entrants, &BTreeMap::from([(1, approved), (2, true)]), None).unwrap();
        assert_eq!(settled.players[0].manual_review, Some(status));
        assert_eq!(settled.players[0].adjusted_damage, 10_000);
        assert_eq!(settled.players[1].manual_review, Some(ReviewStatus::Approved));
        assert_eq!(settled.players[1].adjusted_damage, expected);
    }

    let solo = settle(&game, &entrants[..1]).unwrap();
    assert_eq!(solo.players[0].manual_review, None);
}

#[test]
fn rank_effects_remove_a_card_transfer_damage_and_exempt_one_player() {
    let baseline = ["v15_hatred", "v9_fun_underdog", "v15_television", "v15_scratch", "v15_slap"];
    let mut game = report();
    for (player, damage) in game.players.iter_mut().zip([40000, 50000, 10000, 45000, 30000]) {
        player.stats.insert(crate::matches::DAMAGE.into(), damage);
    }
    let hands: Vec<_> = baseline.iter().enumerate().map(|(i, id)| LockedHand {
        user_id: i as i64 + 1, card_id: (*id).into(), automatic: false,
        target_user_id: (i == 0).then_some(2), predicted_damage: None, puuid_at_deal: None, card_json: None,
    }).collect();
    let entrants: Vec<_> = game.players[..5].iter().zip(&hands).map(|(player, hand)| Entrant {
        player, nickname: format!("队员{}", hand.user_id), hand: Some(hand),
        user_id: hand.user_id, previous_damage: None,
    }).collect();
    let result = settle(&game, &entrants).unwrap();
    let scores = &result.players;
    assert_eq!(scores[0].adjusted_damage, 36000);
    assert!(scores[1].card_disabled);
    assert_eq!(scores[1].card.as_ref().unwrap().id, baseline[1]);
    assert_eq!(scores.iter().filter(|p| p.excluded_from_ranking).count(), 1);
    let excluded = scores.iter().find(|p| p.excluded_from_ranking).unwrap();
    assert_eq!(excluded.post_game.as_ref().unwrap().reward_access, Some("restored"));
    assert_eq!(scores.iter().map(|p| p.adjusted_damage).sum::<i64>(), 172050);
    if !scores[2].excluded_from_ranking {
        assert_eq!(scores[2].adjusted_damage, if scores[1].excluded_from_ranking {14500} else {15000});
    }
    let average = crate::draft::catalog_card("v15_average").unwrap();
    assert_eq!(evaluate(average, &game, &entrants[0], &entrants).0, 33750);
    assert_eq!(evaluate(average, &game, &entrants[0], &entrants[..3]).0, 40000);
    let flexible = crate::draft::catalog_card("v15_average_r2").unwrap();
    for (count, expected) in [(1, 40000), (2, 40000), (3, 30000), (4, 35000), (5, 33750)] {
        assert_eq!(evaluate(flexible, &game, &entrants[0], &entrants[..count]).0, expected);
    }
    let opponent = game.players.iter().find(|player| player.team_id != entrants[0].player.team_id).unwrap();
    let mixed = entrants[..3].iter().enumerate().map(|(index, entrant)| Entrant {
        player: if index == 2 { opponent } else { entrant.player },
        nickname: entrant.nickname.clone(),
        hand: entrant.hand,
        user_id: entrant.user_id,
        previous_damage: None,
    }).collect::<Vec<_>>();
    assert_eq!(evaluate(flexible, &game, &mixed[0], &mixed).0, 40000);
}

#[test]
fn gear_challenges_require_confirmation_and_check_the_available_match_facts() {
    use crate::match_review::{ReviewStatus, evaluate};

    let mut game = report();
    let five_items = Rule::Milestone { variant: "fiveItems".into() };
    let no_items_eight = Rule::Milestone { variant: "noItemsEight".into() };
    let no_items_six = Rule::Milestone { variant: "noItemsSix".into() };
    for slot in 0..7 {
        game.players[0].stats.insert(format!("item{slot}"), 3001);
    }
    let check = |game: &MatchReport, rule: &Rule, decision| {
        let (status, damage, _) = evaluate(rule, game, &game.players[0], 10_006, decision, None).unwrap();
        (status, damage)
    };
    assert_eq!(check(&game, &five_items, Some(true)), (ReviewStatus::Ineligible, 10_006));
    game.players[0].stats.insert("item5".into(), 0);
    assert_eq!(check(&game, &five_items, None), (ReviewStatus::Pending, 10_006));
    assert_eq!(check(&game, &five_items, Some(true)), (ReviewStatus::Approved, 11_807));
    assert_eq!(check(&game, &five_items, Some(false)), (ReviewStatus::Rejected, 10_006));
    assert_eq!(check(&game, &no_items_eight, Some(true)), (ReviewStatus::Approved, 12_007));
    game.game_duration = 359;
    assert_eq!(check(&game, &no_items_six, Some(true)), (ReviewStatus::Ineligible, 10_006));
    game.game_duration = 360;
    assert_eq!(check(&game, &no_items_six, None), (ReviewStatus::Pending, 10_006));
    assert_eq!(check(&game, &no_items_six, Some(true)), (ReviewStatus::Approved, 12_007));
    assert_eq!(check(&game, &no_items_eight, Some(true)), (ReviewStatus::Ineligible, 10_006));
    game.game_duration = 479;
    assert_eq!(check(&game, &no_items_eight, Some(true)), (ReviewStatus::Ineligible, 10_006));
}

#[test]
fn interactions_do_not_depend_on_entrant_order_or_cross_teams() {
    let mut r = report();
    for (p, d) in r
        .players
        .iter_mut()
        .zip([50001, 40003, 30005, 20007, 10009])
    {
        p.stats.insert(crate::matches::DAMAGE.into(), d);
    }
    let hands: Vec<_> = (0..5)
        .map(|i| LockedHand {
            user_id: i + 1,
            card_id: "v3_team_mercy".into(),
            automatic: false,
            target_user_id: None,
            predicted_damage: None,
            puuid_at_deal: None,
            card_json: None,
        })
        .collect();
    let mut entrants: Vec<_> = r.players[..5]
        .iter()
        .enumerate()
        .map(|(i, p)| Entrant {
            player: p,
            nickname: format!("玩家{i}"),
            hand: Some(&hands[i]),
            user_id: i as i64 + 1,
            previous_damage: None,
        })
        .collect();
    let normal = settle(&r, &entrants).unwrap();
    entrants.reverse();
    let reversed = settle(&r, &entrants).unwrap();
    for row in normal.players {
        let same = reversed
            .players
            .iter()
            .find(|p| p.participant_id == row.participant_id)
            .unwrap();
        assert_eq!(row.adjusted_damage, same.adjusted_damage);
    }
    // A room participant from the opposing team must not become the recipient.
    entrants.push(Entrant {
        player: &r.players[5],
        nickname: "对手".into(),
        hand: None,
        user_id: 99,
        previous_damage: None,
    });
    let with_enemy = settle(&r, &entrants).unwrap();
    let enemy = with_enemy
        .players
        .iter()
        .find(|p| p.participant_id == 6)
        .unwrap();
    assert_eq!(enemy.original_damage, enemy.adjusted_damage);
    assert!(enemy.team_effects.is_empty());
}

#[test]
fn five_identical_cards_never_compound_and_conversion_limits_survive_extreme_stats() {
    let mut r = report();
    for p in &mut r.players {
        p.stats.insert("totalHeal".into(), i64::MAX);
    }
    for card in ["v2_convert_02", "v2_tactic_01", "v2_team_07", "v2_fun_06"] {
        let hands: Vec<_> = (1..=5)
            .map(|i| LockedHand {
                user_id: i,
                card_id: card.into(),
                automatic: false,
                target_user_id: None,
                predicted_damage: None,
                puuid_at_deal: None,
                card_json: None,
            })
            .collect();
        let entrants: Vec<_> = r.players[..5]
            .iter()
            .enumerate()
            .map(|(i, p)| Entrant {
                player: p,
                nickname: format!("玩家{i}"),
                hand: Some(&hands[i]),
                user_id: i as i64 + 1,
                previous_damage: None,
            })
            .collect();
        let settled = settle(&r, &entrants).unwrap();
        assert_eq!(settled.version, 2);
        for (i, row) in settled.players.iter().enumerate() {
            let expected = evaluate(row.card.as_ref().unwrap(), &r, &entrants[i], &entrants).0;
            assert_eq!(row.adjusted_damage, expected);
            assert!(row.team_effects.is_empty());
            if card == "v2_convert_02" {
                assert_eq!(expected, 12000);
            }
            if card == "v2_tactic_01" {
                assert_eq!(expected, 10600);
            }
            if card == "v2_team_07" {
                assert_eq!(expected, 11500);
            }
        }
    }
}

#[test]
fn missing_data_zero_damage_and_remakes_do_not_produce_invented_bonuses() {
    let mut r = report();
    r.players[0].stats.remove("totalHeal");
    let c = CARDS.iter().find(|c| c.id == "v2_convert_02").unwrap();
    let own = Entrant {
        player: &r.players[0],
        nickname: "玩家".into(),
        hand: None,
        user_id: 1,
        previous_damage: None,
    };
    let (value, message) = evaluate(c, &r, &own, &[]);
    assert_eq!(value, 10000);
    assert!(message.contains("缺少"));
    r.game_duration = 100;
    let own = Entrant {
        player: &r.players[0],
        nickname: "玩家".into(),
        hand: None,
        user_id: 1,
        previous_damage: None,
    };
    assert_eq!(evaluate(&CARDS[10], &r, &own, &[]).0, 10000);
    r.game_duration = 900;
    r.players[0].stats.insert(crate::matches::DAMAGE.into(), 0);
    let own = Entrant {
        player: &r.players[0],
        nickname: "玩家".into(),
        hand: None,
        user_id: 1,
        previous_damage: None,
    };
    assert_eq!(evaluate(c, &r, &own, &[]).0, 0);
}

#[test]
fn invalid_admin_parameters_are_rejected() {
    for r in [
        Rule::Boost {
            condition: "always".into(),
            rate: 0.151,
        },
        Rule::Conversion {
            metric: "totalHeal".into(),
            rate: 0.41,
            cap: 0.4,
            absolute_cap: 5000,
        },
        Rule::Conversion {
            metric: "totalHeal".into(),
            rate: 0.4,
            cap: 0.41,
            absolute_cap: 5000,
        },
        Rule::Boost {
            condition: "arbitrary".into(),
            rate: 0.1,
        },
        Rule::Boost {
            condition: "always".into(),
            rate: f64::NAN,
        },
    ] {
        assert!(!r.valid());
    }
}

fn score(r: &MatchReport, card: &crate::draft::Card) -> (i64, String) {
    let own = Entrant {
        player: &r.players[0],
        nickname: "玩家".into(),
        hand: None,
        user_id: 1,
        previous_damage: None,
    };
    evaluate(card, r, &own, &[])
}

#[test]
fn warm_echo_converts_total_healing_for_listed_enchanters_only() {
    use crate::draft::catalog_card;
    let card = catalog_card("v2_convert_02_enchanter_20261213").unwrap();
    let previous = catalog_card("v2_convert_02_buff_v9").unwrap();
    let mut game = report();
    game.players[0].stats.insert("totalHealsOnTeammates".into(), 500);
    for champion_id in [16, 37, 40, 43, 44, 117, 235, 267, 350, 427, 432, 497, 888, 902] {
        game.players[0].champion_id = champion_id;
        assert_eq!(score(&game, card).0, 12_560);
    }
    for champion_id in [22, 53, 99, 111, 555, 9999] {
        game.players[0].champion_id = champion_id;
        let (damage, explanation) = score(&game, card);
        assert_eq!(damage, 10_000);
        assert!(explanation.contains("不在软辅名单"));
        assert_eq!(score(&game, previous).0, 12_560);
    }
    game.players[0].champion_id = 16;
    game.players[0].stats.remove("totalHeal");
    assert_eq!(score(&game, card).0, 10_000);
}

#[test]
fn december_balance_uses_new_thresholds_and_keeps_historical_cards() {
    use crate::draft::catalog_card;
    let mut game = report();
    for (stat, value) in [
        ("assists", 12), ("timeCCingOthers", 25), ("goldSpent", 9000),
        ("longestTimeSpentLiving", 120), ("largestKillingSpree", 3),
    ] {
        game.players[0].stats.insert(stat.into(), value);
    }
    for (family, old_id, old_score, new_score) in [
        ("v2_convert_01", "v2_convert_01_buff_v9", 10_750, 10_950),
        ("v2_convert_10", "v2_convert_10_buff_v9", 13_600, 17_200),
        ("v2_tactic_03", "v2_tactic_03_buff_v9", 10_000, 11_500),
        ("v2_tactic_06", "v2_tactic_06", 10_000, 11_500),
        ("v2_tactic_07", "v2_tactic_07_buff_v9", 10_000, 11_500),
        ("v2_tactic_14", "v2_tactic_14_buff_v9", 10_000, 11_500),
        ("v2_tactic_15", "v2_tactic_15_buff_v9", 10_000, 11_800),
        ("v2_tactic_17", "v2_tactic_17_buff_v9", 11_300, 11_800),
        ("v2_fun_09", "v2_fun_09", 10_600, 10_800),
    ] {
        let old = catalog_card(old_id).unwrap();
        let new = catalog_card(&format!("{family}_balance_20261213")).unwrap();
        assert_eq!(score(&game, old).0, old_score, "{old_id}");
        assert_eq!(score(&game, new).0, new_score, "{family}");
    }
    let digits = catalog_card("v2_fun_04_balance_20261213").unwrap();
    assert_eq!(score(&game, digits).0, 10_800);
    game.players[0].stats.insert("assists".into(), 11);
    assert_eq!(score(&game, digits).0, 11_800);
}

#[test]
fn v9_buffs_are_fixed_in_each_card_and_keep_previous_versions() {
    use crate::draft::{BALANCE_REVISIONS, catalog_card};
    let mut boosts = 0;
    let mut conversions = 0;
    for revision in BALANCE_REVISIONS
        .iter()
        .filter(|r| r.card.id.ends_with("_buff_v9"))
    {
        let old = catalog_card(revision.replaces.as_deref().unwrap()).unwrap();
        match (
            old.rule.as_ref().unwrap(),
            revision.card.rule.as_ref().unwrap(),
        ) {
            (
                Rule::Boost {
                    condition: old_condition,
                    rate: before,
                },
                Rule::Boost {
                    condition,
                    rate: after,
                },
            ) => {
                assert_eq!(condition, old_condition);
                assert!(*before <= 0.1);
                assert!(
                    (1..=3).contains(
                        &((after * 100.0).round() as i64 - (before * 100.0).round() as i64)
                    )
                );
                boosts += 1;
            }
            (
                Rule::Conversion {
                    metric: old_metric,
                    rate: before,
                    ..
                },
                Rule::Conversion {
                    metric,
                    rate: after,
                    cap,
                    absolute_cap,
                },
            ) => {
                assert_eq!(metric, old_metric);
                assert!(
                    (5..=10).contains(
                        &((after * 100.0).round() as i64 - (before * 100.0).round() as i64)
                    )
                );
                assert_eq!((*cap, *absolute_cap), (0.0, 0));
                conversions += 1;
            }
            _ => {}
        }
        assert!(revision.card.rule.as_ref().unwrap().valid());
    }
    assert_eq!((boosts, conversions), (24, 10));
    let r = report();
    assert_eq!(score(&r, catalog_card("v2_tactic_01").unwrap()).0, 10600);
    assert_eq!(
        score(&r, catalog_card("v2_tactic_01_buff_v9").unwrap()).0,
        10900
    );
}

#[test]
fn underdog_adds_exactly_eight_thousand_even_with_zero_raw_damage() {
    let card = crate::draft::catalog_card("v9_fun_underdog").unwrap();
    assert_eq!(card.unique_key(), Some("underdog"));
    let mut r = report();
    for raw in [0, 1, 10000, 1000000] {
        r.players[0]
            .stats
            .insert(crate::matches::DAMAGE.into(), raw);
        assert_eq!(score(&r, card).0, raw + 8000);
    }
    let result = interaction_result(
        [10000; 5],
        [
            "v9_fun_underdog",
            "v2_tactic_01",
            "v2_tactic_01",
            "v2_tactic_01",
            "v2_tactic_01",
        ],
    );
    assert_eq!(result.version, 9);
    assert_eq!(result.players[0].adjusted_damage, 18000);
}

#[test]
fn strong_deducts_only_the_holders_raw_damage() {
    let result = interaction_result(
        [50001, 20000, 10000, 0, i64::MAX],
        [
            "v10_fun_strong",
            "v2_tactic_01",
            "v2_tactic_01",
            "v10_fun_strong",
            "v10_fun_strong",
        ],
    );
    assert_eq!(result.version, 10);
    assert_eq!(result.players[0].original_damage, 50001);
    assert_eq!(result.players[0].adjusted_damage, 35001);
    let revised = interaction_result(
        [50001, 20000, 10000, 0, i64::MAX],
        ["v10_fun_strong_r2", "v2_tactic_01", "v2_tactic_01", "v10_fun_strong_r2", "v10_fun_strong_r2"],
    );
    assert_eq!(revised.players[0].adjusted_damage, 42501);
    assert_eq!(revised.players[1].adjusted_damage, 21200);
    assert_eq!(revised.players[4].adjusted_damage, (i128::from(i64::MAX) - i128::from(i64::MAX) * 15 / 100) as i64);
    assert_eq!(result.players[1].adjusted_damage, 21200);
    assert_eq!(result.players[3].adjusted_damage, 0);
    assert_eq!(
        result.players[4].adjusted_damage,
        (i128::from(i64::MAX) - i128::from(i64::MAX) * 3 / 10) as i64
    );
}

#[test]
fn previous_half_replaces_current_damage_and_ignores_incoming_damage_effects() {
    let card_id = "v11_fun_previous_half";
    let card = crate::draft::catalog_card(card_id).unwrap();
    assert_eq!(card.unique_key(), Some("previousHalf"));
    let r = report();
    let hands = [card_id, "v6_team_dive_bomb"].map(|id| LockedHand {
        user_id: 0,
        card_id: id.into(),
        automatic: false,
        target_user_id: None,
        predicted_damage: None,
        puuid_at_deal: None,
        card_json: None,
    });
    let mut entrants = [0, 1].map(|i| Entrant {
        player: &r.players[i],
        nickname: format!("玩家{}", i + 1),
        hand: Some(&hands[i]),
        user_id: (i + 1) as i64,
        previous_damage: None,
    });
    assert_eq!(evaluate(card, &r, &entrants[0], &entrants).0, 10000);
    entrants[0].previous_damage = Some(83_001);
    let settled = settle(&r, &entrants).unwrap();
    assert_eq!(settled.version, 11);
    assert_eq!(settled.players[0].original_damage, 10000);
    assert_eq!(settled.players[0].adjusted_damage, 41_500);
    assert!(settled.players[0].team_effects.is_empty());
    assert_eq!(settled.players[1].adjusted_damage, 9000);
    entrants[0].previous_damage = Some(0);
    assert_eq!(settle(&r, &entrants).unwrap().players[0].adjusted_damage, 0);
}

#[test]
fn buffed_blind_box_uses_all_new_rates_without_extra_caps() {
    let card = crate::draft::catalog_card("v2_fun_07_buff_v9").unwrap();
    let mut r = report();
    let mut values = std::collections::BTreeSet::new();
    // All three outcomes must be reachable and deterministic for the same match.
    for id in 1..=200 {
        r.game_id = id.to_string();
        let (result, _) = score(&r, card);
        values.insert(result);
        assert_eq!(score(&r, card).0, result);
    }
    assert_eq!(values, [10800, 12160, 16000].into_iter().collect());
}

fn post_result(
    damage: [i64; 5],
    duel: Option<(usize, i64)>,
    tail: Option<usize>,
    boost: Option<usize>,
    duration: i64,
) -> crate::settlement::Settlement {
    let mut r = report();
    r.started_at = 1796400000000;
    r.game_duration = duration;
    for (p, d) in r.players.iter_mut().zip(damage) {
        p.stats.insert(crate::matches::DAMAGE.into(), d);
    }
    let hands: Vec<_> = (0..5)
        .map(|i| LockedHand {
            user_id: i as i64 + 1,
            card_id: if duel.is_some_and(|(h, _)| h == i) {
                "v5_team_duel"
            } else if tail == Some(i) {
                "v5_fun_date_tail"
            } else if boost == Some(i) {
                "v2_tactic_01"
            } else {
                "v3_fun_reverse"
            }
            .into(),
            target_user_id: duel.filter(|(h, _)| *h == i).map(|(_, t)| t),
            predicted_damage: None,
            automatic: false,
            puuid_at_deal: None,
            card_json: None,
        })
        .collect();
    let entrants: Vec<_> = r.players[..5]
        .iter()
        .enumerate()
        .map(|(i, p)| Entrant {
            player: p,
            nickname: format!("玩家{}", i + 1),
            hand: Some(&hands[i]),
            user_id: i as i64 + 1,
            previous_damage: None,
        })
        .collect();
    settle(&r, &entrants).unwrap()
}

#[test]
fn theft_moves_three_percent_of_each_teammates_original_damage() {
    let damage = [50_000, 40_003, 30_009, 20_000, 10_000];
    let result = interaction_result(damage, [
        "v12_team_theft", "v3_fun_reverse", "v3_fun_reverse", "v3_fun_reverse", "v3_fun_reverse",
    ]);
    let scores: Vec<_> = result.players.iter().map(|row| row.adjusted_damage).collect();
    assert_eq!(scores, [53_000, 38_803, 29_109, 19_400, 9_700]);
    assert_eq!(scores.iter().sum::<i64>(), damage.iter().sum::<i64>());
    assert_eq!(result.players[0].team_effects.len(), 4);
}

#[test]
fn twin_uses_both_scores_after_personal_effects_and_doubles_a_tied_minimum() {
    let mut r = report();
    for (player, damage) in r.players.iter_mut().zip([30_001, 50_000, 41_500, 60_000, 70_000]) {
        player.stats.insert(crate::matches::DAMAGE.into(), damage);
    }
    let hands = ["v12_team_twin", "v2_tactic_01"].map(|id| LockedHand {
        user_id: 1,
        card_id: id.into(),
        automatic: false,
        target_user_id: Some(2),
        predicted_damage: None,
        puuid_at_deal: None,
        card_json: None,
    });
    let entrants: Vec<_> = r.players[..5].iter().enumerate().map(|(i, player)| Entrant {
        player,
        nickname: format!("玩家{}", i + 1),
        hand: hands.get(i),
        user_id: i as i64 + 1,
        previous_damage: None,
    }).collect();
    let settled = settle(&r, &entrants).unwrap();
    assert_eq!(settled.version, 12);
    for row in &settled.players[..2] {
        assert_eq!(row.adjusted_damage, 41_500);
        assert!(row.post_game.as_ref().unwrap().double_penalty);
    }
    assert_eq!(settled.players[2].adjusted_damage, 41_500);
    assert!(settled.players[2].post_game.is_none());

    let paired_hands = [hands[0].clone(), LockedHand {
        user_id: 2,
        target_user_id: Some(1),
        predicted_damage: None,
        ..hands[0].clone()
    }];
    let paired_entrants: Vec<_> = entrants.iter().enumerate().map(|(i, entrant)| Entrant {
        player: entrant.player,
        nickname: entrant.nickname.clone(),
        hand: paired_hands.get(i),
        user_id: entrant.user_id,
        previous_damage: None,
    }).collect();
    let paired = settle(&r, &paired_entrants).unwrap();
    for row in &paired.players[..2] {
        assert_eq!(row.card.as_ref().unwrap().id, "v12_team_twin");
        assert_eq!(row.adjusted_damage, 40_000);
        assert!(row.post_game.as_ref().unwrap().double_penalty);
    }

    let missing_partner = settle(&r, &entrants[..1]).unwrap();
    assert_eq!(missing_partner.players[0].adjusted_damage, 30_001);
    assert!(!missing_partner.players[0].post_game.as_ref().unwrap().double_penalty);
}

#[test]
fn duel_penalty_is_symmetric_uses_final_damage_and_keeps_base_penalty() {
    let r = post_result(
        [50005, 40005, 30005, 20005, 10005],
        Some((0, 5)),
        None,
        None,
        900,
    );
    assert_eq!(r.version, 5);
    assert!(r.players[4].post_game.as_ref().unwrap().extra_penalty);
    assert_eq!(
        r.players[4].post_game.as_ref().unwrap().reward_access,
        Some("restored")
    );
    assert!(!r.players[0].post_game.as_ref().unwrap().extra_penalty);
    assert_eq!(
        r.players
            .iter()
            .map(|p| p.adjusted_damage)
            .collect::<Vec<_>>(),
        vec![50005, 40005, 30005, 20005, 10005]
    );
    let own = post_result(
        [9005, 40005, 30005, 20005, 10005],
        Some((0, 5)),
        None,
        None,
        900,
    );
    assert!(own.players[0].post_game.as_ref().unwrap().extra_penalty);
    assert_eq!(
        own.players[0].post_game.as_ref().unwrap().reward_access,
        Some("restored")
    );
    let nonlowest = post_result(
        [50005, 40005, 30005, 20005, 10005],
        Some((0, 4)),
        None,
        None,
        900,
    );
    assert!(
        nonlowest.players[3]
            .post_game
            .as_ref()
            .unwrap()
            .extra_penalty
    );
    assert_eq!(
        nonlowest.players[3]
            .post_game
            .as_ref()
            .unwrap()
            .reward_access,
        None
    );
    // Opponent's 6% card flips the comparison after personal damage bonuses.
    let final_score = post_result(
        [10300, 40000, 30000, 20000, 10000],
        Some((0, 5)),
        None,
        Some(4),
        900,
    );
    assert_eq!(final_score.players[4].adjusted_damage, 10600);
    assert!(
        final_score.players[0]
            .post_game
            .as_ref()
            .unwrap()
            .extra_penalty
    );
}

#[test]
fn post_game_handles_ties_absent_targets_remakes_and_duplicate_unique_cards() {
    let tied = post_result(
        [10005, 40005, 30005, 20005, 10005],
        Some((0, 5)),
        None,
        None,
        900,
    );
    assert!(
        tied.players
            .iter()
            .all(|p| p.post_game.as_ref().is_none_or(|o| !o.extra_penalty))
    );
    let absent = post_result(
        [50005, 40005, 30005, 20005, 10005],
        Some((0, 99)),
        None,
        None,
        900,
    );
    assert!(
        absent
            .players
            .iter()
            .all(|p| p.post_game.as_ref().is_none_or(|o| !o.extra_penalty))
    );
    assert!(absent.players[0].post_game.as_ref().unwrap().notes[0].contains("未同队参赛"));
    let remake = post_result(
        [50005, 40005, 30005, 20005, 10005],
        Some((0, 5)),
        Some(1),
        None,
        100,
    );
    assert!(remake.players.iter().all(|p| p.post_game.is_none()));
    let duplicate =
        interaction_result([50005, 40005, 30005, 20005, 10005], ["v5_fun_date_tail"; 5]);
    assert!(
        duplicate
            .players
            .iter()
            .all(|p| p.post_game.as_ref().unwrap().reward_access.is_none())
    );
}

#[test]
fn date_tail_blocks_multiple_including_holder_and_protects_all_tied_lowest() {
    let r = post_result([20005, 19005, 18006, 9005, 9005], None, Some(0), None, 900);
    for i in [0, 1] {
        assert_eq!(
            r.players[i].post_game.as_ref().unwrap().reward_access,
            Some("blocked")
        );
    }
    for i in [3, 4] {
        assert_eq!(r.players[i].post_game.as_ref().unwrap().reward_access, None);
    }
    assert!(r.players[2].post_game.is_none());
    assert!(r.players[0].post_game.as_ref().unwrap().notes[0].contains("2026-12-05"));
    let combined = post_result(
        [50005, 40005, 30005, 20005, 10005],
        Some((0, 5)),
        Some(1),
        None,
        900,
    );
    assert_eq!(
        combined.players[4]
            .post_game
            .as_ref()
            .unwrap()
            .reward_access,
        Some("restored")
    );
    assert!(
        combined.players[4]
            .post_game
            .as_ref()
            .unwrap()
            .extra_penalty
    );
    // Raw damage ends in 5, but final 6%-boosted damage ends in 0 and is exempt.
    let final_tail = post_result(
        [50000, 40000, 30000, 10085, 9000],
        None,
        Some(0),
        Some(3),
        900,
    );
    assert_eq!(final_tail.players[3].adjusted_damage, 10690);
    assert!(final_tail.players[3].post_game.is_none());
}

#[test]
fn date_tail_uses_the_start_date_in_shanghai_including_leap_days() {
    use crate::post_game::start_date;
    assert_eq!(start_date(1796399999000), (2026, 12, 4));
    assert_eq!(start_date(1796400000000), (2026, 12, 5));
    assert_eq!(start_date(1709136000000), (2024, 2, 29));
    assert_eq!(start_date(1796486400000), (2026, 12, 6));
    assert_eq!(start_date(0), (1970, 1, 1));
}

#[test]
fn commander_banner_uses_independent_evidence_and_never_rewards_tied_or_zero_kills() {
    let card = CARDS
        .iter()
        .find(|c| c.id == "v4_tactic_commander_banner")
        .unwrap();
    let mut r = report();
    assert_eq!(score(&r, card).0, 10000);
    assert!(score(&r, card).1.contains("数据不足"));
    r.players[0].stats.insert("nexusKills".into(), 1);
    assert_eq!(score(&r, card).0, 10600); // Banner alone, timeline absent.
    for p in &mut r.players[..5] {
        p.stats.insert("hexTimelineVerified".into(), 1);
        p.stats.insert("hexDamageLeaderKills".into(), 0);
    }
    assert_eq!(score(&r, card).0, 10600); // All zero must not count as most.
    r.players[0].stats.insert("hexDamageLeaderKills".into(), 2);
    assert_eq!(score(&r, card).0, 11500);
    let updated = crate::draft::catalog_card("v4_tactic_commander_banner_r2").unwrap();
    assert_eq!(score(&r, updated).0, 13000);
    r.players[1].stats.insert("hexDamageLeaderKills".into(), 2);
    assert_eq!(score(&r, card).0, 10600); // Ties fail unique most.
    assert_eq!(score(&r, updated).0, 11000);
    r.players[1].stats.insert("hexDamageLeaderKills".into(), 1);
    r.players[0].stats.insert("nexusKills".into(), 0);
    assert_eq!(score(&r, card).0, 10600); // Commander alone.
    assert_eq!(score(&r, updated).0, 11000);
    r.players[0].stats.remove("nexusKills");
    assert_eq!(score(&r, card).0, 10600);
    r.players[2].stats.remove("hexTimelineVerified");
    assert_eq!(score(&r, card).0, 10000);
    r.players[0].stats.insert("nexusKills".into(), 1);
    r.winning_team_id = Some(200);
    assert_eq!(score(&r, card).0, 10000); // Never a losing-team nexus credit.
    assert_eq!(score(&r, updated).0, 10000);
}

#[test]
fn lucky_tail_uses_raw_damage_and_keeps_the_saved_version() {
    use crate::{draft::catalog_card, matches::DAMAGE};
    let mut game = report();
    let old = catalog_card("v2_fun_03").unwrap();
    let updated = catalog_card("v2_fun_03_r2").unwrap();
    for digit in 0..10 {
        let damage = 1000 + digit;
        game.players[0].stats.insert(DAMAGE.into(), damage);
        let (old_bonus, new_bonus) = if [0, 6, 8].contains(&digit) {
            (120, 240 + digit * 24 / 100)
        } else {
            (40, 100)
        };
        assert_eq!(score(&game, old).0, damage + old_bonus);
        assert_eq!(score(&game, updated).0, damage + new_bonus);
    }
}

#[test]
fn balance_revisions_keep_old_effects_and_tighten_easy_conditions() {
    use crate::draft::{BALANCE_REVISIONS, catalog_card};
    let mut r = report();
    let old = catalog_card("v2_tactic_02").unwrap();
    let revised = catalog_card("v2_tactic_02_r2").unwrap();
    assert_eq!(score(&r, old).0, 11000); // Historical 12-assist rule unchanged.
    assert_eq!(score(&r, revised).0, 10000);
    r.players[0].stats.insert("assists".into(), 30);
    assert_eq!(score(&r, revised).0, 10800);
    r.game_duration = 1200; // Same count in longer match no longer qualifies.
    assert_eq!(score(&r, revised).0, 10000);
    for rev in BALANCE_REVISIONS.iter() {
        assert!(rev.card.rule.as_ref().unwrap().valid());
        if let Rule::Conversion {
            absolute_cap: new_cap,
            cap: new_ratio,
            ..
        } = rev.card.rule.as_ref().unwrap()
        {
            let Rule::Conversion {
                absolute_cap: old_cap,
                cap: old_ratio,
                ..
            } = catalog_card(&rev.family).unwrap().rule.as_ref().unwrap()
            else {
                panic!()
            };
            if rev.replaces.is_some() {
                assert_eq!(*new_cap, 0);
            } else {
                assert_eq!(*new_cap, (*old_cap + 2500).min(8000));
            }
            if *new_ratio != 0.0 {
                assert_eq!(old_ratio, new_ratio);
            }
        }
    }
    r.players[0]
        .stats
        .insert(crate::matches::DAMAGE.into(), 5000);
    r.players[0].stats.insert("totalHeal".into(), 100000);
    assert_eq!(score(&r, catalog_card("v2_convert_02_r2").unwrap()).0, 6000); // Short low-damage cap stays 20%.
}


#[test]
fn little_k_awards_top_kills_then_verified_time_without_changing_damage() {
    use crate::{city::City, matches::DAMAGE, settlement::settle_for_city};
    let mut game = report();
    for (player, (damage, kills, at)) in game.players.iter_mut().zip([
        (10_000, 17, 420_777), (60_000, 17, 441_064), (88_000, 16, 203_000),
    ]) {
        player.stats.extend([(DAMAGE.into(), damage), ("kills".into(), kills),
            ("hexLastKillAtMs".into(), at), ("hexTimelineVerified".into(), 1)]);
    }
    let settle_little_k = |game: &MatchReport| {
        let entrants: Vec<_> = game.players[..3].iter().map(|player| Entrant {
            player, nickname: player.game_name.clone(), hand: None,
            user_id: player.participant_id, previous_damage: None,
        }).collect();
        settle_for_city(game, &entrants, Some(City::LittleK)).unwrap()
    };
    let result = settle_little_k(&game);
    assert!(result.players[0].rank_key() > result.players[2].rank_key());
    assert!(result.players[2].rank_key() > result.players[1].rank_key());
    assert_eq!(result.players[0].adjusted_damage, 10_000);
    let saved = serde_json::to_value(result).unwrap();
    assert_eq!(saved["city"], "littleK");
    assert_eq!(saved["players"][0]["cityAward"]["reachedAtMs"], 420_777);
    game.players[1].stats.remove("hexLastKillAtMs");
    let fallback = settle_little_k(&game);
    assert!(fallback.players[1].city_award.is_some());
    game.players[0].stats.insert("kills".into(), 18);
    assert!(settle_little_k(&game).players[0].city_award.is_some());
}

#[tokio::test]
async fn city_draw_uses_configured_percentages_and_never_selects_two() {
    use crate::adventure::Event;
    use crate::city::{City, draw};
    let dir = tempfile::tempdir().unwrap();
    let store = crate::store::Store::open(&dir.path().join("cities.sqlite")).await.unwrap();
    let linked = crate::city::settings(&store.0, Event::Rebellion.id()).await.unwrap();
    assert!(linked.enabled);
    assert_eq!(linked.probability, None);
    // Even a stale probability from an older version must not enter the draw.
    sqlx::query("UPDATE city_settings SET probability=100 WHERE id='rebellion'")
        .execute(&store.0).await.unwrap();
    let mut results = Vec::new();
    for roll in 0..100 {
        results.push(draw(&store.0, 0, roll, Some(5), 5).await.unwrap());
        assert!(!matches!(draw(&store.0, 0, roll, None, 3).await.unwrap(), Some(City::Isolated(..))));
    }
    let count = |city| results.iter().filter(|&&drawn| drawn == city).count();
    for city in [
        City::LittleK, City::Heartsteel, City::ChaosUncapped, City::TotalMadness, City::BrassBlast,
        City::QuickRefineStreak, City::Adventure(Event::OnePiece), City::Adventure(Event::Banquet),
        City::Adventure(Event::Treasury), City::Adventure(Event::Tournament), City::Adventure(Event::Emperor),
        City::Adventure(Event::DeathBook), City::Adventure(Event::Shuffle),
    ] {
        assert_eq!(count(Some(city)), 5, "{city:?}");
    }
    assert_eq!(count(Some(City::Isolated(5, 5))), 2);
    assert_eq!(count(Some(City::Adventure(Event::Rebellion))), 0);
    assert_eq!(count(None), 33);
    let quick_refine = crate::city::settings(&store.0, crate::city::QUICK_REFINE_ID).await.unwrap();
    assert!(quick_refine.enabled);
    assert_eq!(quick_refine.probability, Some(5));
    sqlx::query("UPDATE city_settings SET enabled=0 WHERE id='quickRefine'")
        .execute(&store.0).await.unwrap();
    for roll in 0..100 {
        assert_ne!(draw(&store.0, 0, roll, Some(5), 5).await.unwrap(), Some(City::QuickRefineStreak));
    }
    sqlx::query("UPDATE city_settings SET enabled=0 WHERE id='brassBlast'")
        .execute(&store.0).await.unwrap();
    let chaos = crate::city::settings(&store.0, crate::city::CHAOS_ID).await.unwrap();
    assert!(!chaos.damage_cap_enabled);
    sqlx::query("UPDATE city_settings SET enabled=0 WHERE id='banquet'").execute(&store.0).await.unwrap();
    sqlx::query("UPDATE city_settings SET damage_cap_enabled=1 WHERE id='chaos'")
        .execute(&store.0).await.unwrap();
    assert_eq!(draw(&store.0, 0, 0, Some(5), 5).await.unwrap(), Some(City::Chaos));
}

#[test]
fn equipment_and_chaos_cities_use_verified_scoreboard_stats_after_hexes() {
    use crate::{city::City, settlement::settle_for_city};
    let mut game = report();
    for (player, item) in game.players.iter_mut().zip([3084, 223084, 3157]) {
        for slot in 0..6 {
            player.stats.insert(format!("item{slot}"), if slot == 4 { item } else { 0 });
        }
    }
    let results = |game: &MatchReport, city| {
        let entrants: Vec<_> = game.players[..4].iter().map(|player| Entrant {
            player, nickname: player.game_name.clone(), user_id: player.participant_id,
            hand: None, previous_damage: None,
        }).collect();
        serde_json::to_value(settle_for_city(game, &entrants, Some(city)).unwrap()).unwrap()
    };
    let steel = results(&game, City::Heartsteel);
    for index in 0..4 {
        assert_eq!(steel["players"][index]["adjustedDamage"], if index < 2 { 11_000 } else { 10_000 });
    }
    assert_eq!(steel["players"][2]["cityAdjustment"]["equipped"], false);
    assert!(steel["players"][3]["cityAdjustment"]["equipped"].is_null());

    let brass_card = CARDS.iter().find(|card| card.name == "黄铜爆音").unwrap();
    assert!(!City::Heartsteel.allows_card(brass_card));
    assert!(!City::BrassBlast.allows_card(brass_card));
    let brass = results(&game, City::BrassBlast);
    assert_eq!(brass["players"][0]["adjustedDamage"], 10_000);
    game.players[0].stats.insert("playerAugment1".into(), 3071);
    let brass = results(&game, City::BrassBlast);
    assert_eq!(brass["players"][0]["adjustedDamage"], 11_000);
    assert_eq!(brass["players"][1]["adjustedDamage"], 10_000);
    assert_eq!(brass["players"][0]["cityAdjustment"]["selected"], true);
    assert_eq!(brass["players"][1]["cityAdjustment"]["selected"], false);

    let chaos = results(&game, City::Chaos);
    assert_eq!(chaos, results(&game, City::Chaos));
    assert_ne!(chaos["players"][0]["cityAdjustment"], chaos["players"][1]["cityAdjustment"]);
    for player in chaos["players"].as_array().unwrap() {
        let detail = &player["cityAdjustment"];
        assert_eq!(detail["kills"], 30); // Includes the ally outside the room.
        assert_eq!(detail["deaths"], 30);
        let percent = detail["percent"].as_i64().unwrap();
        assert_eq!(player["adjustedDamage"], 10_000 + 100 * percent);
    }
    for player in &mut game.players[..5] {
        player.stats.insert("kills".into(), 30);
        player.stats.insert("deaths".into(), 0);
    }
    assert_eq!(results(&game, City::Chaos)["players"][0]["adjustedDamage"], 15_000);
    assert!(results(&game, City::ChaosUncapped)["players"][0]["adjustedDamage"].as_i64().unwrap() > 15_000);
    for player in &mut game.players[..5] {
        player.stats.insert("kills".into(), 0);
        player.stats.insert("deaths".into(), 101);
    }
    assert_eq!(results(&game, City::ChaosUncapped)["players"][0]["adjustedDamage"], 0);
    game.players[4].stats.remove("kills");
    assert!(results(&game, City::Chaos)["players"][0].get("cityAdjustment").is_none());

    for (city, names) in [
        (City::Heartsteel, &["开摆", "为朕而死，岂不应当？"][..]),
        (City::ChaosUncapped, &["双生花", "刮刮乐", "榜首威压", "老师，我送的是电视机"][..]),
    ] {
        for name in names {
            let card = CARDS.iter().find(|card| card.name == *name).unwrap_or_else(|| panic!("missing {name}"));
            assert!(!city.allows_card(card), "{name}");
        }
    }
}

#[test]
fn dorm_city_four_vs_one_uses_post_hex_damage() {
    use crate::{city::City, matches::DAMAGE, settlement::settle_for_city};
    let mut game = report();
    for (player, damage) in game.players.iter_mut().zip([40_000, 30_000, 20_000, 10_000, 20_000]) {
        player.stats.insert(DAMAGE.into(), damage);
    }
    let hands: Vec<_> = (1..=5).map(|user_id| LockedHand {
        user_id, card_id: "v9_fun_underdog".into(), automatic: false,
        target_user_id: None, predicted_damage: None, puuid_at_deal: None, card_json: None,
    }).collect();
    let roster: Vec<_> = game.players[..5].iter().zip(&hands).map(|(player, hand)| Entrant {
        player, nickname: player.game_name.clone(), hand: Some(hand), user_id: hand.user_id, previous_damage: None,
    }).collect();
    let baseline = settle(&game, &roster).unwrap();
    let expected_team_average = (2 + baseline.players[..4].iter().map(|row| row.adjusted_damage).sum::<i64>()) / 4;
    let current = settle_for_city(&game, &roster, Some(City::Isolated(5, 5))).unwrap();
    assert!(current.players[..4].iter().all(|row| row.adjusted_damage == expected_team_average));
    assert_eq!(current.players[4].adjusted_damage, (baseline.players[4].adjusted_damage * 125 + 50) / 100);
    let current_four = settle_for_city(&game, &roster[..4], Some(City::Isolated(4, 4))).unwrap();
    assert!(current_four.players[..3].iter().all(|row| row.adjusted_damage == 38_000));
    assert_eq!(current_four.players[3].adjusted_damage, 20_700);
    let result = settle_for_city(&game, &roster, Some(City::DormVsSoloReduced(5, 5))).unwrap();
    assert!(baseline.players.iter().any(|row| row.original_damage != row.adjusted_damage));
    let expected_solo = (baseline.players[4].adjusted_damage * 130 + 50) / 100;
    assert!(result.players[..4].iter().all(|row| row.adjusted_damage == expected_team_average));
    assert_eq!(result.players[4].adjusted_damage, expected_solo);
    let saved = serde_json::to_value(result).unwrap();
    assert_eq!(saved["cityComparison"], json!({"soloParticipantId":5,"dormDamage":expected_team_average,"soloDamage":expected_solo,"soloBonusPercent":30}));
    let four = settle_for_city(&game, &roster[..4], Some(City::DormVsSoloReduced(4, 4))).unwrap();
    assert!(four.players[..3].iter().all(|row| row.adjusted_damage == 38_000));
    assert_eq!(four.players[3].adjusted_damage, 21_600);
    assert_eq!(serde_json::to_value(four).unwrap()["cityComparison"]["soloBonusPercent"], 20);
    let old_city: City = serde_json::from_value(json!({"dormVsSolo":[4,4]})).unwrap();
    let old = settle_for_city(&game, &roster[..4], Some(old_city)).unwrap();
    assert_eq!(old.players[3].adjusted_damage, 22_500);
    let partial = settle_for_city(&game, &roster[..4], Some(City::DormVsSolo(4, 5))).unwrap();
    assert!(partial.city_comparison.is_none());
    assert!(partial.players.iter().all(|row| row.pre_city_damage.is_none()));
}

#[test]
fn rebel_hunt_uses_the_same_target_damage_for_each_challenger() {
    let mut game = report();
    for (player, damage) in game.players.iter_mut().zip([30_000, 20_000, 16_000, 20_000]) {
        player.stats.insert(crate::matches::DAMAGE.into(), damage);
    }
    let hands: Vec<_> = (1..=3).map(|user_id| LockedHand {
        user_id, card_id: crate::draft::REBEL_HUNT_ID.into(), automatic: false,
        target_user_id: Some(4), predicted_damage: None, puuid_at_deal: None, card_json: None,
    }).collect();
    let entrants: Vec<_> = game.players[..4].iter().enumerate().map(|(i, player)| Entrant {
        player, nickname: player.game_name.clone(), hand: hands.get(i), user_id: player.participant_id,
        previous_damage: None,
    }).collect();
    let rows = settle(&game, &entrants).unwrap().players;
    assert!(rows[0].excluded_from_ranking);
    assert_eq!(rows[0].post_game.as_ref().unwrap().reward_access, Some("restored"));
    assert!(!rows[1].excluded_from_ranking);
    assert_eq!(rows[1].adjusted_damage, 18_000);
    assert_eq!(rows[2].adjusted_damage, 14_400);
    assert_eq!(rows[3].adjusted_damage, 20_000);
    let absent = settle(&game, &entrants[..3]).unwrap().players;
    assert_eq!(absent[0].adjusted_damage, 30_000);
    assert!(!absent[0].excluded_from_ranking);
}

#[test]
fn high_death_share_halves_only_the_taken_damage_conversion() {
    use crate::draft::catalog_card;
    let cards = [
        ("v2_convert_04_balance_20261213", 16_000, 13_000),
        ("v2_convert_05_balance_20261213", 14_800, 12_400),
        ("v2_convert_06_balance_20261213", 13_600, 11_800),
        ("v2_convert_07_balance_20261213", 12_400, 11_200),
        ("v15_scars_r2", 30_000, 15_000),
    ];
    // Include a non-room ally with deaths and an opposing entrant. Neither counts.
    for (own_deaths, ally_deaths, is_halved) in [
        (9, Some(11), true), (9, Some(12), false), (0, Some(0), false), (9, None, false),
    ] {
        let mut game = report();
        game.players[0].stats.insert("deaths".into(), own_deaths);
        game.players[1].stats.remove("deaths");
        if let Some(deaths) = ally_deaths {
            game.players[1].stats.insert("deaths".into(), deaths);
        }
        let entrants = [0, 1, 5].map(|i| Entrant {
            player: &game.players[i], nickname: format!("玩家{i}"), hand: None,
            user_id: i as i64 + 1, previous_damage: None,
        });
        for (id, normal, reduced) in cards {
            let mut card = catalog_card(id).unwrap().clone();
            assert_eq!(evaluate(&card, &game, &entrants[0], &entrants).0, normal);
            card.halve_on_high_death_share = true;
            let (damage, note) = evaluate(&card, &game, &entrants[0], &entrants);
            assert_eq!(damage, if is_halved { reduced } else { normal }, "{id}: {note}");
            if is_halved {
                assert!(note.contains("9 / 同队房间总死亡 20（45.00%）"), "{note}");
            }
        }
        if is_halved {
            let mut capped = catalog_card("v2_convert_04").unwrap().clone();
            let normal = evaluate(&capped, &game, &entrants[0], &entrants).0;
            capped.halve_on_high_death_share = true;
            assert_eq!(evaluate(&capped, &game, &entrants[0], &entrants).0, 10_000 + (normal - 10_000) / 2);
        }
        if own_deaths > 0 {
            let mut card = catalog_card("v15_scars_r2").unwrap().clone();
            card.halve_on_high_death_share = true;
            assert_eq!(evaluate(&card, &game, &entrants[0], &entrants[..1]).0, 15_000);
        }
    }
}

#[test]
fn blind_box_only_halves_the_mitigation_branch() {
    let mut game = report();
    let mut card = crate::draft::catalog_card("v2_fun_07_buff_v9").unwrap().clone();
    let mut seen = std::collections::HashSet::new();
    for game_id in 1..=50 {
        game.game_id = game_id.to_string();
        let own = Entrant {
            player: &game.players[0], nickname: "玩家".into(), hand: None,
            user_id: 1, previous_damage: None,
        };
        let room = std::slice::from_ref(&own);
        card.halve_on_high_death_share = false;
        let (old, _) = evaluate(&card, &game, &own, room);
        card.halve_on_high_death_share = true;
        assert_eq!(evaluate(&card, &game, &own, room).0, if old == 16_000 { 13_000 } else { old });
        seen.insert(old);
    }
    assert_eq!(seen, [12_160, 16_000, 10_800].into_iter().collect());
}

#[test]
fn damage_prediction_checks_endpoints_and_only_penalizes_same_team_after_approval() {
    use crate::{match_review::ReviewStatus, settlement::settle_with_reviews};
    use std::collections::BTreeMap;

    let game = report();
    for (forecast, expected) in [
        (5_000, ReviewStatus::Pending),
        (15_000, ReviewStatus::Pending),
        (4_999, ReviewStatus::Ineligible),
        (15_001, ReviewStatus::Ineligible),
    ] {
        let hand = LockedHand {
            user_id: 1, card_id: "damage_prediction".into(), automatic: false,
            target_user_id: None, predicted_damage: Some(forecast), puuid_at_deal: None, card_json: None,
        };
        let entrants = [0, 1, 5].map(|i| Entrant {
            player: &game.players[i], nickname: format!("队友{i}"),
            hand: (i == 0).then_some(&hand), user_id: i as i64 + 1, previous_damage: None,
        });
        let pending = settle(&game, &entrants).unwrap();
        assert_eq!(pending.players[0].manual_review, Some(expected));
        assert!(pending.players.iter().all(|row| row.adjusted_damage == 10_000));
        let rejected = settle_with_reviews(&game, &entrants, &BTreeMap::from([(1, false)]), None).unwrap();
        assert!(rejected.players.iter().all(|row| row.adjusted_damage == 10_000));
        let approved = settle_with_reviews(&game, &entrants, &BTreeMap::from([(1, true)]), None).unwrap();
        let damage = approved.players.iter().map(|row| row.adjusted_damage).collect::<Vec<_>>();
        if expected == ReviewStatus::Pending {
            assert_eq!(damage, [11_800, 8_200, 10_000]);
            assert!(approved.players[1].team_effects.iter().any(|note| note.contains("1800")));
        } else {
            assert_eq!(damage, [10_000, 10_000, 10_000]);
        }
    }
}

#[test]
fn healing_bonus_adds_total_heal_only_for_soft_support_and_keeps_missing_zero_and_extreme_values_safe() {
    let mut card = crate::draft::catalog_card("enchanter_heal_damage").unwrap().clone();
    card.rule = Some(Rule::Milestone { variant: "enchanterHealBonus".into() });
    assert!(crate::hex_rules::normalize_card(&mut card));
    assert!(card.effect.contains("加到原始伤害"));
    let mut game = report();
    let score = |game: &MatchReport| {
        let own = Entrant { player: &game.players[0], nickname: "软辅".into(), hand: None, user_id: 1, previous_damage: None };
        evaluate(&card, game, &own, std::slice::from_ref(&own)).0
    };
    for champion in [117,432,902,427] {
        game.players[0].champion_id = champion;
        assert_eq!(score(&game), 18_000);
    }
    game.players[0].stats.insert("totalHeal".into(), 0);
    assert_eq!(score(&game), 10_000);
    game.players[0].stats.remove("totalHeal");
    assert_eq!(score(&game), 10_000);
    game.players[0].stats.insert("totalHeal".into(), i64::MAX);
    assert_eq!(score(&game), i64::MAX);
    game.players[0].champion_id = 22;
    assert_eq!(score(&game), 10_000);
}
