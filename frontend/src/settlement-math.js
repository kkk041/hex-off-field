const numbers = new Intl.NumberFormat('zh-CN')
const fmt = value => Number.isFinite(value) ? numbers.format(value) : '未提供'
const percent = value => Number.isFinite(value) ? `${(value * 100).toFixed(1)}%` : '未提供'
const statNames = { doubleKills: '双杀次数', kills: '击杀', deaths: '死亡', assists: '助攻', totalHeal: '总治疗量', totalHealsOnTeammates: '队友治疗量', totalDamageShieldedOnTeammates: '队友护盾量', totalDamageTaken: '承受伤害', damageSelfMitigated: '缓和伤害', timeCCingOthers: '控制敌人时间（秒）', goldEarned: '获得金币', goldSpent: '已花金币', turretKills: '推塔次数', longestTimeSpentLiving: '最长存活（秒）', largestMultiKill: '最大多杀', largestKillingSpree: '最高连续击杀', champLevel: '结束等级', physicalDamageDealtToChampions: '对英雄物理伤害', magicDamageDealtToChampions: '对英雄魔法伤害', trueDamageDealtToChampions: '对英雄真实伤害', damageDealtToObjectives: '对目标伤害', damageDealtToTurrets: '推塔伤害', physicalDamageTaken: '承受物理伤害', magicDamageTaken: '承受魔法伤害' }

function roomDeathShare(result, game) {
  const card = result.appliedCard ?? result.card
  if (!card?.halveOnHighDeathShare || result.cardDisabled) return null
  const player = game.players.find(p => p.participantId === result.participantId)
  const entrants = game.settlement?.players
  if (!player || !entrants) return null
  const participants = new Set(entrants.map(p => p.participantId))
  const deaths = game.players.filter(p => p.teamId === player.teamId && participants.has(p.participantId))
    .map(p => p.stats?.deaths)
  if (!deaths.every(n => Number.isSafeInteger(n) && n >= 0)) return null
  const total = deaths.reduce((sum, n) => sum + n, 0)
  const own = player.stats?.deaths
  if (!Number.isSafeInteger(own) || own < 0) return null
  return { own, total, halved: total > 0 && own * 100 >= total * 45 }
}

export function scarsReplacementRate(result, game) {
  const { rule } = result.appliedCard ?? result.card ?? {}
  if (rule?.kind !== 'milestone' || result.cardDisabled) return undefined
  const rate = ({ scars: 80, scars60: 60 })[rule.variant]
  return roomDeathShare(result, game)?.halved ? rate / 2 : rate
}

