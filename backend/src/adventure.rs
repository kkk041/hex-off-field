use crate::{
    draft::{Card, DraftError},
    hex_rules::Rule,
    matches::{MatchReport, DAMAGE},
    settlement::{Entrant, ResultRow},
    store::{now, Store, StoreError},
};
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Event {
    OnePiece,
    Banquet,
    Treasury,
    Tournament,
    Emperor,
    DeathBook,
    Shuffle,
    Rebellion,
}

pub(crate) fn description(rule: &Rule) -> Option<(&'static str, &'static str)> {
    let variant = match rule {
        Rule::PostGame { variant } | Rule::Milestone { variant } => variant.as_str(),
        _ => return None,
    };
    Some(match variant {
        "consorts" => ("指定两名妃子比原始伤害。胜者获得你12%的原伤，败者扣12%原伤，贬入冷宫。", "两人必须不同且同队参赛。并列不赏不罚。冷宫妃子在本房间下一局必定获得「因爱生恨」备选牌，可自行决定是否选择。"),
        "loveHate" => ("窃取上局皇帝本局原始伤害的15%。", "仅上局被贬入冷宫的人必得此备选牌。皇帝本局未同队参赛时不生效，实际转移不超过其可扣伤害。"),
        "prophecy" => ("指定一名队友，预言他本局原伤第一。猜中加20%，猜错扣5%。", "全房公开预言。只比较同队参赛的房间成员，并列第一也算成功。队友未参赛则不加不扣。"),
        "redPacket" => ("发出10000伤害的拼手气红包。每有一位队友领取，你增加4000伤害。", "参赛队友点击「开」立即看到随机分到的伤害，每人可领一次。最少有20秒可领，未领取的份额过期，已领伤害在赛后结算。"),
        "undercover" => ("秘密指定一名接头人。你们的助攻相差不超过3次，双方伤害加15%。", "结算时才公开接头人。只比较同队参赛者，按各自原始伤害增加。"),
        "regent" => ("上局伤害第一成为天子。他每次击杀，你加0.8%，再次夺冠再加5%。", "天子须是同房间上局独占结算第一的队友，且本局仍参赛。额外5%以发放此奖励前的最终排名判断，击杀加成无上限。"),
        "reckoning" => ("清算上局扣过你伤害的队友。原伤每超过其中一人，你加10%。", "只追溯本房间上一场有效对局，按实际扣伤来源去重。目标须本局同队参赛，无上限。"),
        "honest" => ("每被队友发动一次指定类局外海克斯，你加12%伤害。", "只统计实际生效的指定，不含未接受的邀请或取消的选择。同一次指定只记一次，按原始伤害增加，无上限。"),
        "extermination" => ("每亲手击杀敌方五人各一次，伤害加8%，无上限。", "按击杀次数最少的敌人计算完整轮数。需完整击杀记录，记录缺失时不猜测次数。"),
        "oldEnemies" => ("每击杀一次与上局敌方阵容重复的英雄，伤害加3%，无上限。", "按本房间上一场有效对局的敌方英雄计算。相同英雄重复击杀可以累加，需完整击杀记录。"),
        "revenge" => ("复仇达到5次后，每次复仇加3%伤害，无上限。", "敌人击杀你后，你再亲手击杀他算一次复仇。每次死亡只产生一次待复仇机会，第5次复仇开始加伤。需完整时间线。"),
        "softTarget" => ("每亲手击杀一次敌方最终原伤最低的英雄，增加3%伤害，无上限。", "心里预判即可，无需指定。赛后自动核对敌方五人的原始伤害，并列最低者的击杀次数合计。缺少完整伤害或击杀记录时不加成。"),
        "usurp" => ("若原伤超过上一轮给你烙印的皇帝，你增加20%伤害。", "仅上局完成臣子任务的人可选，皇帝须仍在同队。上局判定未完成时不会提前发放。"),
        "eradicate" => ("上局每有一人讨伐你失败，你增加5%伤害，最多20%。", "只向上局成功抵御讨伐的反贼发放，人数按上局最终结算确定。"),
        "amnesty" => ("赦免反贼，取消本轮讨伐。你与反贼各增加8%伤害。", "仅原皇帝可选，必须在其他人锁牌前完成。赦免后全房的讨伐牌会被替换，不能再讨伐。"),
        _ => return None,
    })
}

pub(crate) fn variant(card: &Card) -> Option<&str> {
    match card.rule.as_ref()? {
        Rule::PostGame { variant } | Rule::Milestone { variant } => Some(variant),
        _ => None,
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Previous {
    pub raw: i64,
    pub adjusted: i64,
    pub top: bool,
    pub enemies: Vec<i64>,
    pub sources: Vec<i64>,
    pub story: Value,
    pub champion: i64,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShuffleTransfer {
    pub user_id: i64,
    pub nickname: String,
    pub from_user_id: i64,
    pub from_nickname: String,
    pub to_user_id: i64,
    pub to_nickname: String,
    pub original_card: Card,
    pub received_card: Card,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct State {
    pub round_id: i64,
    pub started_at: i64,
    pub deadline_at: i64,
    pub seed: u32,
    pub members: Vec<i64>,
    pub ring: Vec<i64>,
    pub previous: BTreeMap<i64, Previous>,
    pub choices: BTreeMap<i64, BTreeMap<String, i64>>,
    // Missing in older rounds, where two claimants split the treasure.
    pub share_contested_treasure: bool,
    pub emperor: Option<i64>,
    pub rebel: Option<i64>,
    pub pending_hunt: bool,
    pub rebellion_ready: bool,
    pub shuffled: bool,
    pub transfers: Vec<ShuffleTransfer>,
    pub tasks: BTreeMap<i64, String>,
    pub sports: Vec<String>,
}

impl State {
    fn choice(&self, user: i64, action: &str) -> Option<i64> {
        self.choices.get(&user)?.get(action).copied()
    }
    fn random_bit(&self, user: i64, salt: u64) -> i64 {
        let mut value =
            u64::from(self.seed) ^ (user as u64).wrapping_mul(0x9e3779b97f4a7c15) ^ salt;
        value ^= value >> 30;
        value = value.wrapping_mul(0xbf58476d1ce4e5b9);
        ((value ^ (value >> 27)) & 1) as i64
    }
    fn ring_next(&self, user: i64) -> Option<i64> {
        let position = self.ring.iter().position(|id| *id == user)?;
        self.ring.get((position + 1) % self.ring.len()).copied()
    }
    pub(crate) fn earned(&self, user: i64) -> Option<&'static str> {
        let previous = self.previous.get(&user)?;
        if previous
            .story
            .get("coldPalace")
            .and_then(Value::as_i64)
            .is_some()
        {
            return Some("loveHate");
        }
        if previous
            .story
            .get("loyalTo")
            .and_then(Value::as_i64)
            .is_some_and(|id| self.members.contains(&id))
        {
            return Some("usurp");
        }
        if previous
            .story
            .get("failedHunters")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            > 0
        {
            return Some("eradicate");
        }
        if self.pending_hunt && self.emperor == Some(user) && self.rebel.is_some() {
            return Some("amnesty");
        }
        None
    }
}

pub(crate) async fn prepare(
    connection: &mut SqliteConnection,
    room: i64,
    members: &[i64],
    simulation: bool,
) -> Result<State, sqlx::Error> {
    let mut state = State {
        members: members.to_vec(),
        ring: members.to_vec(),
        seed: rand::random(),
        ..Default::default()
    };
    state.ring.shuffle(&mut rand::rng());
    let mut sports = vec![
        "kills",
        "assists",
        "totalDamageTaken",
        "totalHeal",
        "timeCCingOthers",
        "goldEarned",
        "largestCriticalStrike",
    ];
    sports.shuffle(&mut rand::rng());
    state.sports = sports.into_iter().take(3).map(str::to_owned).collect();
    let history: Vec<(String, String, Option<String>, String, i64)> = sqlx::query_as(
        "SELECT r.platform_id,r.game_id,r.hex_result,r.member_snapshot,r.owner_player_team_id FROM room_match r
         JOIN rooms room ON room.room_key=r.room_key JOIN match g USING(platform_id,game_id)
         WHERE room.id=? AND (r.platform_id='SIMULATION')=? AND g.duration_seconds>=300
         ORDER BY g.started_at DESC,r.game_id DESC LIMIT 2"
    ).bind(room).bind(simulation).fetch_all(&mut *connection).await?;
    let Some((platform, game, body, snapshot, team)) = history.first() else {
        return Ok(state);
    };
    let result: Value = serde_json::from_str(body.as_deref().unwrap_or("null"))
        .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    if !result["reviewContext"].is_null() {
        return Ok(state);
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct SavedMember {
        user_id: i64,
        puuid: String,
    }
    let roster: Vec<SavedMember> =
        serde_json::from_str(snapshot).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let players: Vec<(String, i64, i64, i64, i64)> = sqlx::query_as("SELECT puuid,participant_id,champion_id,team_id,champion_damage FROM match_player WHERE platform_id=? AND game_id=?")
        .bind(platform).bind(game).fetch_all(&mut *connection).await?;
    let rows = result["players"].as_array().cloned().unwrap_or_default();
    let ranked: Vec<_> = rows
        .iter()
        .filter(|r| r["excludedFromRanking"] != true)
        .collect();
    let top = ranked
        .iter()
        .map(|r| {
            (
                r["cityAward"].is_object(),
                r["adjustedDamage"].as_i64().unwrap_or(0),
            )
        })
        .max();
    let winners: Vec<_> = ranked
        .iter()
        .filter(|r| {
            Some((
                r["cityAward"].is_object(),
                r["adjustedDamage"].as_i64().unwrap_or(0),
            )) == top
        })
        .collect();
    for member in roster {
        let Some(player) = players.iter().find(|p| p.0 == member.puuid && p.3 == *team) else {
            continue;
        };
        let row = rows.iter().find(|r| r["participantId"] == player.1);
        let mut previous = Previous {
            raw: player.4,
            champion: player.2,
            enemies: players
                .iter()
                .filter(|p| p.3 != *team)
                .map(|p| p.2)
                .collect(),
            ..Default::default()
        };
        if let Some(row) = row {
            previous.adjusted = row["adjustedDamage"].as_i64().unwrap_or(player.4);
            previous.top = winners.len() == 1 && winners[0]["participantId"] == player.1;
            previous.sources = serde_json::from_value(row["postGame"]["penaltySources"].clone())
                .unwrap_or_default();
            previous.story = row["postGame"]["story"].clone();
        }
        state.previous.insert(member.user_id, previous);
    }
    state.rebellion_ready = history.len() == 2
        && history.iter().all(|(_, _, body, _, _)| {
            body.as_ref()
                .and_then(|b| serde_json::from_str::<Value>(b).ok())
                .is_some_and(|v| {
                    v["reviewContext"].is_null()
                        && v["players"].as_array().is_some_and(|rows| {
                            rows.iter().any(|r| {
                                matches!(
                                    r["card"]["rule"]["variant"].as_str(),
                                    Some("imperialBrand" | "rebelHunt" | "amnesty")
                                )
                            })
                        })
                })
        });
    if let Some((&rebel, emperor)) = state.previous.iter().find_map(|(user, previous)| {
        previous.story["rebelAgainst"]
            .as_i64()
            .map(|emperor| (user, emperor))
    }) {
        state.rebel = Some(rebel);
        state.emperor = Some(emperor);
        if state.rebellion_ready {
            let older = &history[1];
            let same_lineage: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM room_match r
                 JOIN json_each(r.hex_result,'$.players') result
                 JOIN match_player p ON p.platform_id=r.platform_id AND p.game_id=r.game_id
                    AND p.participant_id=json_extract(result.value,'$.participantId')
                 JOIN json_each(r.member_snapshot) member ON json_extract(member.value,'$.puuid')=p.puuid
                 WHERE r.platform_id=? AND r.game_id=? AND r.room_key=(SELECT room_key FROM rooms WHERE id=?)
                    AND json_extract(member.value,'$.userId')=?
                    AND json_extract(result.value,'$.postGame.story.rebelAgainst')=?)"
            ).bind(&older.0).bind(&older.1).bind(room).bind(rebel).bind(emperor)
                .fetch_one(&mut *connection).await?;
            state.rebellion_ready =
                same_lineage && members.contains(&rebel) && members.contains(&emperor);
        }
    } else {
        state.rebellion_ready = false;
    }
    Ok(state)
}

pub(crate) async fn save(
    connection: &mut SqliteConnection,
    state: &State,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE hex_rounds SET adventure_state=? WHERE id=?")
        .bind(serde_json::to_string(state).expect("state"))
        .bind(state.round_id)
        .execute(connection)
        .await?;
    Ok(())
}

pub(crate) async fn load(
    connection: &mut SqliteConnection,
    round: i64,
) -> Result<State, sqlx::Error> {
    let body: String = sqlx::query_scalar("SELECT adventure_state FROM hex_rounds WHERE id=?")
        .bind(round)
        .fetch_one(&mut *connection)
        .await?;
    let mut state: State =
        serde_json::from_str(&body).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let choices: Vec<(i64, String, i64)> =
        sqlx::query_as("SELECT user_id,action,choice FROM adventure_choices WHERE round_id=?")
            .bind(round)
            .fetch_all(&mut *connection)
            .await?;
    for (user, action, choice) in choices {
        state
            .choices
            .entry(user)
            .or_default()
            .insert(action, choice);
    }
    // Older rounds retained both the picked and transferred IDs. Recover display
    // metadata only when the entire recorded rotation agrees; never recalculate scores.
    if state.shuffled && state.transfers.is_empty() {
        state.transfers = shuffle_transfers(connection, round, &state).await?;
    }
    Ok(state)
}

async fn shuffle_transfers(connection: &mut SqliteConnection, round: i64, state: &State) -> Result<Vec<ShuffleTransfer>, sqlx::Error> {
    let hands: Vec<(i64, String, String, Option<String>)> = sqlx::query_as(
        "SELECT h.user_id,u.nickname,COALESCE(h.binding_card_id,json_extract(h.cards,'$[' ||
         (CASE WHEN h.selected_slot=3 THEN 6 ELSE h.selected_slot + CASE WHEN h.refreshed & (1 << h.selected_slot) != 0 THEN 3 ELSE 0 END END) || ']')),h.transferred_card_id
         FROM hex_hands h JOIN users u ON u.id=h.user_id WHERE h.round_id=? AND (h.selected_slot IS NOT NULL OR h.binding_card_id IS NOT NULL)"
    ).bind(round).fetch_all(&mut *connection).await?;
    let count = state.members.len();
    if count < 2 || hands.len() != count { return Ok(Vec::new()); }
    let offset = if state.seed % 2 == 0 { 1 } else { count - 1 };
    let mut result = Vec::new();
    for (index, user) in state.members.iter().enumerate() {
        let source = state.members[(index + offset) % count];
        let target = state.members[(index + count - offset) % count];
        let (Some(own), Some(from), Some(to)) = (
            hands.iter().find(|h| h.0 == *user), hands.iter().find(|h| h.0 == source), hands.iter().find(|h| h.0 == target)
        ) else { return Ok(Vec::new()); };
        if own.3.as_deref() != Some(from.2.as_str()) { return Ok(Vec::new()); }
        result.push(ShuffleTransfer {
            user_id: *user, nickname: own.1.clone(), from_user_id: source, from_nickname: from.1.clone(),
            to_user_id: target, to_nickname: to.1.clone(),
            original_card: crate::draft::saved_card(connection, &own.2).await?,
            received_card: crate::draft::saved_card(connection, &from.2).await?,
        });
    }
    Ok(result)
}

