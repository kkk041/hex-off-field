//! Version 2: personal, additive bonuses, always based on raw match statistics.
use crate::{
    draft::Card,
    matches::{DAMAGE, MatchReport, Player},
    settlement::Entrant,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(crate) const REMAINING_GOLD: &str = "remainingGold";
const ENCHANTER_TOTAL_HEAL: &str = "enchanterTotalHeal";
const ENCHANTER_NAMES: &str = "索拉卡、娑娜、迦娜、卡尔玛、璐璐、娜美、赛娜、悠米、烈娜塔、米利欧、巴德、艾翁、塔里克（宝石）、洛、奈德丽（豹女）";
const ENCHANTER_IDS: [i64; 15] = [16, 37, 40, 43, 44, 76, 117, 235, 267, 350, 427, 432, 497, 888, 902];

#[derive(Clone, Deserialize, Serialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Rule {
    Conversion {
        metric: String,
        rate: f64,
        // Zero means no ceiling relative to raw champion damage.
        #[serde(default)]
        cap: f64,
        // Zero disables the fixed point ceiling; positive values preserve old rules.
        #[serde(default, rename = "absoluteCap")]
        absolute_cap: i64,
    },
    Boost {
        condition: String,
        rate: f64,
    },
    Fun {
        variant: String,
    },
    Interaction {
        variant: String,
    },
    Milestone {
        variant: String,
    },
    PostGame {
        variant: String,
    },
}

pub(crate) fn metric_name(key: &str) -> Option<&'static str> {
    Some(match key {
        "physicalDamageDealtToChampions" => "对英雄物理伤害",
        "magicDamageDealtToChampions" => "对英雄魔法伤害",
        "totalHealsOnTeammates" => "对队友治疗量",
        "totalHeal" => "总治疗量",
        ENCHANTER_TOTAL_HEAL => "软辅总治疗量",
        "totalDamageShieldedOnTeammates" => "对队友护盾量",
        "totalDamageTaken" => "承受伤害",
        "damageSelfMitigated" => "自我缓和伤害",
        "physicalDamageTaken" => "承受物理伤害",
        "magicDamageTaken" => "承受魔法伤害",
        "damageDealtToObjectives" => "对目标伤害",
        "damageDealtToTurrets" => "对防御塔伤害",
        "goldEarned" => "获得金币",
        REMAINING_GOLD => "最后记录的剩余金币",
        _ => return None,
    })
}

pub(crate) fn condition_name(key: &str) -> Option<&'static str> {
    Some(match key {
        "always" => "本局结算",
        "assists12" => "助攻≥12",
        "assistsPaceV4" => "助攻≥25且每分钟≥2，参团率≥65%",
        "participation75V4" => "参团率≥75%",
        "takedownsPaceV4" => "击杀＋助攻≥35且每分钟≥2.5，参团率≥70%",
        "assistStyleV4" => "助攻≥25且≥击杀的2倍，参团率≥65%",
        "doubleKillV4" => "双杀≥3次或三杀及以上≥1次，且参团率≥60%",
        "dpm1500V4" => "每分钟伤害≥1500，且占本方伤害≥22%",
        "topAssistV4" => "助攻为本方最高且≥25，参团率≥65%（并列均触发）",
        "participation60" => "参团率≥60%",
        "takedowns20" => "击杀＋助攻≥20",
        "assistStyle" => "助攻≥击杀，且击杀＋助攻≥10",
        "enchanterEscort" => "软辅且助攻≥20、参团率≥75%",
        "enchanterEscort26" => "仅限软辅，助攻大于25",
        "enchanterMortality" => "仅限软辅，死亡次数低于本方平均",
        "enchanterControl" => "软辅且控制得分≥22、助攻≥15",
        "enchanterSustain" => "软辅且总治疗量≥8000、参团率≥60%",
        "enchanterBackline" => "软辅且死亡次数≤本方平均、助攻≥20",
        "enchanterPush" => "软辅且对防御塔伤害≥400、助攻≥15",
        "cc30" => "控制敌人时间≥30秒",
        "cc25" => "控制敌人时间≥25秒",
        "spent85" => "已花金币≥获得金币的85%",
        "spent75" => "已花金币≥获得金币的75%",
        "win" => "赢下本局",
        "tower" => "参与推塔≥1次",
        "frontline" => "承受伤害≥原始伤害",
        "mitigation60" => "缓和伤害≥承受伤害的60%（承伤需大于0）",
        "support30" => "总治疗量≥原始伤害的30%",
        "threeTypes" => "物理、魔法、真实伤害各占原始伤害≥10%",
        "oneType70" => "某一种对英雄伤害占比≥70%",
        "oneType50" => "某一种对英雄伤害占比≥50%",
        "alive180" => "最长存活≥180秒，且参团率≥40%",
        "alive120" => "最长存活≥120秒，且参团率≥30%",
        "doubleKill" => "本局取得过双杀",
        "spree3" => "最高连续击杀≥3",
        "level16" => "结束时等级≥16",
        "dpm1000" => "每分钟对英雄伤害≥1000",
        "deathsBelowAverage" => "死亡次数≤本方平均，且参团率≥40%",
        "closeGame" => "双方全队总伤害较低一方达到较高一方的90%",
        "teamAssist" => "全队总助攻≥总击杀的1.5倍（击杀需大于0）",
        "shareBand" => "个人占全队原始伤害15%～25%",
        "balancedTeam" => "本方至少3人各占全队原始伤害≥15%",
        "topAssist" => "助攻为本方最高且≥8（并列均触发）",
        "topTwoCc" => "控制时间为本方前二且≥15秒（并列均触发）",
        "lowDamage" => "原始伤害为本方后两名，且参团率≥40%（并列均触发）",
        "participationAbove" => "参团率≥本方平均，且≥40%",
        "topSupport" => "总治疗量为本方最高且≥3000（并列均触发）",
        "roomParticipation" => "至少2位同队房间成员，且他们各自参团率均≥50%",
        "brassBlast" => "仅在大喇叭城邦中生效",
        _ => return None,
    })
}

