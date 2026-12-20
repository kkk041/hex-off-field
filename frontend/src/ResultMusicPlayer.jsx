import { useEffect, useId, useRef, useState } from 'react'
import { Headphones, ListMusic, ListOrdered, Music2, Pause, Play, Plus, Repeat, Repeat1, Search, Shuffle, SkipBack, SkipForward, Volume2, VolumeX, X } from 'lucide-react'
import { desktop } from './api.js'
import { requestMusic } from './music-client.js'
import { RoomMusicSwitch, useRoomMusic } from './RoomMusic.jsx'

const sources = { netease: '网易云音乐', tencent: 'QQ 音乐', kugou: '酷狗音乐' }
const playModes = [
  { id: 'sequential', label: '列表播放', icon: ListOrdered },
  { id: 'loop', label: '列表循环', icon: Repeat },
  { id: 'single', label: '单曲循环', icon: Repeat1 },
  { id: 'shuffle', label: '随机播放', icon: Shuffle },
]
const time = value => `${Math.floor(value / 60)}:${String(Math.floor(value % 60)).padStart(2, '0')}`

export default function ResultMusicPlayer() {
  const audio = useRef(null)
  const urls = useRef([])
  const picker = useRef(null)
  const root = useRef(null)
  const listButton = useRef(null)
  const searchRequest = useRef(null)
  const playbackRequest = useRef(null)
  const loadedTrack = useRef(null)
  const listId = useId()
  const roomMusic = useRoomMusic()
  const registerPlayer = roomMusic?.registerPlayer
  const backgroundPlaying = roomMusic?.playing ?? false
  const [tracks, setTracks] = useState([])
  const [modeIndex, setModeIndex] = useState(0)
  const mode = playModes[modeIndex]
  const ModeIcon = mode.icon
  const [tab, setTab] = useState('search')
  const [index, setIndex] = useState(0)
  const [open, setOpen] = useState(false)
  const [playing, setPlaying] = useState(false)
  const [position, setPosition] = useState(0)
  const [duration, setDuration] = useState(0)
  const [volume, setVolume] = useState(.20)
  const [soundHintDismissed, setSoundHintDismissed] = useState(false)
  const [error, setError] = useState('')
  const [importError, setImportError] = useState('')
  const [query, setQuery] = useState('')
  const [provider, setProvider] = useState('netease')
  const [loadingTrack, setLoadingTrack] = useState(false)
  const [results, setResults] = useState(null)
  const [searching, setSearching] = useState(false)
  const [searchError, setSearchError] = useState('')
  const track = tracks[index]
  useEffect(() => {
    return () => {
      searchRequest.current?.abort()
      playbackRequest.current?.abort()
      urls.current.forEach(url => URL.revokeObjectURL(url))
    }
  }, [])
  useEffect(() => { audio.current.volume = volume }, [volume])
  useEffect(() => registerPlayer?.(() => {
    playbackRequest.current?.abort()
    audio.current?.pause()
    setLoadingTrack(false)
  }), [registerPlayer])

  useEffect(() => {
    if (!open) return
    const outside = event => { if (!root.current?.contains(event.target)) setOpen(false) }
    const escape = event => { if (event.key === 'Escape') { setOpen(false); listButton.current?.focus() } }
    document.addEventListener('pointerdown', outside)
    document.addEventListener('keydown', escape)
    return () => { document.removeEventListener('pointerdown', outside); document.removeEventListener('keydown', escape) }
  }, [open])
  function ensureWebSound(media) {
    if (desktop) return
    if (media.muted) media.muted = false
    if (media.volume === 0) media.volume = volume || .20
  }
  function startAudio() {
    const media = audio.current
    ensureWebSound(media)
    media.play().catch(reason => {
      if (reason.name === 'AbortError') return
      setError(reason.name === 'NotAllowedError' ? '请点一次播放按钮继续收听。' : '这首歌暂时无法播放，可以试试其他版本。')
    })
  }
  async function loadTrack(song, restart = false) {
    if (!song || backgroundPlaying) return
    const media = audio.current
    playbackRequest.current?.abort()
    setError('')
    if (song === loadedTrack.current && !media.error) {
      if (restart) media.currentTime = 0
      startAudio()
      return
    }
    loadedTrack.current = null
    media.pause()
    media.removeAttribute('src')
    media.load()
    setPosition(0)
    setDuration(0)

    if (song.src) {
      setLoadingTrack(false)
      media.src = song.src
      loadedTrack.current = song
      startAudio()
      return
    }
    const controller = new AbortController()
    playbackRequest.current = controller
    setLoadingTrack(true)
    try {
      const { src } = await requestMusic('stream', { provider: song.provider, id: song.id }, controller.signal)
      if (controller.signal.aborted) return
      media.src = src
      loadedTrack.current = song
      startAudio()
    } catch (reason) {
      if (!controller.signal.aborted) setError(reason.message)
    } finally {
      if (!controller.signal.aborted) setLoadingTrack(false)
    }
  }
  function select(next, queue = tracks) {
    setIndex(next)
    void loadTrack(queue[next], true)
  }
  function step(delta, ended = false) {
    if (!tracks.length || backgroundPlaying) return
    if (ended && mode.id === 'single') {
      void loadTrack(track, true)
      return
    }
    if (mode.id === 'shuffle' && tracks.length > 1) {
      const offset = 1 + Math.floor(Math.random() * (tracks.length - 1))
      select((index + offset) % tracks.length)
      return
    }
    const next = index + delta
    if (ended && mode.id === 'sequential' && next >= tracks.length) {
      setPlaying(false)
      return
    }
    select((next + tracks.length) % tracks.length)
  }
  function changeProvider(event) {
    searchRequest.current?.abort()
    setProvider(event.target.value)
    setResults(null)
    setSearchError('')
    setSearching(false)
  }
  async function searchMusic(event) {
    event.preventDefault()
    const keyword = query.trim()
    if (!keyword) return
    searchRequest.current?.abort()
    const controller = new AbortController()
    searchRequest.current = controller
    setSearching(true)
    setResults(null)
    setSearchError('')
    try {
      const { songs } = await requestMusic('search', { provider, q: keyword }, controller.signal)
      if (!controller.signal.aborted) setResults(songs)
    } catch (reason) {
      if (!controller.signal.aborted) setSearchError(reason.message)
    } finally {
      if (!controller.signal.aborted) setSearching(false)
    }
  }
  function chooseOnlineTrack(song) {
    setTab('queue')
    const existing = tracks.findIndex(item => item.provider === song.provider && item.id === song.id)
    if (existing >= 0) {
      select(existing)
      return
    }
    const updated = [...tracks, { ...song, cover: 'online' }]
    setTracks(updated)
    select(updated.length - 1, updated)
  }
  function addFiles(event) {
    const files = Array.from(event.target.files || [])
    const supported = files.filter(file => !/\.ncm$/i.test(file.name))
    setImportError(supported.length === files.length ? '' : '网易云 .ncm 文件请在网易云音乐里播放。这里可添加 MP3、WAV 等普通音频文件。')
    const additions = supported.map(file => {
      const src = URL.createObjectURL(file)
      urls.current.push(src)
      return { title: file.name.replace(/\.[^.]+$/, ''), artist: '本地音乐', src, cover: 'local' }
    })
    if (additions.length) {
      setTracks(current => [...current, ...additions])
      setTab('queue')
    }
    event.target.value = ''
  }
  return <section className="result-music" ref={root} aria-label="复盘音乐播放器">
    <audio ref={audio} preload="none" onLoadedMetadata={e => setDuration(Number.isFinite(e.currentTarget.duration) ? e.currentTarget.duration : 0)} onTimeUpdate={e => setPosition(e.currentTarget.currentTime)} onVolumeChange={e => ensureWebSound(e.currentTarget)} onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onEnded={() => step(1, true)} onError={() => { if (loadedTrack.current) setError('无法读取这首歌，可以切到下一首。') }} />
    <span aria-hidden="true" className={`rm-cover rm-${track?.cover ?? 'local'}`}><Headphones size={14} /></span>
    <div className="rm-track"><strong title={track?.title}>{track?.title || '复盘音乐'}</strong><small>{backgroundPlaying ? `${roomMusic.cueLabel}背景音乐播放中` : track?.artist || sources[track?.provider] || '搜索歌曲或添加本地音乐'}</small></div>
    <div className="rm-transport">
      <button type="button" className="rm-mode" title={mode.label} aria-label={`播放模式：${mode.label}`} onClick={() => setModeIndex(current => (current + 1) % playModes.length)}><ModeIcon aria-hidden="true" /></button>
      <button type="button" aria-label="上一首" disabled={!track || backgroundPlaying} onClick={() => step(-1)}><SkipBack /></button>
      <button type="button" className="rm-play" aria-label={playing ? '暂停音乐' : '播放音乐'} disabled={!track || loadingTrack || backgroundPlaying} onClick={() => playing ? audio.current.pause() : void loadTrack(track)}>{playing ? <Pause /> : <Play />}</button>
      <button type="button" aria-label="下一首" disabled={!track || backgroundPlaying} onClick={() => step(1)}><SkipForward /></button>
    </div>
    <button type="button" className="rm-list-toggle" ref={listButton} aria-label="播放列表和音量" aria-controls={listId} aria-expanded={open} onClick={() => setOpen(!open)}><ListMusic /></button>
    <RoomMusicSwitch />
    <label className="rm-seek"><span>{time(position)}</span><input type="range" min="0" max={duration || 1} step="0.1" value={Math.min(position,duration)} disabled={!duration} style={{ '--rm-progress': `${duration ? Math.min(100, position / duration * 100) : 0}%` }} aria-label="播放进度" aria-valuetext={`${time(position)} / ${time(duration)}`} onChange={e => { audio.current.currentTime = Number(e.target.value); setPosition(Number(e.target.value)) }} /><span>{time(duration)}</span></label>
    {!desktop && playing && !soundHintDismissed && <div className="rm-sound-hint"><span role="status">听不到？右键浏览器标签页，选择“取消静音”。</span><button type="button" aria-label="关闭声音提示" onClick={() => setSoundHintDismissed(true)}><X /></button></div>}
    {loadingTrack && <small className="rm-loading" role="status">正在加载歌曲…</small>}
    {error && <small className="rm-error" role="status">{error}</small>}
    {open && <div className="rm-queue" id={listId}>
      <header className="rm-queue-heading">
        <span className="rm-queue-mark"><Headphones aria-hidden="true" /></span>
        <strong>复盘音乐</strong>
        <button type="button" aria-label="关闭播放列表" onClick={() => { setOpen(false); listButton.current.focus() }}><X /></button>
      </header>
      <div className="rm-queue-tabs" role="group" aria-label="播放列表视图">
        <button type="button" aria-pressed={tab === 'queue'} onClick={() => setTab('queue')}><ListMusic />播放队列{tracks.length > 0 && <small>{tracks.length}</small>}</button>
        <button type="button" aria-pressed={tab === 'search'} onClick={() => setTab('search')}><Search />搜索音乐</button>
      </div>
      {tab === 'queue' ? <div className="rm-queue-body">
        {tracks.length ? <ol aria-label="播放队列">{tracks.map((song, i) => <li key={song.src || song.provider + ':' + song.id}>
          <button className="rm-song" type="button" aria-current={index === i ? 'true' : undefined} disabled={backgroundPlaying} onClick={() => select(i)}>
            <span className="rm-song-icon">{index === i && playing ? <Pause /> : <Music2 />}</span>
            <span className="rm-song-copy"><strong title={song.title}>{song.title}</strong><small>{song.artist || sources[song.provider]}</small></span>
            {i === index && playing && <small className="rm-now-playing">播放中</small>}
          </button>
        </li>)}</ol> : <p className="rm-empty">队列是空的。搜一首歌，或添加本地音乐。</p>}
      </div> : <div className="rm-queue-body">
        <form className="rm-online-search" onSubmit={searchMusic}>
          <select aria-label="音乐来源" value={provider} onChange={changeProvider}>
            {Object.entries(sources).map(([id, label]) => <option key={id} value={id}>{label}</option>)}
          </select>
          <div className="rm-search-field">
            <input type="search" aria-label="搜索歌曲、歌手" placeholder="歌曲或歌手" maxLength={100} value={query} onChange={event => setQuery(event.target.value)} />
            <button type="submit" disabled={searching || !query.trim()} aria-label="搜歌"><Search /></button>
          </div>
        </form>
        {searching && <p className="rm-empty" role="status">正在搜索音乐…</p>}
        {searchError && <p className="rm-empty" role="status">{searchError}</p>}
        {results?.length === 0 && <p className="rm-empty" role="status">这个来源没有找到歌曲。</p>}
        {!!results?.length && <ul className="rm-search-results" aria-label="音乐搜索结果">
          {results.map(song => <li key={song.provider + ':' + song.id}>
            <button type="button" className="rm-song" onClick={() => chooseOnlineTrack(song)}>
              <span className="rm-song-icon"><Music2 /></span><span className="rm-song-copy"><strong>{song.title}</strong><small>{song.artist}</small></span><Play />
            </button>
          </li>)}
        </ul>}
      </div>}
      <footer>
        <button type="button" onClick={() => picker.current.click()}><Plus />添加本地音乐</button>
        <input ref={picker} type="file" accept="audio/*,.flac,.m4a,.ogg" multiple hidden onChange={addFiles} />
        <label>{volume ? <Volume2 /> : <VolumeX />}<input type="range" min={desktop ? 0 : .01} max="1" step="0.01" value={volume} style={{ '--rm-progress': (volume * 100) + '%' }} aria-label="播放器音量" aria-valuetext={`${Math.round(volume * 100)}%`} onChange={e => setVolume(Number(e.target.value))} /><output className="rm-volume-value">{Math.round(volume * 100)}%</output></label>
      </footer>
      {importError && <small className="rm-import-error" role="status">{importError}</small>}
    </div>}
  </section>
}
