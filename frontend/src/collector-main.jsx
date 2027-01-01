import { createRoot } from 'react-dom/client'
import { useEffect, useRef, useState } from 'react'
import { Bell, BellOff, Minus, X } from 'lucide-react'
import { draftKey, popups, windowAction, ClosePrompt, DraftPreference } from './DesktopOptions.jsx'
import { SyncPanel, WindowTool } from './SyncPanel.jsx'
import { guardDesktopWindow } from './DesktopGuard.js'
import { request } from './api.js'
import { useDesktopCollector } from './useCollectorConnection.js'
import { timeoutSignal } from './request-timeout.js'
import { applySiteAppearance } from './site-appearance.js'
import { DraftDialog, BindingInviteDialog } from './DraftDialogs.jsx'
import HexDraft from './HexDraft.jsx'
import { targetSelectionClosed } from './card-constraints.js'
import './styles.css'
import './snow-ink.css'
import './client-controls.css'
import './classic-themes.css'
import './desktop.css'
import './desktop-updates.css'
import './collector.css'

function Login({ act, pending, error }) {
  return <main className="sync-login">
    <header data-tauri-drag-region="">
      <WindowTool label="收至托盘" icon={Minus} onClick={() => windowAction('hide')}/>
      <WindowTool label="关闭" icon={X} onClick={() => windowAction('close')} danger/>
    </header>
    <form onSubmit={e => {
      e.preventDefault()
      void act('login', '/auth/login', Object.fromEntries(new FormData(e.currentTarget)))
    }}>
      <img src={import.meta.env.BASE_URL + 'hexofffield-logo.png'} alt="" width="36" height="36"/>
      <h1>HexOffField 采集器</h1>
      <label>网站账号<input name="username" autoComplete="username" required maxLength={64}/></label>
      <label>密码<input type="password" name="password" autoComplete="current-password" required maxLength={128}/></label>
      {error && <small role="alert">{error.message}</small>}
      <button disabled={!!pending} className="button primary">{pending ? '正在连接…' : '登录并同步'}</button>
    </form>
  </main>
}

function Collector() {
  const [state, setState] = useState(null)
  const [pending, setPending] = useState('')
  const [error, setError] = useState(null)
  const [offline, setOffline] = useState(false)
  const [visible, setVisible] = useState(false)
  const [enabled, setEnabled] = useState(popups)
  const busy = useRef(false)
  const read = useRef(null)
  const user = state?.user
  const room = state?.room
  const status = useDesktopCollector(user, state?.collectorStatus)
  const draft = room?.draft
  const invite = draft?.bindingInvite
  const incoming = !!invite && invite.targetId === user?.id && !invite.declined && !invite.expired &&
    !draft.settled && !targetSelectionClosed(room.gameflow?.phase)
  const key = draftKey(room, user)
  const prompt = incoming ? 'invite-' + invite.id : key

  useEffect(() => {
    document.body.dataset.mini = String(!!user)
    void windowAction(user ? 'status' : 'login').catch(() => {})
    if (!user) return
    let timer
    let active = true
    async function refresh() {
      if (!active) return
      if (!busy.current) {
        const controller = new AbortController()
        read.current = controller
        try {
          const result = await request('/state', undefined, timeoutSignal(5000, controller.signal))
          if (!controller.signal.aborted) { setState(result); setOffline(false) }
        } catch { if (!controller.signal.aborted) setOffline(true) }
      }
      if (active) timer = setTimeout(refresh, 1600)
    }
    timer = setTimeout(refresh, 1200)
    const presence = () => request('/presence', {}, timeoutSignal(5000)).catch(() => {})
    void presence()
    const heartbeat = setInterval(presence, 20000)
    return () => {
      active = false
      read.current?.abort()
      clearTimeout(timer)
      clearInterval(heartbeat)
    }
  }, [user?.id])

  useEffect(() => {
    setVisible(!!prompt && popups())
    setEnabled(popups())
    setError(previous => previous?.action === 'login' ? previous : null)
  }, [prompt])

  const open = visible && !!prompt
  useEffect(() => {
    if (!open) return
    void windowAction('draft').catch(() => setVisible(false))
    return () => { void windowAction('restore').then(() => windowAction(document.body.dataset.mini === 'true' ? 'status' : 'login')).catch(() => {}) }
  }, [open])

  async function act(action, path, body = {}) {
    if (busy.current) return
    busy.current = true
    read.current?.abort()
    setPending(action)
    setError(null)
    try {
      const result = await request(path, body, timeoutSignal(8000))
      setState(result)
      setOffline(false)
    } catch (e) {
      setError({ action, code: e.code, message: e.message })
      if (e.status === 401 || action === 'logout') setState(null)
    } finally {
      busy.current = false
      setPending('')
    }
  }
  const close = () => { setVisible(false); setEnabled(popups()) }
  return <>
    {user ? <SyncPanel user={user} room={room} status={offline ? 'offline' : status || state.collectorStatus}
      logout={() => act('logout', '/auth/logout')}
      pick={prompt ? () => setVisible(true) : null}
      preferences={<WindowTool label={enabled ? '关闭选牌提醒' : '开启选牌提醒'} icon={enabled ? Bell : BellOff} onClick={() => {
        localStorage.setItem('hexofffield.desktop-draft-reminder', enabled ? 'never' : 'on')
        setEnabled(!enabled)
      }}/>}/> : <Login pending={pending} act={act} error={error}/>}
    {open && (incoming ? <BindingInviteDialog invite={invite} roundId={draft.id} serverNow={draft.serverNow}
      sender={room.members.find(m => m.id === invite.senderId)?.nickname || '队友'} pending={pending} error={error} act={act}/> :
      <DraftDialog open close={close}>
        <HexDraft preference={<DraftPreference/>} room={room} userId={user.id} isOwner={room.ownerId === user.id} pending={pending}
          error={error} act={act} visible onClose={close}/>
      </DraftDialog>)}
    <ClosePrompt collector/>
  </>
}

guardDesktopWindow()
applySiteAppearance()
createRoot(document.getElementById('root')).render(<Collector/>)