export function calculationFacts(result, game) {
  const player = game.players.find(p => p.participantId === result.participantId)
  if (!player) return []
  const team = game.players.filter(p => p.teamId === player.teamId)
  const stat = (p, key) => p.stats?.[key] ?? (key === 'magicDamageTaken' ? p.stats?.magicalDamageTaken : undefined)
  const sum = key => team.every(p => Number.isFinite(stat(p, key))) ? team.reduce((n, p) => n + stat(p, key), 0) : null
  const teamKills = sum('kills')
  const participation = p => Number.isFinite(teamKills) && Number.isFinite(stat(p, 'kills')) && Number.isFinite(stat(p, 'assists')) ? teamKills > 0 ? (stat(p, 'kills') + stat(p, 'assists')) / teamKills : 0 : null
  const all = team.map(participation)
  const ownShare = sum('totalDamageDealtToChampions') > 0 ? result.originalDamage / sum('totalDamageDealtToChampions') : null
  const rule = result.appliedCard?.rule ?? result.card?.rule
  if (rule?.kind === 'interaction' && rule.variant === 'bloodSwap') return [['交换比例', '双方各自原始伤害的10%，分别向下取整'], ['交换对象', '随机一位同队房间队友。对象和实际差额见好友互动明细']]
  if (rule?.kind === 'interaction' && ['theft', 'theft4'].includes(rule.variant)) return [['偷取比例', '每位同队房间队友原始伤害的' + (rule.variant === 'theft4' ? 4 : 3) + '%，逐笔向下取整'], ['实际到账', '队友实际扣掉的分数，逐笔见好友互动明细']]
  if (rule?.kind === 'postGame' && rule.variant === 'twin') return [['计算方式', '双方伤害取均值，向下取整'], ['惩罚', '均值为房间最低时，两人各受双倍惩罚']]
  if (rule?.kind === 'postGame' && rule.variant === 'imperialBrand') return [['臣子要求', '第二件成装购买骑士之誓，赛后由房主确认'], ['遵旨', '目标结算伤害加 5%'], ['违令', '目标结算伤害扣 8%']]
  if (rule?.kind === 'fun' && (result.appliedCard ?? result.card)?.halveOnHighDeathShare) return []
  if (rule?.kind === 'fun' && rule.variant === 'previousHalf') return [['结算基准', '上一局原始对英雄伤害 × 50%，向下取整']]
  const strongRate = rule?.kind === 'fun' && ({ strong: 30, strong15: 15 })[rule.variant]
  if (strongRate) return [['扣减比例', `原始对英雄伤害的${strongRate}%`], ['取整方式', '扣除的伤害向下取整']]
  if (rule?.kind === 'fun' && rule.variant === 'underdog') return [['牌效', '固定增加8,000伤害'], ['计算方式', `${fmt(result.originalDamage)} + 8,000 = ${fmt(result.originalDamage + 8000)}`], ['选择限制', '每轮全房间只会出现一张，刷新也算'], ['作者寄语', '希望选择此海克斯的人心里有数']]
  const warGodRate = rule?.kind === 'milestone' && ({ warGod: '1%', warGod07: '0.7%', warGod08: '0.8%' })[rule.variant]
  if (warGodRate) {
    const rate = warGodRate
    return [['击杀次数', fmt(stat(player, 'kills'))], ['每次击杀加成', `原始伤害的${rate}`], ['加成上限', '无上限'], ['计算方式', `原始伤害 × 击杀次数 × ${rate}，加分向下取整`]]
  }
  if (['claimCredit', 'damageLoan', 'lossStreak', 'winStreak', 'killFocus'].includes(rule?.variant)) return []
  if (rule?.kind === 'milestone' && rule.variant === 'fiveItems') {
    const slots = Array.from({ length: 6 }, (_, index) => stat(player, `item${index}`))
    return [['结束时占用格数', slots.every(Number.isFinite) ? `${slots.filter(item => item > 0).length} / 6` : '未提供'], ['达标加成', '原始伤害 × 18%']]
  }
  if (rule?.kind === 'milestone' && ['noItemsEight', 'noItemsSix'].includes(rule.variant)) {
    return [['禁买装备时间', '开局至 ' + (rule.variant === 'noItemsSix' ? 6 : 8) + ':00 前'], ['达标加成', '原始伤害 × 20%']]
  }
  if (rule?.kind === 'milestone') {
    const minutes = Math.floor(game.duration / 60)
    switch (rule.variant) {
      case 'femaleKillsEnemy': return [['每次击杀敌方女性英雄', '+1.2%'], ['群雄争霸', '仅敌方无女性英雄时，直接加12%']]
      case 'commanderBannerV3': {
        const enemies = game.players.filter(p => p.teamId !== player.teamId)
        const highest = enemies.length === 5 ? Math.max(...enemies.map(p => stat(p, 'kills'))) : NaN
        const leaders = enemies.filter(p => stat(p, 'kills') === highest)
        const against = p => stat(player, 'hexKillsAgainst' + p.participantId) ?? 0
        const verified = highest > 0 && stat(player, 'hexKillBreakdownVerified') === 1
          && enemies.reduce((total, p) => total + against(p), 0) === stat(player, 'kills')
        const count = leaders.reduce((total, p) => total + against(p), 0)
        return [['敌方击杀王', highest > 0 ? leaders.map(p => p.gameName || '席位 ' + p.participantId).join('、') + ' · ' + highest + ' 杀' : '无有效记录'],
          ['斩帅', verified ? '击杀 ' + count + ' / 2 次' : '缺少有效击杀明细'],
          ['夺旗', stat(player, 'nexusKills') === 1 ? '主水晶最后一击' : '没有最后一击记录'],
          ['奖励', '单项 +12%，两项共 +35%']]
      }
      case 'femaleKills': return [['叠加方式', '亲手击杀敌方女性英雄，每次加1.2%原始伤害。同一英雄重复击杀照算，无上限。'], ['群雄争霸', '双方都没有女性英雄时，伤害加10%。']]
      case 'changeDigit': return [['换算方式', '随机抽一位数字，翻倍或减半']]
      case 'roomAverage': return [['换算方式', '同队四名房间成员的原始伤害平均值']]
      case 'roomAverageFlexible': return [['触发条件', '至少 3 名房间成员同队参赛'], ['换算方式', '其余同队房间成员的原始伤害平均值，向下取整后替代原伤']]
      case 'slowCookTiered': {
        const first = Math.min(10, Math.max(0, minutes - 10))
        const second = Math.max(0, minutes - 20)
        return [['10至20分钟', fmt(first) + ' 分钟 × 1.0%'], ['20分钟以后', fmt(second) + ' 分钟 × 1.2%'], ['累计加成', percent((first * 10 + second * 12) / 1000)]]
      }
      case 'slowCookThreeStages': {
        const start = Math.min(10, minutes)
        const middle = Math.min(10, Math.max(0, minutes - 10))
        const end = Math.max(0, minutes - 20)
        return [['累计加成', percent((start * 5 + middle * 10 + end * 12) / 1000)],
          ['前10分钟', fmt(start) + ' 分钟 × 0.5%'], ['10至20分钟', fmt(middle) + ' 分钟 × 1.0%'],
          ['20分钟以后', fmt(end) + ' 分钟 × 1.2%']]
      }
      case 'slowCook': return [['打满分钟数', fmt(minutes)], ['加成比例', percent(minutes * .008)]]
      case 'quickDraw': return [['打满分钟数', fmt(minutes)], ['伤害变化', percent((250 - minutes * 8) / 1000)]]
      case 'enchanterHealBonus': return [['总治疗量', fmt(stat(player, 'totalHeal'))], ['治疗转化比例', '100%']]
      case 'enchanterHealDamage': return [['总治疗量', fmt(stat(player, 'totalHeal'))], ['等额替代原伤', fmt(result.healingReplacement)]]
      case 'scars':
      case 'scars60': {
        const taken = stat(player, 'totalDamageTaken')
        const rate = scarsReplacementRate(result, game)
        if (rate == null) return []
        const baseline = Number.isFinite(taken) ? `${fmt(taken)} × ${rate}% = ${fmt(Math.floor(taken * rate / 100))}（向下取整）` : '缺少承伤数据，沿用原始伤害'
        return [['总承受伤害', fmt(taken)], ['替代原伤', baseline]]
      }
      case 'slapThreeQuarters': return [['控制得分', fmt(stat(player, 'timeCCingOthers'))], ['每点加成', '原始伤害的0.75%']]
      case 'slapQuarter': return [['控制得分', fmt(stat(player, 'timeCCingOthers'))], ['每点加成', '原始伤害的0.25%']]
      case 'slap': return [['控制得分', fmt(stat(player, 'timeCCingOthers'))], ['每点加成', '原始伤害的0.1%']]
    }
  }
  if (rule?.kind === 'postGame' && ['television', 'hatred', 'scratch'].includes(rule.variant)) return []
  if (rule?.variant === 'reverseDamage') return [['反转时机', '伤害互动全部完成后，数字倒序一次'], ['数字示例', '123456→654321；12000→21'], ['最终排名', '使用反转后的数值'], ['增伤上限', '不受常规15%上限限制']]
  if (rule?.kind === 'interaction' && ['selfDestruct', 'diveBomb'].includes(rule.variant)) return [['影响范围', '实际同队参赛的房间成员'], ['扣分基数', '每个人自己的原始伤害'], ['随机比例', '5%～10%的整数，每人独立抽取'], ['自己的比例', rule.variant === 'diveBomb' ? '固定10%，不会额外再扣一轮随机比例' : '独立抽取5%～10%'], ['叠加方式', '多张牌的扣分按原伤相加，不逐次乘算'], ['随机结果', '按本局固定，目标和实际扣分见好友互动明细']]
  if (rule?.kind === 'postGame') return [['比较方式', '按最终伤害比较'], ['牌效类型', '赛后互动'], ['参与范围', '本局和你同队的房间队友'], ['选择限制', '每轮全房间只会出现一张，刷新也算'], ['约定说明', '惩罚和奖励由房间队友约定']]
  if (rule?.kind === 'milestone') {
    const verified = team.length === 5 && team.every(p => stat(p, 'hexTimelineVerified') === 1 && Number.isFinite(stat(p, 'hexDamageLeaderKills')))
    const count = stat(player, 'hexDamageLeaderKills')
    const peers = team.filter(p => p.participantId !== player.participantId)
    return [['击杀敌方伤害王次数', verified ? fmt(count) : '时间线不足，未判成功'],
      ['其他队友最高次数', verified ? fmt(Math.max(...peers.map(p => stat(p, 'hexDamageLeaderKills')))) : '未提供'],
      ['斩帅判定', '至少2次且独占本方最多；敌方伤害王并列时合并计算'],
      ['水晶最后一击', stat(player, 'nexusKills') === 1 ? '客户端记录归属本人' : stat(player, 'nexusKills') === 0 ? '不归属本人' : '缺少记录，未判成功'],
      ['奖励规则', rule.variant === 'commanderBannerV2' ? '完成一项加10%，两项全成共加30%' : '成功一项：原伤×6%；成功两项：原伤×15%；不累加成21%']]
  }
  if (rule?.kind === 'conversion') {
    const enchanter = rule.metric === 'enchanterTotalHeal'
    const metric = enchanter ? 'totalHeal' : rule.metric
    const source = metric === 'remainingGold' ? '最后记录的剩余金币' : statNames[metric] ?? metric
    const share = roomDeathShare(result, game)
    const factor = share?.halved ? 0.5 : 1
    const rate = rule.rate * factor
    const facts = [[source, fmt(stat(player, metric))], ['转换系数', percent(rate)]]
    if (enchanter) facts.unshift(['触发条件', '仅限卡面列出的软辅英雄'])
    if (rule.cap > 0) facts.push(['比例封顶', `${fmt(result.originalDamage)} × ${percent(rule.cap * factor)}`])
    if (rule.absoluteCap > 0) facts.push(['点数封顶', fmt(rule.absoluteCap * factor)])
    facts.push(['实际取值', rule.cap > 0 ? rule.absoluteCap > 0 ? '转换值、比例上限、点数上限取最小值，并向下取整' : '转换值与原伤比例上限取最小值，并向下取整' : '转换来源 × 转换系数，全额加分并向下取整，无额外封顶'])
    return facts
  }
  if (rule?.kind === 'interaction' && rule.variant === 'mercyUncapped') return [['赠伤比例', '持牌者原始伤害的8%，点数向下取整'], ['目标', '按原始伤害确定同队房间成员中的最低者'], ['并列处理', '并列最低平分，整数余数按对局位置分配'], ['上限', '无固定点数上限，也无受赠比例上限'], ['多人持有', '每位持牌者各赠8%，受赠伤害相加'], ['总分', '赠出多少本人扣多少，不连锁重排']]
  const condition = rule?.condition ?? ''
  if (condition.startsWith('enchanter')) {
    const fields = {
      enchanterEscort: ['assists'],
      enchanterEscort26: ['assists'],
      enchanterMortality: ['deaths'],
      enchanterControl: ['timeCCingOthers', 'assists'],
      enchanterSustain: ['totalHeal'],
      enchanterBackline: ['deaths', 'assists'],
      enchanterPush: ['damageDealtToTurrets', 'assists'],
    }
    const facts = (fields[condition] ?? []).map(key => [key === 'timeCCingOthers' ? '控制得分' : statNames[key], fmt(stat(player, key))])
    if (condition === 'enchanterEscort' || condition === 'enchanterSustain') facts.push(['本人参团率', percent(participation(player))])
    if (condition === 'enchanterBackline' || condition === 'enchanterMortality') {
      const deaths = sum('deaths')
      facts.push(['本方平均死亡次数', deaths == null ? '未提供' : (deaths / team.length).toFixed(1)])
    }
    facts.push(['达标加成', percent(rule.rate)])
    return facts
  }
  let keys = ['kills', 'assists']
  const fields = { cc30: ['timeCCingOthers'], spent85: ['goldSpent', 'goldEarned'], tower: ['turretKills'], frontline: ['totalDamageTaken'], mitigation60: ['damageSelfMitigated', 'totalDamageTaken'], support30: ['totalHeal'], threeTypes: ['physicalDamageDealtToChampions', 'magicDamageDealtToChampions', 'trueDamageDealtToChampions'], oneType70: ['physicalDamageDealtToChampions', 'magicDamageDealtToChampions', 'trueDamageDealtToChampions'], alive180: ['longestTimeSpentLiving', 'kills', 'assists'], doubleKill: ['largestMultiKill'], spree3: ['largestKillingSpree'], level16: ['champLevel'], deathsBelowAverage: ['deaths', 'kills', 'assists'], topAssist: ['assists'], topTwoCc: ['timeCCingOthers'], topSupport: ['totalHeal'], always: [] }
  if (condition in fields) keys = fields[condition]
  if (condition === 'doubleKillV4') keys = ['doubleKills', 'largestMultiKill', 'kills', 'assists']
  const facts = keys.map(key => [statNames[key], fmt(stat(player, key))])
  if (/participation|alive180|deathsBelowAverage|lowDamage|roomParticipation|assistsPaceV4|takedownsPaceV4|assistStyleV4|doubleKillV4|topAssistV4/.test(condition)) {
    facts.push(['本方总击杀', fmt(teamKills)], ['本人参团率', percent(participation(player))], ['本方平均参团率', all.length && all.every(Number.isFinite) ? percent(all.reduce((a, b) => a + b, 0) / all.length) : '未提供'], ['参团率算法', '（本人击杀＋助攻）÷本方总击杀；全队0击杀时记0'])
  }
  if (/shareBand|balancedTeam|closeGame|lowDamage|dpm1500V4/.test(condition) || rule?.kind === 'interaction') facts.push(['本方原始总伤害', fmt(sum('totalDamageDealtToChampions'))], ['本人原伤占比', percent(ownShare)])
  if (condition === 'deathsBelowAverage') facts.push(['本方平均死亡次数', Number.isFinite(sum('deaths')) ? (sum('deaths') / team.length).toFixed(1) : '未提供'])
  if (condition === 'teamAssist') facts.push(['本方总助攻', fmt(sum('assists'))], ['本方总击杀', fmt(teamKills)])
  if (condition === 'dpm1000' || condition === 'dpm1500V4') facts.push(['对局时长', `${game.duration} 秒`], ['每分钟伤害', fmt(Math.floor(result.originalDamage * 60 / game.duration))])
  if (/assistsPaceV4|takedownsPaceV4/.test(condition)) {
    const count = condition === 'assistsPaceV4' ? stat(player, 'assists') : stat(player, 'kills') + stat(player, 'assists')
    facts.push(['对局时长', `${game.duration} 秒`], ['每分钟次数', Number.isFinite(count) && game.duration > 0 ? (count * 60 / game.duration).toFixed(2) : '未提供'])
  }
  if (condition === 'win') facts.push(['本局结果', player.win === true ? '胜利' : player.win === false ? '失败' : '未提供'])
  if (Number.isFinite(rule?.rate)) facts.push(['触发后的加成比例', percent(rule.rate)])
  return facts
}
