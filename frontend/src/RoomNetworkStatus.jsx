import { useEffect, useState } from 'react'
import { Wifi, WifiOff } from 'lucide-react'

export default function RoomNetworkStatus({ responseMs, syncError }) {
  const [online, setOnline] = useState(() => navigator.onLine)
  useEffect(() => {
    const update = () => setOnline(navigator.onLine)
    window.addEventListener('online', update)
    window.addEventListener('offline', update)
    return () => {
      window.removeEventListener('online', update)
      window.removeEventListener('offline', update)
    }
  }, [])

  let tone = 'idle'
  let label = '检测中'
  let time = null
  if (!online || syncError) {
    tone = 'down'
    label = online ? '连接失败' : '已离线'
  } else if (responseMs != null) {
    time = `${Math.max(1, Math.round(responseMs))} ms`
    if (responseMs >= 1000) {
      tone = 'down'
      label = '较慢'
    } else if (responseMs >= 400) {
      tone = 'slow'
      label = '偏慢'
    } else {
      tone = 'good'
      label = '良好'
    }
  }
  const Icon = !online || syncError ? WifiOff : Wifi
  return <div className="room-network" data-tone={tone} title="当前浏览器请求 HexOffField 的近期响应时间">
    <Icon aria-hidden="true" />
    <span>网站连接</span>
    <strong>{label}</strong>
    {time && <span className="room-network-time">{time}</span>}
  </div>
}
