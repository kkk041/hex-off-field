export const cityEvents = {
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
    effect: '从你打伤对面英雄的第一下算起，1 秒内亲手把他秒掉，结算伤害就加 3%。',
    detail: '这局第一杀也算，秒得越多加得越多，上不封顶。',
    pausedReason: '赛后还查不到秒杀次数，这个城邦暂时抽不到。',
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

export function cityAdjustmentText(adjustment) {
  if (adjustment.kind === 'perfectFarewell') {
    const prior = Number(adjustment.previousDamage).toLocaleString('zh-CN')
    return '前 ' + adjustment.previousGames + ' 局共 ' + prior + ' 原始伤害 · 加上本局原始伤害后取平均'
  }
  if (adjustment.kind === 'totalMadness') return '倒序得到 ' + adjustment.reversedDigits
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
