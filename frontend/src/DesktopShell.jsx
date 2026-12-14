import { Bell, ChartNoAxesCombined, Gamepad2, Layers3, LogOut, Settings, Shield, UserRound, UsersRound } from 'lucide-react'
import Avatar from './Avatar.jsx'
import './desktop.css'

const navigation = [
  ['room', '#', UsersRound, '开黑房间'],
  ['history', '#history', ChartNoAxesCombined, '对局战绩'],
  ['cards', '#cards', Layers3, '海克斯牌库'],
  ['profile', '#profile', UserRound, '个人中心'],
  ['updates', '#updates', Bell, '更新公告'],
  ['admin', '#admin', Shield, '管理后台'],
]

export default function DesktopShell({ screen, user, room, pending, collectorStatus, logout, openSettings, children }) {
  const active = screen === 'lobby' ? 'room' : screen
  const connection = {
    ready: 'LOL 已连接',
    waitingForLol: '等待 LOL 登录',
    accountMismatch: 'LOL 账号不符',
    identityConflict: '请检查游戏账号',
    checking: '正在查找 LOL',
    connecting: '正在确认账号',
    offline: 'LOL 连接已断开',
  }[collectorStatus] ?? '游戏账号待确认'

  return <div className="desktop-app" data-screen={screen || 'loading'}>
    {user && <aside className="desktop-rail">
      <a className="desktop-brand" href="#" aria-label="HexOffField"><img src={`${import.meta.env.BASE_URL}hexofffield-logo.png`} width="32" height="32" alt="" /><span>HexOffField</span></a>
      <nav aria-label="主导航" className="desktop-nav">
        {navigation.filter(([id]) => id !== 'admin' || user.isAdmin).map(([id, href, Icon, label]) => (
          <a key={id} href={href} aria-label={label} title={label} aria-current={id === active ? 'page' : undefined}>
            <Icon aria-hidden="true" /><span>{id === 'room' && !room ? '房间大厅' : label}</span>
          </a>
        ))}
      </nav>
      <div className="desktop-rail-footer">
        <button className="desktop-connection" title={connection} aria-label={`${connection}，游戏账号设置`} onClick={openSettings}>
          <Gamepad2 aria-hidden="true" /><span>{connection}</span><i aria-hidden="true" data-ready={collectorStatus === 'ready'} />
        </button>
        <div className="desktop-user"><Avatar person={user} /><strong title={user.nickname}>{user.nickname}</strong></div>
        <div className="desktop-user-actions">
          <button className="button quiet icon-button" onClick={openSettings} disabled={!!pending} title="游戏账号设置" aria-label="游戏账号设置"><Settings aria-hidden="true" /></button>
          <button className="button quiet icon-button" onClick={logout} disabled={!!pending} title="退出登录" aria-label="退出登录"><LogOut aria-hidden="true" /></button>
        </div>
      </div>
    </aside>}
    <div className="desktop-workspace" tabIndex={-1}>{children}</div>
  </div>
}
