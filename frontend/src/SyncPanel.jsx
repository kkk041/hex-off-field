import { ArrowUpRight, ChevronRight, LogOut, Maximize2, Minus, X } from 'lucide-react'
import { windowAction } from './DesktopOptions.jsx'

const connections = {
  ready: ['LOL 已连接', '可同步队伍和战绩'],
  waitingForLol: ['等待登录 LOL', '登录游戏后自动连接'],
  accountMismatch: ['账号不一致', '请切换到本机登录的游戏账号'],
  identityConflict: ['游戏账号异常', '请检查游戏昵称和标签'],
  checking: ['正在查找 LOL', '正在检测游戏客户端'],
  connecting: ['连接中', '正在核对游戏账号'],
  offline: ['连接已断开', '正在尝试重新连接'],
  unpaired: ['账号待确认', '请选用本局的游戏账号'],
  updateRequired: ['需要更新', '请到官网下载最新版'],
}
export function connectionInfo(status) {
  return connections[status] || connections.unpaired
}

export function WindowTool({ label, icon: Icon, onClick, danger = false }) {
  return <button type="button" className="window-tool" data-danger={danger || undefined}
    title={label} aria-label={label} onClick={onClick}><Icon aria-hidden="true" /></button>
}

export function SyncPanel({ user, room, status, expand, openRoom, logout, pick, preferences }) {
  const [label, detail] = connectionInfo(status)
  const ready = status === 'ready'
  const account = user.riotId || user.pendingRiotId || user.nickname
  return <section className="mini-sync" aria-label="对局同步" data-status={status}>
    <header data-tauri-drag-region="">
      <span className="sync-status"><i/>{label}</span>
      <div data-tauri-drag-region="" />
      {preferences}
      {expand && <WindowTool label="打开主界面" icon={Maximize2} onClick={expand}/>}
      {logout && <WindowTool label="退出登录" icon={LogOut} onClick={logout}/>}
      <WindowTool label="收至托盘" icon={Minus} onClick={() => windowAction('hide')}/>
      <WindowTool label="关闭" icon={X} onClick={() => windowAction('close')} danger/>
    </header>
    <footer>
      <img src={import.meta.env.BASE_URL + 'hexofffield-logo.png'} width="38" height="38" alt=""/>
      <div title={account + ' · ' + detail}>
        <strong>{account}</strong>
        <small>{room ? '房间 ' + room.code : ready ? '等待加入房间' : detail}</small>
      </div>
      {pick ? <button onClick={pick}>选择海克斯<ArrowUpRight/></button> :
        openRoom ? <button onClick={openRoom}>{ready ? '打开房间' : '查看账号'}<ChevronRight/></button>
        : null}
    </footer>
  </section>
}
