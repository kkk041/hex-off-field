import { createRoot } from 'react-dom/client'
import { useEffect, useState } from 'react'
import { CheckCircle2, Circle, Minus, RefreshCw, X } from 'lucide-react'
import { windowAction } from './DesktopOptions.jsx'
import { WindowTool } from './SyncPanel.jsx'
import { invoke } from '@tauri-apps/api/core'
import { guardDesktopWindow } from './DesktopGuard.js'
import { applySiteAppearance } from './site-appearance.js'
import './styles.css'
import './snow-ink.css'
import './client-controls.css'
import './classic-themes.css'
import './desktop.css'
import './collector.css'

const copy = {
  checking: ['正在启动采集器', '正在检查本机的英雄联盟客户端'],
  waitingForLol: ['等待登录英雄联盟', '请先打开 LOL 客户端，登录后会自动检测'],
  available: ['等待网页配对', '回到已登录的 HexOffField 网页，采集器会自动连接'],
  connecting: ['正在配对网页', '正在建立本机采集和网页之间的连接'],
  linked: ['采集已连接', '网页已经完成配对，可以收起窗口'],
  ready: ['采集已连接', '网页已经完成配对，可以收起窗口'],
  offline: ['采集器已停止', '重新打开此窗口即可恢复'],
  identityConflict: ['账号核对失败', '请确认 LOL 客户端登录的是房主使用的账号'],
}
function CollectorStatus() {
  const [status, setStatus] = useState('checking')
  useEffect(() => {
    let active = true
    let timer
    async function check() {
      try {
        const value = await invoke('collector_status', { userId: 0 })
        if (active) setStatus(value)
      } catch { if (active) setStatus('offline') }
      if (active) timer = setTimeout(check, 2500)
    }
    void check()
    return () => { active = false; clearTimeout(timer); void invoke('collector_stop', { userId: 0 }).catch(() => {}) }
  }, [])
  const [title, detail] = copy[status] || copy.checking
  const connected = status === 'linked' || status === 'ready'
  return <main className="sync-status-window" data-status={status}>
    <header data-tauri-drag-region="">
      <span className="sync-status"><i/>{title}</span>
      <div data-tauri-drag-region="" />
      <WindowTool label="重新检查" icon={RefreshCw} onClick={() => setStatus('checking')}/>
      <WindowTool label="收至托盘" icon={Minus} onClick={() => windowAction('hide')}/>
      <WindowTool label="关闭采集器" icon={X} onClick={() => windowAction('close')} danger/>
    </header>
    <section>
      <div className="collector-mark">{connected ? <CheckCircle2/> : <Circle/>}</div>
      <div>
        <strong>HexOffField 采集器</strong>
        <p>{detail}</p>
        <small>网页登录后会自动配对，不需要在这里再次输入账号密码。</small>
      </div>
    </section>
    <footer><span data-connected={connected}>{connected ? '正在同步 LOL 对局' : '采集器在后台等待'}</span></footer>
  </main>
}

guardDesktopWindow()
applySiteAppearance()
createRoot(document.getElementById('root')).render(<CollectorStatus/>)
