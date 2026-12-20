import { useEffect, useRef, useState } from 'react'
import { ChevronDown, Download, MonitorDown } from 'lucide-react'
import { request } from './api.js'
import { timeoutSignal } from './request-timeout.js'

export default function CollectorDownload() {
  const [pairing, setPairing] = useState(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const input = useRef(null)

  useEffect(() => {
    if (!pairing) return
    const expiry = setTimeout(() => setPairing(null), Math.max(0, pairing.expiresAt - Date.now()))
    return () => clearTimeout(expiry)
  }, [pairing])

  async function generate() {
    setBusy(true)
    setError('')
    try {
      setPairing(await request('/collector/pair-code', {}, timeoutSignal(5000)))
    } catch {
      setError('暂时无法生成配对码，请重试。')
    } finally {
      setBusy(false)
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(pairing.code)
      setPairing(current => current?.code === pairing.code ? { ...current, copied: true } : current)
    } catch {
      input.current?.select()
    }
  }

  return <section className="profile-tool" aria-labelledby="collector-title">
    <div className="profile-tool-row">
      <span className="profile-tool-icon" aria-hidden="true"><MonitorDown /></span>
      <div className="profile-tool-label">
        <h2 id="collector-title">房主采集器</h2>
        <p>房主在玩 LOL 的电脑运行 · Windows 64 位</p>
      </div>
      <a className="button profile-tool-download" href="/downloads/HexOffField-Collector.cmd" download="HexOffField-Collector.cmd"><Download aria-hidden="true" />下载</a>
    </div>
    <details className="profile-pairing">
      <summary>手动配对<ChevronDown aria-hidden="true" /></summary>
      <div className="profile-pairing-content">
        <p>在采集器窗口按 P，输入生成的配对码。配对码 5 分钟内有效。</p>
        <button type="button" className="button secondary" disabled={busy} onClick={generate}>{busy ? '生成中…' : '生成配对码'}</button>
        {error && <p role="alert" className="error">{error}</p>}
        {pairing && <div className="profile-pair-code">
          <input ref={input} value={pairing.code} readOnly aria-label="采集器配对码" onFocus={event => event.currentTarget.select()} />
          <button type="button" className="button secondary" onClick={copy}>{pairing.copied ? '已复制' : '复制'}</button>
        </div>}
      </div>
    </details>
  </section>
}
