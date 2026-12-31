export const cityEvents = {
  onePiece: { route: 'onePiece', name: 'ONE PIECE', scope: '三人以上', effect: '20,000 伤害宝藏，只有你选独吞才能独得。', detail: '没人抢就全员平分。只有一人抢，他全拿。两人以上抢，抢的人各扣5%结算伤害，选平分的人分完宝藏。全员抢则宝藏沉海。开场12秒，秘密选择60秒，超时算平分。' },
  banquet: {"route": "banquet", "name": "鸿门宴", "scope": "三人以上", "effect": "敬一杯酒，留一杯酒。美酒加8%，毒酒扣4%。", "detail": "全房随机形成敬酒闭环，敬酒与换杯各30秒，超时随机。各人最终喝两杯，增幅合计为+16%、+4%或−8%。秘密选择赛后揭晓。敬酒名单未完整同队参赛时，本局酒杯不加不扣。"},
  treasury: {"route": "treasury", "name": "富可敌国", "scope": "国库补助", "effect": "金币和伤害都低于队内平均时，每少1金币补1点伤害。", "detail": "海克斯结算后，按同队参赛成员的金币和伤害分别计算平均值，向下取整。每少1金币补1点固定伤害，每人最多补6000，最多补到队内平均伤害。金币数据不全时全员不发放。"},
  tournament: {"route": "tournament", "name": "天下第一武道会", "scope": "全房共享", "effect": "随机三项比试，每项冠军增加4000伤害。", "detail": "比赛项目从击杀、助攻、承伤、治疗、控制得分、金币、最高暴击中抽取。并列冠军平分该项4000，余数按对局席位补齐；独占三项冠军再加4000。某项数据不全仅跳过该项。"},
  emperor: {"route": "emperor", "name": "功高震主", "scope": "上局冠军在场", "effect": "上局第一成为皇帝，先加15%。有人超过，皇位就动摇。", "detail": "按本局原始伤害比较，每位超过皇帝的人增加8%结算伤害，皇帝增幅减少5个百分点，五人局最低降到−5%；原伤持平不算超过。屏蔽改变皇帝身份或退出排名的相关海克斯。"},
  deathBook: {"route": "deathBook", "name": "生死簿", "scope": "全房共享", "effect": "每人一道任务，完成可获得6%至22%增伤。", "detail": "优先按英雄定位分配。击杀与助攻合计15次加6%，30次助攻加10%，亲手击杀敌方每人一次加12%，三杀加16%，参与一血和一塔加18%，亲手击杀敌方每人两次加22%。"},
  shuffle: {"route": "shuffle", "name": "乾坤未定", "scope": "全房共享", "effect": "全员锁牌后，海克斯随机向左或向右传一位。", "detail": "按房间座位传递。身份、跨局、提前指定及强制发放的牌不进入本城邦牌池。"},
  rebellion: {
    route: 'rebellion', name: '乱臣贼子', scope: '隐藏联动', linked: true,
    effect: '秘密站队皇帝或反贼，获胜阵营加12%结算伤害。',
    detail: '同一对皇帝与反贼连续两局触发相关剧情，下局两人均参赛且至少3人时必定触发。房主开启的完美谢幕优先。首领不能换边，以两人的原始伤害定胜负，平局不加分，未选择默认拥护皇帝。',
  },

  littleK: {
    route: 'little-k',
    name: '小K子',
    scope: '全房共享',
    effect: '房间击杀最多的人直接拿第 1 名。',
    detail: '击杀并列时，先达到该人头数的人胜出。无法分出先后时，比较结算伤害。其余玩家按结算伤害排名。',
  },
  heartsteel: {
    route: 'heartsteel',
    name: '强行钢',
    scope: '全房共享',
    effect: '打完时装备栏里有心之钢的房间队友，结算伤害加 10%。',
    detail: '其他队友的伤害照常结算。本局抽不到「开摆」和「为朕而死，岂不应当？」。',
  },
  chaos: {
    route: 'chaos',
    name: '混乱之地',
    scope: '全房共享',
    effect: '己方每击杀一次，每位房间队友各抽 1～5% 伤害加成。己方每死亡一次，再各抽 1～5% 扣减。',
    detail: '计入游戏里同队五人的击杀和死亡，加减相抵后按净变化结算。',
  },
  quickRefine: {
    route: 'quick-refine',
    name: '顷刻炼化',
    scope: '全房共享',
    effect: '10 秒内再次亲手击杀敌方英雄，每次增伤 2%。60 秒内每死满 3 次，扣 5% 伤害。',
    detail: '每次击杀刷新 10 秒计时。死亡满 3 次扣一次，已计算的死亡不再计入下一组。加减相抵后结算，伤害最低为 0。对局不足 5 分钟或时间线不完整时不加不扣。',
  },
  perfectFarewell: {
    route: 'perfect-farewell',
    name: '完美谢幕',
    scope: '房主手动开启',
    manual: true,
    effect: '这把打完，按每个人在这个房间的原始平均伤害排名。',
    detail: '把每个人在这个房间打过的全部有效对局原始伤害加起来，再除以他自己的参赛局数。这把也算，所有局外海克斯加成都不计入平均。',
  },
  totalMadness: {
    route: 'total-madness',
    name: '彻底疯狂',
    scope: '全房共享',
    effect: '全员的结算伤害逐位倒序，用反转后的伤害排名。',
    detail: '海克斯和伤害互动先算完，再反转。比如 123,450 会变成 54,321。',
  },
  brassBlast: {
    route: 'brass-blast',
    name: '大喇叭',
    scope: '全房共享',
    effect: '局内选中「黄铜爆音」的人增加10%伤害，其他人不增不减。',
    detail: '本城邦有5%概率出现。结算时核对客户端记录的局内海克斯，确认选中「黄铜爆音」后才获得10%结算伤害，未选中者维持原结算伤害。',
  },
  dormVsSolo: {
    route: 'dorm-vs-solo',
    name: '孤立无援',
    scope: '四至五人开黑',
    effect: '随机一名房间内队友被孤立无援，因此获得结算伤害增幅。',
    detail: '其余人绑定为团队。先结算海克斯，再比较团队平均伤害与孤立者加成后的伤害。团队三人时，孤立者加 15%，团队四人时加 25%。',
  },
}

