import { useEffect, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { ChevronDown, Copy, Gamepad2, LogOut, Minus, PictureInPicture2, Settings, Square, UserRound, X } from 'lucide-react'
import { windowAction } from './DesktopOptions.jsx'
import { SyncPanel, connectionInfo, WindowTool } from './SyncPanel.jsx'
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

function WindowButtons() {
  const [maximized, setMaximized] = useState(false)
  useEffect(() => {
    const app = getCurrentWindow()
    const update = () => app.isMaximized().then(setMaximized).catch(() => {})
    void update()
    const listening = app.onResized(update)
    return () => { void listening.then(stop => stop()) }
  }, [])
  return <div className="desktop-window-actions">
    <WindowTool label="最小化" icon={Minus} onClick={() => windowAction('minimize')}/>
    <WindowTool label={maximized ? '还原' : '最大化'} icon={maximized ? Copy : Square} onClick={() => getCurrentWindow().toggleMaximize()}/>
    <WindowTool label="关闭" icon={X} onClick={() => windowAction('close')} danger/>
  </div>
}

export default function DesktopShell({ screen, user, room, pending, collectorStatus, logout, openSettings, children }) {
  const [mini, setMini] = useState(false)
  useEffect(() => {
    const listening = listen('desktop-open-main', () => {
      delete document.body.dataset.floating
      setMini(false)
    })
    return () => { void listening.then(stop => stop()) }
  }, [])
  useEffect(() => {
    if (!mini) return
    if (!user) { setMini(false); return }
    document.body.dataset.mini = 'true'
    void windowAction('mini').catch(() => setMini(false))
    return () => {
      delete document.body.dataset.mini
      void windowAction('full').catch(() => {})
    }
  }, [mini, user?.id])
  const active = screen === 'lobby' ? 'room' : screen
  const [connection, detail] = connectionInfo(collectorStatus)
  const account = user?.riotId || user?.pendingRiotId || '选择游戏账号'
  return <div className="desktop-app" data-screen={screen || 'loading'}>
    {user && mini && <SyncPanel user={user} room={room} status={collectorStatus}
      expand={() => setMini(false)} openRoom={() => {
        setMini(false)
        location.hash = collectorStatus === 'ready' ? '' : 'profile'
      }}/>}
    <header className="desktop-tools" data-tauri-drag-region="" aria-label="桌面工具栏">
      <a className="desktop-brand" href="#" aria-label="HexOffField"><img src={import.meta.env.BASE_URL + 'hexofffield-logo.png'} width="28" height="28" alt=""/><span>HexOffField</span></a>
      <div className="desktop-drag" data-tauri-drag-region="" />
      <MusicControls compact={!user}/>
      {user && <div className="desktop-tools-actions">
        <details className="desktop-user">
          <summary className="desktop-identity" title={user.nickname}><Avatar person={user} /><span>{user.nickname}</span><ChevronDown/></summary>
          <div onClick={event => event.currentTarget.closest('details').removeAttribute('open')}>
            <a href="#profile"><UserRound/>个人中心</a>
            <button type="button" onClick={logout} disabled={!!pending}><LogOut/>退出登录</button>
          </div>
        </details>
        <WindowTool label="客户端设置" icon={Settings} onClick={openSettings}/>
        <DesktopUpdateButton />
        <WindowTool label="切换到采集浮窗" icon={PictureInPicture2} onClick={() => setMini(true)}/>
      </div>}
      <WindowButtons/>
    </header>
    {user && <aside className="desktop-rail">
      <nav aria-label="主导航" className="desktop-nav">
        {navigation.filter(([id]) => id !== 'admin' || user.isAdmin).map(([id, href, label]) => (
          <a key={id} href={href} aria-label={label} title={label} aria-current={id === active ? 'page' : undefined}>
            <ThemeIcon name={id} /><span>{id === 'room' && !room ? '房间大厅' : label}</span>
          </a>
        ))}
      </nav>
      <button className="desktop-connection" data-status={collectorStatus} title={connection + ' · ' + account + ' · ' + detail}
        aria-label={connection + '，游戏账号设置'} onClick={openSettings}>
        <span className="sync-game"><Gamepad2/><i/></span>
        <span>{connection}<small>{account}</small></span>
      </button>
    </aside>}
    <div className="desktop-workspace" tabIndex={-1}>{children}</div>
  </div>
}
