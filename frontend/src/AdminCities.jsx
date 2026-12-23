import ValidatedForm from './ValidatedForm.jsx'
import { useState } from 'react'
import { Castle } from 'lucide-react'
import { request } from './api.js'
import { AdminError, AdminModal } from './AdminDetails.jsx'
import useAdminResource from './useAdminResource.js'
import { cityEvents } from './city-events.js'

const cityEndpoint = city => `/admin/cities/${city.route}`

function CityEditor({ city, entry, close, saved }) {
  const [enabled, setEnabled] = useState(entry.enabled && !city.pausedReason)
  const [probability, setProbability] = useState(String(entry.probability ?? ''))
  const [damageCapEnabled, setDamageCapEnabled] = useState(Boolean(entry.damageCapEnabled))
  const isChaos = city.route === 'chaos'
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  async function submit(event) {
    event.preventDefault()
    setBusy(true)
    setError('')
    try {
      const result = await request(cityEndpoint(city), {
        enabled,
        ...(!city.linked && { probability: Number(probability) }),
        ...(isChaos && { damageCapEnabled }),
      })
      saved(result)
    } catch (failure) {
      setError(failure.message)
      setBusy(false)
    }
  }

  return <AdminModal title={`编辑城邦 · ${city.name}`} close={close} busy={busy}>
    <ValidatedForm className="admin-form" onSubmit={submit}>
      <div className="admin-rule-preview"><strong>结算规则</strong><p>{city.effect}</p><p>{city.detail}</p></div>
      {!city.linked && <label>触发概率（%）<input type="number" min="0" max="100" step="1" required value={probability}
        disabled={busy} onChange={event => setProbability(event.target.value)} /></label>}
      <label className="admin-check"><input type="checkbox" checked={enabled} disabled={busy || Boolean(city.pausedReason)}
        onChange={event => setEnabled(event.target.checked)} />{city.linked ? '启用剧情联动' : '启用，加入后续城邦抽取'}</label>
      {city.pausedReason && <p className="admin-hint">{city.pausedReason}</p>}
      {isChaos && <label className="admin-check"><input type="checkbox" checked={damageCapEnabled} disabled={busy}
        onChange={event => setDamageCapEnabled(event.target.checked)} />限制伤害增减幅度（最多加 50% 或扣 50%）</label>}
      {!city.linked && <p className="admin-hint">每局最多触发一个城邦，启用的随机城邦概率合计不超过 100%。保存后，下次抽取时生效。</p>}
      {error && <p className="error" role="alert">{error}</p>}
      <button className="button primary" disabled={busy}>{busy ? '保存中…' : '保存设置'}</button>
    </ValidatedForm>
  </AdminModal>
}

function CityCard({ city, revision, onSaved }) {
  const { data, loading, error, retry } = useAdminResource(cityEndpoint(city), revision)
  const [editor, setEditor] = useState(null)

  return <>
    {loading && <p className="admin-feedback" role="status">正在读取城邦设置…</p>}
    {error && <AdminError error={error} retry={retry} />}
    {data && <article className={`admin-card admin-city-card${data.enabled ? '' : ' admin-card-off'}`}>
      <div className="admin-card-meta"><span>{city.scope}</span><span>{data.enabled && !city.pausedReason ? '已启用' : '已停用'}</span></div>
      <h2 className="admin-city-title"><Castle aria-hidden="true" />{city.name}</h2>
      {city.linked ? <p><strong>满足条件必定触发</strong></p> : <p><strong>{data.probability}%</strong> 触发概率</p>}
      <p>{city.effect}</p><small>{city.detail}</small>
      {city.pausedReason && <p>{city.pausedReason}</p>}
      {city.route === 'chaos' && <p>伤害幅度限制 · {data.damageCapEnabled ? '已启用（±50%）' : '已关闭'}</p>}
      <button className="button quiet" type="button" onClick={() => setEditor(data)}>编辑设置 ↗</button>
    </article>}
    {editor && <CityEditor city={city} entry={editor} close={() => setEditor(null)} saved={() => { setEditor(null); onSaved() }} />}
  </>
}

export default function AdminCities({ revision, onSaved }) {
  return <div className="admin-card-grid">{Object.values(cityEvents).map(city => city.manual
    ? <article key={city.route} className="admin-card admin-city-card">
      <div className="admin-card-meta"><span>{city.scope}</span></div>
      <h2 className="admin-city-title"><Castle aria-hidden="true" />{city.name}</h2>
      <p>{city.effect}</p><small>{city.detail}</small>
    </article>
    : <CityCard key={city.route} city={city} revision={revision} onSaved={onSaved} />)}</div>
}
