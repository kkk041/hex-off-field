import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { FolderOpen, Undo2, Minimize2, Minus, Power, Trash2, X } from 'lucide-react'
import { desktop } from './api.js'
import { draftKey, watchDraftDialog } from './draft-window.js'
import useSecondsRemaining from './useSecondsRemaining.js'
import './draft-window.css'

const closeKey = 'hexofffield.window-close'
const popupKey = 'hexofffield.desktop-draft-reminder'
const mode = () => localStorage.getItem(closeKey) || 'ask'
export const popups = () => localStorage.getItem(popupKey) !== 'never'
export const windowAction = action => invoke('window_action', { action })
export function useDraftWindow(room, user, screen) {
  const candidate = draftKey(room, user)
  const seconds = useSecondsRemaining(candidate ? room.draft.deadlineAt : null, room?.draft?.serverNow)
  const key = seconds > 0 ? candidate : null
  const shown = useRef(null)
  useEffect(() => {
    if (!key) return
    const old = document.title
    document.title = '【请选海克斯】' + old
    let stop
    if (desktop && popups() && shown.current !== key) {
      if (screen !== 'room') window.location.hash = ''
      const background = !document.hasFocus() || document.body.dataset.mini === 'true'
      if (background) stop = watchDraftDialog(() => {
        if (shown.current === key || !popups()) return
        document.body.dataset.floating = 'true'
        const pick = document.querySelector('.room-draft-dialog[open] .hex-pick')
        if (!pick?.getClientRects().length || getComputedStyle(pick).visibility !== 'visible') {
          delete document.body.dataset.floating
          return
        }
        shown.current = key
        void windowAction('draft').catch(restoreDraft)
      }, restoreDraft)
    }
    return () => {
      document.title = old
      stop?.()
    }
  }, [key])
}

export function restoreDraft() {
  if (!document.body.dataset.floating) return
  delete document.body.dataset.floating
  void windowAction('restore').catch(() => {})
}

export function DraftPreference() {
  const [off, setOff] = useState(() => !popups())
  return <><label className="draft-pref"><input type="checkbox" checked={off} onChange={event => {
    setOff(event.target.checked)
    localStorage.setItem(popupKey, event.target.checked ? 'never' : 'on')
  }}/>下次不弹出</label>
    <button type="button" className="draft-minimize window-tool" aria-label="最小化选牌窗口" title="最小化选牌窗口"
      onClick={() => windowAction('minimize')}><Minus aria-hidden="true"/></button>
  </>
}

function StorageLocation() {
  const [data, setData] = useState(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  function run(action) {
    setBusy(true)
    setError('')
    invoke(action).then(setData).catch(failure => setError(String(failure))).finally(() => setBusy(false))
  }
  useEffect(() => { run('storage_info') }, [])
  return <div className="desktop-storage">
    <h2>本机数据与缓存</h2>
    {data && <p>{data.active}</p>}
    {data?.pending && <p role="status">下次启动后使用 {data.pending}</p>}
    {!!(error || data?.pending && data.warning) && <p role="alert">{error || data.warning}</p>}
    <div>
      <button className="button quiet" disabled={busy} onClick={() => run('choose_storage')}><FolderOpen/>更改位置</button>
      {data?.pending && <button className="button quiet" disabled={busy} onClick={() => run('reset_storage')}><Undo2/>撤销更改</button>}
    </div>
  </div>
}

export function ClientPreferences() {
  const [choice, setChoice] = useState(mode)
  const [enabled, setEnabled] = useState(popups)
  const [status, setStatus] = useState('')
  return <section className="client-preferences">
    <h2>客户端偏好</h2>
    <label>关闭窗口时<select value={choice} onChange={e => {
      setChoice(e.target.value)
      localStorage.setItem(closeKey, e.target.value)
    }}><option value="ask">每次询问</option><option value="tray">缩小到托盘</option><option value="exit">退出应用</option></select></label>
    <label><input type="checkbox" checked={enabled} onChange={e => {
      setEnabled(e.target.checked)
      localStorage.setItem(popupKey, e.target.checked ? 'on' : 'never')
    }}/>后台收到新牌时弹出桌面浮窗</label>
    <button className="button quiet" onClick={() => invoke('credentials', { action: 'clear' })
      .then(() => setStatus('已清除')).catch(() => setStatus('无法清除，请重试'))}><Trash2 size={15}/>清除本机记住的密码</button>
    <small role="status">{status}</small>
    <StorageLocation/>
  </section>
}

export function ClosePrompt({ collector = false }) {
  const dialog = useRef(null)
  const [always, setAlways] = useState(false)
  const [failure, setFailure] = useState(false)
  function leave(choice, remember) {
    if (remember) localStorage.setItem(closeKey, choice)
    dialog.current.close()
    setAlways(false)
    restoreDraft()
    void (choice === 'tray' ? windowAction('hide') : invoke('desktop_exit')).catch(() => {
      setFailure(true)
      dialog.current?.showModal()
    })
  }
  useEffect(() => {
    const listening = listen('desktop-close', () => {
      if (mode() === 'ask') dialog.current?.showModal()
      else leave(mode(), false)
    })
    const opened = listen('desktop-open-main', () => dialog.current?.close())
    return () => {
      void listening.then(stop => stop())
      void opened.then(stop => stop())
    }
  }, [])
  return <dialog ref={dialog} className="desktop-exit-dialog" aria-labelledby="close-label" onClose={() => setAlways(false)}>
    <button className="button quiet icon-button" style={{float:'right'}} aria-label="取消" onClick={() => dialog.current.close()}><X/></button>
    <h2 id="close-label">还要继续同步对局吗？</h2>
    <p>缩小到托盘后仍会同步战绩。点击托盘图标可打开{collector ? '采集器' : '主界面'}。</p>
    <label><input type="checkbox" checked={always} onChange={e => setAlways(e.target.checked)}/>记住这次选择，下次不再询问</label>
    {failure && <p role="alert">操作失败，请重试。</p>}
    <div className="desktop-update-actions">
      <button type="button" className="button quiet" onClick={() => leave('exit', always)}><Power/>退出应用</button>
      <button type="button" className="button primary" onClick={() => leave('tray', always)}><Minimize2/>缩小到托盘</button>
    </div>
  </dialog>
}
