import { Download, MonitorDown } from 'lucide-react'
export default function CollectorDownload() {
  return <section className="profile-tool" aria-labelledby="collector-title">
    <div className="profile-tool-row">
      <span className="profile-tool-icon"><MonitorDown /></span>
      <div className="profile-tool-label">
        <h2 id="collector-title">网页采集器</h2>
        <p>免安装 · 同步对局和选牌提醒</p>
      </div>
      <a className="button profile-tool-download" href="/downloads/HexOffField-Collector.exe" download><Download />下载独立采集器</a>
    </div>
  </section>
}