const TASK_SYNC_GRACE_MS: i64 = 8_000;
const PACKET_CLAIM_MS: i64 = 20_000;
const PACKET_DAMAGE: i64 = 10_000;

pub(crate) async fn publish_due_tasks(store: &Store) -> Result<(), StoreError> {
    let rooms: Vec<i64> = sqlx::query_scalar(
        "SELECT room_id FROM hex_rounds h WHERE h.event_city='deathBook' AND h.cancelled=0
         AND h.id=(SELECT max(id) FROM hex_rounds WHERE room_id=h.room_id)
         AND h.deadline_at>? AND COALESCE(json_extract(h.adventure_state,'$.tasks'),'{}')='{}'
         AND NOT EXISTS(SELECT 1 FROM room_match WHERE hex_round_id=h.id)",
    ).bind(now()).fetch_all(&store.0).await?;
    if rooms.is_empty() { return Ok(()); }
    let mut tx = store.room_write().await?;
    for room in rooms {
        publish_room_tasks(&mut tx, room).await?;
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn publish_room_tasks(
    connection: &mut SqliteConnection,
    room: i64,
) -> Result<(), StoreError> {
    let body: Option<String> = sqlx::query_scalar(
        "SELECT adventure_state FROM hex_rounds h WHERE room_id=?
         AND id=(SELECT max(id) FROM hex_rounds WHERE room_id=h.room_id)
         AND event_city='deathBook' AND cancelled=0 AND deadline_at>?
         AND COALESCE(json_extract(adventure_state,'$.tasks'),'{}')='{}'
         AND NOT EXISTS(SELECT 1 FROM room_match WHERE hex_round_id=h.id)",
    ).bind(room).bind(now()).fetch_optional(&mut *connection).await?;
    let Some(body) = body else { return Ok(()) };
    let state: State = serde_json::from_str(&body).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let flow = crate::collector_coordination::source(connection, room).await?
        .and_then(|source| serde_json::from_str::<Value>(&source.gameflow).ok())
        .filter(|flow| matches!(flow["phase"].as_str(), Some("ChampSelect" | "GameStart" | "InProgress" | "InGame" | "Reconnect")));
    let roster: Vec<(i64, String)> = sqlx::query_as(
        "SELECT h.user_id,COALESCE(h.puuid_at_deal,u.puuid,'') FROM hex_hands h
         JOIN users u ON u.id=h.user_id WHERE h.round_id=?",
    ).bind(state.round_id).fetch_all(&mut *connection).await?;
    let champions: BTreeMap<_, _> = roster.into_iter().map(|(user, puuid)| {
        let champion = flow.as_ref().and_then(|flow| flow["champions"][&puuid].as_i64()).unwrap_or(0);
        (user, champion)
    }).collect();
    if champions.is_empty() || (now() < state.started_at + TASK_SYNC_GRACE_MS && champions.values().any(|id| *id == 0)) {
        return Ok(());
    }
    let tasks = assign_tasks(&champions, state.seed);
    sqlx::query("UPDATE hex_rounds SET adventure_state=json_set(adventure_state,'$.tasks',json(?))
        WHERE id=? AND COALESCE(json_extract(adventure_state,'$.tasks'),'{}')='{}'")
        .bind(serde_json::to_string(&tasks).expect("tasks")).bind(state.round_id).execute(connection).await?;
    Ok(())
}

fn packet_shares(state: &State, sender: i64) -> BTreeMap<i64, i64> {
    let mut recipients: Vec<_> = state.members.iter().copied().filter(|id| *id != sender).collect();
    let mut rng = StdRng::seed_from_u64((u64::from(state.seed) << 32) ^ sender as u64);
    recipients.shuffle(&mut rng);
    let mut remaining = PACKET_DAMAGE;
    let count = recipients.len();
    recipients.into_iter().enumerate().map(|(index, user)| {
        let left = (count - index) as i64;
        let amount = if left == 1 { remaining } else {
            rng.random_range(1..=(2 * remaining / left).min(remaining - left + 1))
        };
        remaining -= amount;
        (user, amount)
    }).collect()
}

fn packet_amount(choice: i64) -> Option<i64> {
    (-PACKET_DAMAGE..=-1).contains(&choice).then(|| -choice)
}

async fn packet_deadline(connection: &mut SqliteConnection, round: i64, sender: i64) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT MAX(h.locked_at + ?,r.deadline_at) FROM hex_hands h
         JOIN hex_rounds r ON r.id=h.round_id JOIN members m ON m.room_id=r.room_id AND m.user_id=h.user_id
         WHERE h.round_id=? AND h.user_id=? AND h.locked_at IS NOT NULL AND h.automatic=0",
    ).bind(PACKET_CLAIM_MS).bind(round).bind(sender).fetch_optional(connection).await
}

pub(crate) async fn view(
    connection: &mut SqliteConnection,
    round: i64,
    user: i64,
    active: bool,
) -> Result<Value, sqlx::Error> {
    let state = load(connection, round).await?;
    let hands = crate::draft::locked_hands(connection, round).await?;
    let second_targets: BTreeMap<i64, i64> = hands
        .iter()
        .filter(|h| h.card().ok().as_ref().and_then(variant) == Some("consorts"))
        .filter_map(|h| {
            state
                .choice(h.user_id, "consorts")
                .map(|target| (h.user_id, target))
        })
        .collect();
    let mut packets = Vec::new();
    if active && state.members.contains(&user) {
        for hand in &hands {
            if hand.card().ok().as_ref().and_then(variant) != Some("redPacket") { continue; }
            if let Some(deadline) = packet_deadline(connection, round, hand.user_id).await? {
                let key = format!("packet-{}", hand.user_id);
                let claims: BTreeMap<_, _> = state.choices.iter().filter_map(|(&recipient, choices)| {
                    choices.get(&key).map(|&choice| (recipient, packet_amount(choice)))
                }).collect();
                packets.push(json!({"senderId": hand.user_id, "deadlineAt": deadline, "claims": claims}));
            }
        }
    }
    let tasks: BTreeMap<_, _> = state.tasks.iter().filter_map(|(&user, key)| {
        let (name, bonus) = task_details(key)?;
        Some((user, json!({"name": name, "bonus": bonus})))
    }).collect();
    // Other players' secret choices stay private.
    Ok(
        json!({"startedAt": state.started_at, "deadlineAt": state.deadline_at, "own": state.choices.get(&user),
        "shareContestedTreasure":state.share_contested_treasure,
        "toastTarget": state.ring_next(user), "ring": state.ring, "emperor": state.emperor, "rebel": state.rebel,
        "task": state.tasks.get(&user), "tasks": tasks, "packets": packets, "sports": state.sports, "shuffled": state.shuffled, "secondTargets": second_targets,
        "transfers": state.transfers,
        "direction": state.shuffled.then_some(if state.seed % 2 == 0 { "left" } else { "right" })}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Action {
    pub round_id: i64,
    pub action: String,
    pub choice: i64,
}

impl Store {
    pub(crate) async fn adventure_action(
        &self,
        user: i64,
        action: Action,
    ) -> Result<(), StoreError> {
        let mut tx = self.room_write().await?;
        let current: Option<(i64, Option<String>, bool, i64)> = sqlx::query_as(
            "SELECT r.deadline_at,r.event_city,r.party_started,r.room_id FROM hex_rounds r JOIN hex_hands h ON h.round_id=r.id
             JOIN members m ON m.user_id=h.user_id AND m.room_id=r.room_id WHERE r.id=? AND h.user_id=? AND r.cancelled=0
             AND r.id=(SELECT max(id) FROM hex_rounds WHERE room_id=r.room_id)
             AND NOT EXISTS(SELECT 1 FROM room_match WHERE hex_round_id=r.id)"
        ).bind(action.round_id).bind(user).fetch_optional(&mut *tx).await?;
        let Some((deadline, city, _started, _room)) = current else {
            return Err(DraftError::Stale.into());
        };
        let state = load(&mut tx, action.round_id).await?;
        let packet_action = action.action.starts_with("packet-");
        if !packet_action && now() >= deadline.min(state.deadline_at) {
            return Err(DraftError::Closed.into());
        }
        let mut saved_choice = action.choice;
        let allowed = match action.action.as_str() {
            "treasure" => {
                city.as_deref() == Some("onePiece")
                    && (0..=1).contains(&action.choice)
                    && now() >= state.started_at + 12_000
            }
            "toast" => {
                city.as_deref() == Some("banquet")
                    && now() < state.started_at + 30_000
                    && (0..=1).contains(&action.choice)
            }
            "swap" => {
                city.as_deref() == Some("banquet")
                    && now() >= state.started_at + 30_000
                    && now() < state.started_at + 60_000
                    && (0..=1).contains(&action.choice)
            }
            "faction" => {
                city.as_deref() == Some("rebellion")
                    && Some(user) != state.emperor
                    && Some(user) != state.rebel
                    && (0..=1).contains(&action.choice)
            }
            key if packet_action => {
                let sender = key.strip_prefix("packet-").and_then(|id| id.parse::<i64>().ok());
                let Some(sender) = sender.filter(|&id| key == format!("packet-{id}") && id != user && action.choice == 1) else {
                    return Err(DraftError::InvalidTarget.into());
                };
                let Some(deadline_at) = packet_deadline(&mut tx, action.round_id, sender).await? else {
                    return Err(DraftError::InvalidTarget.into());
                };
                let is_packet = crate::draft::locked_hands(&mut tx, action.round_id).await?.iter()
                    .any(|hand| hand.user_id == sender && hand.card().ok().as_ref().and_then(variant) == Some("redPacket"));
                let Some(amount) = packet_shares(&state, sender).get(&user).copied().filter(|_| is_packet) else {
                    return Err(DraftError::InvalidTarget.into());
                };
                if state.choice(user, key).is_some() { return Ok(()); }
                if now() >= deadline_at { return Err(DraftError::Closed.into()); }
                // Positive 1 marks a claim made with the original, post-match drawing rules.
                if !state.members.iter().any(|&recipient| state.choice(recipient, key) == Some(1)) {
                    saved_choice = -amount;
                }
                true
            }
            _ => false,
        };
        if !allowed {
            return Err(DraftError::InvalidTarget.into());
        }
        sqlx::query("INSERT INTO adventure_choices(round_id,user_id,action,choice) VALUES (?,?,?,?) ON CONFLICT DO NOTHING")
            .bind(action.round_id).bind(user).bind(action.action).bind(saved_choice).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

pub(crate) async fn validate_pick(
    connection: &mut SqliteConnection,
    round: i64,
    user: i64,
    card: &Card,
    first: Option<i64>,
    choice: Option<i64>,
) -> Result<(), StoreError> {
    let Some(kind) = variant(card) else {
        return Ok(());
    };
    if kind == "consorts" {
        let state = load(connection, round).await?;
        let value = choice.ok_or(DraftError::InvalidTarget)?;
        if Some(value) == first || value == user || !state.members.contains(&value) {
            return Err(DraftError::InvalidTarget.into());
        }
        sqlx::query("INSERT INTO adventure_choices(round_id,user_id,action,choice) VALUES (?,?,?,?) ON CONFLICT(round_id,user_id,action) DO UPDATE SET choice=excluded.choice")
            .bind(round).bind(user).bind(kind).bind(value).execute(&mut *connection).await?;
    }
    if kind == "amnesty" {
        let state = load(connection, round).await?;
        let locked = crate::draft::locked_hands(connection, round).await?;
        if !state.pending_hunt
            || state.emperor != Some(user)
            || state.rebel.is_none()
            || !locked.is_empty()
        {
            return Err(DraftError::Closed.into());
        }
        let replacement: String = sqlx::query_scalar("SELECT id FROM hex_catalog WHERE enabled=1 AND current=1 AND json_extract(body,'$.rule.kind')='boost' ORDER BY id LIMIT 1").fetch_one(&mut *connection).await?;
        let hands: Vec<(i64, String)> =
            sqlx::query_as("SELECT user_id,cards FROM hex_hands WHERE round_id=?")
                .bind(round)
                .fetch_all(&mut *connection)
                .await?;
        for (member, body) in hands {
            let mut cards: Vec<String> =
                serde_json::from_str(&body).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
            for id in &mut cards {
                if id == crate::draft::REBEL_HUNT_ID {
                    *id = replacement.clone();
                }
            }
            sqlx::query("UPDATE hex_hands SET cards=? WHERE round_id=? AND user_id=?")
                .bind(serde_json::to_string(&cards).unwrap())
                .bind(round)
                .bind(member)
                .execute(&mut *connection)
                .await?;
        }
        sqlx::query(
            "UPDATE hex_rounds SET rebel_user_id=NULL,rebel_issuer_user_id=NULL WHERE id=?",
        )
        .bind(round)
        .execute(connection)
        .await?;
    }
    Ok(())
}

pub(crate) fn assign_tasks(champions: &BTreeMap<i64, i64>, seed: u32) -> BTreeMap<i64, String> {
    let tags: BTreeMap<i64, Vec<String>> =
        serde_json::from_str(include_str!("champion_tags.json")).expect("champion tags");
    let mut used = Vec::new();
    let mut result = BTreeMap::new();
    let mut members: Vec<_> = champions.iter().collect();
    members.sort_by_key(|(user, champion)| (!tags.contains_key(*champion), (**user as u64).wrapping_mul(u64::from(seed) | 1)));
    for (&user, &champion) in members {
        let roles = tags.get(&champion).cloned().unwrap_or_default();
        let preferred = if roles.is_empty() {
            vec!["participation", "assists", "triple"]
        } else if roles.iter().any(|r| r == "Support") {
            vec!["assists", "firsts"]
        } else if roles.iter().any(|r| r == "Tank") {
            vec!["firsts", "assists", "participation"]
        } else if roles.iter().any(|r| r == "Marksman" || r == "Mage") {
            vec!["triple", "allOnce", "allTwice"]
        } else {
            vec!["allOnce", "triple", "participation"]
        };
        let selected = preferred
            .into_iter()
            .chain([
                "participation", "assists", "allOnce", "triple", "firsts", "allTwice",
            ])
            .find(|task| !used.contains(task))
            .unwrap_or("assists");
        used.push(selected);
        result.insert(user, selected.to_owned());
    }
    result
}

pub(crate) async fn shuffle(
    connection: &mut SqliteConnection,
    round: i64,
) -> Result<(), sqlx::Error> {
    let event: Option<String> = sqlx::query_scalar("SELECT event_city FROM hex_rounds WHERE id=?")
        .bind(round)
        .fetch_one(&mut *connection)
        .await?;
    if event.as_deref() != Some("shuffle") {
        return Ok(());
    }
    let mut state = load(connection, round).await?;
    if state.shuffled {
        return Ok(());
    }
    let hands = crate::draft::locked_hands(connection, round).await?;
    if hands.len() != state.members.len() || hands.len() < 2 {
        return Ok(());
    }
    let count = state.members.len();
    for (index, user) in state.members.iter().enumerate() {
        let source =
            state.members[(index + if state.seed % 2 == 0 { 1 } else { count - 1 }) % count];
        let Some(hand) = hands.iter().find(|h| h.user_id == source) else {
            return Ok(());
        };
        sqlx::query("UPDATE hex_hands SET transferred_card_id=?,target_user_id=NULL,predicted_damage=NULL WHERE round_id=? AND user_id=?")
            .bind(&hand.card_id).bind(round).bind(user).execute(&mut *connection).await?;
    }
    state.shuffled = true;
    state.transfers = shuffle_transfers(connection, round, &state).await?;
    save(connection, &state).await
}

fn pct(value: i64, rate: i64) -> i64 {
    (i128::from(value) * i128::from(rate) / 100).clamp(i128::from(i64::MIN), i128::from(i64::MAX))
        as i64
}
fn add(row: &mut ResultRow, amount: i64, text: String) {
    row.adjusted_damage = row.adjusted_damage.saturating_add(amount).max(0);
    crate::post_game::note(row, text);
}
pub(crate) fn story(row: &mut ResultRow, key: &str, value: Value) {
    let outcome = row.post_game.get_or_insert_with(Default::default);
    let saved = outcome.story.get_or_insert_with(|| json!({}));
    saved[key] = value;
}
pub(crate) fn penalty(row: &mut ResultRow, source: i64) {
    let sources = &mut row
        .post_game
        .get_or_insert_with(Default::default)
        .penalty_sources;
    if !sources.contains(&source) {
        sources.push(source);
    }
}

pub(crate) fn settle(
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
    city: Option<crate::city::City>,
    state: &State,
) {
    if report.game_duration < 300 || entrants.is_empty() {
        return;
    }
    let index = |id: i64| entrants.iter().position(|e| e.user_id == id);
    let raw: Vec<i64> = rows.iter().map(|r| r.original_damage).collect();
    let fixed_scores: Vec<_> = entrants
        .iter()
        .zip(rows.iter())
        .map(|(entrant, row)| {
            !row.card_disabled
                && entrant.previous_damage.is_some()
                && row
                    .card
                    .as_ref()
                    .and_then(|card| card.rule.as_ref())
                    .is_some_and(Rule::uses_previous_half)
        })
        .collect();
    let targets: Vec<Option<usize>> = entrants
        .iter()
        .map(|e| {
            e.hand
                .and_then(|h| h.target_user_id)
                .and_then(index)
                .filter(|&j| entrants[j].player.team_id == e.player.team_id)
        })
        .collect();
    let kinds: Vec<Option<String>> = rows
        .iter()
        .map(|r| {
            (!r.card_disabled)
                .then(|| r.card.as_ref().and_then(variant).map(str::to_owned))
                .flatten()
        })
        .collect();
    let mut changes = vec![0_i64; rows.len()];
    let mut transfers: Vec<(usize, usize, i64)> = Vec::new();
    for i in 0..rows.len() {
        let user = entrants[i].user_id;
        let index = |id: i64| {
            entrants
                .iter()
                .position(|e| e.user_id == id && e.player.team_id == entrants[i].player.team_id)
        };
        let max_raw = entrants
            .iter()
            .enumerate()
            .filter(|(_, e)| e.player.team_id == entrants[i].player.team_id)
            .map(|(j, _)| raw[j])
            .max()
            .unwrap_or(0);
        let name = rows[i]
            .card
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let kind = kinds[i].as_deref().unwrap_or("");
        let target = targets[i].filter(|&j| j != i);
        let previous = state.previous.get(&user);
        let result: Option<(i64, String)> = match kind {
            "prophecy" => target.map(|j| {
                let rate = if raw[j] == max_raw { 20 } else { -5 };
                (
                    pct(raw[i], rate),
                    format!(
                        "预言{}原伤第一，{}，自身{rate:+}%。",
                        rows[j].nickname,
                        if rate > 0 { "成功" } else { "失败" }
                    ),
                )
            }),
            "undercover" => target
                .map(|j| {
                    let a = entrants[i].player.stats.get("assists");
                    let b = entrants[j].player.stats.get("assists");
                    let success = a.zip(b).is_some_and(|(a, b)| a.abs_diff(*b) <= 3);
                    let text = format!(
                        "接头人是{}，助攻 {} / {}，{}。",
                        rows[j].nickname,
                        a.map(ToString::to_string)
                            .unwrap_or_else(|| "未记录".into()),
                        b.map(ToString::to_string)
                            .unwrap_or_else(|| "未记录".into()),
                        if success { "双方加15%" } else { "未达成" }
                    );
                    if success {
                        changes[j] = changes[j].saturating_add(pct(raw[j], 15));
                    }
                    crate::post_game::note(&mut rows[j], text.clone());
                    Some((if success { pct(raw[i], 15) } else { 0 }, text))
                })
                .flatten(),
            "honest" => {
                let count = targets
                    .iter()
                    .enumerate()
                    .filter(|(j, t)| *j != i && **t == Some(i) && kinds[*j].is_some())
                    .count()
                    + entrants
                        .iter()
                        .enumerate()
                        .filter(|(j, e)| {
                            *j != i
                                && entrants[*j].player.team_id == entrants[i].player.team_id
                                && kinds[*j].as_deref() == Some("consorts")
                                && state.choice(e.user_id, "consorts") == Some(user)
                        })
                        .count();
                Some((
                    pct(raw[i], count as i64 * 12),
                    format!("收到 {count} 次指定，增加 {}%。", count * 12),
                ))
            }
            "consorts" => {
                if let Some((a, b)) = target
                    .zip(state.choice(user, "consorts").and_then(index))
                    .filter(|(a, b)| a != b && *b != i)
                {
                    if raw[a] != raw[b] {
                        let (winner, loser) = if raw[a] > raw[b] { (a, b) } else { (b, a) };
                        let transfer = pct(raw[i], 12).min(rows[i].adjusted_damage);
                        transfers.push((i, winner, transfer));
                        changes[loser] = changes[loser].saturating_sub(pct(raw[loser], 12));
                        story(&mut rows[loser], "coldPalace", json!(user));
                        if !fixed_scores[loser]
                            && rows[loser].adjusted_damage > 0
                            && pct(raw[loser], 12) > 0
                        {
                            penalty(&mut rows[loser], user);
                        }
                        let text = format!(
                            "{}赢得青睐，获赏 {transfer}；{}被贬入冷宫，扣12%。",
                            rows[winner].nickname, rows[loser].nickname
                        );
                        for j in [i, a, b] {
                            crate::post_game::note(&mut rows[j], text.clone());
                        }
                    } else {
                        crate::post_game::note(
                            &mut rows[i],
                            "两位妃子原伤并列，本局不赏不罚。".into(),
                        );
                    }
                }
                None
            }
            "loveHate" => {
                if let Some(j) = previous
                    .and_then(|p| p.story["coldPalace"].as_i64())
                    .and_then(index)
                {
                    let amount = pct(raw[j], 15);
                    transfers.push((j, i, amount));
                    crate::post_game::note(
                        &mut rows[j],
                        format!("因爱生恨，被{}窃取 {amount} 伤害。", entrants[i].nickname),
                    );
                    Some((0, format!("向{}讨回15%原始伤害。", rows[j].nickname)))
                } else {
                    Some((0, "上一轮皇帝未同队参赛。".into()))
                }
            }
            "regent" => state
                .previous
                .iter()
                .find(|(id, p)| **id != user && p.top)
                .and_then(|(id, _)| index(*id))
                .map(|j| {
                    let kills = entrants[j].player.stats.get("kills").copied().unwrap_or(0);
                    let rate = kills.saturating_mul(8);
                    (
                        (i128::from(raw[i]) * i128::from(rate) / 1000).min(i128::from(i64::MAX))
                            as i64,
                        format!(
                            "天子{}击杀{kills}次，增伤{:.1}%。",
                            rows[j].nickname,
                            rate as f64 / 10.0
                        ),
                    )
                }),
            "reckoning" => {
                let count = previous
                    .map(|p| {
                        p.sources
                            .iter()
                            .filter_map(|id| index(*id))
                            .filter(|&j| raw[i] > raw[j])
                            .count()
                    })
                    .unwrap_or(0);
                Some((
                    pct(raw[i], count as i64 * 10),
                    format!("清算成功 {count} 人，加 {}%。", count * 10),
                ))
            }
            "usurp" => previous
                .and_then(|p| p.story["loyalTo"].as_i64())
                .and_then(index)
                .map(|j| {
                    let rate = if raw[i] > raw[j] { 20 } else { 0 };
                    (
                        pct(raw[i], rate),
                        format!(
                            "与{}比较原伤，篡位{}，加{rate}%。",
                            rows[j].nickname,
                            if rate > 0 { "成功" } else { "失败" }
                        ),
                    )
                }),
            "eradicate" => {
                let count = previous
                    .and_then(|p| p.story["failedHunters"].as_i64())
                    .unwrap_or(0)
                    .clamp(0, 4);
                Some((
                    pct(raw[i], count * 5),
                    format!("上局 {count} 人讨伐失败，加{}%。", count * 5),
                ))
            }
            "amnesty" => state.rebel.and_then(index).map(|j| {
                changes[j] = changes[j].saturating_add(pct(raw[j], 8));
                crate::post_game::note(&mut rows[j], "获得赦免，加8%。".into());
                (pct(raw[i], 8), "赦免天下，双方各加8%。".into())
            }),
            "redPacket" => {
                let key = format!("packet-{user}");
                let mut recipients: Vec<_> = entrants
                    .iter()
                    .enumerate()
                    .filter(|(j, e)| {
                        *j != i
                            && e.player.team_id == entrants[i].player.team_id
                            && !fixed_scores[*j]
                            && state.choice(e.user_id, &key).is_some()
                    })
                    .map(|(j, _)| j)
                    .collect();
                recipients.sort_by_key(|&j| {
                    crate::hex_interactions::fixed_roll(
                        report,
                        entrants[j].user_id,
                        user,
                        "packet-order",
                    )
                });
                let mut remaining = PACKET_DAMAGE;
                for (position, &j) in recipients.iter().enumerate() {
                    let left = (recipients.len() - position) as i64;
                    let stored = state.choice(entrants[j].user_id, &key).and_then(packet_amount);
                    let amount = if let Some(amount) = stored {
                        amount
                    } else if left == 1 {
                        remaining
                    } else {
                        1 + (crate::hex_interactions::fixed_roll(
                            report,
                            entrants[j].user_id,
                            user,
                            "packet-amount",
                        ) % (2 * remaining / left).max(1) as u64) as i64
                    };
                    let amount = if stored.is_some() { amount } else { amount.min(remaining - left + 1) };
                    remaining -= amount;
                    changes[j] = changes[j].saturating_add(amount);
                    crate::post_game::note(
                        &mut rows[j],
                        format!("领取{}的红包，获得 {amount} 伤害。", entrants[i].nickname),
                    );
                }
                Some((
                    recipients.len() as i64 * 4000,
                    format!(
                        "{}人领取红包，增加{}伤害。",
                        recipients.len(),
                        recipients.len() * 4000
                    ),
                ))
            }
            "extermination" | "oldEnemies" | "revenge" | "softTarget" => {
                let stats = &entrants[i].player.stats;
                let enemies: Vec<_> = report
                    .players
                    .iter()
                    .filter(|p| p.team_id != entrants[i].player.team_id)
                    .collect();
                let verified =
                    stats.get("hexKillBreakdownVerified") == Some(&1) && enemies.len() == 5;
                let count = |enemy: &crate::matches::Player| {
                    stats
                        .get(&format!("hexKillsAgainst{}", enemy.participant_id))
                        .copied()
                        .unwrap_or(0)
                };
                if !verified || kind == "revenge" && stats.get("hexRevengeCount").is_none() {
                    Some((0, "这局缺少完整击杀记录，无法计算加成。".into()))
                } else if kind == "softTarget" {
                    if enemies.iter().any(|p| p.stats.get(DAMAGE).is_none_or(|&d| d < 0)) {
                        Some((0, "敌方原始伤害记录不全，无法确认最低者。".into()))
                    } else {
                        let minimum = enemies.iter().map(|p| p.stats[DAMAGE]).min().unwrap();
                        let targets: Vec<_> = enemies.iter().filter(|p| p.stats[DAMAGE] == minimum).collect();
                        let kills = targets.iter().map(|p| count(p)).fold(0_i64, i64::saturating_add);
                        let rate = kills.saturating_mul(3);
                        let names = targets.iter().map(|p| p.game_name.as_str()).collect::<Vec<_>>().join("、");
                        Some((pct(raw[i], rate), format!("敌方原伤最低为{names}（{minimum}），亲手击杀{kills}次，增伤{rate}%。")))
                    }
                } else {
                    let rate = match kind {
                        "extermination" => enemies
                            .iter()
                            .map(|p| count(p))
                            .min()
                            .unwrap_or(0)
                            .saturating_mul(8),
                        "oldEnemies" => enemies
                            .iter()
                            .filter(|p| {
                                previous.is_some_and(|old| old.enemies.contains(&p.champion_id))
                            })
                            .map(|p| count(p))
                            .fold(0_i64, i64::saturating_add)
                            .saturating_mul(3),
                        "revenge" => stats
                            .get("hexRevengeCount")
                            .copied()
                            .unwrap_or(0)
                            .saturating_sub(4)
                            .max(0)
                            .saturating_mul(3),
                        _ => unreachable!(),
                    };
                    Some((pct(raw[i], rate), format!("{name}达成增幅 {rate}%。")))
                }
            }
            _ => None,
        };
        if let Some((amount, text)) = result {
            changes[i] = changes[i].saturating_add(amount);
            crate::post_game::note(&mut rows[i], text);
        }
    }
    for ((row, change), fixed) in rows.iter_mut().zip(changes).zip(&fixed_scores) {
        if !fixed {
            row.adjusted_damage = row.adjusted_damage.saturating_add(change).max(0);
        } else if change != 0 {
            crate::post_game::note(row, "本局按上局伤害的一半结算，队友的增减伤不计入。".into());
        }
    }
    transfers.retain(|(from, to, _)| !fixed_scores[*from] && !fixed_scores[*to]);
    let balances: Vec<_> = rows.iter().map(|row| row.adjusted_damage).collect();
    let mut transfer_changes = vec![0_i128; rows.len()];
    for source in 0..rows.len() {
        let offers: Vec<_> = transfers
            .iter()
            .filter(|(from, _, _)| *from == source)
            .map(|(_, to, amount)| (*to, *amount))
            .collect();
        for (target, amount) in crate::hex_interactions::allocate(&offers, balances[source], rows) {
            let amount = amount.min(
                (i128::from(i64::MAX) - i128::from(balances[target]) - transfer_changes[target])
                    .max(0)
                    .min(i128::from(i64::MAX)) as i64,
            );
            transfer_changes[source] -= i128::from(amount);
            transfer_changes[target] += i128::from(amount);
            if amount > 0 {
                penalty(&mut rows[source], entrants[target].user_id);
            }
            let text = format!(
                "{}向{}实际转移 {amount} 伤害。",
                rows[source].nickname, rows[target].nickname
            );
            crate::post_game::note(&mut rows[source], text.clone());
            crate::post_game::note(&mut rows[target], text);
        }
    }
    for (row, delta) in rows.iter_mut().zip(transfer_changes) {
        row.adjusted_damage =
            (i128::from(row.adjusted_damage) + delta).clamp(0, i128::from(i64::MAX)) as i64;
    }
    if let Some(crate::city::City::Adventure(event)) = city {
        if entrants
            .iter()
            .all(|e| e.player.team_id == entrants[0].player.team_id)
        {
            settle_city(event, report, entrants, rows, state);
        }
    }
}

pub(crate) fn regent_bonus(entrants: &[Entrant<'_>], rows: &mut [ResultRow], state: &State) {
    let highest = rows
        .iter()
        .filter(|r| !r.excluded_from_ranking)
        .map(ResultRow::rank_key)
        .max();
    let leaders: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.excluded_from_ranking && Some(r.rank_key()) == highest)
        .map(|(i, _)| entrants[i].user_id)
        .collect();
    for (entrant, row) in entrants.iter().zip(rows) {
        if row.card_disabled || row.card.as_ref().and_then(variant) != Some("regent") {
            continue;
        }
        let crowned = state
            .previous
            .iter()
            .any(|(id, p)| *id != entrant.user_id && p.top && leaders.contains(id));
        if crowned {
            let before = row.adjusted_damage;
            add(
                row,
                pct(row.original_damage, 5),
                "天子再次夺冠，额外增加自身原伤的5%。".into(),
            );
            row.post_game
                .get_or_insert_with(Default::default)
                .late_bonus = Some(row.adjusted_damage - before);
        }
    }
}

fn settle_city(
    event: Event,
    report: &MatchReport,
    entrants: &[Entrant<'_>],
    rows: &mut [ResultRow],
    state: &State,
) {
    let index = |id| entrants.iter().position(|e| e.user_id == id);
    let before: Vec<_> = rows.iter().map(|r| r.adjusted_damage).collect();
    let mut changes = vec![0_i64; rows.len()];
    let mut messages = vec![String::new(); rows.len()];
    let mut details = vec![Value::Null; rows.len()];
    match event {
        Event::OnePiece => {
            let greedy: Vec<_> = entrants
                .iter()
                .enumerate()
                .filter(|(_, e)| state.choice(e.user_id, "treasure") == Some(1))
                .map(|(i, _)| i)
                .collect();
            let contested = greedy.len() >= if state.share_contested_treasure { 2 } else { 3 };
            let recipients = if !contested && !greedy.is_empty() {
                greedy.clone()
            } else if state.share_contested_treasure || !contested {
                (0..rows.len()).filter(|i| !greedy.contains(i)).collect()
            } else {
                Vec::new()
            };
            for (position, &i) in recipients.iter().enumerate() {
                changes[i] = 20000 / recipients.len() as i64
                    + i64::from(position < (20000 % recipients.len() as i64) as usize);
            }
            if contested {
                for &i in &greedy {
                    changes[i] = -pct(before[i], 5);
                }
            }
            let names = greedy
                .iter()
                .map(|&i| rows[i].nickname.as_str())
                .collect::<Vec<_>>()
                .join("、");
            for i in 0..rows.len() {
                if state.share_contested_treasure {
                    let greedy_choice = greedy.contains(&i);
                    let automatic = state.choice(entrants[i].user_id, "treasure").is_none();
                    let outcome = match greedy.len() {
                        0 => "全员平分".to_owned(),
                        1 => format!("{names} 独得宝藏"),
                        _ if recipients.is_empty() => "全员独吞，宝藏沉海，所有人扣5%".to_owned(),
                        _ => format!("{}人争抢，各扣5%，其余{}人平分宝藏", greedy.len(), recipients.len()),
                    };
                    let choice = if automatic { "超时平分" } else if greedy_choice { "独吞" } else { "平分" };
                    messages[i] = format!("{choice} · {outcome}，本次{:+}伤害。", changes[i]);
                    details[i] = json!({"kind":"onePiece","greedy":greedy_choice,"automatic":automatic,
                        "claimants":greedy.len(), "recipients":recipients.len(), "contested":contested});
                    continue;
                }
                messages[i] = format!(
                    "独吞者{}；宝藏{}。本次{:+}伤害。有人满载而归，有人葬身大海。",
                    if names.is_empty() { "无人" } else { &names },
                    if greedy.len() < 3 {
                        "已分配"
                    } else {
                        "沉入大海"
                    },
                    changes[i]
                );
            }
        }
        Event::Banquet => {
            let complete = state.ring.len() >= 3 && state.ring.len() == rows.len()
                && state.ring.iter().collect::<std::collections::BTreeSet<_>>().len() == rows.len()
                && state.ring.iter().all(|id| index(*id).is_some());
            if !complete {
                messages.fill("敬酒成员未完整同队参赛，本局酒杯不加不扣。".into());
                details.fill(json!({"kind":"banquet","complete":false}));
            } else {
                let mut rates = vec![0; rows.len()];
                let mut cups = vec![Vec::new(); rows.len()];
                for (i, entrant) in entrants.iter().enumerate() {
                    let j = index(state.ring_next(entrant.user_id).expect("complete ring")).expect("complete participants");
                    let offered = state.choice(entrant.user_id,"toast").unwrap_or_else(||state.random_bit(entrant.user_id,10));
                    let swap = state.choice(entrants[j].user_id,"swap").unwrap_or_else(||state.random_bit(entrants[j].user_id,20));
                    let received = if swap == 1 { 1-offered } else { offered };
                    for (who,wine,label) in [(j,received,format!("收到{}的酒",rows[i].nickname)),(i,1-received,format!("敬给{}后留下的酒",rows[j].nickname))] {
                        let rate=if wine==1 {8}else{-4};rates[who]+=rate;
                        cups[who].push(json!({"label":label,"wine":if wine==1 {"美酒"}else{"毒酒"},"percent":rate,
                            "received":who==j,"fromNickname":rows[i].nickname,
                            "seat":state.ring.iter().position(|id| *id==entrant.user_id),
                            "offeredWine":if offered==1 {"美酒"}else{"毒酒"},"swapped":swap==1,"decisionBy":rows[j].nickname,
                            "toastAutomatic":state.choice(entrant.user_id,"toast").is_none(),"swapAutomatic":state.choice(entrants[j].user_id,"swap").is_none()}));
                    }
                }
                for i in 0..rows.len() {
                    changes[i]=pct(before[i],rates[i]);
                    let good=cups[i].iter().filter(|cup|cup["wine"]=="美酒").count();
                    messages[i]=format!("喝到{good}杯美酒、{}杯毒酒，合计{:+}%，本次{:+}伤害。",2-good,rates[i],changes[i]);
                    details[i]=json!({"kind":"banquet","complete":true,"cups":cups[i],"percent":rates[i]});
                }
            }
        }
        Event::Treasury => {
            const RELIEF_CAP: i64 = 6000;
            let gold: Option<Vec<i64>> = entrants.iter().map(|e| {
                e.player.stats.get("goldEarned").copied().filter(|&v| v >= 0)
            }).collect();
            if let Some(gold) = gold.filter(|g| !g.is_empty()) {
                // Freeze both averages before paying anyone, regardless of seat order.
                let average = |values: &[i64]| {
                    (values.iter().map(|&v| i128::from(v)).sum::<i128>() / values.len() as i128) as i64
                };
                let average_gold = average(&gold);
                let average_damage = average(&before);
                for (i, &amount) in gold.iter().enumerate() {
                    let gold_gap = (average_gold - amount).max(0);
                    let damage_gap = (average_damage - before[i]).max(0);
                    let prize = gold_gap.min(damage_gap).min(RELIEF_CAP);
                    changes[i] = prize;
                    messages[i] = if damage_gap == 0 {
                        "伤害已达到队内平均值，无需补助。".into()
                    } else if gold_gap == 0 {
                        "金币已达到队内平均值，无需补助。".into()
                    } else {
                        format!("金币比队内平均少{gold_gap}，伤害差{damage_gap}，国库补助 +{prize} 伤害。")
                    };
                    details[i] = json!({"kind":"treasury", "complete":true, "gold":amount,
                        "averageGold":average_gold, "averageDamage":average_damage,
                        "goldGap":gold_gap, "damageGap":damage_gap, "prize":prize});
                }
            } else {
                messages.fill("金币数据不全，本局不发放国库补助。".into());
                details.fill(json!({"kind":"treasury","complete":false}));
            }
        }
        Event::Tournament => {
            let mut wins=vec![0;rows.len()];
            let mut contests=vec![Vec::new();rows.len()];
            for field in &state.sports {
                let values:Option<Vec<i64>>=entrants.iter().map(|e|e.player.stats.get(field).copied()).collect();
                let Some(values)=values else {
                    for i in 0..rows.len(){
                        messages[i].push_str(&format!("{}数据不全，该项不发奖。",metric(field)));
                        contests[i].push(json!({"metric":field,"label":metric(field),"status":"missing","value":entrants[i].player.stats.get(field),"prize":0}));
                    }
                    continue;
                };
                let highest=*values.iter().max().expect("nonempty entrants");
                let mut winners:Vec<_>=(0..values.len()).filter(|&i|values[i]==highest).collect();
                // Preserve all 4,000 points; a tied remainder goes by stable match seat.
                winners.sort_by_key(|&i|entrants[i].player.participant_id);
                let names:Vec<_>=winners.iter().map(|&i|rows[i].nickname.clone()).collect();
                for i in 0..rows.len(){
                    let place=winners.iter().position(|&winner|winner==i);
                    let prize=place.map(|position|4000/winners.len() as i64+i64::from(position<4000%winners.len())).unwrap_or(0);
                    changes[i]+=prize;
                    if place.is_some()&&winners.len()==1{wins[i]+=1;}
                    let status=if place.is_none(){"notWinner"}else if winners.len()==1{"winner"}else{"tied"};
                    contests[i].push(json!({"metric":field,"label":metric(field),"value":values[i],"highest":highest,"winners":names,"prize":prize,"status":status}));
                }
            }
            for i in 0..rows.len(){
                let sweep=if wins[i]==3 {4000}else{0};
                changes[i]+=sweep;
                let prizes=contests[i].iter().filter(|c|c["prize"].as_i64().unwrap_or(0)>0).count();
                let missing=contests[i].iter().filter(|c|c["status"]=="missing").count();
                messages[i]=format!("{}项获奖，比赛奖励共+{}伤害。",prizes,changes[i]);
                if sweep>0{messages[i].push_str("含独占三冠奖励4000。");}
                if missing>0{messages[i].push_str(&format!("{missing}项数据不全未发奖。"));}
                if state.sports.is_empty(){messages[i]="未记录比赛项目，本局不发奖。".into();}
                details[i]=json!({"kind":"tournament","contests":contests[i],"sweepBonus":sweep});
            }
        }
        Event::Emperor => {
            let emperor_id=state.emperor.or_else(||state.previous.iter().find(|(_,p)|p.top).map(|(&id,_)|id));
            if let Some(emperor)=emperor_id.and_then(index){
                let challengers:Vec<_>=(0..rows.len()).filter(|&i|i!=emperor&&rows[i].original_damage>rows[emperor].original_damage).collect();
                let names:Vec<_>=challengers.iter().map(|&i|rows[i].nickname.clone()).collect();
                for i in 0..rows.len(){
                    let rate=if i==emperor{15-challengers.len() as i64*5}else if challengers.contains(&i){8}else{0};
                    changes[i]=pct(before[i],rate);
                    messages[i]=if i==emperor{format!("{}人原伤超过你，皇帝加成 15% − {} × 5% = {rate:+}%。",challengers.len(),challengers.len())}
                        else{format!("你的原伤 {}，皇帝{}原伤 {}；{}。",rows[i].original_damage,rows[emperor].nickname,rows[emperor].original_damage,
                            if rate==8{"超过皇帝，增加8%"}else if rows[i].original_damage==rows[emperor].original_damage{"与皇帝持平，不加不扣"}else{"未超过皇帝，不加不扣"})};
                    details[i]=json!({"kind":"emperor","complete":true,"emperorNickname":rows[emperor].nickname,"emperorRaw":rows[emperor].original_damage,
                        "raw":rows[i].original_damage,"percent":rate,"role":if i==emperor{"emperor"}else{"challenger"},"challengers":names});
                }
            }else{
                messages.fill("皇帝未同队参赛，本局功高震主不加不扣。".into());
                details.fill(json!({"kind":"emperor","complete":false}));
            }
        }
        Event::Rebellion => {
            if let Some((a, b)) = state
                .emperor
                .and_then(index)
                .zip(state.rebel.and_then(index))
            {
                let winner = rows[a].original_damage.cmp(&rows[b].original_damage);
                for i in 0..rows.len() {
                    let faction = if i == a {
                        0
                    } else if i == b {
                        1
                    } else {
                        state.choice(entrants[i].user_id, "faction").unwrap_or(0)
                    };
                    let won = if faction == 0 {
                        winner.is_gt()
                    } else {
                        winner.is_lt()
                    };
                    if won {
                        changes[i] = pct(before[i], 12);
                    }
                    messages[i] = format!(
                        "拥护{}，{}。",
                        if faction == 0 {
                            &rows[a].nickname
                        } else {
                            &rows[b].nickname
                        },
                        if won {
                            "阵营获胜，加12%"
                        } else if winner.is_eq() {
                            "两方平局"
                        } else {
                            "阵营落败"
                        }
                    );
                }
            }
        }
        Event::DeathBook => {
            for (i, e) in entrants.iter().enumerate() {
                let Some(task) = state.tasks.get(&e.user_id).map(String::as_str) else {
                    messages[i] = "本局未记录生死簿任务，不计算城邦加成。".into();
                    continue;
                };
                let stat = |key: &str| e.player.stats.get(key).copied().unwrap_or(0);
                let counts: Vec<_> = report
                    .players
                    .iter()
                    .filter(|p| p.team_id != e.player.team_id)
                    .map(|p| stat(&format!("hexKillsAgainst{}", p.participant_id)))
                    .collect();
                let Some((name, rate)) = task_details(task) else { continue };
                let (progress, goal, complete) = match task {
                    "allOnce" | "allTwice" => {
                        let minimum = if task == "allOnce" { 1 } else { 2 };
                        (counts.iter().filter(|&&n| n >= minimum).count() as i64, 5,
                            stat("hexKillBreakdownVerified") == 1 && counts.len() == 5)
                    }
                    "triple" => (["tripleKills", "quadraKills", "pentaKills"].iter().map(|key| stat(key)).max().unwrap_or(0), 1, true),
                    "spree" => (stat("largestKillingSpree"), 5, true), // 已发出的旧任务
                    "participation" => (stat("kills").saturating_add(stat("assists")), 15, true),
                    "firsts" => (i64::from(stat("firstBloodKill") > 0 || stat("firstBloodAssist") > 0)
                        + i64::from(stat("firstTowerKill") > 0 || stat("firstTowerAssist") > 0), 2, true),
                    "assists" => (stat("assists"), 30, true),
                    _ => continue,
                };
                let success = complete && progress >= goal;
                if success {
                    changes[i] = pct(before[i], rate);
                }
                let status = if !complete { "缺少完整击杀记录" } else if success { "已完成" } else { "未完成" };
                let awarded = if success { rate } else { 0 };
                messages[i] = format!("{name} · {status}，增伤{awarded}%。");
                details[i] = json!({"kind":"deathBook", "task":name, "complete":complete,
                    "progress":progress, "goal":goal, "success":success, "bonus":rate, "percent":awarded});
            }
        }
        Event::Shuffle => {
            for (i, entrant) in entrants.iter().enumerate() {
                if let Some(transfer) = state.transfers.iter().find(|t| t.user_id == entrant.user_id) {
                    messages[i] = format!("换牌已生效：{} → {}，按收到的海克斯结算。", transfer.original_card.name, transfer.received_card.name);
                    story(&mut rows[i], "shuffleTransfer", json!(transfer));
                } else {
                    messages[i] = if state.shuffled {
                        "已完成换牌，按收到的海克斯结算；旧记录缺少传递明细。".to_owned()
                    } else {
                        "本局未完成换牌，按原选海克斯结算。".to_owned()
                    };
                }
            }
        },
    }
    for i in 0..rows.len() {
        rows[i].pre_city_damage = Some(before[i]);
        rows[i].city_adjustment = Some(crate::city::CityAdjustment::Adventure {
            text: messages[i].clone(),
        });
        if details[i].is_object() {
            details[i]["summary"]=json!(messages[i]);
            details[i]["beforeDamage"]=json!(before[i]);
            details[i]["change"]=json!(changes[i]);
            story(&mut rows[i],"cityResult",details[i].clone());
        }
        add(&mut rows[i], changes[i], messages[i].clone());
    }
}

fn metric(key: &str) -> &str {
    match key {
        "kills" => "击杀",
        "assists" => "助攻",
        "totalDamageTaken" => "承伤",
        "totalHeal" => "治疗",
        "timeCCingOthers" => "控制",
        "goldEarned" => "金币",
        "largestCriticalStrike" => "最高暴击",
        _ => key,
    }
}
fn task_details(key: &str) -> Option<(&'static str, i64)> {
    Some(match key {
        "participation" => ("击杀与助攻合计15次", 6),
        "allOnce" => ("亲手击杀敌方每人一次", 12),
        "triple" => ("完成一次三杀", 16),
        "spree" => ("连续击杀五人", 12),
        "firsts" => ("参与一血和一塔", 18),
        "allTwice" => ("亲手击杀敌方每人两次", 22),
        "assists" => ("达到30次助攻", 10),
        _ => return None,
    })
}

impl Event {
    pub(crate) fn parse(id: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(id.to_owned())).ok()
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::OnePiece => "onePiece",
            Self::Banquet => "banquet",
            Self::Treasury => "treasury",
            Self::Tournament => "tournament",
            Self::Emperor => "emperor",
            Self::DeathBook => "deathBook",
            Self::Shuffle => "shuffle",
            Self::Rebellion => "rebellion",
        }
    }

    pub(crate) fn eligible(self, participants: i64) -> bool {
        participants
            >= match self {
                Self::OnePiece | Self::Banquet | Self::Rebellion => 3,
                _ => 2,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        city::City, draft::LockedHand, round_effects::RoundExtras, settlement::settle_with_extras,
    };

    fn report() -> MatchReport {
        serde_json::from_value(json!({
            "roomCode":"ABCDEF", "platformId":"HN1", "gameId":"991", "startedAt":1000000,
            "gameDuration":900, "gameMode":"KIWI", "mapId":12, "queueId":2400,
            "players": (1..=10).map(|id| json!({
                "participantId":id, "puuid":format!("puuid-{id}"), "gameName":format!("玩家{id}"),
                "championId":id, "teamId":if id<=5 {100} else {200},
                "stats":{"totalDamageDealtToChampions":id*10000, "kills":10, "deaths":5, "assists":30,
                    "goldEarned":18000, "hexKillBreakdownVerified":1,
                    "hexKillsAgainst6":2, "hexKillsAgainst7":2, "hexKillsAgainst8":2, "hexKillsAgainst9":2, "hexKillsAgainst10":2,
                    "hexRevengeCount":5, "totalHeal":10000, "totalDamageTaken":20000, "timeCCingOthers":10,"largestCriticalStrike":1000}
            })).collect::<Vec<_>>()
        })).unwrap()
    }

    fn score(
        game: &MatchReport,
        count: usize,
        city: Option<Event>,
        state: State,
        choices: &[(i64, &str, Option<i64>)],
    ) -> Value {
        let hands: Vec<_> = choices
            .iter()
            .map(|&(user, kind, target)| LockedHand {
                user_id: user,
                card_id: if kind == "rebelHunt" {
                    crate::draft::REBEL_HUNT_ID.into()
                } else {
                    format!("adventure_{kind}")
                },
                automatic: false,
                target_user_id: target,
                predicted_damage: None,
                puuid_at_deal: None,
                card_json: None,
            })
            .collect();
        let entrants: Vec<_> = game
            .players
            .iter()
            .take(count)
            .map(|player| Entrant {
                player,
                nickname: player.game_name.clone(),
                user_id: player.participant_id,
                hand: hands.iter().find(|h| h.user_id == player.participant_id),
                previous_damage: None,
            })
            .collect();
        serde_json::to_value(
            settle_with_extras(
                game,
                &entrants,
                &Default::default(),
                city.map(City::Adventure),
                &RoundExtras {
                    adventure: state,
                    ..Default::default()
                },
            )
            .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn contested_treasure_goes_to_sharers_in_every_room_size() {
        let game = report();
        for count in 3..=5 {
            for mask in 0_usize..1 << count {
                let mut state = State { share_contested_treasure: true, ..Default::default() };
                for i in 0..count {
                    let choice = (mask >> i) & 1;
                    if i != 0 || choice == 1 {
                        state.choices.entry(i as i64 + 1).or_default().insert("treasure".into(), choice as i64);
                    }
                }
                let result = score(&game, count, Some(Event::OnePiece), state, &[]);
                let greedy = mask.count_ones() as usize;
                let mut prizes = 0;
                for i in 0..count {
                    let row = &result["players"][i];
                    let info = &row["postGame"]["story"]["cityResult"];
                    let took = mask & (1 << i) != 0;
                    assert_eq!(info["greedy"], took);
                    assert_eq!(info["automatic"], i == 0 && !took);
                    let raw = (i as i64 + 1) * 10000;
                    let delta = row["adjustedDamage"].as_i64().unwrap() - raw;
                    if greedy >= 2 && took {
                        assert_eq!(delta, -raw / 20);
                    } else if greedy == 1 {
                        assert_eq!(delta, if took { 20000 } else { 0 });
                    } else {
                        assert!((delta - 20000 / (count - greedy) as i64).abs() <= 1);
                    }
                    prizes += delta.max(0);
                }
                assert_eq!(prizes, if greedy == count { 0 } else { 20000 });
            }
        }
    }

    #[test]
    fn treasure_conserves_twenty_thousand_and_penalizes_three_greedy_players() {
        let game = report();
        for greedy in 0..=4 {
            let mut state = State::default();
            for user in 1..=greedy {
                state
                    .choices
                    .entry(user)
                    .or_default()
                    .insert("treasure".into(), 1);
            }
            let result = score(&game, 4, Some(Event::OnePiece), state, &[]);
            let rows = result["players"].as_array().unwrap();
            let change: i64 = rows
                .iter()
                .map(|r| {
                    r["adjustedDamage"].as_i64().unwrap() - r["originalDamage"].as_i64().unwrap()
                })
                .sum();
            assert_eq!(
                change,
                if greedy < 3 {
                    20000
                } else {
                    -(1..=greedy).sum::<i64>() * 500
                }
            );
            if greedy == 1 {
                assert_eq!(rows[0]["adjustedDamage"], 30000);
            }
            if greedy == 2 {
                assert_eq!(rows[0]["adjustedDamage"], 20000);
                assert_eq!(rows[1]["adjustedDamage"], 30000);
            }
        }
    }

    #[test]
    fn banquet_always_assigns_two_cups_and_keeps_every_cup_once() {
        let mut game = report();
        for player in &mut game.players {
            player.stats.insert(DAMAGE.into(), 10000);
        }
        for mask in 0..64 {
            let mut state = State {
                members: vec![1, 2, 3],
                ring: vec![2, 1, 3],
                ..Default::default()
            };
            for i in 0..3 {
                state.choices.insert(
                    i + 1,
                    BTreeMap::from([
                        ("toast".into(), (mask >> i) & 1),
                        ("swap".into(), (mask >> (i + 3)) & 1),
                    ]),
                );
            }
            let result = score(&game, 3, Some(Event::Banquet), state, &[]);
            let values: Vec<_> = result["players"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["adjustedDamage"].as_i64().unwrap())
                .collect();
            assert!(values.iter().all(|v| [9200, 10400, 11600].contains(v)));
            assert_eq!(values.iter().sum::<i64>(), 31200);
        }
    }

    #[test]
    fn consorts_transfer_and_cold_palace_persist_for_next_round() {
        let state = State {
            choices: BTreeMap::from([(1, BTreeMap::from([("consorts".into(), 3)]))]),
            ..Default::default()
        };
        let result = score(&report(), 3, None, state, &[(1, "consorts", Some(2))]);
        assert_eq!(result["players"][0]["adjustedDamage"], 8800);
        assert_eq!(result["players"][1]["adjustedDamage"], 17600);
        assert_eq!(result["players"][2]["adjustedDamage"], 31200);
        assert_eq!(result["players"][1]["postGame"]["story"]["coldPalace"], 1);
        let previous = Previous {
            story: json!({"coldPalace":1}),
            ..Default::default()
        };
        let state = State {
            members: vec![1, 2, 3],
            previous: BTreeMap::from([(2, previous)]),
            ..Default::default()
        };
        assert_eq!(state.earned(2), Some("loveHate"));
        let next = score(&report(), 3, None, state, &[(2, "loveHate", None)]);
        assert_eq!(next["players"][0]["adjustedDamage"], 8500);
        assert_eq!(next["players"][1]["adjustedDamage"], 21500);
    }

    #[test]
    fn packets_pay_exactly_ten_thousand_and_record_each_claim_once() {
        let mut state = State::default();
        for user in [2, 3, 4] {
            state
                .choices
                .insert(user, BTreeMap::from([("packet-1".into(), 1)]));
        }
        let result = score(&report(), 4, None, state.clone(), &[(1, "redPacket", None)]);
        let rows = result["players"].as_array().unwrap();
        assert_eq!(rows[0]["adjustedDamage"], 22000);
        let receipts: i64 = rows[1..]
            .iter()
            .map(|r| r["adjustedDamage"].as_i64().unwrap() - r["originalDamage"].as_i64().unwrap())
            .sum();
        assert_eq!(receipts, 10000);
        assert_eq!(
            result,
            score(&report(), 4, None, state, &[(1, "redPacket", None)])
        );
    }

    #[test]
    fn kill_cards_use_verified_counts_and_revenge_starts_at_fifth() {
        for (kind, expected) in [("extermination", 11600), ("revenge", 10300)] {
            assert_eq!(
                score(&report(), 3, None, State::default(), &[(1, kind, None)])["players"][0]
                    ["adjustedDamage"],
                expected
            );
            let mut missing = report();
            missing.players[0].stats.remove("hexKillBreakdownVerified");
            assert_eq!(
                score(&missing, 3, None, State::default(), &[(1, kind, None)])["players"][0]
                    ["adjustedDamage"],
                10000
            );
        }
        let soft_score = |game: &MatchReport| score(game, 3, None, State::default(), &[(1, "softTarget", None)])["players"][0]["adjustedDamage"].clone();
        let mut game = report();
        assert_eq!(soft_score(&game), 10600);
        game.players[6].stats.insert(DAMAGE.into(), 60000);
        assert_eq!(soft_score(&game), 11200);
        game.players[0].stats.remove("hexKillBreakdownVerified");
        assert_eq!(soft_score(&game), 10000);
        let mut incomplete = report();
        assert!(incomplete.valid());
        incomplete.players[9].stats.remove(DAMAGE);
        assert!(!incomplete.valid());
    }

    #[test]
    fn death_book_awards_by_difficulty_and_checks_the_kill_log() {
        let mut game = report();
        let mut state = State::default();
        state.tasks.insert(1, "participation".into());
        state.tasks.insert(2, "allTwice".into());
        state.tasks.insert(3, "triple".into());
        game.players[2].stats.insert("quadraKills".into(), 1);
        let result = score(&game, 3, Some(Event::DeathBook), state.clone(), &[]);
        for (index, expected) in [10600, 24400, 34800].into_iter().enumerate() {
            assert_eq!(result["players"][index]["adjustedDamage"], expected);
        }
        game.players[1].stats.remove("hexKillBreakdownVerified");
        let result = score(&game, 3, Some(Event::DeathBook), state, &[]);
        assert_eq!(result["players"][1]["adjustedDamage"], 20000);
        assert_eq!(result["players"][1]["postGame"]["story"]["cityResult"]["complete"], false);
    }

    #[test]
    fn tasks_are_distinct_and_deterministic() {
        let champions = BTreeMap::from([(1, 16), (2, 22), (3, 54), (4, 0), (5, 103)]);
        let tasks = assign_tasks(&champions, 21);
        assert!(tasks.values().all(|key| !matches!(key.as_str(), "spree" | "quadra" | "penta")));
        assert_eq!(tasks, assign_tasks(&champions, 21));
        assert_eq!(
            tasks
                .values()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            5
        );
    }

    #[tokio::test]
    async fn secret_choices_are_private_idempotent_and_reject_wrong_room_or_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("adventures.sqlite"))
            .await
            .unwrap();
        let mut users = Vec::new();
        for i in 0..4 {
            users.push(
                store
                    .register(&format!("sailor{i}"), &format!("玩家{i}"), "test")
                    .await
                    .unwrap()
                    .id,
            );
        }
        store.create_room(users[0]).await.unwrap();
        let (room, code): (i64, String) =
            sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
                .bind(users[0])
                .fetch_one(&store.0)
                .await
                .unwrap();
        for user in &users[1..3] {
            store.join_room(*user, &code).await.unwrap();
        }
        let mut tx = store.room_write().await.unwrap();
        sqlx::query("UPDATE city_settings SET enabled=(id='onePiece'),probability=CASE WHEN id='onePiece' THEN 100 ELSE probability END").execute(&mut *tx).await.unwrap();
        let round = crate::draft::deal_round(&mut tx, room, users[..3].to_vec(), None, false)
            .await
            .unwrap();
        let mut state = load(&mut tx, round).await.unwrap();
        assert_eq!(state.deadline_at - state.started_at, 72000);
        assert!(state.share_contested_treasure);
        state.started_at -= 13000;
        save(&mut tx, &state).await.unwrap();
        tx.commit().await.unwrap();
        let action = |choice| Action {
            round_id: round,
            action: "treasure".into(),
            choice,
        };
        store.adventure_action(users[0], action(1)).await.unwrap();
        store.adventure_action(users[0], action(0)).await.unwrap();
        assert!(store.adventure_action(users[3], action(1)).await.is_err());
        let mut connection = store.0.acquire().await.unwrap();
        assert_eq!(
            view(&mut connection, round, users[0], true).await.unwrap()["own"]["treasure"],
            1
        );
        assert!(view(&mut connection, round, users[1], true).await.unwrap()["own"].is_null());
        sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
            .bind(now() - 1)
            .bind(round)
            .execute(&mut *connection)
            .await
            .unwrap();
        drop(connection);
        assert!(store.adventure_action(users[1], action(1)).await.is_err());
    }

    #[tokio::test]
    async fn missing_champions_still_publish_tasks_and_packet_claims_are_final() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("adventure-live.sqlite")).await.unwrap();
        let mut users = Vec::new();
        for index in 1..=4 {
            let name = format!("task_player_{index}");
            users.push(store.register(&name, &name, "test").await.unwrap().id);
        }
        let (sender, teammate, late, outsider) = (users[0], users[1], users[2], users[3]);
        store.create_room(sender).await.unwrap();
        let (room, code): (i64, String) = sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
            .bind(sender).fetch_one(&store.0).await.unwrap();
        store.join_room(teammate, &code).await.unwrap();
        store.join_room(late, &code).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        sqlx::query("UPDATE city_settings SET enabled=(id='deathBook'),probability=100 WHERE id='deathBook' OR enabled=1")
            .execute(&mut *tx).await.unwrap();
        let round = crate::draft::deal_round(&mut tx, room, users[..3].to_vec(), None, false).await.unwrap();
        let mut state = load(&mut tx, round).await.unwrap();
        publish_room_tasks(&mut tx, room).await.unwrap();
        assert!(load(&mut tx, round).await.unwrap().tasks.is_empty());
        state.started_at -= TASK_SYNC_GRACE_MS;
        save(&mut tx, &state).await.unwrap();
        tx.commit().await.unwrap();
        publish_due_tasks(&store).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        let visible = view(&mut tx, round, sender, true).await.unwrap();
        assert_eq!(visible["tasks"].as_object().unwrap().len(), 3);
        assert_eq!(visible["tasks"], view(&mut tx, round, teammate, true).await.unwrap()["tasks"]);
        let lock = now();
        sqlx::query("UPDATE hex_hands SET cards=json_set(cards,'$[6]','adventure_redPacket'),selected_slot=3,locked_at=? WHERE round_id=? AND user_id=?")
            .bind(lock).bind(round).bind(sender).execute(&mut *tx).await.unwrap();
        sqlx::query("UPDATE hex_rounds SET deadline_at=? WHERE id=?")
            .bind(lock - 1).bind(round).execute(&mut *tx).await.unwrap();
        assert!(view(&mut tx, round, outsider, true).await.unwrap()["packets"].as_array().unwrap().is_empty());
        tx.commit().await.unwrap();
        let claim = || Action { round_id: round, action: format!("packet-{sender}"), choice: 1 };
        assert!(store.adventure_action(sender, claim()).await.is_err());
        assert!(store.adventure_action(outsider, claim()).await.is_err());
        store.adventure_action(teammate, claim()).await.unwrap();
        store.adventure_action(teammate, claim()).await.unwrap();
        let mut tx = store.room_write().await.unwrap();
        let visible = view(&mut tx, round, teammate, true).await.unwrap();
        let claims = visible["packets"][0]["claims"].as_object().unwrap();
        assert_eq!(claims.len(), 1);
        let amount = claims[&teammate.to_string()].as_i64().unwrap();
        let state = load(&mut tx, round).await.unwrap();
        let shares = packet_shares(&state, sender);
        assert_eq!(shares.values().sum::<i64>(), PACKET_DAMAGE);
        assert_eq!(shares[&teammate], amount);
        let mut scoring = State::default();
        scoring.choices.insert(2, BTreeMap::from([("packet-1".to_owned(), -amount)]));
        let result = score(&report(), 3, None, scoring, &[(1, "redPacket", None)]);
        assert_eq!(result["players"][0]["adjustedDamage"], 14_000);
        assert_eq!(result["players"][1]["adjustedDamage"], 20_000 + amount);
        sqlx::query("UPDATE hex_hands SET locked_at=? WHERE round_id=? AND user_id=?")
            .bind(lock - PACKET_CLAIM_MS - 1).bind(round).bind(sender).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
        assert!(store.adventure_action(late, claim()).await.is_err());
    }

    #[test]
    fn new_effects_reject_enemy_targets_and_extreme_kill_counts_remain_safe() {
        for kind in ["prophecy", "undercover"] {
            let result = score(&report(), 6, None, State::default(), &[(1, kind, Some(6))]);
            assert_eq!(result["players"][0]["adjustedDamage"], 10000);
            assert_eq!(result["players"][5]["adjustedDamage"], 60000);
        }
        let mut game = report();
        game.players[0]
            .stats
            .insert("hexRevengeCount".into(), i64::MAX);
        for enemy in 6..=10 {
            game.players[0]
                .stats
                .insert(format!("hexKillsAgainst{enemy}"), i64::MAX);
        }
        for kind in ["revenge", "extermination", "oldEnemies"] {
            let state = State {
                previous: BTreeMap::from([(
                    1,
                    Previous {
                        enemies: vec![6, 7, 8, 9, 10],
                        ..Default::default()
                    },
                )]),
                ..Default::default()
            };
            let result = score(&game, 5, None, state, &[(1, kind, None)]);
            assert!(result["players"][0]["adjustedDamage"].as_i64().unwrap() >= 10000);
        }
        let result = score(&report(), 3, Some(Event::DeathBook), State::default(), &[]);
        assert_eq!(result["players"][0]["adjustedDamage"], 10000);
        assert!(result["players"][0]["cityAdjustment"]["text"]
            .as_str()
            .unwrap()
            .contains("未记录生死簿任务"));
    }

    #[tokio::test]
    async fn shuffle_is_atomic_once_and_never_creates_a_twin_binding() {
        for seed in [0, 1] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("shuffle.sqlite"))
            .await
            .unwrap();
        let mut users = Vec::new();
        for i in 0..3 {
            users.push(
                store
                    .register(&format!("shuffle{i}"), "玩家", "test")
                    .await
                    .unwrap()
                    .id,
            );
        }
        store.create_room(users[0]).await.unwrap();
        let (room, code): (i64, String) =
            sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
                .bind(users[0])
                .fetch_one(&store.0)
                .await
                .unwrap();
        for &user in &users[1..] {
            store.join_room(user, &code).await.unwrap();
        }
        let mut tx = store.room_write().await.unwrap();
        sqlx::query("UPDATE city_settings SET enabled=(id='shuffle'),probability=CASE WHEN id='shuffle' THEN 100 ELSE probability END").execute(&mut *tx).await.unwrap();
        sqlx::query("UPDATE users SET username='admin',force_healing_card=1 WHERE id=?")
            .bind(users[0])
            .execute(&mut *tx)
            .await
            .unwrap();
        let round = crate::draft::deal_round(&mut tx, room, users.clone(), None, false)
            .await
            .unwrap();
        let mut state = load(&mut tx, round).await.unwrap();
        state.seed = seed;
        save(&mut tx, &state).await.unwrap();
        assert!(view(&mut tx, round, users[0], true).await.unwrap()["transfers"].as_array().unwrap().is_empty());
        let mut cards = Vec::new();
        for &user in &users {
            let body: String =
                sqlx::query_scalar("SELECT cards FROM hex_hands WHERE round_id=? AND user_id=?")
                    .bind(round)
                    .bind(user)
                    .fetch_one(&mut *tx)
                    .await
                    .unwrap();
            let ids: Vec<String> = serde_json::from_str(&body).unwrap();
            for id in &ids {
                let card = crate::draft::saved_card(&mut tx, id).await.unwrap();
                assert!(City::Adventure(Event::Shuffle).allows_card(&card));
            }
            cards.push(ids[0].clone());
        }
        tx.commit().await.unwrap();
        for (i, &user) in users.iter().enumerate() {
            store
                .update_draft(
                    user,
                    serde_json::from_value(json!({"roundId": round, "slot": 0, "cardId": cards[i]})).unwrap(),
                    true,
                )
                .await
                .unwrap();
        }
        let mut tx = store.room_write().await.unwrap();
        for _ in 0..2 {
            shuffle(&mut tx, round).await.unwrap();
            let hands = crate::draft::locked_hands(&mut tx, round).await.unwrap();
            for (i, &user) in users.iter().enumerate() {
                let source = (i + if state.seed % 2 == 0 {
                    1
                } else {
                    users.len() - 1
                }) % users.len();
                assert_eq!(
                    hands.iter().find(|h| h.user_id == user).unwrap().card_id,
                    cards[source]
                );
            }
        }
        let bindings: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM hex_hands WHERE round_id=? AND binding_card_id IS NOT NULL",
        )
        .bind(round)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(bindings, 0);
        let saved = load(&mut tx, round).await.unwrap();
        assert!(saved.shuffled);
        assert_eq!(saved.transfers.len(), users.len());
        for (i, transfer) in saved.transfers.iter().enumerate() {
            let offset = if seed == 0 { 1 } else { users.len() - 1 };
            assert_eq!(transfer.original_card.id, cards[i]);
            assert_eq!(transfer.received_card.id, cards[(i + offset) % users.len()]);
            assert_eq!(transfer.from_user_id, users[(i + offset) % users.len()]);
            assert_eq!(transfer.to_user_id, users[(i + users.len() - offset) % users.len()]);
        }
        // A pre-upgrade round can recover the same transfer facts without writes.
        sqlx::query("UPDATE hex_rounds SET adventure_state=json_remove(adventure_state,'$.transfers') WHERE id=?").bind(round).execute(&mut *tx).await.unwrap();
        let recovered = load(&mut tx, round).await.unwrap();
        assert_eq!(serde_json::to_value(&saved.transfers).unwrap(), serde_json::to_value(&recovered.transfers).unwrap());
        let persisted: Option<String> = sqlx::query_scalar("SELECT json_extract(adventure_state,'$.transfers') FROM hex_rounds WHERE id=?").bind(round).fetch_one(&mut *tx).await.unwrap();
        assert!(persisted.is_none());
        let result = score(&report(), 3, Some(Event::Shuffle), recovered, &[]);
        assert_eq!(result["players"][0]["postGame"]["story"]["shuffleTransfer"]["originalCard"]["id"], cards[0]);
        assert_eq!(result["players"][0]["adjustedDamage"], 10000);
        // Missing or contradictory hand records must not invent a successful rotation.
        sqlx::query("UPDATE hex_hands SET transferred_card_id=NULL WHERE round_id=? AND user_id=?").bind(round).bind(users[0]).execute(&mut *tx).await.unwrap();
        assert!(load(&mut tx, round).await.unwrap().transfers.is_empty());
        sqlx::query("UPDATE hex_hands SET transferred_card_id=? WHERE round_id=? AND user_id=?").bind(&saved.transfers[0].received_card.id).bind(round).bind(users[0]).execute(&mut *tx).await.unwrap();
        // The history endpoint augments old results, without changing any saved score.
        let mut old_result = result.clone();
        for row in old_result["players"].as_array_mut().unwrap() {
            row["postGame"].as_object_mut().unwrap().remove("story");
        }
        let old_body = serde_json::to_string(&old_result).unwrap();
        let game = report();
        sqlx::query("INSERT INTO match(platform_id,game_id,started_at,duration_seconds,game_mode,map_id) VALUES('HN1','991',1000000,900,'KIWI',12)").execute(&mut *tx).await.unwrap();
        for player in game.players.iter().take(3) {
            sqlx::query("INSERT INTO match_player(platform_id,game_id,puuid,participant_id,game_name,champion_id,team_id,champion_damage,stats_json) VALUES('HN1','991',?,?,?,?,100,?,?)")
                .bind(&player.puuid).bind(player.participant_id).bind(&player.game_name).bind(player.champion_id).bind(player.participant_id * 10000).bind(serde_json::to_string(&player.stats).unwrap()).execute(&mut *tx).await.unwrap();
        }
        let snapshot: Vec<_> = users.iter().enumerate().map(|(i,user)| json!({"userId":user,"nickname":format!("旧昵称{i}"),"riotId":format!("玩家{}",i+1),"puuid":format!("puuid-{}",i+1)})).collect();
        let key: String = sqlx::query_scalar("SELECT room_key FROM rooms WHERE id=?").bind(room).fetch_one(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot,hex_round_id,hex_result) VALUES(?,?,'HN1','991',100,?,?,?)")
            .bind(&key).bind(&code).bind(serde_json::to_string(&snapshot).unwrap()).bind(round).bind(&old_body).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
        let detail = serde_json::to_value(store.room_game(users[0], "HN1", "991").await.unwrap().unwrap()).unwrap();
        let shown = &detail["settlement"]["players"];
        for i in 0..3 {
            assert_eq!(shown[i]["adjustedDamage"], old_result["players"][i]["adjustedDamage"]);
            assert_eq!(shown[i]["postGame"]["story"]["shuffleTransfer"]["nickname"], format!("旧昵称{i}"));
        }
        let unchanged: String = sqlx::query_scalar("SELECT hex_result FROM room_match WHERE room_key=?").bind(&key).fetch_one(&store.0).await.unwrap();
        assert_eq!(unchanged, old_body);
        }
    }

    #[tokio::test]
    async fn rebellion_requires_two_consecutive_results_with_the_same_leaders() {
        use crate::draft::{deal_round, mark_party_round_started};
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lineage.sqlite"))
            .await
            .unwrap();
        let mut users = Vec::new();
        for i in 0..3 {
            users.push(
                store
                    .register(&format!("lineage{i}"), "玩家", "test")
                    .await
                    .unwrap()
                    .id,
            );
        }
        store.create_room(users[0]).await.unwrap();
        let (room, code): (i64, String) = sqlx::query_as("SELECT id, code FROM rooms WHERE owner_id=?")
            .bind(users[0])
            .fetch_one(&store.0)
            .await
            .unwrap();
        for &user in &users[1..] {
            store.join_room(user, &code).await.unwrap();
        }
        let snapshot =
            json!([{"userId":users[0],"puuid":"emperor"},{"userId":users[1],"puuid":"rebel"}])
                .to_string();
        let mut tx = store.room_write().await.unwrap();
        sqlx::query("UPDATE city_settings SET enabled=(id IN ('rebellion','heartsteel')),
                     probability=CASE WHEN id='heartsteel' THEN 100 ELSE 0 END")
            .execute(&mut *tx).await.unwrap();
        let city_sql = "SELECT COALESCE(finale_city, event_city, shared_city) FROM hex_rounds WHERE id=?";
        for game in 1..=3 {
            sqlx::query("INSERT INTO match VALUES('HN1',?,?,900,'KIWI',12,2400,100)")
                .bind(game.to_string())
                .bind(game * 1000000)
                .execute(&mut *tx)
                .await
                .unwrap();
            sqlx::query("INSERT INTO match_player VALUES('HN1',?,'emperor',1,'皇帝',22,100,10000,'{}'),('HN1',?,'rebel',2,'反贼',23,100,20000,'{}')").bind(game.to_string()).bind(game.to_string()).execute(&mut *tx).await.unwrap();
            let result = json!({"players":[{"participantId":1,"adjustedDamage":10000,"card":{"rule":{"variant":if game==1 {"imperialBrand"} else {"rebelHunt"}}}},{"participantId":2,"adjustedDamage":20000,"postGame":{"story":{"rebelAgainst":if game<3 {users[0]} else {users[2]}}}}]});
            sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot,hex_result) SELECT room_key,code,'HN1',?,100,?,? FROM rooms WHERE id=?").bind(game.to_string()).bind(&snapshot).bind(result.to_string()).bind(room).execute(&mut *tx).await.unwrap();
            let state = prepare(&mut tx, room, &users, false).await.unwrap();
            assert_eq!(state.rebellion_ready, game == 2);
            assert!(!state.pending_hunt);
            assert_ne!(state.earned(users[0]), Some("amnesty"));
            let round = deal_round(&mut tx, room, users.clone(), None, false).await.unwrap();
            let city: String = sqlx::query_scalar(city_sql).bind(round).fetch_one(&mut *tx).await.unwrap();
            assert_eq!(city, if game == 2 { "rebellion" } else { "heartsteel" });
            if game == 2 {
                assert_eq!(
                    (state.emperor, state.rebel),
                    (Some(users[0]), Some(users[1]))
                );
                assert!(
                    !prepare(&mut tx, room, &users[1..], false)
                        .await
                        .unwrap()
                        .rebellion_ready
                );
                let reopened = deal_round(&mut tx, room, users.clone(), Some(round), false).await.unwrap();
                let city: String = sqlx::query_scalar(city_sql).bind(reopened).fetch_one(&mut *tx).await.unwrap();
                assert_eq!(city, "rebellion");
                mark_party_round_started(&mut tx, room).await.unwrap();
                let short = deal_round(&mut tx, room, users[..2].to_vec(), None, false).await.unwrap();
                let city: String = sqlx::query_scalar(city_sql).bind(short).fetch_one(&mut *tx).await.unwrap();
                assert_eq!(city, "heartsteel");
                mark_party_round_started(&mut tx, room).await.unwrap();
                sqlx::query("UPDATE city_settings SET enabled=0 WHERE id='rebellion'").execute(&mut *tx).await.unwrap();
                let disabled = deal_round(&mut tx, room, users.clone(), None, false).await.unwrap();
                let city: String = sqlx::query_scalar(city_sql).bind(disabled).fetch_one(&mut *tx).await.unwrap();
                assert_eq!(city, "heartsteel");
                sqlx::query("UPDATE city_settings SET enabled=1 WHERE id='rebellion'").execute(&mut *tx).await.unwrap();
            }
            mark_party_round_started(&mut tx, room).await.unwrap();
        }
        let mut game = report();
        game.players[2].stats.insert(DAMAGE.into(), 10000);
        let result = score(
            &game,
            3,
            None,
            State {
                emperor: Some(1),
                rebel: Some(2),
                pending_hunt: true,
                ..Default::default()
            },
            &[(3, "rebelHunt", Some(2))],
        );
        assert_eq!(result["players"][1]["postGame"]["story"]["rebelAgainst"], 1);
        assert_eq!(
            result["players"][1]["postGame"]["story"]["failedHunters"],
            1
        );
    }

    #[tokio::test]
    async fn amnesty_replaces_hunt_offers_and_rejects_stale_hunt_picks() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("amnesty.sqlite"))
            .await
            .unwrap();
        let mut users = Vec::new();
        for i in 0..3 {
            users.push(
                store
                    .register(&format!("amnesty{i}"), "玩家", "test")
                    .await
                    .unwrap()
                    .id,
            );
        }
        store.create_room(users[0]).await.unwrap();
        let (room, code): (i64, String) =
            sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?")
                .bind(users[0])
                .fetch_one(&store.0)
                .await
                .unwrap();
        for &user in &users[1..] {
            store.join_room(user, &code).await.unwrap();
        }
        let mut tx = store.room_write().await.unwrap();
        sqlx::query("UPDATE city_settings SET enabled=0")
            .execute(&mut *tx)
            .await
            .unwrap();
        let round = crate::draft::deal_round(&mut tx, room, users.clone(), None, false)
            .await
            .unwrap();
        let mut state = load(&mut tx, round).await.unwrap();
        state.emperor = Some(users[0]);
        state.rebel = Some(users[1]);
        state.pending_hunt = true;
        save(&mut tx, &state).await.unwrap();
        sqlx::query("UPDATE hex_rounds SET rebel_user_id=?,rebel_issuer_user_id=? WHERE id=?")
            .bind(users[1])
            .bind(users[0])
            .bind(round)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE hex_hands SET cards=json_set(cards,'$[0]','adventure_amnesty') WHERE round_id=? AND user_id=?").bind(round).bind(users[0]).execute(&mut *tx).await.unwrap();
        sqlx::query(
            "UPDATE hex_hands SET cards=json_set(cards,'$[6]',?) WHERE round_id=? AND user_id=?",
        )
        .bind(crate::draft::REBEL_HUNT_ID)
        .bind(round)
        .bind(users[2])
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        store
            .update_draft(
                users[0],
                serde_json::from_value(json!({"roundId": round, "slot": 0, "cardId": "adventure_amnesty"})).unwrap(),
                true,
            )
            .await
            .unwrap();
        assert!(store
            .update_draft(
                users[2],
                serde_json::from_value(json!({"roundId": round, "slot": 3, "cardId": crate::draft::REBEL_HUNT_ID})).unwrap(),
                true
            )
            .await
            .is_err());
        let remaining: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM hex_hands WHERE round_id=? AND cards LIKE '%rebel_hunt%'",
        )
        .bind(round)
        .fetch_one(&store.0)
        .await
        .unwrap();
        assert_eq!(remaining, 0);
    }
    #[test]
    fn treasury_limits_relief_to_both_shortfalls_and_the_personal_cap() {
        let mut game = report();
        let amounts = [5000, 12000, 12000, 35004, 11000];
        let damages = [10000, 20000, 29000, 41000, 50004];
        for ((player, gold), damage) in game.players.iter_mut().zip(amounts).zip(damages) {
            player.stats.insert("goldEarned".into(), gold);
            player.stats.insert(DAMAGE.into(), damage);
        }
        let result = score(&game, 5, Some(Event::Treasury), State::default(), &[]);
        for (i, prize) in [6000, 3000, 1000, 0, 0].into_iter().enumerate() {
            let row = &result["players"][i];
            let detail = &row["postGame"]["story"]["cityResult"];
            assert_eq!(detail["averageGold"], 15000);
            assert_eq!(detail["averageDamage"], 30000);
            assert_eq!(detail["goldGap"], (15000 - amounts[i]).max(0));
            assert_eq!(detail["damageGap"], (30000 - damages[i]).max(0));
            assert_eq!(detail["change"], prize);
            assert_eq!(row["adjustedDamage"], damages[i] + prize);
        }
    }

    #[test]
    fn treasury_requires_complete_data_and_a_real_gold_gap() {
        let mut game = report();
        for count in [1, 5] {
            let equal = score(&game, count, Some(Event::Treasury), State::default(), &[]);
            for row in equal["players"].as_array().unwrap() {
                assert_eq!(row["adjustedDamage"], row["originalDamage"]);
                assert_eq!(row["postGame"]["story"]["cityResult"]["goldGap"], 0);
            }
        }
        game.players[0].stats.insert("goldEarned".into(), 9000);
        game.players[4].stats.remove("goldEarned");
        let missing = score(&game, 5, Some(Event::Treasury), State::default(), &[]);
        for row in missing["players"].as_array().unwrap() {
            assert_eq!(row["adjustedDamage"], row["originalDamage"]);
            assert!(row["cityAdjustment"]["text"].as_str().unwrap().contains("数据不全"));
        }
    }

    #[test]
    fn tournament_awards_exact_pools_and_explains_losses_and_missing_metrics() {
        for count in 2..=5 {
            let mut game=report();
            let state=State{sports:vec!["kills".into(),"assists".into(),"totalHeal".into()],..Default::default()};
            for p in &mut game.players {p.stats.insert(DAMAGE.into(),10000);}
            let result=score(&game,count,Some(Event::Tournament),state.clone(),&[]);
            let total:i64=result["players"].as_array().unwrap().iter().map(|r|r["adjustedDamage"].as_i64().unwrap()-10000).sum();
            assert_eq!(total,12000,"three prize pools must not lose points for {count} players");
            for field in &state.sports {game.players[0].stats.insert(field.clone(),100000);}
            let result=score(&game,count,Some(Event::Tournament),state.clone(),&[]);
            assert_eq!(result["players"][0]["adjustedDamage"],26000);
            assert!(!result["players"][1]["cityAdjustment"]["text"].as_str().unwrap().is_empty());
            game.players[1].stats.remove("assists");
            let result=score(&game,count,Some(Event::Tournament),state,&[]);
            assert_eq!(result["players"][0]["adjustedDamage"],18000);
            assert!(result["players"][1]["cityAdjustment"]["text"].as_str().unwrap().contains("数据不全"));
        }
    }

    #[test]
    fn emperor_compares_raw_damage_and_explains_every_outcome() {
        for challengers in 0..=4 {
            let mut game=report();
            for (i,p) in game.players.iter_mut().enumerate(){p.stats.insert(DAMAGE.into(),if i>0&&i<=challengers {10001}else{10000});}
            let state=State{emperor:Some(1),previous:BTreeMap::from([(1,Previous{top:true,..Default::default()})]),..Default::default()};
            let result=score(&game,5,Some(Event::Emperor),state,&[]);
            assert_eq!(result["players"][0]["adjustedDamage"],10000+100*(15-challengers as i64*5));
            for (i,row) in result["players"].as_array().unwrap().iter().enumerate(){
                assert!(!row["cityAdjustment"]["text"].as_str().unwrap().is_empty());
                if i>0{assert_eq!(row["adjustedDamage"],if i<=challengers {10801}else{10000});}
            }
        }
        let result=score(&report(),3,Some(Event::Emperor),State{emperor:Some(9),..Default::default()},&[]);
        assert!(result["players"][0]["cityAdjustment"]["text"].as_str().unwrap().contains("未同队参赛"));
    }

    #[tokio::test]
    async fn banquet_actions_respect_both_phases_privacy_and_membership() {
        let dir=tempfile::tempdir().unwrap();let store=Store::open(&dir.path().join("banquet.sqlite")).await.unwrap();
        let mut users=Vec::new();for i in 0..4{users.push(store.register(&format!("guest{i}"),"客人","test").await.unwrap().id);}
        store.create_room(users[0]).await.unwrap();
        let (room,code):(i64,String)=sqlx::query_as("SELECT id,code FROM rooms WHERE owner_id=?").bind(users[0]).fetch_one(&store.0).await.unwrap();
        for id in &users[1..3]{store.join_room(*id,&code).await.unwrap();}
        let mut tx=store.room_write().await.unwrap();sqlx::query("UPDATE city_settings SET enabled=(id='banquet'),probability=100").execute(&mut *tx).await.unwrap();
        let round=crate::draft::deal_round(&mut tx,room,users[..3].to_vec(),None,false).await.unwrap();tx.commit().await.unwrap();
        let action=|kind:&str,choice|Action{round_id:round,action:kind.into(),choice};
        assert!(store.adventure_action(users[0],action("swap",1)).await.is_err());
        assert!(store.adventure_action(users[3],action("toast",1)).await.is_err());
        assert!(store.adventure_action(users[0],action("toast",2)).await.is_err());
        store.adventure_action(users[0],action("toast",1)).await.unwrap();store.adventure_action(users[0],action("toast",0)).await.unwrap();
        let mut tx=store.room_write().await.unwrap();let mut state=load(&mut tx,round).await.unwrap();
        assert_eq!(state.choice(users[0],"toast"),Some(1));
        let other=view(&mut tx,round,users[1],true).await.unwrap();assert!(other["own"].is_null());assert!(other.get("choices").is_none());
        state.started_at=now()-31000;state.deadline_at=state.started_at+60000;save(&mut tx,&state).await.unwrap();tx.commit().await.unwrap();
        assert!(store.adventure_action(users[1],action("toast",0)).await.is_err());
        store.adventure_action(users[1],action("swap",1)).await.unwrap();
        let mut tx=store.room_write().await.unwrap();let mut state=load(&mut tx,round).await.unwrap();state.started_at=now()-61000;state.deadline_at=state.started_at+60000;save(&mut tx,&state).await.unwrap();tx.commit().await.unwrap();
        assert!(store.adventure_action(users[2],action("swap",1)).await.is_err());
    }

    #[test]
    fn banquet_three_to_five_players_timeouts_and_incomplete_rosters() {
        let mut game=report();for p in &mut game.players{p.stats.insert(DAMAGE.into(),10000);}
        for count in 3..=5 {
            for mask in 0..(1 << (count * 2)) {
                let mut state=State{members:(1..=count as i64).collect(),ring:(1..=count as i64).rev().collect(),..Default::default()};
                for i in 0..count {state.choices.insert(i as i64+1,BTreeMap::from([("toast".into(),(mask >> i)&1),("swap".into(),(mask >> (i+count))&1)]));}
                let result=score(&game,count,Some(Event::Banquet),state,&[]);
                let rows=result["players"].as_array().unwrap();
                assert_eq!(rows.iter().map(|r|r["adjustedDamage"].as_i64().unwrap()).sum::<i64>(),10400*count as i64);
                for row in rows {let cups=row["postGame"]["story"]["cityResult"]["cups"].as_array().unwrap();assert_eq!(cups.len(),2);assert!(cups.iter().all(|cup|cup["toastAutomatic"]==false&&cup["swapAutomatic"]==false));}
            }
            let state=State{seed:42,members:(1..=count as i64).collect(),ring:(1..=count as i64).collect(),..Default::default()};
            let saved:State=serde_json::from_value(serde_json::to_value(&state).unwrap()).unwrap();
            let automatic=score(&game,count,Some(Event::Banquet),state.clone(),&[]);
            assert_eq!(automatic,score(&game,count,Some(Event::Banquet),saved,&[]));
            assert_eq!(automatic["players"][0]["postGame"]["story"]["cityResult"]["cups"][0]["swapAutomatic"],true);
            let incomplete=score(&game,count-1,Some(Event::Banquet),state,&[]);
            for row in incomplete["players"].as_array().unwrap(){assert_eq!(row["adjustedDamage"],10000);assert_eq!(row["postGame"]["story"]["cityResult"]["complete"],false);}
        }
    }

    #[test]
    fn city_percentages_apply_after_cards_and_use_raw_for_emperor_comparison() {
        let mut game=report();game.players[0].stats.insert(DAMAGE.into(),10000);game.players[1].stats.insert(DAMAGE.into(),9000);
        let mut strong=crate::draft::catalog_card("v10_fun_strong_r2").unwrap().clone();
        strong.rule=Some(serde_json::from_value(json!({"kind":"boost","condition":"always","rate":0.5})).unwrap());
        let hand=LockedHand{user_id:2,card_id:strong.id.clone(),card_json:Some(serde_json::to_string(&strong).unwrap()),automatic:false,target_user_id:None,predicted_damage:None,puuid_at_deal:None};
        let entrants:Vec<_>=game.players.iter().take(2).map(|p|Entrant{user_id:p.participant_id,player:p,nickname:p.game_name.clone(),hand:(p.participant_id==2).then_some(&hand),previous_damage:None}).collect();
        let extras=RoundExtras{adventure:State{emperor:Some(1),previous:BTreeMap::from([(1,Previous{top:true,..Default::default()})]),..Default::default()},..Default::default()};
        let result=settle_with_extras(&game,&entrants,&Default::default(),Some(City::Adventure(Event::Emperor)),&extras).unwrap();
        let json=serde_json::to_value(result).unwrap();
        assert_eq!(json["players"][0]["adjustedDamage"],11500);
        assert_eq!(json["players"][1]["preCityDamage"],13500);
        assert_eq!(json["players"][1]["adjustedDamage"],13500,"higher hex damage must not count as higher raw damage");
        game.players[0].stats.insert("goldEarned".into(),18000);game.players[1].stats.insert("goldEarned".into(),12000);
        let entrants:Vec<_>=game.players.iter().take(2).map(|p|Entrant{user_id:p.participant_id,player:p,nickname:p.game_name.clone(),hand:(p.participant_id==2).then_some(&hand),previous_damage:None}).collect();
        let result=serde_json::to_value(settle_with_extras(&game,&entrants,&Default::default(),Some(City::Adventure(Event::Treasury)),&Default::default()).unwrap()).unwrap();
        assert_eq!(result["players"][0]["adjustedDamage"], 10000);
        assert_eq!(result["players"][1]["adjustedDamage"], 13500, "a low-gold player already leading after cards gets no relief");
    }

    #[tokio::test]
    async fn emperor_needs_unique_previous_leader_still_in_room() {
        let dir=tempfile::tempdir().unwrap();let store=Store::open(&dir.path().join("emperor-trigger.sqlite")).await.unwrap();
        let mut users=Vec::new();for i in 0..3{users.push(store.register(&format!("crown{i}"),"成员","test").await.unwrap().id);}
        store.create_room(users[0]).await.unwrap();let (room,code,key):(i64,String,String)=sqlx::query_as("SELECT id,code,room_key FROM rooms WHERE owner_id=?").bind(users[0]).fetch_one(&store.0).await.unwrap();
        for &user in &users[1..]{store.join_room(user,&code).await.unwrap();}
        let mut tx=store.room_write().await.unwrap();sqlx::query("UPDATE city_settings SET enabled=(id='emperor'),probability=100").execute(&mut *tx).await.unwrap();
        let no_history=crate::draft::deal_round(&mut tx,room,users.clone(),None,false).await.unwrap();
        assert!(sqlx::query_scalar::<_,Option<String>>("SELECT event_city FROM hex_rounds WHERE id=?").bind(no_history).fetch_one(&mut *tx).await.unwrap().is_none());
        sqlx::query("INSERT INTO match(platform_id,game_id,started_at,duration_seconds,game_mode,map_id) VALUES('HN1','crown',100,900,'ARAM',12)").execute(&mut *tx).await.unwrap();
        for i in 0..3 {sqlx::query("INSERT INTO match_player(platform_id,game_id,puuid,participant_id,game_name,champion_id,team_id,champion_damage,stats_json) VALUES('HN1','crown',?,?,'玩家',1,100,10000,'{}')").bind(format!("crown-{i}")).bind(i+1).execute(&mut *tx).await.unwrap();}
        let snapshot:Vec<_>=users.iter().enumerate().map(|(i,user)|json!({"userId":user,"puuid":format!("crown-{i}")})).collect();
        sqlx::query("INSERT INTO room_match(room_key,room_code,platform_id,game_id,owner_player_team_id,member_snapshot,hex_result) VALUES(?,?,'HN1','crown',100,?,?)")
            .bind(&key).bind(&code).bind(serde_json::to_string(&snapshot).unwrap()).bind(json!({"players":[{"participantId":1,"adjustedDamage":20000},{"participantId":2,"adjustedDamage":20000},{"participantId":3,"adjustedDamage":10000}]}).to_string()).execute(&mut *tx).await.unwrap();
        let tied=prepare(&mut tx,room,&users,false).await.unwrap();assert!(!tied.previous.values().any(|p|p.top));
        sqlx::query("UPDATE room_match SET hex_result=json_set(hex_result,'$.players[0].adjustedDamage',21000) WHERE room_key=?").bind(&key).execute(&mut *tx).await.unwrap();
        let unique=prepare(&mut tx,room,&users,false).await.unwrap();assert!(unique.previous[&users[0]].top);
        sqlx::query("UPDATE hex_rounds SET cancelled=1 WHERE room_id=?").bind(room).execute(&mut *tx).await.unwrap();
        let dealt=crate::draft::deal_round(&mut tx,room,users.clone(),None,false).await.unwrap();assert_eq!(load(&mut tx,dealt).await.unwrap().emperor,Some(users[0]));
        sqlx::query("UPDATE hex_rounds SET cancelled=1 WHERE room_id=?").bind(room).execute(&mut *tx).await.unwrap();
        let absent=crate::draft::deal_round(&mut tx,room,users[1..].to_vec(),None,false).await.unwrap();
        assert!(sqlx::query_scalar::<_,Option<String>>("SELECT event_city FROM hex_rounds WHERE id=?").bind(absent).fetch_one(&mut *tx).await.unwrap().is_none());
    }

}