fn fun_description(key: &str) -> Option<&'static str> {
    Some(match key {
        "coin" => "抛硬币：一半概率加12%，一半不加分。",
        "dice" => "掷1～6点，每点增加2%伤害。",
        "coinV2" => "抛硬币：一半概率加18%，一半加1%。",
        "diceV2" => "掷1～6点，每点增加3%伤害。",
        "tail" => "伤害末位是0、6、8时加12%，其余加4%。",
        "tailBoosted" => "原始伤害末位是0、6、8时加24%，其余加10%。",
        "kda" => "击杀＋助攻的个位是7时加15%，其余加5%。",
        "kdaV2" => "击杀＋助攻的个位是7时加18%，其余加8%。",
        "assistParity" => "助攻是双数加10%，单数加5%。",
        "lucky" => "从同队房间成员抽1位；抽中自己加12%，否则加3%。",
        "box" => "等概率开出：总治疗×20%、缓和伤害×8%、伤害加6%。",
        "boxRatio" => "等概率开出：总治疗×20%、缓和伤害×8%、伤害加6%。",
        "boxUncapped" => "等概率开出：总治疗×20%、缓和伤害×8%、伤害加6%。",
        "boxBuffed" => "等概率开出：总治疗×27%、缓和伤害×15%、伤害加8%。",
        "fortuneBuffed" => "随机抽到小吉、中吉、大吉，分别加6%、8%、11%。",
        "underdog" => "本局结算，直接增加8000伤害。",
        "strong" => "结算时扣除自己原始对英雄伤害的30%。",
        "strong15" => "结算时扣除自己原始对英雄伤害的15%。",
        "previousHalf" => "用自己上一局原始对英雄伤害的50%结算本局。",
        "round" => "伤害补到下一个整千，最多增加原始伤害的8%。",
        "roundUncapped" => "伤害补到下一个整千。",
        "code" => "与随机1位同队房间成员伤害末位相同加12%，否则加6%。",
        "codeV2" => "与随机1位同队房间成员伤害末位相同加18%，否则加8%。",
        "fortune" => "随机抽到小吉、中吉、大吉，分别加3%、6%、9%。",
        _ => return None,
    })
}

impl Rule {
    pub(crate) fn requires_enchanter(&self) -> bool {
        match self {
            Self::Conversion { metric, .. } => metric == ENCHANTER_TOTAL_HEAL,
            Self::Boost { condition, .. } => condition.starts_with("enchanter"),
            Self::Milestone { variant } => matches!(variant.as_str(), "enchanterHealDamage" | "enchanterHealBonus"),
            _ => false,
        }
    }

    pub(crate) fn healing_replacement(&self, player: &Player) -> Option<i64> {
        if !matches!(self, Self::Milestone { variant } if variant == "enchanterHealDamage")
            || !ENCHANTER_IDS.contains(&player.champion_id)
        {
            return None;
        }
        player.stats.get("totalHeal").copied().filter(|amount| *amount >= 0)
    }

