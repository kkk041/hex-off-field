const number = new Intl.NumberFormat('zh-CN')
export const adminNumber = value => Number.isFinite(value) ? number.format(value) : '未提供'
export const adminDate = value => Number.isFinite(value) && value > 0 ? new Date(value).toLocaleString('zh-CN', { hour12: false }) : '未记录'

const yesNo = value => value === true || value === 1 ? '是' : value === false || value === 0 ? '否' : '未提供'
const seconds = value => Number.isFinite(value) ? `${Math.floor(value / 60)}分${Math.floor(value % 60)}秒` : '未提供'
const metric = (key, label, hint = '', type = 'number') => ({ key, label, hint, type })

const groups = [
  ['战斗表现', [metric('kills', '击杀'), metric('deaths', '死亡'), metric('assists', '助攻'), metric('champLevel', '结束时等级'),
    metric('doubleKills', '双杀次数'), metric('tripleKills', '三杀次数'), metric('quadraKills', '四杀次数'), metric('pentaKills', '五杀次数'),
    metric('largestMultiKill', '单次最多连杀', '一次连续多杀中击杀的人数，例如三杀记为3。'),
    metric('largestKillingSpree', '不死最高连杀', '两次死亡之间最多完成的击杀数。'), metric('killingSprees', '连杀次数'),
    metric('largestCriticalStrike', '最高单次暴击'), metric('firstBloodKill', '拿下一血', '', 'boolean'), metric('firstBloodAssist', '助攻一血', '', 'boolean')]],
  ['输出伤害', [metric('totalDamageDealtToChampions', '对英雄总伤害', '实际对敌方英雄造成的伤害；也是局外海克斯结算的原始伤害。'),
    metric('physicalDamageDealtToChampions', '对英雄物理伤害'), metric('magicDamageDealtToChampions', '对英雄魔法伤害'), metric('trueDamageDealtToChampions', '对英雄真实伤害'),
    metric('totalDamageDealt', '全部目标总伤害', '包含英雄、小兵、野怪等，不等于对英雄伤害。'), metric('physicalDamageDealt', '全部目标物理伤害'),
    metric('magicDamageDealt', '全部目标魔法伤害'), metric('trueDamageDealt', '全部目标真实伤害')]],
  ['承伤与支援', [metric('totalDamageTaken', '承受总伤害'), metric('physicalDamageTaken', '承受物理伤害'), metric('magicDamageTaken', '承受魔法伤害'), metric('trueDamageTaken', '承受真实伤害'),
    metric('damageSelfMitigated', '自我缓和伤害', '通过护甲、魔抗和减伤等抵消的伤害。'), metric('totalHeal', '总治疗量', '包含对自己和队友的治疗，不等于只治疗队友。'),
    metric('totalHealsOnTeammates', '治疗队友'), metric('totalDamageShieldedOnTeammates', '为队友提供护盾'), metric('totalUnitsHealed', '治疗单位数'),
    metric('timeCCingOthers', '控制得分', '客户端赛后面板显示的控制得分。'), metric('totalTimeCrowdControlDealt', '全部控制时长', '客户端单独统计的累计控制时长。', 'seconds'),
    metric('longestTimeSpentLiving', '最长连续存活', '', 'seconds'), metric('totalTimeSpentDead', '累计死亡时间', '', 'seconds')]],
  ['经济与视野', [metric('goldEarned', '获得金币'), metric('goldSpent', '花费金币'), metric('totalMinionsKilled', '击杀小兵'), metric('neutralMinionsKilled', '击杀野怪'),
    metric('neutralMinionsKilledTeamJungle', '己方野区野怪'), metric('neutralMinionsKilledEnemyJungle', '敌方野区野怪'), metric('visionScore', '视野得分'),
    metric('wardsPlaced', '放置守卫'), metric('wardsKilled', '摧毁守卫'), metric('visionWardsBoughtInGame', '购买控制守卫'), metric('sightWardsBoughtInGame', '购买侦查守卫')]],
  ['推塔与战略目标', [metric('damageDealtToTurrets', '对防御塔伤害'), metric('damageDealtToObjectives', '对战略目标伤害', '客户端统计的防御建筑、史诗野怪等战略目标伤害。'),
    metric('turretKills', '摧毁防御塔'), metric('inhibitorKills', '摧毁召唤水晶'), metric('nexusKills', '水晶最后一击', '敌方主水晶的击杀归属；用于“斩帅夺旗”的夺旗条件。'),
    metric('firstTowerKill', '拿下第一座塔', '', 'boolean'), metric('firstTowerAssist', '助攻第一座塔', '', 'boolean'), metric('firstInhibitorKill', '拿下首个召唤水晶', '', 'boolean'),
    metric('firstInhibitorAssist', '助攻首个召唤水晶', '', 'boolean'), metric('dragonKills', '击杀小龙'), metric('baronKills', '击杀纳什男爵')]],
  ['对局结果与海克斯判定', [metric('win', '本局结果', '', 'outcome'), metric('gameEndedInSurrender', '投降结束', '', 'boolean'), metric('gameEndedInEarlySurrender', '提前投降结束', '', 'boolean'),
    metric('hexTimelineVerified', '击杀时间线核对通过', '所有人的击杀与死亡数均与赛后统计一致。', 'boolean'),
    metric('hexFollowupKills10s', '10秒内接杀次数', '顷刻炼化每次接杀增伤2%，每次亲手击杀重新计时。'),
    metric('hexDeathTriples60s', '60秒内死亡3次的组数', '顷刻炼化每组扣5%，每次死亡只计入一组。'),
    metric('hexDamageLeaderKills', '击杀敌方伤害王次数', '对方原始对英雄伤害最高者；并列时合并计算。'), metric('subteamPlacement', '小队最终名次')]],
]

