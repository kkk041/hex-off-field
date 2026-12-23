import test from 'node:test'
import assert from 'node:assert/strict'
import { adminStatGroups, auditFacts } from './admin-format.js'

test('city audit omits linked rates and preserves zero for random cities', () => {
  const changes = (before, after) => auditFacts({ action: 'city.settings', details: { before, after } })
  assert.deepEqual(changes({ enabled: true }, { enabled: false }), [['城邦状态', '已启用', '已停用']])
  assert.deepEqual(changes({ enabled: true, probability: 5 }, { enabled: true, probability: 0 })[1], ['触发概率', '5%', '0%'])
})

test('admin statistics explain useful values in Chinese and do not expose raw fields', () => {
  const groups = adminStatGroups({ totalDamageDealtToChampions: 12345, magicalDamageTaken: 2500, totalHeal: 0, win: 1, firstBloodKill: 0, longestTimeSpentLiving: 185, perk0Var1: 42, internalUnknown: 999 })
  const values = Object.fromEntries(groups.flatMap(g => g.entries.map(e => [e.label, e.value])))
  assert.equal(values['对英雄总伤害'], '12,345')
  assert.equal(values['承受魔法伤害'], '2,500')
  assert.equal(values['总治疗量'], '0')
  assert.equal(values['本局结果'], '胜利')
  assert.equal(values['拿下一血'], '否')
  assert.equal(values['最长连续存活'], '3分5秒')
  assert.ok(groups.flatMap(g => g.entries).find(e => e.label === '总治疗量').hint.includes('自己'))
  assert.equal('为队友提供护盾' in values, false)
  assert.equal(JSON.stringify(groups).includes('internalUnknown'), false)
  assert.equal(JSON.stringify(groups).includes('perk0Var1'), false)
})

test('audit changes show readable before and after values without dumping rules', () => {
  const facts = auditFacts({ action: 'card.publish', details: { before: { name: '旧名称', effect: '伤害加6%。' }, after: { name: '新名称', effect: '伤害加8%。', rule: { condition: 'assistsPaceV4' } }, enabled: true } })
  assert.deepEqual(facts.find(f => f[0] === '效果'), ['效果', '伤害加6%。', '伤害加8%。'])
  assert.equal(JSON.stringify(facts).includes('assistsPaceV4'), false)
  assert.deepEqual(auditFacts({ action: 'account.permission', details: { before: false, isAdmin: true } }), [['后台访问权限', '无权限', '允许访问']])
})
