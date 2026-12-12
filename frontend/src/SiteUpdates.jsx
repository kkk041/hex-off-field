import { useEffect, useState } from 'react'
import { request } from './api.js'
import ChangeDirection from './ChangeDirection.jsx'
import './site-updates.css'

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
    {updates.map(update => <article className="site-update-entry" key={update.date}>
      <h2><time dateTime={update.date}>{update.date.replaceAll('-', '.')}</time></h2>
      <div className="site-update-copy">
        {update.site && <p>调整优化了网站。</p>}
        <UpdateGroup title="海克斯" entries={update.hexes} />
        <UpdateGroup title="城邦" entries={update.cities} />
      </div>
    </article>)}
  </main>
}
