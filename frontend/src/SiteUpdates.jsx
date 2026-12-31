import { useEffect, useState } from 'react'
import { request } from './api.js'
import ChangeDirection from './ChangeDirection.jsx'
import './site-updates.css'
import { ChevronDown, ChevronLeft, ChevronRight, Search } from 'lucide-react'

const directionLabels = { up: '上调', down: '下调' }

function UpdateGroup({ title, entries }) {
  if (!entries?.length) return null
  return <section className="site-update-group">
    <h3>{title}</h3>
    <dl>{entries.map(([name, detail]) => <div className="site-update-item" key={name}>
      <dt>{name}</dt>
      {typeof detail === 'string' ? <dd>{detail}</dd> : <dd>
        {detail.changes?.length > 0 && <ul className="site-update-changes">
          {detail.changes.map(({ label, from, to, direction }) => <li key={label}>
            <span>{label}</span>
            <span className="site-update-values">
              <span className="site-update-from">{from}</span>
              <span className="site-update-separator">→</span>
              <strong>{to}</strong>
              <ChangeDirection direction={direction} label={directionLabels[direction]} />
            </span>
          </li>)}
        </ul>}
        {detail.note && <p className="site-update-note">{detail.note}</p>}
      </dd>}
    </div>)}</dl>
  </section>
}

export default function SiteUpdates({ heading }) {
  const [updates, setUpdates] = useState([])
  const [error, setError] = useState('')
  const [loaded, setLoaded] = useState(false)
  const [attempt, setAttempt] = useState(0)
  const [month,setMonth] = useState('')
  const [query,setQuery] = useState('')
  const [page,setPage] = useState(0)
  const needle=query.trim().toLowerCase()
  const months=[...new Set(updates.map(u=>u.date.slice(0,7)))]
  const filtered=updates.filter(u=>u.date.startsWith(month)).map(u=>{
    if(!needle || u.date.includes(needle)) return u
    const matching=items=>items?.filter(item=>JSON.stringify(item).toLowerCase().includes(needle))
    return {...u,hexes:matching(u.hexes),cities:matching(u.cities),site:u.site && '调整优化了网站'.includes(needle)}
  }).filter(u=>u.site || u.hexes?.length || u.cities?.length)
  const pages=Math.max(1,Math.ceil(filtered.length/6))
  useEffect(() => {
    const controller = new AbortController()
    setError('')
    request('/updates', undefined, controller.signal).then(entries => {
      if (!controller.signal.aborted) { setUpdates(entries); setLoaded(true) }
    }).catch(failure => {
      if (!controller.signal.aborted) setError(failure.message)
    })
    return () => controller.abort()
  }, [attempt])
  return <main id="main" className="frame workspace site-updates">
    <h1 tabIndex={-1} ref={heading}>更新公告</h1>
    {error ? <div><p className="error" role="alert">{error}</p><button className="button secondary" onClick={() => setAttempt(value => value + 1)}>重试</button></div>
      : !loaded && <p role="status">正在读取更新公告…</p>}
    {loaded && <div className="archive-controls">
      <label><Search size={17}/><input type="search" aria-label="搜索公告" placeholder="搜海克斯、城邦或日期" value={query} onChange={e=>{setQuery(e.target.value);setPage(0)}} /></label>
      <select aria-label="月份" value={month} onChange={e=>{setMonth(e.target.value);setPage(0)}}><option value="">全部月份</option>
        {months.map(m=><option key={m}>{m}</option>)}</select>
      <button className="button quiet icon-button" aria-label="上一页" disabled={!page} onClick={()=>setPage(page-1)}><ChevronLeft/></button>
      <span>{page+1} / {pages}</span>
      <button className="button quiet icon-button" aria-label="下一页" disabled={page+1>=pages} onClick={()=>setPage(page+1)}><ChevronRight/></button>
    </div>}
    {loaded && !filtered.length && <p role="status">没有匹配的更新</p>}
    {filtered.slice(page*6,page*6+6).map((update,index) => <details className="archive-day" key={month+needle+update.date} open={index===0 || !!needle}>
      <summary><time dateTime={update.date}>{update.date.replaceAll('-', '.')}</time>
        <span>{[update.site && '网站优化',update.hexes?.length && '海克斯 '+update.hexes.length,update.cities?.length && '城邦 '+update.cities.length].filter(Boolean).join(' · ')}</span><ChevronDown size={18}/></summary>
      <div className="site-update-copy">
        {update.site && <p>调整优化了网站。</p>}
        <UpdateGroup title="海克斯" entries={update.hexes} />
        <UpdateGroup title="城邦" entries={update.cities} />
      </div>
    </details>)}
  </main>
}
