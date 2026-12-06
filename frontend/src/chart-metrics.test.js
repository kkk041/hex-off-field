import test from 'node:test'
import assert from 'node:assert/strict'
import { chartAxis, chartPlayers, metricValue } from './chart-metrics.js'

test('axis contains the largest value and has finite ascending tick marks', () => {
  for (const value of [0, 1, 17, 15488, 78807, 126368, 1e9, NaN]) {
    const axis = chartAxis(value)
    assert.ok(axis.maximum > 0)
    if (Number.isFinite(value)) assert.ok(axis.maximum >= value)
    assert.equal(axis.ticks[0], 0)
    assert.ok(Math.abs(axis.ticks.at(-1) - axis.maximum) < 1e-6)
    assert.ok(axis.ticks.every(Number.isFinite))
    assert.ok(axis.ticks.slice(1).every((tick, i) => tick > axis.ticks[i]))
  }
})
test('missing fields remain distinct from zero and hex effects use their own values', () => {
  const player = { stats: { totalHeal: 0, totalDamageDealtToChampions: 100 }, result: { originalDamage: 100, adjustedDamage: 145 } }
  assert.equal(metricValue(player, 'totalHeal'), 0)
  assert.equal(metricValue(player, 'goldSpent'), null)
  assert.equal(metricValue(player, 'adjustedDamage'), 145)
  assert.equal(metricValue(player, 'originalDamage'), 100)
  assert.equal(metricValue({ stats: { totalHeal: -1 } }, 'totalHeal'), null)
  assert.equal(metricValue({ stats: { magicalDamageTaken: 42 } }, 'magicDamageTaken'), 42)
})

test('client style ordering puts our team and our own champion first', () => {
  const players = [{ participantId: 1, teamId: 100 }, { participantId: 6, teamId: 200 }, { participantId: 7, teamId: 200, own: true }]
  assert.deepEqual(chartPlayers(players, '200').map(p => p.participantId), [7, 6, 1])
  assert.deepEqual(players.map(p => p.participantId), [1, 6, 7])
})
