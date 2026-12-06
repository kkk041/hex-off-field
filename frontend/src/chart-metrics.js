export const metricGroups = [
  { name: '对英雄造成伤害', metrics: [
    ['totalDamageDealtToChampions', '对英雄的总伤害'], ['physicalDamageDealtToChampions', '对英雄的物理伤害'],
    ['magicDamageDealtToChampions', '对英雄的魔法伤害'], ['trueDamageDealtToChampions', '对英雄的真实伤害'],
  ] },
  { name: '总造成伤害', metrics: [
    ['totalDamageDealt', '造成总伤害'], ['physicalDamageDealt', '造成物理伤害'], ['magicDamageDealt', '造成魔法伤害'],
    ['trueDamageDealt', '造成真实伤害'], ['damageDealtToTurrets', '对防御塔的总伤害'], ['damageDealtToObjectives', '对战略点的总伤害'],
  ] },
  { name: '承受伤害和治疗', metrics: [
    ['totalHeal', '输出治疗效果'], ['totalHealsOnTeammates', '对队友的治疗'], ['totalDamageTaken', '承受伤害'],
    ['physicalDamageTaken', '承受物理伤害'], ['magicDamageTaken', '承受魔法伤害'], ['trueDamageTaken', '承受的真实伤害'],
    ['damageSelfMitigated', '自我缓和的伤害'], ['totalDamageShieldedOnTeammates', '为队友提供护盾'],
  ] },
  { name: '收入', metrics: [['goldEarned', '获得金钱'], ['goldSpent', '花费金钱']] },
  { name: '视野', metrics: [
    ['visionScore', '视野得分'], ['wardsPlaced', '放置守卫'], ['wardsKilled', '摧毁守卫'], ['visionWardsBoughtInGame', '购买控制守卫'],
  ] },
  { name: '野怪和小兵', metrics: [
    ['totalMinionsKilled', '击杀小兵'], ['neutralMinionsKilled', '击杀野怪'],
    ['neutralMinionsKilledTeamJungle', '击杀我方野怪'], ['neutralMinionsKilledEnemyJungle', '击杀敌方野怪'],
  ] },
  { name: '战斗表现', metrics: [
    ['kills', '击杀'], ['deaths', '死亡'], ['assists', '助攻'], ['timeCCingOthers', '控制敌人时间（秒）'],
    ['largestKillingSpree', '最长连杀'], ['largestMultiKill', '最多连续击杀'],
  ] },
]

export const adjustedGroup = { name: '局外海克斯', metrics: [['adjustedDamage', '海克斯结算伤害'], ['originalDamage', '原始对英雄伤害']] }

export function metricValue(player, key) {
  const value = key === 'adjustedDamage' || key === 'originalDamage' ? player.result?.[key]
    : key === 'magicDamageTaken' ? player.stats?.magicDamageTaken ?? player.stats?.magicalDamageTaken : player.stats?.[key]
  return Number.isFinite(value) && value >= 0 ? value : null
}

export function chartAxis(maximum, count = 8) {
  const max = Number.isFinite(maximum) && maximum > 0 ? maximum : 1
  const raw = max / count
  const magnitude = 10 ** Math.floor(Math.log10(raw))
  const fraction = raw / magnitude
  const step = (fraction < 1.5 ? 1 : fraction < 3 ? 2 : fraction < 7 ? 5 : 10) * magnitude
  const ceiling = Math.ceil(max / step) * step
  return { maximum: ceiling, ticks: Array.from({ length: Math.round(ceiling / step) + 1 }, (_, index) => Number((index * step).toPrecision(12))) }
}

export function chartPlayers(players, ownTeam) {
  return players.toSorted((a, b) => {
    const ownA = String(a.teamId) === String(ownTeam)
    const ownB = String(b.teamId) === String(ownTeam)
    return Number(ownB) - Number(ownA) || Number(ownB && !!b.own) - Number(ownA && !!a.own)
  })
}
