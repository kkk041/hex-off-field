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
        <p>优先使用桌面客户端，自动采集并弹出选牌提醒。网页采集器仅作为备用方案，运行期间请勿关闭。</p>
      </div>
      <a className="button profile-tool-download" href="/downloads/HexOffField-Setup-x64.exe" download><Download aria-hidden="true" />下载桌面客户端</a>
    </div>
    <details className="profile-pairing">
      <summary>手动配对<ChevronDown aria-hidden="true" /></summary>
      <div className="profile-pairing-content">
        <p>暂时只能使用网页采集器时，再下载命令行备用采集器。它必须保持运行，配对码 5 分钟内有效。</p>
        <a className="button quiet" href="/downloads/HexOffField-Collector.cmd" download>下载备用采集器</a>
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