export function cityRuleDetail(city, damageCapPercent) {
  return city.route === 'chaos' && damageCapPercent != null
    ? `${city.detail} 最多加 ${damageCapPercent}% 或扣 ${damageCapPercent}%。`
    : city.detail
}

export function cityAdjustmentText(adjustment, compact = false) {
  if (adjustment.kind === 'adventure') return adjustment.text
  if (adjustment.kind === 'perfectFarewell') {
    const prior = Number(adjustment.previousDamage).toLocaleString('zh-CN')
    return '前 ' + adjustment.previousGames + ' 局共 ' + prior + ' 原始伤害 · 加上本局原始伤害后取平均'
  }
  if (adjustment.kind === 'totalMadness') return '倒序得到 ' + adjustment.reversedDigits
  if (adjustment.kind === 'brassBlast') return adjustment.selected ? '局内已选黄铜爆音 · 伤害 +10%' : '局内未选黄铜爆音 · 伤害不变'
  if (adjustment.kind === 'quickRefineMissingTimeline') return compact ? '时间线不完整' : '未获得完整的击杀与死亡记录，本局不加不扣。'
  if (adjustment.kind === 'quickRefineStreak') {
    const { followupKills, deathTriples, percent } = adjustment
    const net = percent <= -100 ? '伤害扣至 0' : `净变化 ${percent > 0 ? '+' : ''}${percent}%`
    if (compact) return net
    if (!followupKills && !deathTriples) return '本局未触发连杀奖励或死亡扣减。'
    const changes = []
    if (followupKills) changes.push(`10 秒内接杀 ${followupKills} 次 +${followupKills * 2}%`)
    if (deathTriples) changes.push(`60 秒内阵亡 3 次 × ${deathTriples} 组 −${deathTriples * 5}%`)
    if (changes.length > 1 || percent <= -100) changes.push(net)
    return changes.join(' · ')
  }
  if (adjustment.kind === 'quickRefineUnavailable') return '这局查不到秒杀次数，伤害照常结算。'
  if (adjustment.kind === 'quickRefine') {
    if (adjustment.quickKills == null) return '旧规则 · 未读到完整击杀时间线'
    return '旧规则 · ' + adjustment.quickKills + ' 次接杀 · 伤害 +' + adjustment.percent + '%'
  }
  if (adjustment.kind === 'heartsteel') {
    if (adjustment.equipped == null) return '装备记录不全 · 伤害照常结算'
    return adjustment.equipped ? '持有心之钢 · 伤害 +10%' : '未出心之钢 · 伤害照常结算'
  }
  const { kills, deaths, gainPercent, lossPercent, percent } = adjustment
  const cap = percent !== gainPercent - lossPercent ? '（已达幅度限制）' : percent < -100 ? '（伤害扣至 0）' : ''
  return `${kills} 次击杀 +${gainPercent}% · ${deaths} 次死亡 −${lossPercent}% · 净变化 ${percent > 0 ? '+' : ''}${percent}%${cap}`
}

export const isolatedCityComparison = '先结算海克斯，再比较团队平均伤害与孤立者加成后的伤害。'

export function isCityTie(settlement) {
  const comparison = settlement.cityComparison
  return !!comparison && comparison.dormDamage === comparison.soloDamage
}
