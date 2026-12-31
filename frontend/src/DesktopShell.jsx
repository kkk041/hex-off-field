import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { windowAction } from './DesktopOptions.jsx'
import { Gamepad2, LogOut, Settings, Minimize2, Maximize2, ChevronRight } from 'lucide-react'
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
  const [mini, setMini] = useState(false)
  useEffect(() => {
    if (user) void invoke('collector_mode').then(setMini).catch(() => {})
  }, [user?.id])
  useEffect(() => {
    const compact = mini && !!user
    document.body.dataset.mini = String(compact)
    if (!document.body.dataset.floating && (compact || document.body.dataset.wasMini === 'true')) void windowAction(compact ? 'mini' : 'full').catch(() => setMini(false))
    document.body.dataset.wasMini = String(compact)
    return () => { delete document.body.dataset.mini }
  }, [mini, user?.id])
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
    {!user && <MusicControls />}
    {user && mini && <section className="mini-sync">
      <header><img src="./hexofffield-logo.png" width="24" alt=""/>HexOffField · 采集器
        <button className="button quiet icon-button" title="打开主界面" onClick={() => setMini(false)}><Maximize2/></button>
      </header>
      <strong><Gamepad2/>{connection}</strong>
      <small>{user.riotId ?? user.nickname} · {room ? '房间 ' + room.code : '等待加入房间'}</small>
      <button className="button secondary" onClick={() => { location.hash = ''; setMini(false) }}>打开房间</button>
      <button className="button quiet" onClick={() => windowAction('hide')}>收至托盘</button>
    </section>}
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
        <button className="desktop-connection" data-ready={collectorStatus === "ready"} title={`${connectionDetail} 点击查看游戏账号设置。`} aria-label={`${connection}，点击查看游戏账号设置`} onClick={openSettings}>
          <Gamepad2 aria-hidden="true" /><span>{connection}</span><small>{user.riotId ?? '选择游戏账号'}</small><ChevronRight aria-hidden="true"/>
        </button>
        <MusicControls />
        <div className="desktop-tools-actions">
          <button className="button quiet icon-button" onClick={() => setMini(true)} aria-label="切换到采集器浮窗" title="切换到采集器浮窗"><Minimize2/></button>
          <DesktopUpdateButton />
          <button className="button quiet icon-button" onClick={openSettings} disabled={!!pending} title="游戏账号设置" aria-label="游戏账号设置"><Settings aria-hidden="true" /></button>
          <a className="desktop-identity" href="#profile" aria-label="个人中心" title={user.nickname}>
            <Avatar person={user} /><span>{user.nickname}</span>
          </a>
          <button className="button quiet icon-button" onClick={logout} disabled={!!pending} title="退出登录" aria-label="退出登录"><LogOut /></button>
        </div>
      </header>}
      {children}
    </div>
  </div>
}