    pub(crate) fn category(&self) -> &'static str {
        match self {
            Self::Interaction { .. } | Self::PostGame { .. } => "趣味",
            Self::Milestone { variant } if matches!(variant.as_str(),
                "damageLoan" | "changeDigit" | "roomAverage" | "roomAverageFlexible" | "quickDraw"
            ) => "趣味",
            Self::Fun { variant } if matches!(variant.as_str(),
                "reverseDisplay" | "reverseDamage" | "strong" | "strong15" | "previousHalf"
            ) => "趣味",
            _ => "增伤",
        }
    }
    pub(crate) fn unique_key(&self) -> Option<&str> {
        if crate::adventure::description(self).is_some() { return None; }
        match self {
            Self::PostGame { variant } if !matches!(variant.as_str(), "rebelHunt" | "damagePrediction") => Some(variant),
            Self::Milestone { variant } if matches!(variant.as_str(), "noItemsEight" | "noItemsSix") => Some("noItemsEight"),
            Self::Interaction { variant } if variant == "bloodSwap" => Some(variant),
            Self::Fun { variant } if matches!(variant.as_str(), "underdog" | "previousHalf") => {
                Some(variant)
            }
            _ => None,
        }
    }
    pub(crate) fn requires_target(&self) -> bool {
        matches!(self, Self::PostGame { variant } if matches!(variant.as_str(), "duel" | "twin" | "hatred" | "imperialBrand" | "consorts" | "undercover" | "prophecy"))
    }
    pub(crate) fn requires_consent(&self) -> bool {
        matches!(self, Self::PostGame { variant } if variant == "twin")
    }
    pub(crate) fn strong_deduction_percent(&self) -> Option<i64> {
        match self {
            Self::Fun { variant } if variant == "strong" => Some(30),
            Self::Fun { variant } if variant == "strong15" => Some(15),
            _ => None,
        }
    }
    pub(crate) fn uses_damage_prediction(&self) -> bool {
        matches!(self, Self::PostGame { variant } if variant == "damagePrediction")
    }
    pub(crate) fn uses_previous_half(&self) -> bool {
        matches!(self, Self::Fun { variant } if variant == "previousHalf")
    }
    pub(crate) fn manual_rate(&self) -> Option<i64> {
        match self {
            Self::Milestone { variant } if variant == "fiveItems" => Some(18),
            Self::Milestone { variant } if matches!(variant.as_str(), "noItemsEight" | "noItemsSix") => Some(20),
            _ => None,
        }
    }
    pub(crate) fn converts_taken_damage(&self) -> bool {
        match self {
            Self::Conversion { metric, .. } => matches!(metric.as_str(),
                "totalDamageTaken" | "damageSelfMitigated" | "physicalDamageTaken" | "magicDamageTaken"),
            Self::Milestone { variant } => matches!(variant.as_str(), "scars" | "scars60"),
            Self::Fun { variant } => matches!(variant.as_str(), "box" | "boxRatio" | "boxUncapped" | "boxBuffed"),
            _ => false,
        }
    }

    fn war_god_per_mille(&self) -> Option<i128> {
        match self {
            Self::Milestone { variant } if variant == "warGod" => Some(10),
            Self::Milestone { variant } if variant == "warGod07" => Some(7),
            Self::Milestone { variant } if variant == "warGod08" => Some(8),
            _ => None,
        }
    }

    fn extra_description(&self) -> Option<(&'static str, &'static str)> {
        if let Some(description) = crate::adventure::description(self) { return Some(description); }
        Some(match self {
            Self::PostGame { variant } if variant == "claimCredit" => (
                "我的表现很不错！赛后请队友投票，决定这局的伤害。",
                "全房唯一。除持牌人外，同队参赛的房间队友每人一票，60 秒内投完。赞成票多加20%，平票加10%，反对票多扣1%。弃权不计票。"),
            Self::Milestone { variant } if variant == "damageLoan" => (
                "本局借 20,000 伤害，下一局偿还。",
                "下一场有效真实房间对局扣 20,000 加该局原始伤害的10%，最低扣到0。账号只能有一笔未还借款，还款当局不能再借。"),
            Self::Milestone { variant } if variant == "lossStreak" => (
                "同一房间连续 3 场独占结算伤害最低后，下局选牌会拿到此牌。选中后，本局伤害加35%。",
                "每场至少两人参与伤害排名。并列最低、缺席或结算未完成会打断连输。只统计至少 5 分钟的真实对局。"),
            Self::Milestone { variant } if variant == "winStreak" => (
                "同一房间连续 5 场独占伤害第一后，下局选牌会拿到此牌。选中后，本局伤害加50%。",
                "获得局外海克斯作者的认可，本局可以不必C。按同一房间最近五场的结算伤害判定，每场至少两人参赛。并列、缺席或结算未完成会打断连胜。"),
            Self::Milestone { variant } if variant == "killFocus" => (
                "亲手击杀同一个敌方玩家的次数占自己总击杀的50%或以上，伤害加18%。",
                "只算本人取得的人头。没有击杀或击杀时间线不完整时不触发。"),
            _ => return None,
        })
    }

    pub(crate) fn valid(&self) -> bool {
        if self.extra_description().is_some() { return true; }
        match self {
            Self::Conversion {
                metric,
                rate,
                cap,
                absolute_cap,
            } => {
                let max_rate = match metric.as_str() {
                    REMAINING_GOLD => 1.0,
                    "goldEarned" => 0.6,
                    _ => 0.4,
                };
                metric_name(metric).is_some()
                    && rate.is_finite()
                    && *rate > 0.0
                    && *rate <= max_rate
                    && cap.is_finite()
                    && *cap >= 0.0
                    && *cap <= 0.4
                    && (metric != ENCHANTER_TOTAL_HEAL || *cap == 0.0)
                    && (!matches!(
                        metric.as_str(),
                        "physicalDamageDealtToChampions" | "magicDamageDealtToChampions"
                    ) || (*rate <= 0.2 && *cap <= 0.15))
                    && (*absolute_cap == 0 || (1..=8000).contains(absolute_cap))
                    && (*cap != 0.0 || *absolute_cap == 0)
            }
            Self::Boost { condition, rate } => {
                condition_name(condition).is_some()
                    && rate.is_finite()
                    && *rate > 0.0
                    && *rate <= match condition.as_str() {
                        "enchanterEscort26" | "enchanterMortality" => 0.60,
                        "alive120" | "spree3" | "cc25" => 0.18,
                        _ => 0.15,
                    }
            }
            Self::Fun { variant } => {
                matches!(variant.as_str(), "reverseDisplay" | "reverseDamage")
                    || fun_description(variant).is_some()
            }
            Self::Interaction { variant } => matches!(
                variant.as_str(),
                "mercy"
                    | "mercyUncapped"
                    | "pressure"
                    | "pressureRatio"
                    | "selfDestruct"
                    | "diveBomb"
                    | "theft"
                    | "theft4"
                    | "bloodSwap"
            ),
            Self::Milestone { variant } => {
                matches!(variant.as_str(), "commanderBanner" | "commanderBannerV2" | "commanderBannerV3") || self.war_god_per_mille().is_some()
                    || self.manual_rate().is_some()
                    || crate::new_hex::description(self).is_some()
            }
            Self::PostGame { variant } => matches!(variant.as_str(), "duel" | "dateTail" | "twin" | "claimCredit")
                || crate::new_hex::description(self).is_some(),
        }
    }
    pub(crate) fn describe(&self) -> (String, String) {
        if let Some((effect, detail)) = crate::new_hex::description(self) {
            return (effect.into(), detail.into());
        }
        match self {
            Self::Milestone { variant } if variant == "fiveItems" => (
                "整局最多占用五个装备格，达标后伤害加18%。".into(),
                "鞋子和散件都占一格。网站核对结束时的六个普通装备格，由房主根据队友的监督结果确认整局达标。".into(),
            ),
            Self::Milestone { variant } if variant == "noItemsSix" => (
                "开局前6分钟不买装备，达标后伤害加20%。".into(),
                "全房唯一。出门装也算，从6:00开始可以买。打满6分钟后，由房主根据队友的监督结果确认。".into(),
            ),
            Self::Milestone { variant } if variant == "noItemsEight" => (
                "开局前8分钟不买装备，达标后伤害加20%。".into(),
                "全房唯一。出门装也算，从8:00开始可以买。打满8分钟后，由房主根据队友的监督结果确认。".into(),
            ),
            Self::Interaction { variant } if variant == "mercyUncapped" => (
                "若原伤不垫底，赠出自身8%伤害给最低者，无上限。".into(),
                "仅实际同队参赛的房间成员；按原始伤害确定最低者，并列最低平分。赠出多少本人就扣多少，无固定点数或受赠比例上限；多名持牌者的赠伤相加，不连锁重排。".into()),
            Self::Interaction { variant } if variant == "pressureRatio" => (
                "原伤独占榜首时，第3、4名各扣自身原伤的10%。".into(),
                "至少4位同队房间成员；第3、4名有并列则不触发。不设固定点数上限；同牌不叠加，不重新排位。".into()),
            Self::Milestone { variant } if variant == "warGod08" => (
                "每次击杀增加原始伤害的0.8%，无加成上限。".into(),
                "只计算击杀，不含助攻。30次击杀加24%。加分向下取整，仅影响自己。".into(),
            ),
            Self::Milestone { variant } if variant == "warGod07" => (
                "每次击杀增加原始伤害的0.7%，无加成上限。".into(),
                "只计算击杀，不含助攻。30次击杀加21%。加分向下取整，仅影响自己。".into(),
            ),
            Self::Milestone { variant } if variant == "warGod" => (
                "每次击杀增加原始伤害的1%，无加成上限。".into(),
                "只计算击杀，不含助攻；例如30次击杀加30%。加分向下取整，仅影响自己。".into()),
            Self::Interaction { variant } if variant == "selfDestruct" => (
                "随机选一位同队好友，你们各自减少5%～10%的伤害。".into(),
                "仅实际同队参赛的房间成员，不选自己；双方独立抽取5%～10%的整数比例，按各自原始伤害扣除。不足2人不生效；随机结果随本局固定。多张效果按原伤相加，最终不低于0。".into()),
            Self::Interaction { variant } if variant == "diveBomb" => (
                "自己减少10%伤害，其余同队好友各减少5%～10%。".into(),
                "仅实际同队参赛的房间成员；自己固定扣原伤10%，其他人分别抽取5%～10%的整数比例，按各自原始伤害扣除。随机结果随本局固定；多张效果按原伤相加，最终不低于0。".into()),
            Self::Interaction { variant } if variant == "bloodSwap" => (
                "随机选一位同队房间队友，你们交换各自原始伤害的10%。".into(),
                "全房唯一。双方各自的10%向下取整。没有可交换的同队房间队友时不触发。由「不想努力了」固定结算伤害的人不参与交换。".into(),
            ),
            Self::Interaction { variant } if matches!(variant.as_str(), "theft" | "theft4") => (
                format!("偷取每位同队房间队友原始伤害的{}%，加到自己的结算伤害。", if variant == "theft4" { 4 } else { 3 }),
                "每笔向下取整。队友最多扣到0，持牌者只拿实际扣掉的分数。多人持牌时同时计算，偷来的分数不会再被偷。".into()),
            Self::Fun { variant } if variant == "reverseDamage" => (
                "将自己的结算伤害数字倒序，直接用于最终排名。".into(),
                "所有伤害互动完成后反转一次：123456→654321，12000→21。可以增伤也可以减伤，不受常规15%增伤上限限制；原始战绩不变，赛后资格按反转后的伤害判断。".into()),
            Self::PostGame { variant } if variant == "twin" => (
                "邀请一名队友绑定，双方都按两人的伤害均值结算。".into(),
                "全房唯一。队友同意后，两人都锁定双生花并替换原有海克斯。伤害互动结算后取均值，向下取整。若均值为本局房间最低（含并列），两人各受双倍惩罚。".into(),
            ),
            Self::PostGame { variant } if variant == "duel" => (
                "开局指定一人比伤害，败者额外受罚；若败者垫底，可参与赛后奖励。".into(),
                "全房唯一。比较同队房间成员的最终结算伤害，平局不加罚；对手锁定后不能更换，对手未参赛则不生效。额外惩罚内容按房间约定，基础惩罚照常承担；不改伤害。超时不会自动选择此牌。".into()),
            Self::PostGame { .. } => (
                "伤害尾数与开局日期尾数相同者，失去本局奖励资格；最低者除外。".into(),
                "全房唯一。比较同队房间成员的最终结算伤害，可同时影响多人，包含持牌者；并列最低均受保护。日期按北京时间开局当天固定，跨午夜不变。不改伤害；奖励按房间约定执行。".into()),
            Self::Milestone { variant } if variant == "commanderBannerV3" => (
                "击杀敌方击杀王至少2次，或拿下主水晶最后一击。单项加12%，两项共加35%。".into(),
                "以敌方最终击杀数定帅，并列时合计击杀次数。夺旗看敌方主水晶最后一击归属。两项单独判定，缺少证据的那项不加分。".into()),
            Self::Milestone { variant } => (
                if variant == "commanderBannerV2" { "斩帅或夺旗完成一项加10%，两项全成共加30%。" } else { "斩帅或夺旗完成一项加6%，两项全成加15%。" }.into(),
                "斩帅：击杀敌方伤害王至少2次且本方独占最多；敌方并列伤害王合并计算。夺旗：拿下敌方水晶最后一击，按客户端水晶击杀归属判定（不区分攻击方式）。缺失的条件不判成功；同牌不叠加。".into()),
            Self::Interaction{variant} if variant=="mercy" => (
                "若原伤不垫底，拿出自身8%伤害赠予最低者。".into(),
                "仅同队房间成员；并列最低平分。每人最多送4000，受赠与个人增伤共用其原伤15%额度且受赠≤4000；只扣实际赠出值。".into()),
            Self::Interaction{..} => (
                "原伤独占榜首时，第3、4名各扣10%伤害。".into(),
                "至少4位同队房间成员；第3、4名有并列则不触发。每人最多扣4000；同牌不叠加，不重新排位。".into()),
            Self::Fun{variant} if variant=="reverseDisplay" => (
                "自己的结算伤害数字倒序展示。".into(),
                "123456→654321，12000→00021。仅展示彩蛋，不改变真实分数与结算排名。".into()),
            Self::Conversion {
                metric,
                rate,
                cap,
                absolute_cap,
            } => (
                format!(
                    "{}的{:0.0}%计入结算伤害。",
                    metric_name(metric).unwrap_or("未知数据"),
                    rate * 100.0
                ),
                if metric == ENCHANTER_TOTAL_HEAL && *cap == 0.0 {
                    format!("{ENCHANTER_NAMES}可触发。以赛后总治疗量计算，缺数据不加分，无额外封顶。")
                } else if metric == REMAINING_GOLD && *cap == 0.0 {
                    "按赛后时间线最后一条记录的余额算，可能和结束瞬间有差。读不到余额，这局就不加伤害。".into()
                } else if *cap == 0.0 {
                    "按转换来源×转换系数全额加分，不设原伤比例或固定点数封顶；缺少数据不生效。".into()
                } else if *absolute_cap == 0 {
                    format!("加分不超过原始伤害的{:0.0}%，不设固定点数上限；缺少数据不生效。", cap * 100.0)
                } else { format!(
                    "加分不超过原始伤害的{:0.0}%且不超过{}；缺少数据不生效。",
                    cap * 100.0,
                    absolute_cap
                ) },
            ),
            Self::Boost { condition, rate } => (
                format!(
                    "{}，伤害加{:0.0}%。",
                    condition_name(condition).unwrap_or("未知条件"),
                    rate * 100.0
                ),
                if self.requires_enchanter() {
                    format!("{ENCHANTER_NAMES}可触发。按自己的原始伤害加分，缺数据不生效。")
                } else {
                    "仅增加自己的结算伤害。".into()
                },
            ),
            Self::Fun { variant } => (
                fun_description(variant).unwrap_or("未知趣味效果").into(),
                match variant.as_str() {
                    "underdog" => "全房唯一。作者希望选择此海克斯的人心里有数；固定加8000，只影响自己，原始战绩不变。",
                    "strong" | "strong15" => "扣除的伤害向下取整，只影响持牌者的结算伤害。",
                    "tailBoosted" => "按原始伤害计算，加分向下取整。",
                    "previousHalf" => "每轮全房唯一。本局实打伤害和队友牌效不计入持牌者的结算。上一局伤害取半后向下取整。查不到上一局时，本牌不生效。",
                    "box" => "转化最多增加原始伤害的10%且不超过3000；开出的数据缺失则不加分。",
                    "boxRatio" => "转化最多增加原始伤害的10%，不设固定点数上限；开出的数据缺失则不加分。",
                    "boxUncapped" | "boxBuffed" => "按抽中的百分比全额加分，无原伤比例或固定点数封顶；开出的数据缺失则不加分。",
                    "code" => "只有自己1人时固定加6%；不改变对方伤害。",
                    "codeV2" => "没有同队房间队友时固定加8%；不改变对方伤害。",
                    "round" => "已经整千则不加分；按向下取整后的上限补齐。",
                    "roundUncapped" => "已经整千则不加分；否则补齐到下一个整千，不设原伤比例或固定点数封顶。",
                    "lucky" => "只有自己1人时固定加6%；同牌各自开奖，不叠加。",
                    _ => "随机结果在结算时固定，重复查看不会重抽。",
                }
                .into(),
            ),
        }
    }
}

