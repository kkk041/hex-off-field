import { Download, MonitorDown } from 'lucide-react'
export default function CollectorDownload() {
  return <section className="profile-tool" aria-labelledby="collector-title">
    <div className="profile-tool-row">
      <span className="profile-tool-icon"><MonitorDown /></span>
      <div className="profile-tool-label">
        <h2 id="collector-title">网页采集器</h2>
        <p>登录同一账号后自动同步，可收至托盘。桌面版已内置。</p>
      </div>
      <a className="button profile-tool-download" href="/downloads/HexOffField-Collector.exe" download><Download />下载浮窗版</a>
    </div>
  </section>
}
