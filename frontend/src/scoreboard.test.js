import test from 'node:test'
import assert from 'node:assert/strict'
import { lowestDamageIds, lowestSettlementIds, settlementDisplayOrder, orderedTeams, ourTeamId } from './scoreboard.js'

const player = (id, team, damage, own = false) => ({ participantId: id, teamId: team, own, stats: { totalDamageDealtToChampions: damage } })

test('red side is first and only allies are included in the minimum', () => {
  const game = { players: [player(1, 100, 1), player(6, 200, 80, true), player(7, 200, 30)] }
  assert.equal(ourTeamId(game), '200')
  const sides = orderedTeams(game)
  assert.deepEqual(sides.map(([id]) => id), ['200', '100'])
  assert.deepEqual([...lowestDamageIds(sides[0][1])], [7])
  assert.deepEqual(game.players.map(p => p.participantId), [1, 6, 7])
})

test('a later room viewer uses the team saved with the match', () => {
  const game = { roomTeamId: 200, players: [player(1, 100, 10), player(6, 200, 20)] }
  assert.equal(orderedTeams(game)[0][0], '200')
  assert.equal(ourTeamId({ players: game.players }), null)
})

test('zero damage and all tied lowest players are highlighted', () => {
  assert.deepEqual([...lowestDamageIds([player(1, 100, 0), player(2, 100, 5), player(3, 100, 0)])], [1, 3])
})

test('missing or invalid damage does not produce a misleading minimum', () => {
  for (const value of [undefined, null, NaN, -1]) {
    assert.equal(lowestDamageIds([player(1, 100, 10), player(2, 100, value)]).size, 0)
  }
  assert.equal(lowestDamageIds([]).size, 0)
})

test('settlement minima use final scores including ties, and do not label a solo player', () => {
  const rows = [{ participantId: 1, originalDamage: 100, adjustedDamage: 120 }, { participantId: 2, originalDamage: 105, adjustedDamage: 105 }, { participantId: 3, originalDamage: 110, adjustedDamage: 105 }]
  assert.deepEqual([...lowestSettlementIds(rows)], [2, 3])
  assert.equal(lowestSettlementIds([rows[0]]).size, 0)
  assert.equal(lowestSettlementIds([...rows, { participantId: 4 }]).size, 0)
})

test('settlement puts the lowest first, self second and keeps actual scores intact', () => {
  const players = [
    { participantId: 1, own: true, result: { participantId: 1, adjustedDamage: 40000 } },
    { participantId: 2, result: { participantId: 2, adjustedDamage: 60000 } },
    { participantId: 3, result: { participantId: 3, adjustedDamage: 10000 } },
    { participantId: 4, result: { participantId: 4, adjustedDamage: 50000 } },
  ]
  assert.deepEqual(settlementDisplayOrder(players).map(p => p.participantId), [3, 1, 2, 4])
  assert.deepEqual(players.map(p => p.participantId), [1, 2, 3, 4])
  players[0].result.adjustedDamage = 10000
  const order = settlementDisplayOrder(players)
  assert.deepEqual(order.map(p => p.participantId), [1, 3, 2, 4])
  assert.equal(new Set(order).size, players.length)
})


test('the city winner can outrank higher damage without becoming the lowest', () => {
  const contestants = [
    { participantId: 1, adjustedDamage: 10, cityAward: { kills: 20 } },
    { participantId: 2, adjustedDamage: 50 },
    { participantId: 3, adjustedDamage: 30 },
  ]
  assert.deepEqual([...lowestSettlementIds(contestants)], [3])
  assert.deepEqual(settlementDisplayOrder(contestants.map(result => ({ participantId: result.participantId, result })))
    .map(player => player.participantId), [3, 1, 2])
})
