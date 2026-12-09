import { useEffect, useState } from 'react'
import { request } from './api.js'
import './site-updates.css'

function UpdateGroup({ title, entries }) {
  if (!entries?.length) return null
  return <section className="site-update-group">
    <h3>{title}</h3>
    <dl>{entries.map(([name, detail]) => <div key={name}><dt>{name}</dt><dd>{detail}</dd></div>)}</dl>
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