pub(crate) fn normalize_card(card: &mut Card) -> bool {
    let Some(rule) = &card.rule else { return false };
    if matches!(rule, Rule::PostGame { variant } if variant == "rebelHunt") && card.id != crate::draft::REBEL_HUNT_ID {
        return false;
    }
    if !rule.valid() || card.name.trim().is_empty() || card.name.chars().count() > 12 {
        return false;
    }
    if card.category != rule.category() {
        return false;
    }
    card.name = card.name.trim().to_owned();
    let (mut effect, detail) = rule.extra_description().map(|(effect,detail)| (effect.into(),detail.into()))
        .unwrap_or_else(|| rule.describe());
    if card.halve_on_high_death_share && rule.converts_taken_damage() {
        let limit = if matches!(rule, Rule::Fun { .. }) { "缓和伤害转化减半" } else { "承伤转化减半" };
        effect.push_str(&format!("若你的死亡次数占同队房间成员总死亡次数的45%或以上，{limit}。"));
    }
    card.effect = effect;
    card.detail = Some(detail);
    true
}

pub(crate) struct DeathShare {
    own: i128,
    total: i128,
}

impl DeathShare {
    pub(crate) fn halves_conversion(&self) -> bool {
        self.total > 0 && self.own * 100 >= self.total * 45
    }

