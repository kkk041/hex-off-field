import test from 'node:test'
import assert from 'node:assert/strict'
import { settlementBreakdown } from './settlement-breakdown.js'
import { calculationFacts } from './settlement-math.js'
import { cityAdjustmentText } from './city-events.js'

const player = { participantId: 1, teamId: 100, stats: { kills: 19, deaths: 0, assists: 5, totalDamageTaken: 90000 } }
function gameFor(result, city = null, comparison = null, others = []) {
  return { duration: 1200, players: [player], settlement: { city, cityComparison: comparison, players: [result, ...others] } }
}
const base = { participantId: 1, nickname: '测试', originalDamage: 69629, adjustedDamage: 78889, card: { name: '战神', rule: { kind: 'milestone', variant: 'warGod07' } }, reason: '19次击杀，加分9260。', teamEffects: [] }

test('current and saved cards show their own rates', () => {
  const game = gameFor(base)
  const facts = (variant, kind = 'milestone') => Object.fromEntries(calculationFacts({ ...base, card:{rule:{kind, variant}} }, game))
  for (const [duration, expected] of [[599,'4.5%'],[600,'5.0%'],[1200,'15.0%'],[1260,'16.2%'],[1500,'21.0%']]) {
    game.duration = duration
    assert.equal(facts('slowCookThreeStages')['累计加成'], expected)
  }
  assert.equal(facts('slowCookTiered')['累计加成'], '16.0%')
  assert.match(facts('theft4', 'interaction')['偷取比例'], /4%/)
  assert.match(facts('theft', 'interaction')['偷取比例'], /3%/)
  assert.match(facts('femaleKillsEnemy')['群雄争霸'], /敌方.*12%/)
  assert.match(facts('femaleKills')['群雄争霸'], /双方.*10%/)
})

test('commander facts use tied enemy kill leaders and independently credited nexus', () => {
  const game = gameFor(base)
  game.players = [{ ...player, stats:{ kills:2, hexKillBreakdownVerified:1, hexKillsAgainst6:1, hexKillsAgainst7:1, nexusKills:1 } },
    ...[8,8,3,1,0].map((kills, i)=>({ teamId:200, participantId:6+i, gameName:'对手'+i, stats:{kills} }))]
  const facts = () => Object.fromEntries(calculationFacts({ ...base, card:{rule:{kind:'milestone',variant:'commanderBannerV3'}} }, game))
  assert.match(facts()['敌方击杀王'], /对手0、对手1/)
  assert.equal(facts()['斩帅'], '击杀 2 / 2 次')
  delete game.players[0].stats.hexKillBreakdownVerified
  assert.match(facts()['斩帅'], /缺少/)
  assert.match(facts()['夺旗'], /最后一击/)
})

test('quick refine distinguishes disjoint death penalties, unavailable timelines and historic kills', () => {
  const summary = cityAdjustment => {
    const result = { ...base, preCityDamage: 78889, cityAdjustment }
    return settlementBreakdown(result, gameFor(result, 'quickRefine')).at(-1).summary
  }
  const streak = { kind: 'quickRefineStreak', followupKills: 3, deathTriples: 1, percent: 1 }
  assert.equal(cityAdjustmentText(streak, true), '净变化 +1%')
  assert.equal(summary(streak), '10 秒内接杀 3 次 +6% · 60 秒内阵亡 3 次 × 1 组 −5% · 净变化 +1%')
  assert.equal(summary({ ...streak, followupKills: 0, percent: -5 }), '60 秒内阵亡 3 次 × 1 组 −5%')
  assert.match(summary({ ...streak, followupKills: 0, deathTriples: 0, percent: 0 }), /未触发/)
  assert.match(summary({ kind: 'quickRefineMissingTimeline' }), /不加不扣/)
  assert.match(summary({ kind: 'quickRefine', quickKills: 2, percent: 6 }), /旧规则.*6%/)
})

test('late regent reward is separate from the saved city change', () => {
  const result = { ...base, originalDamage: 10000, preCityDamage: 10800, adjustedDamage: 16300,
    cityAdjustment: { kind: 'adventure', text: '宝藏加5000' }, postGame: { lateBonus: 500 } }
  const steps = settlementBreakdown(result, gameFor(result, 'onePiece'))
  assert.deepEqual(steps.map(step => step.after - step.before), [800, 5000, 500])
  assert.equal(steps[2].title, '天子再次夺冠')
})

