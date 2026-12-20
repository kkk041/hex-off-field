import { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react'
import { AudioLines, Play, VolumeX } from 'lucide-react'
import { requestMusic } from './music-client.js'
import { timeoutSignal } from './request-timeout.js'
import './result-music.css'

const preferenceKey = 'hexofffield.room-music'
const playedKey = 'hexofffield.last-room-music'
const cues = {
  littleK: { provider: 'netease', id: '4878122', label: '小K子', offset: 0 },
  twin: { provider: 'netease', id: '1992106814', label: '双生花', offset: 0 },
  heartsteel: { provider: 'netease', id: '531925', label: '强行钢', offset: 0 },
  totalMadness: { provider: 'netease', id: '3459352425', label: '彻底疯狂', offset: 20 },
}
const RoomMusic = createContext(null)

function readPreference() {
  try { return localStorage.getItem(preferenceKey) !== 'off' } catch { return true }
}

export function RoomMusicProvider({ room, children }) {
  const [enabled, setEnabled] = useState(readPreference)
  const [status, setStatus] = useState('')
  const [playing, setPlaying] = useState(false)
  const [cueLabel, setCueLabel] = useState('')
  const cueOffset = useRef(0)
  const audio = useRef(null)
  const loading = useRef(null)
  const lastSeen = useRef(new Map())
  const pausePersonal = useRef(null)
  const code = room?.code
  const boundAt = room?.draft?.twinBoundAt
  const serverNow = room?.draft?.serverNow
  const city = room?.draft?.city
  const cityAt = room?.draft?.cityMusicAt

  const registerPlayer = useCallback(pause => {
    pausePersonal.current = pause
    return () => { if (pausePersonal.current === pause) pausePersonal.current = null }
  }, [])

  const stop = useCallback(() => {
    loading.current?.abort()
    loading.current = null
    const media = audio.current
    if (media?.hasAttribute('src')) {
      media.pause()
      media.removeAttribute('src')
      media.load()
    }
    setPlaying(false)
    setStatus('')
    setCueLabel('')
    cueOffset.current = 0
  }, [])

  const start = useCallback(() => {
    const media = audio.current
    const source = media.getAttribute('src')
    if (!source) return
    void media.play().catch(error => {
      if (media.getAttribute('src') !== source || error.name === 'AbortError') return
      setStatus(error.name === 'NotAllowedError' ? 'blocked' : 'unavailable')
    })
  }, [])

  useEffect(() => {
    stop()
    return () => loading.current?.abort()
  }, [code, stop])

  useEffect(() => {
    if (!code || !Number.isFinite(serverNow)) return
    const events = [{ kind: 'twin', at: boundAt }]
    if (city === 'littleK' || city === 'heartsteel' || city === 'totalMadness') events.push({ kind: city, at: cityAt })
    const fresh = events.filter(({ kind, at }) => {
      if (!Number.isFinite(at) || serverNow - at > 30_000) return false
      const key = `${code}:${at}`
      if (lastSeen.current.get(kind) === key) return false
      lastSeen.current.set(kind, key)
      try {
        const storageKey = kind === 'twin' ? playedKey : `${playedKey}.${kind}`
        if (sessionStorage.getItem(storageKey) === key) return false
        sessionStorage.setItem(storageKey, key)
      } catch { /* The current page still remembers the event. */ }
      return true
    }).sort((a, b) => b.at - a.at)
    if (!enabled || !fresh.length) return
    const cue = cues[fresh[0].kind]
    stop()
    setCueLabel(cue.label)
    const controller = new AbortController()
    loading.current = controller
    const signal = timeoutSignal(12_000, controller.signal)
    requestMusic('stream', { provider: cue.provider, id: cue.id }, signal).then(({ src }) => {
      if (controller.signal.aborted) return
      const media = audio.current
      cueOffset.current = cue.offset
      media.volume = .10
      media.src = src
      if (cue.offset > 0) media.currentTime = cue.offset
      start()
    }).catch(() => {
      if (!controller.signal.aborted) setStatus('unavailable')
    })
  }, [boundAt, cityAt, city, code, enabled, serverNow, start, stop])

  function toggle() {
    const next = !enabled
    if (!next) stop()
    setEnabled(next)
    try { localStorage.setItem(preferenceKey, next ? 'on' : 'off') } catch { /* Keep the current setting in memory. */ }
  }

  return <RoomMusic.Provider value={{ enabled, toggle, playing, status, start, registerPlayer, cueLabel }}>
    <audio ref={audio} hidden preload="none" onLoadedMetadata={event => {
      if (cueOffset.current > 0 && event.currentTarget.currentTime < cueOffset.current) {
        event.currentTarget.currentTime = Math.min(cueOffset.current, event.currentTarget.duration)
      }
    }} onPlaying={event => {
      if (!event.currentTarget.hasAttribute('src') || event.currentTarget.paused) return
      pausePersonal.current?.()
      setPlaying(true)
      setStatus('')
    }} onEnded={stop} onError={event => {
      if (!event.currentTarget.hasAttribute('src')) return
      setPlaying(false)
      setStatus('unavailable')
    }} />
    {children}
  </RoomMusic.Provider>
}

export function useRoomMusic() {
  return useContext(RoomMusic)
}

export function RoomMusicSwitch() {
  const music = useRoomMusic()
  if (!music) return null
  const label = music.enabled ? '关闭背景音乐' : '开启背景音乐'
  const Icon = music.enabled ? AudioLines : VolumeX
  return <button type="button" className="rm-bg-toggle" aria-label={label} title={label} data-on={music.enabled} onClick={music.toggle}>
    <Icon aria-hidden="true" /><span>{label}</span>
  </button>
}

export function RoomMusicNotice() {
  const music = useRoomMusic()
  if (music?.status === 'blocked') return <div className="rm-bg-notice" role="status">
    <span>{music.cueLabel}已触发</span><button type="button" onClick={music.start}><Play aria-hidden="true" />播放背景音乐</button>
  </div>
  if (music?.status === 'unavailable') return <p className="rm-bg-notice" role="status">{music.cueLabel}背景音乐暂不可用。</p>
  return null
}
