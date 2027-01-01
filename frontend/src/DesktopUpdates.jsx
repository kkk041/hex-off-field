import { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react'
import { Channel, invoke } from '@tauri-apps/api/core'
import { ArrowDownToLine, RefreshCw, Minus, X } from 'lucide-react'
import './desktop-updates.css'

const UpdateContext = createContext(null)

export function DesktopUpdateButton() {
  const update = useContext(UpdateContext)
  if (!update) return null
  return <button className="button quiet icon-button" onClick={update.open} title="检查版本更新" aria-label="检查版本更新">
    <ArrowDownToLine aria-hidden="true" />
  </button>
}

export default function DesktopUpdates({ children }) {
  const [info, setInfo] = useState(null)
  const [checked, setChecked] = useState(false)
  const [required, setRequired] = useState(false)
  const [open, setOpen] = useState(false)
  const [phase, setPhase] = useState('checking')
  const [error, setError] = useState('')
  const [progress, setProgress] = useState(null)
  const operation = useRef(false)
  const ignored = useRef(null)
  const dialog = useRef(null)
  const busy = phase === 'downloading' || phase === 'installing'

  const check = useCallback(async (manual = false) => {
    if (operation.current) return
    operation.current = true
    if (manual) setOpen(true)
    setPhase('checking')
    setError('')
    try {
      const result = await invoke('desktop_check_update')
      setInfo(result)
      setRequired(result.required)
      setChecked(true)
      setPhase(result.version ? 'available' : 'current')
      if (result.required || (result.version && ignored.current !== result.version)) setOpen(true)
    } catch (failure) {
      setError(typeof failure === 'string' ? failure : '检查更新失败，请稍后重试。')
      setPhase('error')
    } finally {
      operation.current = false
    }
  }, [])

  useEffect(() => {
    void check()
    const timer = window.setInterval(() => void check(), 30 * 60 * 1000)
    const forceUpdate = () => {
      setRequired(true)
      setOpen(true)
      void check(true)
    }
    const online = () => void check()
    window.addEventListener('hexofffield-update-required', forceUpdate)
    window.addEventListener('online', online)
    return () => {
      window.clearInterval(timer)
      window.removeEventListener('hexofffield-update-required', forceUpdate)
      window.removeEventListener('online', online)
    }
  }, [check])

  const visible = open || required
  useEffect(() => {
    const element = dialog.current
    if (!visible || !element) return
    element.showModal()
    return () => element.close()
  }, [visible])

  function close() {
    if (required || busy) return
    ignored.current = info?.version
    setOpen(false)
  }

  async function install() {
    if (operation.current || !info?.canInstall) return
    operation.current = true
    setError('')
    setProgress(null)
    setPhase('downloading')
    const channel = new Channel()
    channel.onmessage = event => {
      setProgress(event)
      setPhase(event.stage)
    }
    try {
      await invoke('desktop_install_update', { onProgress: channel })
    } catch (failure) {
      setError(typeof failure === 'string' ? failure : '更新未完成，请重试。')
      setPhase('available')
    } finally {
      operation.current = false
    }
  }

  const percent = progress?.total ? Math.min(100, Math.floor(progress.downloaded / progress.total * 100)) : null
  const showApp = checked && !required
  return <UpdateContext.Provider value={{ open: () => void check(true) }}>
    {showApp ? children : <main className="desktop-update-start" aria-live="polite">
      <div className="desktop-start-tools" data-tauri-drag-region="">
        <button type="button" className="window-tool" aria-label="最小化" title="最小化" onClick={() => invoke('window_action', { action:'minimize' })}><Minus/></button>
        <button type="button" className="window-tool" data-danger="true" aria-label="关闭" title="关闭" onClick={() => invoke('window_action', { action:'close' })}><X/></button>
      </div>
      <img src={`${import.meta.env.BASE_URL}hexofffield-logo.png`} width="56" height="56" alt="" />
      <h1>HexOffField</h1>
      <p>{required ? '更新后继续开黑' : phase === 'error' ? error : '正在检查版本…'}</p>
      {!required && phase === 'error' && <div className="desktop-update-actions">
        <button className="button quiet" onClick={() => invoke('desktop_exit')}>退出应用</button>
        <button className="button primary" onClick={() => void check()}>重试</button>
      </div>}
    </main>}
    {visible && <dialog ref={dialog} className="desktop-update-dialog" aria-labelledby="desktop-update-title"
      onCancel={event => { event.preventDefault(); close() }}>
      <div className="desktop-update-heading">
        <img src={`${import.meta.env.BASE_URL}hexofffield-logo.png`} width="44" height="44" alt="" />
        <div><h2 id="desktop-update-title">{required ? '请更新后继续使用' : phase === 'checking' ? '正在检查更新' : phase === 'error' ? '暂时无法检查更新' : info?.version ? '发现新版本' : '当前暂无新版本'}</h2>
          {info && <p>{info.version ? `${info.currentVersion} → ${info.version}` : `当前版本 ${info.currentVersion}`}</p>}
        </div>
      </div>
      {required && <p className="desktop-update-reason">当前版本已无法正常使用部分功能，需要更新后才能继续开黑。</p>}
      {info?.version && info.notes && <div className="desktop-update-notes">{info.notes}</div>}
      {busy && <div className="desktop-update-progress" role="status">
        <progress max="100" value={percent ?? undefined} aria-label="更新下载进度" />
        <span>{phase === 'installing' ? '正在安装，完成后自动重新打开…' : `正在下载${percent === null ? '…' : ` ${percent}%`}`}</span>
      </div>}
      {info?.version && !info.canInstall && <p className="desktop-update-reason">这个开发版本尚未接入正式更新包。</p>}
      {error && <p className="error" role="alert">{error}</p>}
      {info?.version && !busy && <p className="desktop-update-hint">更新时会重新启动应用，请先完成当前操作。</p>}
      <div className="desktop-update-actions">
        {required ? <button className="button quiet" disabled={busy} onClick={() => invoke('desktop_exit')}>退出应用</button>
          : <button className="button quiet" disabled={busy} onClick={close}>{info?.version ? '稍后更新' : '关闭'}</button>}
        {info?.version && info.canInstall
          ? <button className="button primary" disabled={busy || phase === 'checking'} onClick={install}><ArrowDownToLine aria-hidden="true" />{busy ? '更新中…' : '更新并重启'}</button>
          : <button className="button primary" disabled={phase === 'checking' || busy} onClick={() => void check(true)}><RefreshCw aria-hidden="true" />重新检查</button>}
      </div>
    </dialog>}
  </UpdateContext.Provider>
}
