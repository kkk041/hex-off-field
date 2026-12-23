use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use crate::{
    draft::Card,
    hex_rules::Rule,
    matches::{MatchReport, MemberSnapshot},
    settlement::{Entrant, ResultRow},
    store::now,
};

const LOAN_AMOUNT: i64 = 20_000;

#[derive(Clone, Default, Deserialize, Serialize)]
pub(crate) struct RoundExtras {
    #[serde(default)]
    pub adventure: crate::adventure::State,
    pub history: BTreeMap<i64, usize>,
    pub loans: BTreeMap<i64, LoanAction>,
    pub claim: Option<Claim>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub farewell: BTreeMap<i64, crate::city::FarewellHistory>,
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
pub(crate) enum LoanAction {
    Borrow,
    Repay,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Claim {
    pub holder: i64,
    pub deadline: i64,
    pub closed: bool,
    pub votes: BTreeMap<i64, Option<bool>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClaimView {
    pub pending: bool,
    pub deadline: i64,
    pub rate: Option<i64>,
    pub voters: Vec<Voter>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Voter {
    pub user_id: i64,
    pub nickname: String,
    pub approved: Option<bool>,
}

pub(crate) fn variant(card: Option<&Card>) -> Option<&str> {
    match card?.rule.as_ref()? {
        Rule::Milestone { variant } | Rule::PostGame { variant } => Some(variant.as_str()),
        _ => None,
    }
}

impl Claim {
    pub fn new(holder: &Entrant<'_>, entrants: &[Entrant<'_>]) -> Self {
        Self {
            holder: holder.user_id,
            deadline: now() + 60_000,
            closed: false,
            votes: entrants
                .iter()
                .filter(|entrant| {
                    entrant.user_id != holder.user_id
                        && entrant.player.team_id == holder.player.team_id
                })
                .map(|entrant| (entrant.user_id, None))
                .collect(),
        }
    }
}

fn pct(raw: i64, rate: i64) -> i64 {
    (i128::from(raw) * i128::from(rate) / 100) as i64
}

pub(crate) fn apply(
    extras: &RoundExtras,
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
) {
    if report.game_duration < 300 {
        return;
    }
    for (entrant, row) in entrants.iter().zip(rows) {
        let raw = row.original_damage;
        let history = extras
            .history
            .get(&entrant.user_id)
            .copied()
            .unwrap_or_default();
        let effect = match variant(row.card.as_ref()) {
            Some("claimCredit") => {
                let Some(claim) = extras
                    .claim
                    .as_ref()
                    .filter(|claim| claim.holder == entrant.user_id)
                else {
                    continue;
                };
                let pending = !claim.closed && claim.votes.values().any(Option::is_none);
                let yes = claim
                    .votes
                    .values()
                    .filter(|vote| **vote == Some(true))
                    .count();
                let no = claim
                    .votes
                    .values()
                    .filter(|vote| **vote == Some(false))
                    .count();
                let rate = if yes > no {
                    20
                } else if yes == no {
                    10
                } else {
                    -1
                };
                row.claim_vote = Some(ClaimView {
                    pending,
                    deadline: claim.deadline,
                    rate: (!pending).then_some(rate),
                    voters: claim
                        .votes
                        .iter()
                        .filter_map(|(&user_id, &approved)| {
                            let nickname = entrants
                                .iter()
                                .find(|e| e.user_id == user_id)?
                                .nickname
                                .clone();
                            Some(Voter {
                                user_id,
                                nickname,
                                approved,
                            })
                        })
                        .collect(),
                });
                if pending {
                    Some((0, "邀功小子等待队友投票。".into()))
                } else {
                    Some((
                        pct(raw, rate),
                        format!("同意 {yes} 票，反对 {no} 票，按原伤 {rate:+}% 结算。"),
                    ))
                }
            }
            Some("damageLoan") => {
                if extras.loans.get(&entrant.user_id) == Some(&LoanAction::Borrow) {
                    row.loan_borrowed = true;
                    Some((
                        LOAN_AMOUNT,
                        "本局借入 20,000 伤害。下一场有效房间对局扣 20,000 加那场原伤的 10%。"
                            .into(),
                    ))
                } else {
                    Some((0, "本局无法新借伤害。".into()))
                }
            }
            Some("lossStreak") => Some(if history >= 3 {
                (
                    pct(raw, 35),
                    "此前连续至少 3 场独占伤害最低，本局加 35%。".into(),
                )
            } else {
                (
                    0,
                    format!("此前连续独占伤害最低 {history} 场，未达到 3 场。"),
                )
            }),
            Some("winStreak") => Some(if history >= 5 {
                (
                    pct(raw, 50),
                    "此前连续至少 5 场独占伤害最高，本局加 50%。".into(),
                )
            } else {
                (
                    0,
                    format!("此前连续独占伤害最高 {history} 场，未达到 5 场。"),
                )
            }),
            Some("killFocus") => Some(kill_focus(report, entrant, raw)),
            _ => None,
        };
        if let Some((change, reason)) = effect {
            row.adjusted_damage = row.adjusted_damage.saturating_add(change).max(0);
            row.reason = Some(reason);
        }
    }
}

pub(crate) fn repay(extras: &RoundExtras, entrants: &[Entrant<'_>], rows: &mut [ResultRow]) {
    for (entrant, row) in entrants.iter().zip(rows) {
        if extras.loans.get(&entrant.user_id) != Some(&LoanAction::Repay) {
            continue;
        }
        let interest = pct(row.original_damage, 10);
        let repayment = LOAN_AMOUNT.saturating_add(interest);
        let deducted = repayment.min(row.adjusted_damage);
        row.adjusted_damage -= deducted;
        crate::post_game::note(
            row,
            format!("高利贷归还 20,000 ＋本局原伤的10%（{interest}），实扣 {deducted}。"),
        );
    }
}

fn kill_focus(report: &MatchReport, entrant: &Entrant<'_>, raw: i64) -> (i64, String) {
    let stats = &entrant.player.stats;
    let Some(&kills) = stats.get("kills").filter(|&&kills| kills > 0) else {
        return (0, "本局没有亲手击杀，未生效。".into());
    };
    let counts: Vec<_> = report
        .players
        .iter()
        .filter(|player| player.team_id != entrant.player.team_id)
        .map(|player| {
            (
                player,
                stats
                    .get(&format!("hexKillsAgainst{}", player.participant_id))
                    .copied()
                    .unwrap_or(0),
            )
        })
        .collect();
    if stats.get("hexKillBreakdownVerified") != Some(&1)
        || counts
            .iter()
            .map(|(_, count)| i128::from(*count))
            .sum::<i128>()
            != i128::from(kills)
    {
        return (0, "未读到完整击杀时间线，未生效。".into());
    }
    let Some((target, count)) = counts
        .into_iter()
        .max_by_key(|(player, count)| (*count, -player.participant_id))
    else {
        return (0, "没有可核对的敌方目标。".into());
    };
    if i128::from(count) * 2 >= i128::from(kills) {
        (
            pct(raw, 18),
            format!(
                "亲手击杀 {} {count} 次，占自身 {kills} 次击杀的至少一半，伤害加 18%。",
                target.game_name
            ),
        )
    } else {
        (
            0,
            format!("对同一敌人最多击杀 {count} 次，未达到自身 {kills} 次击杀的一半。"),
        )
    }
}

pub(crate) async fn load_streak(
    tx: &mut SqliteConnection,
    uid: i64,
    started_at: i64,
    top: bool,
    room_key: &str,
) -> Result<usize, sqlx::Error> {
    let prior: Vec<(Option<String>, String)> = sqlx::query_as(
        "SELECT rm.hex_result, COALESCE((SELECT CAST(p.participant_id AS TEXT) FROM match_player p
          WHERE p.platform_id=m.platform_id AND p.game_id=m.game_id AND p.puuid=json_extract(member.value,'$.puuid')), '')
         FROM room_match rm JOIN match m USING(platform_id,game_id)
         LEFT JOIN json_each(rm.member_snapshot) member ON json_extract(member.value,'$.userId')=?1
         WHERE rm.platform_id<>'SIMULATION' AND m.duration_seconds>=300 AND m.started_at<?2
           AND rm.room_key=?3
         GROUP BY rm.platform_id,rm.game_id ORDER BY m.started_at DESC, rm.platform_id, rm.game_id DESC LIMIT ?4",
    ).bind(uid).bind(started_at).bind(room_key).bind(if top {5} else {3}).fetch_all(tx).await?;
    Ok(prior
        .iter()
        .take_while(|(body, participant)| {
            let Some(id) = participant.parse::<i64>().ok() else {
                return false;
            };
            let Some(body) = body
                .as_deref()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            else {
                return false;
            };
            let Some(rows) = body["players"].as_array() else {
                return false;
            };
            if rows
                .iter()
                .any(|row| row["manualReview"] == "pending" || row["claimVote"]["pending"] == true)
            {
                return false;
            }
            let scores: Vec<_> = rows
                .iter()
                .filter(|row| row["excludedFromRanking"] != true)
                .filter_map(|row| {
                    Some((
                        row["participantId"].as_i64()?,
                        row["adjustedDamage"].as_i64()?,
                    ))
                })
                .collect();
            let Some((_, own)) = scores.iter().find(|(player, _)| *player == id) else {
                return false;
            };
            scores.len() >= 2
                && scores.iter().all(|(player, score)| {
                    *player == id || if top { own > score } else { own < score }
                })
        })
        .count())
}

pub(crate) async fn loan_action(
    tx: &mut SqliteConnection,
    uid: i64,
    report: &MatchReport,
    wants_loan: bool,
) -> Result<Option<LoanAction>, sqlx::Error> {
    let existing: Option<(i64, bool, bool)> = sqlx::query_as(
        "SELECT source_started_at, repayment_game IS NULL,
                COALESCE(repayment_platform=? AND repayment_game=?,0) FROM damage_loans
         WHERE user_id=? AND (repayment_game IS NULL OR (repayment_platform=? AND repayment_game=?)
             OR (source_platform=? AND source_game=?)) ORDER BY source_started_at DESC LIMIT 1",
    )
    .bind(&report.platform_id)
    .bind(&report.game_id)
    .bind(uid)
    .bind(&report.platform_id)
    .bind(&report.game_id)
    .bind(&report.platform_id)
    .bind(&report.game_id)
    .fetch_optional(tx)
    .await?;
    Ok(match existing {
        Some((_, _, true)) => Some(LoanAction::Repay),
        Some((started, true, false)) if started < report.started_at => Some(LoanAction::Repay),
        Some(_) => None,
        None if wants_loan => Some(LoanAction::Borrow),
        None => None,
    })
}

pub(crate) async fn record_loans(
    tx: &mut SqliteConnection,
    report: &MatchReport,
    members: &[MemberSnapshot],
    extras: &RoundExtras,
    rows: &[ResultRow],
) -> Result<(), sqlx::Error> {
    for member in members {
        let Some(action) = extras.loans.get(&member.user_id) else {
            continue;
        };
        match action {
            LoanAction::Repay => {
                sqlx::query("UPDATE damage_loans SET repayment_platform=?, repayment_game=? WHERE user_id=? AND repayment_game IS NULL AND source_started_at<?")
                    .bind(&report.platform_id).bind(&report.game_id).bind(member.user_id).bind(report.started_at).execute(&mut *tx).await?;
            }
            LoanAction::Borrow => {
                let slot = report
                    .players
                    .iter()
                    .find(|player| player.puuid == member.puuid)
                    .map(|player| player.participant_id);
                if !rows
                    .iter()
                    .any(|row| Some(row.participant_id) == slot && row.loan_borrowed)
                {
                    continue;
                }
                sqlx::query("INSERT INTO damage_loans(user_id,source_platform,source_game,source_started_at) VALUES(?,?,?,?)")
                    .bind(member.user_id).bind(&report.platform_id).bind(&report.game_id).bind(report.started_at).execute(&mut *tx).await?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        draft::LockedHand,
        matches::{attach_room_game, save_scoreboard},
        settlement::settle_with_extras,
        store::{Store, StoreError},
    };
    use serde_json::{Value, json};

    #[test]
    fn quick_refine_uses_verified_followups_and_disjoint_death_triples_after_cards() {
        use crate::city::City;
        let mut report = game(1);
        let card = hand("kill_focus");
        let result = |report: &MatchReport| {
            let settled = settle_with_extras(report, &players(report, Some(&card)), &Default::default(),
                Some(City::QuickRefineStreak), &Default::default()).unwrap();
            serde_json::to_value(settled).unwrap()["players"][0].clone()
        };
        let missing = result(&report);
        assert_eq!(missing["adjustedDamage"], 47_200);
        assert_eq!(missing["cityAdjustment"]["kind"], "quickRefineMissingTimeline");
        for (deaths, triples, percent) in [(0, 0, 4), (3, 1, -1), (5, 1, -1), (6, 2, -6), (66, 22, -106)] {
            report.players[0].stats.extend([("hexFollowupKills10s".into(), 2),
                ("hexDeathTriples60s".into(), triples), ("deaths".into(), deaths)]);
            let row = result(&report);
            assert_eq!(row["preCityDamage"], 47_200);
            assert_eq!(row["adjustedDamage"], (472 * (100 + percent)).max(0));
            assert_eq!(row["cityAdjustment"], json!({"kind":"quickRefineStreak", "followupKills":2,
                "deathTriples":triples, "percent":percent}));
        }
        report.players[0].stats.insert("deaths".into(), 3);
        assert_eq!(result(&report)["cityAdjustment"]["kind"], "quickRefineMissingTimeline");
        report.players[0].stats.insert("hexDeathTriples60s".into(), 1);
        report.players[0].stats.remove("hexTimelineVerified");
        assert_eq!(result(&report)["adjustedDamage"], 47_200);
    }

    fn game(id: i64) -> MatchReport {
        let players: Vec<_> = (1..=10).map(|i| json!({
            "participantId": i, "puuid": format!("round-effect-{i}"), "gameName": format!("玩家{i}"),
            "championId": i, "teamId": if i <= 5 { 100 } else { 200 },
            "stats": { "totalDamageDealtToChampions": if i == 1 { 40000 } else { 30000 }, "kills": 4,
                       "hexTimelineVerified": 1, "hexQuickKills": 2, "hexKillBreakdownVerified": 1,
                       "hexKillsAgainst6": 2, "hexKillsAgainst7": 1, "hexKillsAgainst8": 1 }
        })).collect();
        serde_json::from_value(json!({"roomCode":"ABCDEF","platformId":"HN1","gameId":id.to_string(),
            "startedAt":id * 1_000_000,"gameDuration":900,"gameMode":"KIWI","mapId":12,"queueId":2400,"players":players})).unwrap()
    }

    fn hand(card_id: &str) -> LockedHand {
        LockedHand {
            user_id: 1,
            card_id: card_id.into(),
            automatic: false,
            target_user_id: None,
            predicted_damage: None,
            puuid_at_deal: None,
            card_json: None,
        }
    }

    fn players<'a>(game: &'a MatchReport, hand: Option<&'a LockedHand>) -> Vec<Entrant<'a>> {
        game.players
            .iter()
            .take(3)
            .map(|p| Entrant {
                player: p,
                nickname: p.game_name.clone(),
                hand: if p.participant_id == 1 { hand } else { None },
                user_id: p.participant_id,
                previous_damage: None,
            })
            .collect()
    }

    fn members(players: &[Entrant<'_>]) -> Vec<MemberSnapshot> {
        players
            .iter()
            .map(|e| MemberSnapshot {
                user_id: e.user_id,
                nickname: e.nickname.clone(),
                riot_id: e.player.game_name.clone(),
                puuid: e.player.puuid.clone(),
            })
            .collect()
    }

    #[tokio::test]
    async fn finale_cities_use_raw_room_history_and_reverse_the_post_hex_score() {
        use crate::city::{City, farewell_history};
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("finales.sqlite")).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        let mut current = game(110);
        current.players[0].stats.insert("totalDamageDealtToChampions".into(), 60_000);
        let prior = game(108);
        let other = game(109);
        let roster = members(&players(&prior, None));
        for game in [&prior, &other] {
            save_scoreboard(&mut tx, game).await.unwrap();
        }
        let scored = json!({"players":[
            {"participantId":1,"adjustedDamage":80000}, {"participantId":2,"adjustedDamage":10000}
        ]});
        attach_room_game(&mut tx, "final-room", &prior, 100, &roster[..2], None, Some(&scored.to_string())).await.unwrap();
        attach_room_game(&mut tx, "other-room", &other, 100, &roster, None, None).await.unwrap();
        let card = hand("v2_tactic_01");
        let entrants = players(&current, Some(&card));
        let extras = RoundExtras {
            farewell: farewell_history(&mut tx, "final-room", crate::city::FarewellMatches::RealBefore(current.started_at)).await.unwrap(),
            ..Default::default()
        };
        let score = |city| serde_json::to_value(
            settle_with_extras(&current, &entrants, &Default::default(), Some(city), &extras).unwrap()
        ).unwrap();
        let farewell = score(City::PerfectFarewell);
        assert_eq!(farewell["players"][0]["preCityDamage"], 60_000);
        assert_eq!(farewell["players"][0]["adjustedDamage"], 50_000);
        assert_eq!(farewell["players"][1]["adjustedDamage"], 30_000);
        assert_eq!(farewell["players"][2]["adjustedDamage"], 30_000);
        assert_eq!(farewell["players"][2]["cityAdjustment"]["previousGames"], 0);
        let reversed = score(City::TotalMadness);
        assert_eq!(reversed["players"][0]["adjustedDamage"], 636);
        assert_eq!(reversed["players"][0]["cityAdjustment"]["reversedDigits"], "00636");
        assert_eq!(reversed["players"][1]["adjustedDamage"], 3);
        assert_eq!(reversed["players"][1]["originalDamage"], 30_000);
    }

    #[tokio::test]
    async fn claim_accepts_each_teammates_ballot_once_and_replays_the_saved_result() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("votes.sqlite")).await.unwrap();
        let game = game(105);
        let card = hand("claim_credit");
        let entrants = players(&game, Some(&card));
        let claim = Claim::new(&entrants[0], &entrants);
        let deadline = claim.deadline;
        let extras = RoundExtras {
            claim: Some(claim),
            ..Default::default()
        };
        let settlement =
            settle_with_extras(&game, &entrants, &Default::default(), None, &extras).unwrap();
        assert!(settlement.players[0].claim_vote.as_ref().unwrap().pending);
        let mut tx = store.room_write().await.unwrap();
        save_scoreboard(&mut tx, &game).await.unwrap();
        attach_room_game(
            &mut tx,
            "test-key",
            &game,
            100,
            &members(&entrants),
            None,
            Some(&serde_json::to_string(&settlement).unwrap()),
        )
        .await
        .unwrap();
        sqlx::query("INSERT INTO match_claim_votes VALUES('test-key','HN1','105',?)")
            .bind(deadline)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();

        assert!(matches!(
            store.claim_vote(1, "HN1", "105", true).await,
            Err(StoreError::ClaimForbidden)
        ));
        store.claim_vote(2, "HN1", "105", true).await.unwrap();
        assert!(matches!(
            store.claim_vote(2, "HN1", "105", false).await,
            Err(StoreError::ClaimClosed)
        ));
        store.claim_vote(3, "HN1", "105", false).await.unwrap();
        let result: String = sqlx::query_scalar("SELECT hex_result FROM room_match")
            .fetch_one(&store.0)
            .await
            .unwrap();
        let result: Value = serde_json::from_str(&result).unwrap();
        let holder = &result["players"][0];
        assert_eq!(holder["adjustedDamage"], 44_000);
        assert_eq!(holder["claimVote"]["voters"][0]["nickname"], "玩家2");
        assert_eq!(holder["claimVote"]["voters"][1]["approved"], false);
        assert!(result["reviewContext"].is_null());
    }

    #[tokio::test]
    async fn persisted_debt_is_due_on_the_next_game_even_without_a_card() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("loan.sqlite")).await.unwrap();
        let user = store.register("borrower", "队友", "unused").await.unwrap();
        assert_eq!(user.id, 1);
        let source = game(106);
        let card = hand("damage_loan");
        let entrants = players(&source, Some(&card));
        let mut tx = store.room_write().await.unwrap();
        let action = loan_action(&mut tx, user.id, &source, true)
            .await
            .unwrap()
            .unwrap();
        let extras = RoundExtras {
            loans: [(1, action)].into(),
            ..Default::default()
        };
        let result =
            settle_with_extras(&source, &entrants, &Default::default(), None, &extras).unwrap();
        assert_eq!(result.players[0].adjusted_damage, 60_000);
        record_loans(
            &mut tx,
            &source,
            &members(&entrants),
            &extras,
            &result.players,
        )
        .await
        .unwrap();
        assert!(
            loan_action(&mut tx, user.id, &source, true)
                .await
                .unwrap()
                .is_none()
        );
        let next = game(107);
        let entrants = players(&next, None);
        let action = loan_action(&mut tx, user.id, &next, false)
            .await
            .unwrap()
            .unwrap();
        let extras = RoundExtras {
            loans: [(1, action)].into(),
            ..Default::default()
        };
        let result =
            settle_with_extras(&next, &entrants, &Default::default(), None, &extras).unwrap();
        assert_eq!(result.players[0].adjusted_damage, 16_000);
        record_loans(
            &mut tx,
            &next,
            &members(&entrants),
            &extras,
            &result.players,
        )
        .await
        .unwrap();
        assert!(
            loan_action(&mut tx, user.id, &game(108), false)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn streak_counts_only_consecutive_completed_room_matches_and_kill_focus_checks_exact_threshold()
     {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("streak.sqlite"))
            .await
            .unwrap();
        let mut tx = store.room_write().await.unwrap();
        for id in 110..115 {
            let game = game(id);
            let entrants = players(&game, None);
            save_scoreboard(&mut tx, &game).await.unwrap();
            attach_room_game(&mut tx, "test-key", &game, 100, &members(&entrants), None,
                Some(r#"{"players":[{"participantId":1,"adjustedDamage":50000},{"participantId":2,"adjustedDamage":30000},{"participantId":3,"adjustedDamage":25000}]}"#)).await.unwrap();
        }
        let game = game(115);
        let streak = load_streak(&mut tx, 1, game.started_at, true, "test-key")
            .await
            .unwrap();
        assert_eq!(streak, 5);
        assert_eq!(load_streak(&mut tx, 1, game.started_at, true, "another-room").await.unwrap(), 0);
        assert_eq!(
            load_streak(&mut tx, 3, game.started_at, false, "test-key")
                .await
                .unwrap(),
            3
        );
        assert_eq!(
            load_streak(&mut tx, 2, game.started_at, true, "test-key")
                .await
                .unwrap(),
            0
        );
        let card = hand("win_streak");
        let entrants = players(&game, Some(&card));
        let extras = RoundExtras {
            history: [(1, streak)].into(),
            ..Default::default()
        };
        let result =
            settle_with_extras(&game, &entrants, &Default::default(), None, &extras).unwrap();
        assert_eq!(result.players[0].adjusted_damage, 60_000);
        let card = hand("kill_focus");
        let entrants = players(&game, Some(&card));
        use crate::city::{City, QUICK_REFINE_ID};
        let settle = |city| settle_with_extras(
            &game, &entrants, &Default::default(), city, &Default::default(),
        ).unwrap();
        let legacy_city = serde_json::from_str::<City>(r#""quickRefine""#).unwrap();
        let legacy = settle(Some(legacy_city));
        assert_eq!(legacy.players[0].pre_city_damage, Some(47_200));
        assert_eq!(legacy.players[0].adjusted_damage, 50_032);

        let pending_city = City::for_round(false, None, 2, false, false, Some(QUICK_REFINE_ID), false);
        let pending = settle(pending_city);
        assert_eq!(pending.players[0].adjusted_damage, 47_200);
        assert_eq!(serde_json::to_value(&pending.players[0].city_adjustment).unwrap()["kind"], "quickRefineUnavailable");
    }
}
