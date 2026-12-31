import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { Minimize2, Power, Trash2, X } from 'lucide-react'
import { desktop } from './api.js'

const closeKey = 'hexofffield.window-close'
const popupKey = 'hexofffield.desktop-draft-reminder'
const mode = () => localStorage.getItem(closeKey) || 'ask'
const popups = () => localStorage.getItem(popupKey) !== 'never'
export const windowAction = action => invoke('window_action', { action })
export function useDraftWindow(room, user, screen) {
  const draft = room?.draft
  const canPick = !!user && !room?.spectating && !draft?.settled && draft?.locked < draft?.participants &&
    !!draft?.options?.length && !draft.selections?.some(s => s.userId === user.id)
  const key = canPick ? [room.code, draft.id, user.id].join('/') : null
  const shown = useRef(null)
  useEffect(() => {
    if (!key) return
    const old = document.title
    document.title = '【请选海克斯】' + old
    if (desktop && popups() && shown.current !== key) {
      shown.current = key
      if (screen !== 'room') window.location.hash = ''
      if (!document.hasFocus() || document.body.dataset.mini === 'true') {
        document.body.dataset.floating = 'true'
        void windowAction('draft').catch(restoreDraft)
      }
    }
    return () => {
      document.title = old
      restoreDraft()
    }
  }, [key])
}

export function restoreDraft() {
  if (!document.body.dataset.floating) return
  delete document.body.dataset.floating
  void windowAction('restore').then(() => {
    if (document.body.dataset.mini === 'true') return windowAction('mini')
  }).catch(() => {})
}

export function DraftPreference() {
  const [off, setOff] = useState(() => !popups())
  return <label className="draft-pref"><input type="checkbox" checked={off} onChange={event => {
    setOff(event.target.checked)
    localStorage.setItem(popupKey, event.target.checked ? 'never' : 'on')
  }}/>下次不弹出桌面浮窗</label>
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
  </section>
}

export function ClosePrompt() {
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
    return () => { void listening.then(stop => stop()) }
  }, [])
  return <dialog ref={dialog} className="desktop-exit-dialog" aria-labelledby="close-label" onClose={() => setAlways(false)}>
    <button className="button quiet icon-button" style={{float:'right'}} aria-label="取消" onClick={() => dialog.current.close()}><X/></button>
    <h2 id="close-label">还要继续同步对局吗？</h2>
    <p>缩小到托盘后仍会同步战绩。点击任务栏右下角的图标就能回来。</p>
    <label><input type="checkbox" checked={always} onChange={e => setAlways(e.target.checked)}/>记住这次选择，下次不再询问</label>
    {failure && <p role="alert">操作失败，请重试。</p>}
    <div className="desktop-update-actions">
      <button type="button" className="button quiet" onClick={() => leave('exit', always)}><Power/>退出应用</button>
      <button type="button" className="button primary" onClick={() => leave('tray', always)}><Minimize2/>缩小到托盘</button>
    </div>
  </dialog>
}
