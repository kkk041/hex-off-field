import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Gamepad2, LogOut, Settings, X } from 'lucide-react'
import ThemeIcon from './ThemeIcons.jsx'
import Avatar from './Avatar.jsx'
import { DesktopUpdateButton } from './DesktopUpdates.jsx'
import { MusicControls } from './RoomMusic.jsx'
import './desktop.css'

const navigation = [
  ['room', '#', '开黑房间'],
  ['history', '#history', '对局战绩'],
  ['cards', '#cards', '海克斯牌库'],
  ['profile', '#profile', '个人中心'],
  ['updates', '#updates', '更新公告'],
  ['admin', '#admin', '管理后台'],
]

export default function DesktopShell({ screen, user, room, pending, collectorStatus, logout, openSettings, children }) {
  const [draftReminder, setDraftReminder] = useState(false)
  const [exitPrompt, setExitPrompt] = useState(false)
  useEffect(() => {
    const onDraft = () => {
      try { if (localStorage.getItem('hexofffield.desktop-draft-reminder') === 'never') return } catch { /* Continue with the reminder. */ }
      setDraftReminder(true)
    }
    window.addEventListener('hexofffield-draft-reminder', onDraft)
    return () => window.removeEventListener('hexofffield-draft-reminder', onDraft)
  }, [])
  const active = screen === 'lobby' ? 'room' : screen
  const [connection, connectionDetail] = {
    ready: ['LOL 已连接', '已连接这台电脑上的 LOL，可以同步队伍和战绩。'],
    waitingForLol: ['LOL 未连接', '还没检测到已登录的 LOL 客户端，登录后会自动连接。'],
    accountMismatch: ['账号不一致', '这台电脑登录的 LOL 账号与个人中心选用的账号不同，请确认后切换。'],
    identityConflict: ['请检查账号', '游戏账号暂时没核对成功，请检查个人中心选用的昵称和标签。'],
    checking: ['正在查找 LOL', '正在查找这台电脑上的 LOL 客户端。'],
    connecting: ['正在连接', '正在连接 LOL 并核对当前账号。'],
    offline: ['连接已断开', '暂时连不上 LOL，恢复后会自动继续同步。'],
  }[collectorStatus] ?? ['账号待确认', '请在个人中心添加并选用这次要玩的游戏账号。']

  return <div className="desktop-app" data-screen={screen || 'loading'}>
    {!user && <MusicControls compact />}
    {user && <aside className="desktop-rail">
      <a className="desktop-brand" href="#" aria-label="HexOffField"><img src={`${import.meta.env.BASE_URL}hexofffield-logo.png`} width="32" height="32" alt="" /><span>HexOffField</span></a>
      <nav aria-label="主导航" className="desktop-nav">
        {navigation.filter(([id]) => id !== 'admin' || user.isAdmin).map(([id, href, label]) => (
          <a key={id} href={href} aria-label={label} title={label} aria-current={id === active ? 'page' : undefined}>
            <ThemeIcon name={id} /><span>{id === 'room' && !room ? '房间大厅' : label}</span>
          </a>
        ))}
      </nav>
    </aside>}
    <div className="desktop-workspace" tabIndex={-1}>
      {user && <header className="desktop-tools" aria-label="连接与账号">
        <button className="desktop-connection" title={`${connectionDetail} 点击查看游戏账号设置。`} aria-label={`${connection}，点击查看游戏账号设置`} onClick={openSettings}>
          <Gamepad2 aria-hidden="true" /><span>{connection}</span><i aria-hidden="true" data-ready={collectorStatus === 'ready'} />
        </button>
        <MusicControls />
        <div className="desktop-tools-actions">
          <DesktopUpdateButton />
          <button className="button quiet icon-button" onClick={openSettings} disabled={!!pending} title="游戏账号设置" aria-label="游戏账号设置"><Settings aria-hidden="true" /></button>
          <a className="desktop-identity" href="#profile" aria-label="个人中心" title={user.nickname}>
            <Avatar person={user} /><span>{user.nickname}</span>
          </a>
          <button className="button quiet icon-button" onClick={() => {
            try {
              if (localStorage.getItem('hexofffield.exit-prompt') === 'never') return void invoke('desktop_hide_window')
            } catch { /* Show the prompt when storage is unavailable. */ }
            setExitPrompt(true)
          }} disabled={!!pending} title="退出应用" aria-label="退出应用"><LogOut aria-hidden="true" /></button>
        </div>
      </header>}
      {children}
    </div>
    {draftReminder && <aside className="desktop-toast" role="status">
      <div><strong>别忘了选局外海克斯</strong><span>已经进入选人阶段，先锁定海克斯再开局。</span></div>
      <button type="button" className="button primary" onClick={() => { setDraftReminder(false); window.dispatchEvent(new Event('hexofffield-open-draft')) }}>去选牌</button>
      <button type="button" className="button quiet icon-button" title="下次不再提醒" aria-label="下次不再提醒" onClick={() => { try { localStorage.setItem('hexofffield.desktop-draft-reminder', 'never') } catch {} setDraftReminder(false) }}><X /></button>
    </aside>}
    {exitPrompt && <dialog className="desktop-exit-dialog" open>
      <h2>要怎么离开 HexOffField？</h2>
      <p>缩小到托盘后，采集器仍会继续运行。以后可在这里重新打开窗口。</p>
      <label><input type="checkbox" onChange={event => { try { localStorage.setItem('hexofffield.exit-prompt', event.currentTarget.checked ? 'never' : 'ask') } catch {} }} /> 下次不再提醒，直接缩小到托盘</label>
      <div className="desktop-update-actions"><button type="button" className="button quiet" onClick={() => setExitPrompt(false)}>取消</button><button type="button" className="button secondary" onClick={() => { setExitPrompt(false); void invoke('desktop_hide_window') }}>缩小到托盘</button><button type="button" className="button primary" onClick={() => void invoke('desktop_exit')}>退出应用</button></div>
    </dialog>}
  </div>
}
