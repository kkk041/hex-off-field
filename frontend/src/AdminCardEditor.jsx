import Select from './Select.jsx'
import ValidatedForm from './ValidatedForm.jsx'
import { useState } from 'react'
import { request } from './api.js'
import { AdminModal } from './AdminDetails.jsx'

export default function CardEditor({ entry, options, close, saved }) {
  const [card, setCard] = useState(() => {
    const next = JSON.parse(JSON.stringify(entry.card))
    if (next.rule.kind === 'conversion') { next.rule.absoluteCap = 0; next.rule.cap = 0 }
    return next
  })
  const [enabled, setEnabled] = useState(entry.enabled ?? true)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const rule = card.rule
  const conversionMax = { remainingGold: 100, goldEarned: 60, physicalDamageDealtToChampions: 20, magicDamageDealtToChampions: 20 }
  const maxRate = rule.kind === 'conversion'
    ? conversionMax[rule.metric] ?? 40
    : ['enchanterEscort26', 'enchanterMortality'].includes(rule.condition) ? 60
      : ['alive120', 'spree3', 'cc25'].includes(rule.condition) ? 18 : 15
  const key = rule.metric ?? rule.condition ?? rule.variant
  const optionKey = r => r.metric ?? r.condition ?? r.variant
  const kindOptions = [...new Map(options.filter(o => o.rule.kind === rule.kind).map(o => [optionKey(o.rule), o])).values()]
  const changeRule = update => setCard(c => ({ ...c, rule: { ...c.rule, ...update } }))
  function changeKind(kind) {
    const preset = [...options].reverse().find(o => o.rule.kind === kind)
    if (!preset) return
    setCard(c => ({ ...c, category: preset.category, rule: { ...preset.rule } }))
  }
  async function submit(e) {
    e.preventDefault(); setBusy(true); setError('')
    try { await request('/admin/cards', { id: entry.id ?? null, enabled, card }); saved() }
    catch (e) { setError(e.message); setBusy(false) }
  }
  const template = kindOptions.find(o => optionKey(o.rule) === key)
  const hasDeathLimit = (rule.kind === 'conversion' && ['totalDamageTaken', 'damageSelfMitigated', 'physicalDamageTaken', 'magicDamageTaken'].includes(rule.metric))
    || (rule.kind === 'milestone' && ['scars', 'scars60'].includes(rule.variant))
    || (rule.kind === 'fun' && ['box', 'boxRatio', 'boxUncapped', 'boxBuffed'].includes(rule.variant))
  return <AdminModal title={entry.id ? `编辑海克斯 · ${entry.card.name}` : '新增海克斯'} close={close} busy={busy}>
    <ValidatedForm className="admin-form" onSubmit={submit}>
      <p className="admin-hint">保存为新版本，仅后续发牌使用；效果说明根据规则自动生成。</p>
      <label>名称<input required maxLength={12} value={card.name} onChange={e => setCard({ ...card, name: e.target.value })} /></label>
      <div className="admin-form-row">
        <label>效果类型<Select value={rule.kind} onChange={e => changeKind(e.target.value)}><option value="conversion">转化</option><option value="boost">条件增伤</option><option value="fun">随机与特效</option><option value="interaction">好友互动</option><option value="milestone">特殊挑战与成长</option><option value="postGame" disabled={!options.some(o => o.rule.kind === 'postGame')}>赛后互动</option></Select></label>
        <label>牌库分类<input value={card.category} readOnly /></label>
      </div>
      <label>{rule.kind === 'conversion' ? '转换来源' : rule.kind === 'fun' ? '玩法' : '触发条件'}
        <Select value={key} onChange={e => {
          const next = kindOptions.find(o => optionKey(o.rule) === e.target.value)
          setCard({ ...card, category: next.category, rule: { ...next.rule } })
        }}>
          {kindOptions.map(o => <option key={optionKey(o.rule)} value={optionKey(o.rule)}>{o.label.replace(/，伤害加\d+%。$/, '').replace(/的\d+%计入结算伤害。$/, '')}</option>)}
        </Select>
      </label>
      {['conversion', 'boost'].includes(rule.kind) && <label>{rule.kind === 'conversion' ? '转换系数（%）' : '伤害加成（%）'}
        <input type="number" min="1" max={maxRate} step="1" required value={Math.round(rule.rate * 100)} onChange={e => changeRule({ rate: Number(e.target.value) / 100 })} />
      </label>}
      {rule.kind === 'conversion' && <p className="admin-hint">转换来源 × 转换系数全额计入加分，不设额外封顶。{rule.metric === 'enchanterTotalHeal' && '仅卡面列出的软辅英雄可触发。'}</p>}
      <div className="admin-rule-preview"><strong>结算规则</strong><p>{rule.kind === 'conversion' ? `${template?.label.replace(/的\d+%计入结算伤害。$/, '')} × ${Math.round(rule.rate * 100)}%，全额计入加分，无额外封顶。`
        : rule.kind === 'boost' ? `${template?.label.replace(/，伤害加\d+%。$/, '')}，伤害加 ${Math.round(rule.rate * 100)}%。` : template?.label}</p></div>
      {hasDeathLimit && <p className="admin-hint">个人死亡占同队房间成员总死亡的 45% 或以上时，{rule.kind === 'fun' ? '仅缓和伤害转化分支' : '承伤转化'}减半。</p>}
      <label className="admin-check"><input type="checkbox" checked={enabled} onChange={e => setEnabled(e.target.checked)} />启用，加入后续抽牌池</label>
      {error && <p className="error" role="alert">{error}</p>}
      <button className="button primary" disabled={busy}>{busy ? '保存中…' : '保存新版本'}</button>
    </ValidatedForm>
  </AdminModal>
}
