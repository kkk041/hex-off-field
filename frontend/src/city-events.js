export const cityEvents = {
  littleK: {
    route: 'little-k',
    name: '小K子',
    scope: '全房共享',
    effect: '房间击杀最多的人直接拿第 1 名。',
    detail: '击杀并列时，先达到该人头数的人胜出。无法分出先后时，比较结算伤害。其余玩家按结算伤害排名。',
  },
  dormVsSolo: {
    route: 'dorm-vs-solo',
    name: '女生宿舍VS公狗',
    scope: '四至五人开黑',
    effect: '公狗被女生宿舍孤立，因此获得结算伤害增幅。',
    detail: '随机抽一人当公狗，其余人绑定为女生宿舍。先结算海克斯，再比较宿舍平均伤害与公狗加成后伤害。三人抱团加 20%，四人抱团加 30%。',
  },
}

export function isCityTie(settlement) {
  const comparison = settlement.cityComparison
  return !!comparison && comparison.dormDamage === comparison.soloDamage
}