export function adminStatGroups(stats = {}) {
  return groups.map(([title, metrics]) => ({ title, entries: metrics.flatMap(m => {
    const value = stats[m.key] ?? (m.key === 'magicDamageTaken' ? stats.magicalDamageTaken : undefined)
    if (value == null) return []
    const formatted = m.type === 'boolean' ? yesNo(value) : m.type === 'outcome' ? value === 1 || value === true ? '胜利' : value === 0 || value === false ? '失败' : '未提供' : m.type === 'seconds' ? seconds(value) : adminNumber(value)
    return [{ label: m.label, value: formatted, hint: m.hint }]
  }) })).filter(group => group.entries.length)
}

export function auditLabel(action) {
  return { 'card.publish': '发布海克斯版本', 'city.settings': '修改城邦设置', 'card.enable': '重新启用海克斯', 'card.batch_disable': '按选取率停用海克斯', 'account.healing_card': '调整奶王必出', 'account.status': '修改账号状态', 'account.permission': '修改后台权限', 'account.bootstrap_super': '初始化超级管理员' }[action] ?? '管理操作'
}

export function auditFacts(audit) {
  const d = audit.details ?? {}
  if (audit.action === 'city.settings') return [
    ['城邦状态', d.before?.enabled ? '已启用' : '已停用', d.after?.enabled ? '已启用' : '已停用'],
    ...(d.after?.probability != null ? [['触发概率', `${d.before?.probability}%`, `${d.after.probability}%`]] : []),
    ...(Boolean(d.before?.damageCapEnabled) !== Boolean(d.after?.damageCapEnabled) ? [[
      '伤害幅度限制', d.before?.damageCapEnabled ? '已启用' : '已关闭', d.after?.damageCapEnabled ? '已启用' : '已关闭',
    ]] : []),
  ]
  if (audit.action === 'card.enable') return [['抽牌池状态', '已停用', '已启用']]
  if (audit.action === 'card.batch_disable') return [['停用的海克斯', '已启用', (d.cards ?? []).join('、')]]
  if (audit.action === 'card.publish') {
    const fields = [['海克斯名称', 'name'], ['分类', 'category'], ['效果', 'effect'], ['限制与说明', 'detail']]
    return [...fields.map(([label, key]) => [label, d.before?.[key] ?? '新增海克斯', d.after?.[key] ?? '未记录']), ['抽牌池状态', '—', d.enabled ? '已启用' : '已停用']]
  }
  if (audit.action === 'account.healing_card') return [['奶王必出', d.before ? '已开启' : '已关闭', d.enabled ? '已开启' : '已关闭']]
  if (audit.action === 'account.permission') return [['后台访问权限', d.before ? '允许访问' : '无权限', d.isAdmin ? '允许访问' : '无权限']]
  if (audit.action === 'account.status') return [['账号状态', '—', d.disabled ? '已停用，退出登录并解除采集器配对' : '正常，可以登录']]
  if (audit.action === 'account.bootstrap_super') return [['设置结果', '—', '设为唯一超级管理员，可分配后台权限']]
  return [['操作说明', '—', '该记录来自早期版本，暂无可展示的中文说明。']]
}
