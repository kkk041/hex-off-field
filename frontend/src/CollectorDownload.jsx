import { useEffect, useRef, useState } from 'react'
import { ChevronDown, Download, MonitorDown } from 'lucide-react'
import { request } from './api.js'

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
      setPairing(await request('/collector/pair-code', {}, AbortSignal.timeout(5000)))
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

  return <section className="settings-panel collector-download" aria-labelledby="collector-title">
    <div className="settings-panel-heading">
      <span className="settings-panel-icon" aria-hidden="true"><MonitorDown /></span>
      <h3 id="collector-title">房主采集器</h3>
    </div>
    <p className="settings-description">房主用打 LOL 的电脑运行，队友无需安装。</p>
    <a className="collector-download-link" href="/downloads/HexOffField-Collector.cmd" download="HexOffField-Collector.cmd">
      <span className="collector-download-icon" aria-hidden="true"><Download /></span>
      <span className="collector-download-copy"><strong>下载采集器</strong><small>Windows 64 位 · .cmd</small></span>
    </a>
    <p className="settings-hint">下载后双击运行，打开网页房间。结算前请保持采集器窗口开启。</p>
    <details className="collector-pairing">
      <summary>网页没自动连上？<ChevronDown aria-hidden="true" /></summary>
      <div className="collector-pairing-content">
        <p>生成配对码后，在采集器窗口按 P，粘贴并回车。配对码 5 分钟内有效。</p>
        <button type="button" className="button secondary" disabled={busy} onClick={generate}>{busy ? '正在生成…' : '生成配对码'}</button>
        {error && <p role="alert" className="error">{error}</p>}
        {pairing && <div className="collector-pair-code">
          <input ref={input} value={pairing.code} readOnly aria-label="采集器配对码" onFocus={event => event.currentTarget.select()} />
          <button type="button" className="button secondary" onClick={copy}>{pairing.copied ? '已复制' : '复制'}</button>
        </div>}
      </div>
    </details>
  </section>
}