test('personal and city changes use saved amounts and sum exactly once', () => {
  const result = { ...base, preCityDamage: 78889, adjustedDamage: 56901 }
  const game = gameFor(result, 'dormVsSolo', { soloParticipantId: 2, soloBonusPercent: 30 }, [{ participantId: 2, preCityDamage: 69372 }, { participantId: 3, preCityDamage: 34913 }])
  const steps = settlementBreakdown(result, game)
  assert.deepEqual(steps.map(step => step.after - step.before), [9260, -21988])
  assert.equal(steps.reduce((total, step) => total + step.after - step.before, result.originalDamage), result.adjustedDamage)
  assert.match(steps[1].summary, /2 人平均/)
  assert.match(steps[1].formula, /113,802 ÷ 2/)
})

test('saved city bonus takes precedence over current catalog defaults', () => {
  const result = { ...base, preCityDamage: 69372, adjustedDamage: 90184 }
  const steps = settlementBreakdown(result, gameFor(result, 'dormVsSolo', { soloParticipantId: 1, soloBonusPercent: 30 }))
  assert.match(steps[1].formula, /30%/)
  assert.equal(steps[1].after, 90184)
})

test('interaction notes do not become additional numerical deductions', () => {
  const result = { ...base, preCityDamage: 70000, adjustedDamage: 77000, reason: '互动：赠出1000，收到2000，扣除3000', teamEffects: ['偷取扣除3000', '偷取扣除3000'], cityAdjustment: { kind: 'heartsteel', equipped: true } }
  const steps = settlementBreakdown(result, gameFor(result, 'heartsteel'))
  assert.equal(steps.length, 2)
  assert.equal(steps[0].after, 70000)
  assert.match(steps[0].title, /与联动/)
  assert.equal(steps[0].notes.length, 2)
})

test('replacement and digit transformations are distinguished from additions', () => {
  for (const [variant, expected] of [['scars', 'replacement'], ['roomAverageFlexible', 'replacement'], ['previousHalf', 'replacement'], ['changeDigit', 'transformation'], ['reverseDamage', 'transformation']]) {
    const result = { ...base, card: { name: variant, rule: { kind: 'milestone', variant } } }
    assert.equal(settlementBreakdown(result, gameFor(result))[0].amountKind, expected)
  }
})

test('perfect farewell skips discarded personal card effects, including legacy records', () => {
  for (const cityAdjustment of [undefined, { kind: 'perfectFarewell', previousGames: 2, previousDamage: 100000 }]) {
    const result = { ...base, adjustedDamage: 56543, preCityDamage: 69629, cityAdjustment }
    const steps = settlementBreakdown(result, gameFor(result, 'perfectFarewell'))
    assert.equal(steps.length, 1)
    assert.equal(steps[0].kind, 'city')
    assert.equal(steps[0].before, result.originalDamage)
    assert.equal(steps[0].amountKind, 'replacement')
  }
})

test('disabled and pending cards retain their actual state instead of implying success', () => {
  const disabled = { ...base, cardDisabled: true, card: { name: '肉身成圣', rule: { kind: 'milestone', variant: 'scars' } } }
  const step = settlementBreakdown(disabled, gameFor(disabled))[0]
  assert.match(step.summary, /已失效/)
  assert.equal(step.amountKind, 'delta')
  for (const status of ['pending', 'rejected', 'ineligible']) {
    const result = { ...base, manualReview: status }
    assert.match(settlementBreakdown(result, gameFor(result))[0].summary, /待房主确认|未达标|未满足/)
  }
})

test('zero and missing city stages are not replaced with guessed values', () => {
  const result = { ...base, preCityDamage: 0, adjustedDamage: 0, cityAdjustment: { kind: 'totalMadness', reversedDigits: '0' } }
  const steps = settlementBreakdown(result, gameFor(result, 'totalMadness'))
  assert.equal(steps[0].after, 0)
  assert.equal(steps[1].before, 0)
  const old = { ...result, preCityDamage: undefined }
  assert.equal(settlementBreakdown(old, gameFor(old, 'totalMadness'))[1].before, undefined)
})

test('unselected and randomly applied cards retain usable evidence', () => {
  const empty = { ...base, card: null, reason: null, teamEffects: [] }
  assert.equal(settlementBreakdown(empty, gameFor(empty))[0].title, '海克斯结算')
  const random = { ...base, appliedCard: { name: '稳定发挥', rule: { kind: 'boost', condition: 'always', rate: .09 } } }
  assert.equal(settlementBreakdown(random, gameFor(random))[0].title, '稳定发挥')
})
