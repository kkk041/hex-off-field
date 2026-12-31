import { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react'
import { Play, Volume1, Volume2, VolumeX } from 'lucide-react'
import backgroundTrack from './assets/urf.mp3'
import arrivalSound from './assets/onepiece-arrival.mp3'
import { requestMusic } from './music-client.js'
import { timeoutSignal } from './request-timeout.js'

const preferenceKey = 'hexofffield.room-music'
const volumeKey = `${preferenceKey}.volume`
const loginVolumeKey = `${preferenceKey}.login-volume`
const playedKey = 'hexofffield.last-room-music'
const cueDuration = 60_000
const cues = {
  onePiece: { provider: 'netease', id: '456063', offset: 0, arrival: true },
  littleK: { provider: 'netease', id: '4878122', offset: 0 },
  twin: { provider: 'netease', id: '1992106814', offset: 0 },
  heartsteel: { provider: 'netease', id: '531925', offset: 0 },
  totalMadness: { provider: 'netease', id: '3459352425', offset: 20 },
}
const RoomMusic = createContext(null)

function readPreference() {
  try { return localStorage.getItem(preferenceKey) !== 'off' } catch { return true }
}

function readVolume() {
  try {
    const saved = Number(localStorage.getItem(volumeKey))
    if (Number.isInteger(saved) && saved > 0 && saved <= 100) return saved
  } catch { /* Storage may be disabled. */ }
  return 10
}

function readLoginVolume() {
  try {
    const saved = Number(localStorage.getItem(loginVolumeKey))
    if (Number.isInteger(saved) && saved > 0 && saved <= 100) return saved
  } catch { /* Storage may be disabled. */ }
  return 5
}

export function RoomMusicProvider({ room, loginScreen, children }) {
  const [enabled, setEnabled] = useState(readPreference)
  const [volume, setVolume] = useState(readVolume)
  const [loginVolume, setLoginVolume] = useState(readLoginVolume)
  const [blocked, setBlocked] = useState(false)
  const [cueVolume, setCueVolume] = useState(null)
  const cuePlaying = cueVolume != null
  const preferences = useRef({ enabled, volume })
  preferences.current = { enabled, volume }
  const background = useRef(null)
  const audio = useRef(null)
  const arrival = useRef(null)
  const activeCue = useRef(null)
  const lastSeen = useRef(new Map())
  const code = room?.code
  const boundAt = room?.draft?.twinBoundAt
  const serverNow = room?.draft?.serverNow
  const city = room?.draft?.city
  const cityAt = room?.draft?.cityMusicAt

  const clearCue = useCallback(() => {
    const cue = activeCue.current
    if (!cue) return
    activeCue.current = null
    clearTimeout(cue.timer)
    clearTimeout(cue.startTimer)
    arrival.current?.pause()
    cue.controller.abort()
    setCueVolume(null)
    setBlocked(false)
    const media = audio.current
    if (media?.hasAttribute('src')) {
      media.pause()
      media.removeAttribute('src')
      media.load()
    }
  }, [])

  const playBackground = useCallback(() => {
    const media = background.current
    if (!loginScreen || !media || !media.paused || activeCue.current) return
    void media.play().catch(error => {
      if (error.name !== 'AbortError' && media.paused && media.hasAttribute('src')) setBlocked(true)
    })
  }, [loginScreen])

  const failCue = useCallback(() => {
    const cue = activeCue.current
    if (!cue) return
    clearTimeout(cue.startTimer)
    const remaining = cue.introEndsAt - performance.now()
    if (remaining > 0) cue.startTimer = setTimeout(clearCue, remaining)
    else clearCue()
  }, [clearCue])

  const playCue = useCallback(async () => {
    const cue = activeCue.current
    if (!cue) return
    if (performance.now() < cue.introEndsAt) {
      void arrival.current.play().then(() => {
        if (activeCue.current === cue) setBlocked(false)
      }).catch(() => {
        if (activeCue.current === cue) setBlocked(true)
      })
      clearTimeout(cue.startTimer)
      cue.startTimer = setTimeout(() => void playCue(), Math.ceil(cue.introEndsAt - performance.now()))
      return
    }
    arrival.current.pause()
    if (!audio.current.hasAttribute('src')) return clearCue()
    try {
      await audio.current.play()
    } catch (error) {
      if (activeCue.current !== cue) return
      if (error.name === 'NotAllowedError') setBlocked(true)
      else clearCue()
    }
  }, [clearCue])

  useEffect(() => {
    background.current.volume = (loginScreen ? loginVolume : volume) / 100
    audio.current.volume = arrival.current.volume = (cueVolume ?? volume) / 100
  }, [volume, loginVolume, loginScreen, cueVolume])

  useEffect(() => {
    if (loginScreen && enabled) playBackground()
    else {
      background.current.pause()
      setBlocked(false)
    }
  }, [loginScreen, enabled, playBackground])

  useEffect(() => () => clearCue(), [code, clearCue])

  useEffect(() => {
    if (!blocked) return
    function retry(event) {
      if (event.target.closest?.('.music-controls')) return
      if (activeCue.current) void playCue()
      else if (enabled) playBackground()
    }
    window.addEventListener('click', retry, true)
    window.addEventListener('keydown', retry, true)
    return () => {
      window.removeEventListener('click', retry, true)
      window.removeEventListener('keydown', retry, true)
    }
  }, [blocked, enabled, playBackground, playCue])

  useEffect(() => {
    if (!code || !Number.isFinite(serverNow)) return
    const events = [{ kind: 'twin', at: boundAt }]
    if (['littleK', 'heartsteel', 'totalMadness', 'onePiece'].includes(city)) events.push({ kind: city, at: cityAt })
    const fresh = events.filter(({ kind, at }) => {
      if (!Number.isFinite(at) || serverNow - at > 30_000) return false
      const key = `${code}:${at}`
      if (lastSeen.current.get(kind) === key) return false
      lastSeen.current.set(kind, key)
      const storageKey = kind === 'twin' ? playedKey : `${playedKey}.${kind}`
      try {
        if (sessionStorage.getItem(storageKey) === key) return false
        sessionStorage.setItem(storageKey, key)
      } catch { /* The current page still remembers the event. */ }
      return true
    }).sort((a, b) => b.at - a.at)
    if (!fresh.length) return
    clearCue()
    const { provider, id, offset, arrival: hasArrival } = cues[fresh[0].kind]
    // 临时插播不改写用户的登录曲开关和音量。
    const level = preferences.current.enabled ? (loginScreen ? loginVolume : preferences.current.volume) : 10
    audio.current.volume = arrival.current.volume = level / 100
    const arrivalRemaining = hasArrival ? Math.max(0, 12_000 - (serverNow - fresh[0].at)) : 0
    const cue = { controller: new AbortController(), offset, started: false, introEndsAt: performance.now() + arrivalRemaining }
    activeCue.current = cue
    cue.timer = setTimeout(clearCue, Math.max(0, cueDuration - (serverNow - fresh[0].at)))
    setCueVolume(level)
    if (arrivalRemaining > 0) {
      arrival.current.currentTime = Math.max(0, (12_000 - arrivalRemaining) / 1000)
      void arrival.current.play().catch(() => { if (activeCue.current === cue) setBlocked(true) })
    }
    const signal = timeoutSignal(12_000, cue.controller.signal)
    const requestedAt = performance.now()
    requestMusic('stream', { provider, id }, signal).then(({ src }) => {
      if (activeCue.current !== cue) return
      if (signal.aborted || !src) return failCue()
      const media = audio.current
      media.src = src
      if (offset > 0) media.currentTime = offset
      if (arrivalRemaining > 0) cue.startTimer = setTimeout(() => void playCue(), Math.max(0, arrivalRemaining - (performance.now() - requestedAt)))
      else void playCue()
    }).catch(() => {
      if (activeCue.current === cue) failCue()
    })
  }, [boundAt, cityAt, city, code, serverNow, clearCue, failCue, playCue, loginScreen, loginVolume])

  function changeEnabled(next) {
    if (activeCue.current) {
      if (next) void playCue()
      else clearCue()
      return
    }
    if (!next) {
      clearCue()
      background.current.pause()
      setBlocked(false)
    }
    setEnabled(next)
    if (next) playBackground()
    try { localStorage.setItem(preferenceKey, next ? 'on' : 'off') } catch { /* Keep the current setting in memory. */ }
  }

  function changeVolume(value) {
    if (!value) return changeEnabled(false)
    if (activeCue.current) {
      setCueVolume(value)
      if (blocked) void playCue()
      return
    }
    if (loginScreen) {
      setLoginVolume(value)
      try { localStorage.setItem(loginVolumeKey, String(value)) } catch { /* Keep current setting in memory. */ }
    } else setVolume(value)
    if (!enabled || blocked) changeEnabled(true)
    if (!loginScreen) try { localStorage.setItem(volumeKey, String(value)) } catch { /* Keep the current setting in memory. */ }
  }

  return <RoomMusic.Provider value={{ enabled: enabled || cuePlaying, blocked, changeEnabled, volume: cueVolume ?? (loginScreen ? loginVolume : volume), changeVolume, loginScreen, cuePlaying }}>
    <audio ref={arrival} src={arrivalSound} hidden preload="none" />
    <audio ref={background} src={loginScreen ? backgroundTrack : undefined} hidden loop preload="none" onPlaying={() => setBlocked(false)} />
    <audio ref={audio} hidden preload="none" onLoadedMetadata={event => {
      const offset = activeCue.current?.offset
      if (offset > 0 && event.currentTarget.currentTime < offset) {
        event.currentTarget.currentTime = Math.min(offset, event.currentTarget.duration)
      }
    }} onPlaying={event => {
      const cue = activeCue.current
      if (!cue || cue.started || event.currentTarget.paused) return
      cue.started = true
      setBlocked(false)
    }} onTimeUpdate={event => {
      const cue = activeCue.current
      if (cue?.started && event.currentTarget.currentTime - cue.offset >= cueDuration / 1000) clearCue()
    }} onEnded={event => {
      if (event.currentTarget.ended) clearCue()
    }} onError={event => {
      if (event.currentTarget.error && event.currentTarget.hasAttribute('src')) failCue()
    }} />
    {children}
  </RoomMusic.Provider>
}

export function MusicControls({ compact = false }) {
  const { enabled, blocked, changeEnabled, volume, changeVolume, loginScreen, cuePlaying } = useContext(RoomMusic)
  if (!loginScreen && !cuePlaying) return null
  const playing = enabled && !blocked
  const level = enabled ? volume : 0
  const label = cuePlaying ? playing ? '停止本次插播' : '播放本次插播' : playing ? '关闭背景音乐' : '播放背景音乐'
  const Speaker = level > 50 ? Volume2 : Volume1
  const Icon = playing ? Speaker : blocked && !compact ? Play : VolumeX
  return <div className={`music-controls${compact ? ' music-compact' : ''}${loginScreen ? ' music-login' : ''}`} role="group" aria-label="背景音乐">
    <button type="button" className="music-toggle" title={label} aria-label={label} aria-pressed={playing}
      onClick={() => changeEnabled(!playing)}>
      <Icon aria-hidden="true" />
    </button>
    {!compact && <div className="music-volume">
      <input type="range" aria-label="背景音乐音量" min="0" max="100" value={level}
        aria-valuetext={`${level}%`} title={`音量 ${level}%`} style={{ '--volume': `${level}%` }}
        onChange={event => changeVolume(event.currentTarget.valueAsNumber)} />
      <span aria-hidden="true">{level}</span>
    </div>}
  </div>
}
