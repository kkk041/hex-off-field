import { createRoot } from 'react-dom/client'
import { useEffect, useState } from 'react'
import { Bell, BellOff, CheckCircle2, Circle, Minus, X } from 'lucide-react'
import { ClosePrompt, DraftPreference, popups, windowAction } from './DesktopOptions.jsx'
import { DraftDialog, BindingInviteDialog } from './DraftDialogs.jsx'
import HexDraft from './HexDraft.jsx'
import { listen } from '@tauri-apps/api/event'
import useSecondsRemaining from './useSecondsRemaining.js'
import { WindowTool } from './SyncPanel.jsx'
import { invoke } from '@tauri-apps/api/core'
import { guardDesktopWindow } from './DesktopGuard.js'
import DesktopRecovery from './DesktopRecovery.jsx'
import { checkedRoomState } from './draft-window.js'
import { applySiteAppearance } from './site-appearance.js'
import './styles.css'
import './snow-ink.css'
import './client-controls.css'
import './classic-themes.css'
import './desktop.css'
import './desktop-updates.css'
import './collector.css'

const copy = {
  checking: ['正在启动采集器', '正在检查本机的英雄联盟客户端'],
  waitingForLol: ['等待登录英雄联盟', '请先打开 LOL 客户端，登录后会自动检测'],
  available: ['等待网页配对', '回到已登录的 HexOffField 网页，采集器会自动连接'],
  connecting: ['正在配对网页', '正在建立本机采集和网页之间的连接'],
  linked: ['采集已连接', '网页已经完成配对，可以收起窗口'],
  ready: ['采集已连接', '网页已经完成配对，可以收起窗口'],
  offline: ['采集器已停止', '重新打开此窗口即可恢复'],
  portBusy: ['已有采集器在运行', '关闭之前的采集器后会自动重试'],
  updateRequired: ['需要更新', '请从官网下载新版网页采集器'],
  identityConflict: ['账号核对失败', '请确认 LOL 客户端登录的是房主使用的账号'],
}
function CollectorStatus() {
  const [status, setStatus] = useState('checking')
  const [view, setView] = useState(null)
  const [enabled, setEnabled] = useState(popups)
  const [visible, setVisible] = useState(false)
  const [sending, setSending] = useState('')
  const [failure, setFailure] = useState(null)
  const draft = view?.room.draft
  const invite = draft?.bindingInvite
  const seconds = useSecondsRemaining(view?.incoming ? invite?.expiresAt : draft?.deadlineAt, draft?.serverNow)
  const key = seconds > 0 && view ? (view.incoming ? 'invite-' + invite.id : view.roundId) : null
  function close() {
    setVisible(false)
    setEnabled(popups())
  }
  useEffect(() => {
    const opened = listen('desktop-open-main', close)
    return () => { void opened.then(stop => stop()) }
  }, [])
  useEffect(() => {
    setVisible(!!key && popups())
    setEnabled(popups())
    setSending('')
    setFailure(null)
  }, [key])
  const open = !!key && visible
  useEffect(() => {
    if (!open) return
    document.body.dataset.floating = 'true'
    void windowAction('draft').catch(close)
    return () => {
      delete document.body.dataset.floating
      void windowAction('restore').catch(() => {})
    }
  }, [open])
  useEffect(() => {
    if (!sending) return
    const timer = setTimeout(() => setSending(''), 2300)
    return () => clearTimeout(timer)
  }, [sending])
  async function act(action, path, body) {
    if (sending || view?.pending) return
    setSending(action)
    setFailure(null)
    try {
      const result = await invoke('collector_draft', { action: { kind: path.split('/').pop(), ...body } })
      if (!result) close()
    } catch {
      setFailure({ action, message: '暂时连不上网页，请回房间选牌。' })
      setSending('')
    }
  }
  useEffect(() => {
    let active = true
    let timer
    async function check() {
      try {
        const value = await invoke('collector_status', { userId: 0 })
        const next = value === 'linked' ? checkedRoomState(await invoke('collector_draft')) : null
        if (active) {
          setStatus(value)
          setView(next)
          if (next?.pending || next?.error) setSending('')
        }
      } catch { if (active) { setStatus('offline'); setView(null) } }
      if (active) timer = setTimeout(check, 500)
    }
    void check()
    return () => { active = false; clearTimeout(timer); void invoke('collector_stop', { userId: 0 }).catch(() => {}) }
  }, [])
  const [title, detail] = copy[status] || copy.checking
  const connected = status === 'linked' || status === 'ready'
  return <><main className="sync-status-window" data-status={status}>
    <header data-tauri-drag-region="">
      <span className="sync-status"><i/>{title}</span>
      <div data-tauri-drag-region="" />
      <WindowTool label={enabled ? '关闭选牌提醒' : '开启选牌提醒'} icon={enabled ? Bell : BellOff} onClick={() => {
        localStorage.setItem('hexofffield.desktop-draft-reminder', enabled ? 'never' : 'on')
        setEnabled(!enabled)
      }}/>
      <WindowTool label="收至托盘" icon={Minus} onClick={() => windowAction('hide')}/>
      <WindowTool label="关闭采集器" icon={X} onClick={() => windowAction('close')} danger/>
    </header>
    <section>
      <div className="collector-mark">{connected ? <CheckCircle2/> : <Circle/>}</div>
      <div>
        <strong>HexOffField 采集器</strong>
        <p>{detail}</p>
      </div>
    </section>
    <footer><span data-connected={connected}>{connected ? '已连接到网页' : '等待连接'}</span>
      {key && <button className="button quiet" onClick={() => setVisible(true)}>去选牌</button>}</footer>
  </main>
    {open && (view.incoming ? <BindingInviteDialog invite={invite} roundId={draft.id} serverNow={draft.serverNow}
      sender={view.room.members.find(m => m.id === invite.senderId)?.nickname || '队友'} pending={sending || view.pending}
      error={failure || view.error} act={act}/> : <DraftDialog open close={close}>
      <HexDraft preference={<DraftPreference/>} room={view.room} userId={view.userId} isOwner={false}
        pending={sending || view.pending} error={failure || view.error} act={act} visible onClose={close}/>
    </DraftDialog>)}
    <ClosePrompt collector/>
  </>
}

guardDesktopWindow()
applySiteAppearance()
createRoot(document.getElementById('root')).render(<DesktopRecovery><CollectorStatus/></DesktopRecovery>)
