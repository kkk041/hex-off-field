import test from 'node:test'
import assert from 'node:assert/strict'
import { outcomeMarks } from './outcome-marks.js'

test('packets retain each source and distinguish sender rewards', () => {
  const notes = ['3人领取红包，增加12000伤害。', '领取青山的红包，获得 392 伤害。','领取山茶的红包，获得 1532 伤害。']
  assert.deepEqual(outcomeMarks({ notes }).map(m => [m.kind, m.label, m.amount]), [
    ['send', '3人领', 12000], ['receive', '青山', 392], ['receive', '山茶', 1532],
  ])
})

test('team effects without post-game notes and transfer directions', () => {
  assert.equal(outcomeMarks(null, ['强者的余温：收到清风 2400'])[0].amount, 2400)
  assert.equal(outcomeMarks(null, ['强者的余温：赠予阿七 2400，本人扣除相同分数'])[0].amount, -2400)
  const outcome = { notes:['向阳向阿七实际转移 2400 伤害。'] }
  assert.equal(outcomeMarks(outcome, [], '向阳')[0].amount, -2400)
  assert.equal(outcomeMarks(outcome, [], '阿七')[0].amount, 2400)
  assert.equal(outcomeMarks(outcome)[0].kind, 'note')
})

test('city duplicate omitted, legacy description kept, target separate from personal loss', () => {
  const summary = '喝到2杯美酒、0杯毒酒，合计+16%，本次+6214伤害。'
  const legacy = '原始记录没有金额，未生效。'
  const marks = outcomeMarks({ notes:[summary, legacy], story:{cityResult:{summary}} },
    ['自爆：随机选中青山','自爆：青山扣除原伤8%＝3000','自爆：来自山茶，扣除原伤7%＝2500'])
  assert.deepEqual(marks.map(m => m.kind), ['note', 'target', 'bomb'])
  assert.equal(marks[0].note, legacy)
  assert.equal(marks[1].label, '青山 被扣')
  assert.equal(marks[2].amount, -2500)
})
