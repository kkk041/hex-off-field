import test from 'node:test'
import assert from 'node:assert/strict'
import { calculationFacts, scarsReplacementRate } from './settlement-math.js'

test('participation details use the complete allied team, not room entrants or enemy kills', () => {
  const player = (id, team, kills, assists) => ({ participantId: id, teamId: team, stats: { kills, assists } })
  const game = { players: [player(1, 100, 10, 20), player(2, 100, 10, 30), player(3, 100, 10, 40), player(4, 100, 10, 20), player(5, 100, 10, 10), player(6, 200, 100, 0)] }
  const result = { participantId: 1, card: { rule: { kind: 'boost', condition: 'participationAbove', rate: .1 } } }
  const facts = Object.fromEntries(calculationFacts(result, game))
  assert.equal(facts['本方总击杀'], '50')
  assert.equal(facts['本人参团率'], '60.0%')
  assert.equal(facts['本方平均参团率'], '68.0%')
  delete game.players[1].stats.assists
  assert.equal(Object.fromEntries(calculationFacts(result, game))['本方平均参团率'], '未提供')
})

test('conversion details distinguish missing values from zero and support the LCU magic alias', () => {
  const result = { participantId: 1, originalDamage: 25000, card: { rule: { kind: 'conversion', metric: 'magicDamageTaken', rate: .15, cap: .18, absoluteCap: 5000 } } }
  const game = { players: [{ participantId: 1, teamId: 100, stats: { magicalDamageTaken: 0 } }] }
  assert.equal(Object.fromEntries(calculationFacts(result, game))['承受魔法伤害'], '0')
  delete game.players[0].stats.magicalDamageTaken
  assert.equal(Object.fromEntries(calculationFacts(result, game))['承受魔法伤害'], '未提供')
})

test('uncapped conversion explains full multiplication while saved capped cards retain details', () => {
  const game = { players: [{ participantId: 1, teamId: 100, stats: { totalDamageTaken: 100000 } }] }
  const result = { participantId: 1, originalDamage: 10000, card: { rule: { kind: 'conversion', metric: 'totalDamageTaken', rate: .12, cap: 0, absoluteCap: 0 } } }
  const facts = Object.fromEntries(calculationFacts(result, game))
  assert.equal(facts['承受伤害'], '100,000')
  assert.equal(facts['转换系数'], '12.0%')
  assert.equal(facts['比例封顶'], undefined)
  assert.equal(facts['点数封顶'], undefined)
  assert.match(facts['实际取值'], /全额加分.*无额外封顶/)
  result.card.rule.cap = .2
  result.card.rule.absoluteCap = 8000
  const old = Object.fromEntries(calculationFacts(result, game))
  assert.equal(old['比例封顶'], '10,000 × 20.0%')
  assert.equal(old['点数封顶'], '8,000')
})


test('scars replacement uses half the rate at 45% of room deaths', () => {
  const players = [9, 11, 100].map((deaths, i) => ({ participantId: i + 1, teamId: 100, stats: { deaths, totalDamageTaken: 50000 } }))
  const game = { players, settlement: { players: players.slice(0, 2) } }
  const card = { rule: { kind: 'milestone', variant: 'scars60' }, halveOnHighDeathShare: true }
  const result = { participantId: 1, card }
  assert.equal(scarsReplacementRate(result, game), 30)
  assert.match(Object.fromEntries(calculationFacts(result, game))['替代原伤'], /30% = 15,000/)
  players[1].stats.deaths = 12
  assert.equal(scarsReplacementRate(result, game), 60)
  card.halveOnHighDeathShare = false
  players[1].stats.deaths = 11
  assert.equal(scarsReplacementRate(result, game), 60)
})