    pub(crate) fn note(&self) -> String {
        if self.total == 0 {
            return "同队房间成员均未死亡，按原比例转化".into();
        }
        let percent = self.own as f64 / self.total as f64 * 100.0;
        let outcome = if self.halves_conversion() { "转化减半" } else { "按原比例转化" };
        format!("你的死亡 {} / 同队房间总死亡 {}（{percent:.2}%），{outcome}", self.own, self.total)
    }
}

pub(crate) fn death_share(own: &Entrant, room: &[Entrant]) -> Option<DeathShare> {
    let deaths = |entry: &Entrant| entry.player.stats.get("deaths").copied().filter(|n| *n >= 0).map(i128::from);
    let total = room.iter().filter(|entry| entry.player.team_id == own.player.team_id)
        .try_fold(0, |sum, entry| Some(sum + deaths(entry)?))?;
    Some(DeathShare { own: deaths(own)?, total })
}

pub(crate) fn death_share_note(share: Option<&DeathShare>) -> String {
    share.map(DeathShare::note).unwrap_or_else(|| "死亡统计不完整，按原比例转化".into())
}

fn format_percent(rate: f64) -> String {
    format!("{:.4}", rate * 100.0).trim_end_matches('0').trim_end_matches('.').into()
}

fn stat(p: &Player, key: &str) -> Option<f64> {
    p.stats
        .get(key)
        .or_else(|| {
            if key == "magicDamageTaken" {
                p.stats.get("magicalDamageTaken")
            } else {
                None
            }
        })
        .map(|n| (*n).max(0) as f64)
}
fn total(players: &[&Player], key: &str) -> Option<f64> {
    players
        .iter()
        .try_fold(0.0, |sum, p| Some(sum + stat(p, key)?))
}
fn support(p: &Player) -> Option<f64> {
    stat(p, "totalHeal")
}
fn participation(p: &Player, team: &[&Player]) -> Option<f64> {
    let k = total(team, "kills")?;
    Some(if k > 0.0 {
        (stat(p, "kills")? + stat(p, "assists")?) / k
    } else {
        0.0
    })
}
fn roll(report: &MatchReport, p: &Player, salt: &str) -> u64 {
    let b = Sha256::digest(format!(
        "hex-v2:{}:{}:{}:{salt}",
        report.platform_id, report.game_id, p.participant_id
    ));
    u64::from_be_bytes(b[..8].try_into().unwrap())
}
fn condition(
    key: &str,
    report: &MatchReport,
    own: &Entrant<'_>,
    room: &[Entrant<'_>],
) -> Option<bool> {
    let p = own.player;
    let raw = stat(p, DAMAGE)?;
    let team: Vec<_> = report
        .players
        .iter()
        .filter(|x| x.team_id == p.team_id)
        .collect();
    let s = |k| stat(p, k);
    let kp = || participation(p, &team);
    let sum = |k| total(&team, k);
    let team_damage = sum(DAMAGE)?;
    Some(match key {
        "always" => true,
        "assists12" => s("assists")? >= 12.0,
        "assistsPaceV4" => {
            s("assists")? >= 25.0
                && s("assists")? * 60.0 >= 2.0 * report.game_duration as f64
                && kp()? >= 0.65
        }
        "participation75V4" => kp()? >= 0.75,
        "takedownsPaceV4" => {
            let count = s("kills")? + s("assists")?;
            count >= 35.0 && count * 60.0 >= 2.5 * report.game_duration as f64 && kp()? >= 0.7
        }
        "assistStyleV4" => {
            s("assists")? >= 25.0 && s("assists")? >= s("kills")? * 2.0 && kp()? >= 0.65
        }
        "doubleKillV4" => {
            (s("doubleKills")? >= 3.0 || s("largestMultiKill")? >= 3.0) && kp()? >= 0.6
        }
        "dpm1500V4" => {
            raw * 60.0 / report.game_duration as f64 >= 1500.0
                && team_damage > 0.0
                && raw >= team_damage * 0.22
        }
        "topAssistV4" => {
            s("assists")? >= 25.0
                && kp()? >= 0.65
                && team
                    .iter()
                    .map(|x| stat(x, "assists"))
                    .collect::<Option<Vec<_>>>()?
                    .iter()
                    .all(|v| *v <= s("assists").unwrap())
        }
        "enchanterEscort" => s("assists")? >= 20.0 && kp()? >= 0.75,
        "enchanterEscort26" => s("assists")? > 25.0,
        "enchanterMortality" => s("deaths")? * (team.len() as f64) < sum("deaths")?,
        "enchanterControl" => s("timeCCingOthers")? >= 22.0 && s("assists")? >= 15.0,
        "enchanterSustain" => support(p)? >= 8000.0 && kp()? >= 0.60,
        "enchanterBackline" => s("deaths")? * team.len() as f64 <= sum("deaths")? && s("assists")? >= 20.0,
        "enchanterPush" => s("damageDealtToTurrets")? >= 400.0 && s("assists")? >= 15.0,
        "participation60" => kp()? >= 0.6,
        "takedowns20" => s("kills")? + s("assists")? >= 20.0,
        "assistStyle" => s("assists")? >= s("kills")? && s("kills")? + s("assists")? >= 10.0,
        "cc30" => s("timeCCingOthers")? >= 30.0,
        "cc25" => s("timeCCingOthers")? >= 25.0,
        "spent85" | "spent75" => {
            let fraction = if key == "spent75" { 0.75 } else { 0.85 };
            s("goldEarned")? > 0.0 && s("goldSpent")? >= s("goldEarned")? * fraction
        }
        "win" => report.winning_team_id? == p.team_id,
        "tower" => s("turretKills")? >= 1.0,
        "frontline" => s("totalDamageTaken")? >= raw,
        "mitigation60" => {
            s("totalDamageTaken")? > 0.0
                && s("damageSelfMitigated")? >= s("totalDamageTaken")? * 0.6
        }
        "support30" => support(p)? >= raw * 0.3,
        "threeTypes" => [
            "physicalDamageDealtToChampions",
            "magicDamageDealtToChampions",
            "trueDamageDealtToChampions",
        ]
        .iter()
        .map(|k| s(k))
        .collect::<Option<Vec<_>>>()?
        .iter()
        .all(|v| *v >= raw * 0.1),
        "oneType70" | "oneType50" => [
            "physicalDamageDealtToChampions",
            "magicDamageDealtToChampions",
            "trueDamageDealtToChampions",
        ]
        .iter()
        .map(|k| s(k))
        .collect::<Option<Vec<_>>>()?
        .iter()
        .any(|v| *v >= raw * if key == "oneType50" { 0.5 } else { 0.7 }),
        "alive180" => s("longestTimeSpentLiving")? >= 180.0 && kp()? >= 0.4,
        "alive120" => s("longestTimeSpentLiving")? >= 120.0 && kp()? >= 0.3,
        "doubleKill" => s("largestMultiKill")? >= 2.0,
        "spree3" => s("largestKillingSpree")? >= 3.0,
        "level16" => s("champLevel")? >= 16.0,
        "dpm1000" => raw * 60.0 / report.game_duration as f64 >= 1000.0,
        "deathsBelowAverage" => s("deaths")? <= sum("deaths")? / team.len() as f64 && kp()? >= 0.4,
        "closeGame" => {
            let enemy: Vec<_> = report
                .players
                .iter()
                .filter(|x| x.team_id != p.team_id)
                .collect();
            let e = total(&enemy, DAMAGE)?;
            team_damage.max(e) > 0.0 && team_damage.min(e) >= team_damage.max(e) * 0.9
        }
        "teamAssist" => sum("kills")? > 0.0 && sum("assists")? >= sum("kills")? * 1.5,
        "shareBand" => team_damage > 0.0 && (0.15..=0.25).contains(&(raw / team_damage)),
        "balancedTeam" => {
            team_damage > 0.0
                && team
                    .iter()
                    .filter(|x| x.stats[DAMAGE] as f64 >= team_damage * 0.15)
                    .count()
                    >= 3
        }
        "topAssist" => {
            s("assists")? >= 8.0
                && team
                    .iter()
                    .map(|x| stat(x, "assists"))
                    .collect::<Option<Vec<_>>>()?
                    .iter()
                    .all(|v| *v <= s("assists").unwrap())
        }
        "topTwoCc" => {
            s("timeCCingOthers")? >= 15.0
                && team
                    .iter()
                    .map(|x| stat(x, "timeCCingOthers"))
                    .collect::<Option<Vec<_>>>()?
                    .iter()
                    .filter(|v| **v > s("timeCCingOthers").unwrap())
                    .count()
                    < 2
        }
        "lowDamage" => {
            team.iter()
                .filter(|x| (x.stats[DAMAGE] as f64) < raw)
                .count()
                < 2
                && kp()? >= 0.4
        }
        "participationAbove" => {
            let all = team
                .iter()
                .map(|x| participation(x, &team))
                .collect::<Option<Vec<_>>>()?;
            kp()? >= 0.4 && kp()? >= all.iter().sum::<f64>() / all.len() as f64
        }
        "topSupport" => {
            support(p)? >= 3000.0
                && team
                    .iter()
                    .map(|x| support(x))
                    .collect::<Option<Vec<_>>>()?
                    .iter()
                    .all(|v| *v <= support(p).unwrap())
        }
        "roomParticipation" => {
            let members: Vec<_> = room
                .iter()
                .filter(|x| x.player.team_id == p.team_id)
                .collect();
            members.len() >= 2
                && members
                    .iter()
                    .map(|x| participation(x.player, &team))
                    .collect::<Option<Vec<_>>>()?
                    .iter()
                    .all(|v| *v >= 0.5)
        }
        // The city applies this card after personal hex calculation. Outside
        // that city the card is not dealt, so its personal rule is inert.
        "brassBlast" => false,
        _ => return None,
    })
}

fn kills_against_leaders(report: &MatchReport, player: &Player) -> Option<i64> {
    let enemies: Vec<_> = report.players.iter().filter(|p| p.team_id != player.team_id).collect();
    if enemies.len() != 5 || player.stats.get("hexKillBreakdownVerified") != Some(&1) {
        return None;
    }
    let mut highest = -1;
    let mut total = 0_i64;
    let mut slain = 0_i64;
    for enemy in enemies {
        let kills = *enemy.stats.get("kills").filter(|&&k| k >= 0)?;
        let count = player.stats.get(&format!("hexKillsAgainst{}", enemy.participant_id)).copied().unwrap_or(0);
        if count < 0 { return None; }
        total = total.checked_add(count)?;
        if kills > highest {
            highest = kills;
            slain = count;
        } else if kills == highest {
            slain = slain.checked_add(count)?;
        }
    }
    (highest > 0 && player.stats.get("kills") == Some(&total)).then_some(slain)
}

pub(crate) fn evaluate(
    card: &Card,
    report: &MatchReport,
    own: &Entrant<'_>,
    room: &[Entrant<'_>],
) -> (i64, String) {
    let raw = own.player.stats[DAMAGE];
    if card.rule.as_ref().is_some_and(Rule::requires_enchanter)
        && !ENCHANTER_IDS.contains(&own.player.champion_id)
    {
        return (raw, "本局英雄不在软辅名单内，本牌未生效。".into());
    }
    let death_limit = card.halve_on_high_death_share;
    let share = death_limit.then(|| death_share(own, room)).flatten();
    let conversion_factor = if share.as_ref().is_some_and(DeathShare::halves_conversion) { 0.5 } else { 1.0 };
    if let Some(result) = card.rule.as_ref().and_then(|rule| {
        crate::new_hex::personal(rule, report, own, room, death_limit.then_some(share.as_ref()))
    }) {
        return result;
    }
    if card.rule.as_ref().is_some_and(Rule::uses_previous_half) {
        return match own.previous_damage {
            Some(previous) => {
                let adjusted = previous / 2;
                (adjusted, format!("上一局原始伤害 {previous} × 50%，本局结算为 {adjusted}"))
            }
            None => (raw, "查不到上一局伤害，本牌未生效。".into()),
        };
    }
    if let Some(percent) = card.rule.as_ref().and_then(Rule::strong_deduction_percent) {
        let deduction = (i128::from(raw) * i128::from(percent) / 100) as i64;
        let adjusted = raw - deduction;
        return (
            adjusted,
            format!("原始伤害 {raw} × {percent}% 向下取整，扣除 {deduction}，剩余 {adjusted}"),
        );
    }
    if matches!(&card.rule, Some(Rule::Fun { variant }) if variant == "underdog") {
        let result = raw.saturating_add(8000);
        return (
            result,
            format!("全房唯一，固定加8000；原伤{raw}＋加分8000＝{result}"),
        );
    }
    if report.game_duration < 300 || raw <= 0 {
        return (raw, "不足5分钟或原始伤害为0，本局不加分。".into());
    }
    let Some(rule) = &card.rule else {
        return (raw, "未提供新版规则".into());
    };
    if matches!(rule, Rule::Boost { condition, .. } if condition == "brassBlast") {
        return (raw, "本牌由大喇叭城邦统一结算。".into());
    }
    if crate::adventure::description(rule).is_some() { return (raw, "按本局互动与挑战结果结算。".into()); }
    if rule.manual_rate().is_some() || rule.uses_damage_prediction() {
        return (raw, "等待房主确认挑战结果。".into());
    }
    let p = own.player;
    let d = raw as f64;
    if let Some(per_kill) = rule.war_god_per_mille() {
        let Some(&kills) = p.stats.get("kills").filter(|&&n| n >= 0) else {
            return (raw, "缺少击杀统计，本局不加分。".into());
        };
        let total_rate = i128::from(kills) * per_kill;
        let bonus = (i128::from(raw).saturating_mul(total_rate) / 1000)
            .min(i128::from(i64::MAX - raw)) as i64;
        let final_damage = raw + bonus;
        let rate_label = if per_kill == 7 { "0.7" } else { "1" };
        let total_label = if total_rate % 10 == 0 {
            (total_rate / 10).to_string()
        } else {
            format!("{}.{}", total_rate / 10, total_rate % 10)
        };
        return (
            final_damage,
            format!(
                "击杀{kills}次 × {rate_label}%＝加成{total_label}%，无加成上限；原伤{raw}＋加分{bonus}＝{final_damage}"
            ),
        );
    }
    if matches!(rule, Rule::Fun { variant } if variant == "tailBoosted") {
        let digit = raw % 10;
        let percent = if [0, 6, 8].contains(&digit) { 24 } else { 10 };
        let bonus = (i128::from(raw) * percent / 100) as i64;
        let final_damage = raw.saturating_add(bonus);
        return (
            final_damage,
            format!("原伤尾号{digit}，加成{percent}%；原伤{raw}＋加分{bonus}＝{final_damage}"),
        );
    }
    let calculated: Option<(f64, String)> = (|| {
        Some(match rule {
            Rule::PostGame { variant } if variant == "twin" => (
                0.0,
                "双方个人牌效和伤害互动结算后再取平均值".into(),
            ),
            Rule::PostGame { .. } => (
                0.0,
                "赛后互动在最终伤害确定后统一判定，不改变伤害分数".into(),
            ),
            Rule::Milestone { variant } => {
                let team: Vec<_> = report
                    .players
                    .iter()
                    .filter(|x| x.team_id == p.team_id)
                    .collect();
                let commander = if variant == "commanderBannerV3" {
                    kills_against_leaders(report, p).map(|kills| kills >= 2)
                } else { (|| {
                    if team.len() != 5
                        || team
                            .iter()
                            .any(|x| x.stats.get("hexTimelineVerified") != Some(&1))
                    {
                        return None;
                    }
                    let count = *p.stats.get("hexDamageLeaderKills")?;
                    let counts = team
                        .iter()
                        .filter(|x| x.participant_id != p.participant_id)
                        .map(|x| x.stats.get("hexDamageLeaderKills").copied())
                        .collect::<Option<Vec<_>>>()?;
                    Some(count >= 2 && counts.iter().all(|v| *v < count))
                })() };
                let banner = p
                    .stats
                    .get("nexusKills")
                    .filter(|&&v| v <= 1)
                    .map(|&v| v == 1 && report.winning_team_id == Some(p.team_id));
                let successes = [commander, banner]
                    .into_iter()
                    .filter(|v| *v == Some(true))
                    .count();
                let state = |v| match v {
                    Some(true) => "完成",
                    Some(false) => "未完成",
                    None => "数据不足，未判成功",
                };
                (
                    d * match successes {
                        2 if variant == "commanderBannerV3" => 0.35,
                        1 if variant == "commanderBannerV3" => 0.12,
                        2 if variant == "commanderBannerV2" => 0.30,
                        1 if variant == "commanderBannerV2" => 0.10,
                        2 => 0.15,
                        1 => 0.06,
                        _ => 0.0,
                    },
                    format!("斩帅：{}；夺旗：{}", state(commander), state(banner)),
                )
            }
            Rule::Interaction { .. } => (0.0, "互动效果在所有成员完成个人结算后统一处理".into()),
            Rule::Fun { variant } if variant == "reverseDisplay" => {
                (0.0, "数字倒序仅展示，分数不变".into())
            }
            Rule::Fun { variant } if variant == "reverseDamage" => {
                (0.0, "伤害互动完成后，将结算伤害倒序一次并计入排名".into())
            }
            Rule::Conversion {
                metric,
                rate,
                cap,
                absolute_cap,
            } => {
                let source = stat(p, if metric == ENCHANTER_TOTAL_HEAL { "totalHeal" } else { metric })?;
                let actual_rate = rate * conversion_factor;
                let effective_cap = cap * conversion_factor;
                let effective_absolute_cap = *absolute_cap as f64 * conversion_factor;
                let proportional = if *cap == 0.0 {
                    source * actual_rate
                } else {
                    (source * actual_rate).min(d * effective_cap)
                };
                let bonus = if *absolute_cap == 0 {
                    proportional
                } else {
                    proportional.min(effective_absolute_cap)
                };
                let ceiling = if *cap == 0.0 {
                    "无原伤比例或固定点数封顶".into()
                } else if *absolute_cap == 0 {
                    format!("原伤×{}%，无固定点数上限", format_percent(effective_cap))
                } else {
                    format!("min(原伤×{}%, {effective_absolute_cap})", format_percent(effective_cap))
                };
                (
                    bonus,
                    format!(
                        "{} {:0.0} × {}%；加分上限{ceiling}{}",
                        metric_name(metric)?,
                        source,
                        format_percent(actual_rate),
                        if death_limit { format!("；{}", death_share_note(share.as_ref())) } else { String::new() }
                    ),
                )
            }
            Rule::Boost {
                condition: key,
                rate,
            } => {
                let met = condition(key, report, own, room)?;
                (
                    if met { d * rate } else { 0.0 },
                    format!(
                        "{}：{}",
                        condition_name(key)?,
                        if met { "已触发" } else { "未触发" }
                    ),
                )
            }
            Rule::Fun { variant } => {
                let n = roll(report, p, &card.id);
                let mitigation_box = |rate| {
                    let actual_rate = rate * conversion_factor;
                    let source = stat(p, "damageSelfMitigated")?;
                    let mut note = format!("盲盒：缓和伤害 {source:.0} × {}%", format_percent(actual_rate));
                    if death_limit {
                        note.push_str(&format!("；{}", death_share_note(share.as_ref())));
                    }
                    Some((source * actual_rate, note))
                };
                let friends: Vec<_> = room
                    .iter()
                    .filter(|e| e.player.team_id == p.team_id)
                    .collect();
                let (bonus, note) = match variant.as_str() {
                    "coin" | "coinV2" => {
                        let head = n % 2 == 0;
                        let (heads, tails) = if variant == "coinV2" { (0.18, 0.01) } else { (0.12, 0.0) };
                        (
                            d * if head { heads } else { tails },
                            if head {
                                "硬币正面".into()
                            } else {
                                "硬币反面".into()
                            },
                        )
                    }
                    "dice" | "diceV2" => {
                        let point = n % 6 + 1;
                        let bonus = if variant == "diceV2" {
                            d * (point * 3) as f64 / 100.0
                        } else {
                            d * point as f64 * 0.02
                        };
                        (bonus, format!("骰子{point}点"))
                    }
                    "tail" => (
                        d * if [0, 6, 8].contains(&(raw % 10)) {
                            0.12
                        } else {
                            0.04
                        },
                        format!("伤害尾号{}", raw % 10),
                    ),
                    "kda" | "kdaV2" => {
                        let digit = (stat(p, "kills")? + stat(p, "assists")?) as i64 % 10;
                        let (hit, miss) = if variant == "kdaV2" { (0.18, 0.08) } else { (0.15, 0.05) };
                        (
                            d * if digit == 7 { hit } else { miss },
                            format!("参与击杀合计尾号{digit}"),
                        )
                    }
                    "assistParity" => {
                        let assists = stat(p, "assists")? as i64;
                        (
                            d * if assists % 2 == 0 { 0.10 } else { 0.05 },
                            format!("助攻数{assists}"),
                        )
                    }
                    "lucky" => {
                        if friends.len() < 2 {
                            (d * 0.06, "单人固定加6%".into())
                        } else {
                            let winner = friends
                                .iter()
                                .min_by_key(|e| roll(report, e.player, "lucky-winner"))
                                .unwrap();
                            (
                                d * if winner.user_id == own.user_id {
                                    0.12
                                } else {
                                    0.03
                                },
                                format!("今日锦鲤：{}", winner.nickname),
                            )
                        }
                    }
                    "boxBuffed" => match n % 3 {
                        0 => (stat(p, "totalHeal")? * 0.27, "盲盒：总治疗×27%".into()),
                        1 => mitigation_box(0.15)?,
                        _ => (d * 0.08, "盲盒：伤害加8%".into()),
                    },
                    "box" | "boxRatio" | "boxUncapped" => match n % 3 {
                        0 => (
                            (stat(p, "totalHeal")? * 0.2)
                                .min(if variant == "boxUncapped" {
                                    f64::INFINITY
                                } else {
                                    d * 0.1
                                })
                                .min(if variant == "box" {
                                    3000.0
                                } else {
                                    f64::INFINITY
                                }),
                            "盲盒：总治疗×20%".into(),
                        ),
                        1 => {
                            let (bonus, note) = mitigation_box(0.08)?;
                            let bonus = match variant.as_str() {
                                "box" => bonus.min(d * 0.1 * conversion_factor).min(3000.0 * conversion_factor),
                                "boxRatio" => bonus.min(d * 0.1 * conversion_factor),
                                _ => bonus,
                            };
                            (bonus, note)
                        },
                        _ => (d * 0.06, "盲盒：伤害加6%".into()),
                    },
                    "round" | "roundUncapped" => {
                        let gap = (1000 - raw % 1000) % 1000;
                        (
                            if variant == "roundUncapped" {
                                gap as f64
                            } else {
                                (gap as f64).min((d * 0.08).floor())
                            },
                            if variant == "roundUncapped" {
                                format!("距离整千{gap}，全额补齐，无额外封顶")
                            } else {
                                format!("距离整千{gap}，最多补原伤8%")
                            },
                        )
                    }
                    "code" | "codeV2" => {
                        let (hit, miss, solo_note) = if variant == "codeV2" {
                            (0.18, 0.08, "单人固定加8%")
                        } else {
                            (0.12, 0.06, "单人固定加6%")
                        };
                        let peers: Vec<_> = friends
                            .iter()
                            .filter(|e| e.user_id != own.user_id)
                            .collect();
                        if peers.is_empty() {
                            (d * miss, solo_note.into())
                        } else {
                            let peer = peers[n as usize % peers.len()];
                            let same = peer.player.stats[DAMAGE] % 10 == raw % 10;
                            (
                                d * if same { hit } else { miss },
                                format!(
                                    "与{}的伤害尾号{}",
                                    peer.nickname,
                                    if same { "相同" } else { "不同" }
                                ),
                            )
                        }
                    }
                    "fortune" => {
                        let index = n % 3;
                        (
                            d * (index + 1) as f64 * 0.03,
                            format!("抽到{}", ["小吉", "中吉", "大吉"][index as usize]),
                        )
                    }
                    "fortuneBuffed" => {
                        let index = (n % 3) as usize;
                        (
                            d * [0.06, 0.08, 0.11][index],
                            format!("抽到{}", ["小吉", "中吉", "大吉"][index]),
                        )
                    }
                    _ => return None,
                };
                (bonus, note)
            }
        })
    })();
    match calculated {
        None => (raw, "缺少本牌所需统计，本局不加分。".into()),
        Some((bonus, note)) => {
            // Additional clamps exist only for historical capped rule versions.
            let ceiling = match rule {
                Rule::Conversion { cap, .. } if *cap > 0.0 => Some(0.4),
                Rule::Fun { variant } if matches!(variant.as_str(), "box" | "boxRatio") => {
                    Some(0.1)
                }
                Rule::Fun { variant } if variant == "round" => Some(0.15),
                _ => None,
            };
            let calculated = bonus.max(0.0).floor();
            let points = if let Some(cap) = ceiling {
                calculated.min((d * cap).floor())
            } else {
                calculated
            } as i64;
            (
                raw.saturating_add(points),
                format!(
                    "{note}；原伤 {raw} ＋加分 {points} ＝ {}",
                    raw.saturating_add(points)
                ),
            )
        }
    }
}
