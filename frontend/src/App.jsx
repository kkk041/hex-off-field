import { useCallback, useEffect, useRef, useState } from 'react'
import {
  ArrowRight, Check, CircleAlert, Copy, Eye, EyeOff, LogIn, LogOut, Plus, Settings, Swords, UsersRound,
} from 'lucide-react'
import { request } from './api.js'
import { useCollectorConnection } from './useCollectorConnection.js'
import History from './History.jsx'
import HexDraft from './HexDraft.jsx'

function Mark() {
  return <span className="mark" aria-hidden="true"><i /><i /><i /><i /><i /></span>
}

function Avatar({ person, large = false }) {
  return (
    <span className={`avatar tone-${person.id % 5}${large ? ' large' : ''}`} aria-hidden="true">
      {Array.from(person.nickname)[0]?.toUpperCase()}
    </span>
  )
}

function Header({ user, pending, logout, openSettings, historyActive }) {
  return (
    <header className="topbar">
      <div className="frame topbar-inner">
        <a className="brand" href="#" aria-label="同桌首页"><Mark /><span>同桌</span></a>
        {user && <nav className="site-nav" aria-label="主导航">
          <a href="#" aria-current={!historyActive ? 'page' : undefined}><UsersRound aria-hidden="true" />房间</a>
          <a href="#history" aria-current={historyActive ? 'page' : undefined}><Swords aria-hidden="true" />真实战绩</a>
        </nav>}
        {user && (
          <div className="account">
            <Avatar person={user} /><span className="account-name">{user.nickname}</span>
            {openSettings && <button className="button quiet icon-button" onClick={openSettings} disabled={!!pending} aria-label="个人设置" title="个人设置">
              <Settings aria-hidden="true" />
            </button>}
            {logout && <button className="button quiet icon-button" onClick={logout} disabled={!!pending} aria-label="退出登录" title="退出登录">
              <LogOut aria-hidden="true" />
            </button>}
          </div>
        )}
      </div>
    </header>
  )
}

function SettingsDialog({ user, pending, error, save, close, clearError }) {
  const dialog = useRef(null)

  useEffect(() => {
    const element = dialog.current
    element.showModal()
    return () => element.close()
  }, [])

  function submit(event) {
    event.preventDefault()
    const riotId = new FormData(event.currentTarget).get('riotId')
    save(riotId)
  }

  return (
    <dialog ref={dialog} className="identity-dialog" aria-labelledby="identity-title" aria-describedby="identity-help"
      onCancel={(event) => { event.preventDefault(); if (!pending) close() }}>
      <div className="identity-content">
        <h2 id="identity-title">游戏身份设置</h2>
        <p id="identity-help">填写国服 Riot ID，入房后由房主采集器校验。</p>
        {error && <p id="identity-error" className="error" role="alert">{error.message}</p>}
        <form className="identity-form" onSubmit={submit}>
          <label htmlFor="riot-id">Riot ID</label>
          <input id="riot-id" name="riotId" required maxLength={164} defaultValue={user.pendingRiotId ?? user.riotId ?? ''}
            placeholder="昵称#TAG" autoComplete="off" autoCapitalize="none" spellCheck={false} disabled={!!pending}
            aria-describedby={error ? 'identity-error' : 'identity-format'} onChange={clearError} />
          <p id="identity-format" className="identity-format">包含昵称、井号和标签，例如 峡谷队友#12345</p>
          {user.pendingRiotId && <p className="identity-format" role="status">{identityStatus(user)}</p>}
          <div className="identity-actions">
            <button type="button" className="button quiet" disabled={!!pending} onClick={close}>关闭</button>
            <button type="submit" className="button primary" disabled={!!pending}>
              {pending === 'bind' ? '正在提交…' : user.bindingError ? '重试校验' : '提交 Riot ID'}<ArrowRight aria-hidden="true" />
            </button>
          </div>
        </form>
      </div>
    </dialog>
  )
}

function identityStatus(user) {
  if (user.bindingError === 'notFound') return '客户端未找到这个 Riot ID，请检查后重试。'
  if (user.bindingError === 'duplicate') return '这个游戏账号已被绑定，请检查 Riot ID。'
  return '已提交，等待房主采集器校验。'
}

const collectorMessages = {
  unpaired: '请在玩 LOL 的电脑上启动采集器，网页会自动连接。',
  offline: '房主采集器离线。请在玩 LOL 的电脑上启动采集器。',
  waitingForLol: '采集器已运行。请在那台电脑打开并登录国服 LOL，连接后会自动继续。',
  accountMismatch: '当前 LOL 账号与房主已绑定的账号不同，请在客户端切换到已配对的账号。',
  identityConflict: '当前 LOL 账号和填写的 Riot ID 不一致，或该账号已被占用。请核对游戏身份。',
  linked: '本机采集器正在运行，等待房间确认连接。',
}

function CollectorNotice({ status }) {
  const message = collectorMessages[status]
  if (!message) return null

  return <div className="collector-notice">
    <CircleAlert aria-hidden="true" />
    <p role="status">{message}</p>
  </div>
}

function TableArt() {
  return (
    <div className="table-art" aria-hidden="true">
      <div className="table-outline" />
      <div className="table-center"><Mark /></div>
      <i className="chair chair-a" /><i className="chair chair-b" /><i className="chair chair-c" />
      <i className="chair chair-d" /><i className="chair chair-e" />
    </div>
  )
}

function Auth({ pending, error, submit, clearError }) {
  const [register, setRegister] = useState(false)
  const [showPassword, setShowPassword] = useState(false)

  function switchMode(next) {
    if (register === next) return
    clearError()
    setShowPassword(false)
    setRegister(next)
  }

  function onSubmit(event) {
    event.preventDefault()
    submit(register ? 'register' : 'login', Object.fromEntries(new FormData(event.currentTarget)))
  }

  return (
    <main id="main" className="frame auth-layout">
      <section className="auth-art">
        <div className="auth-intro">
          <h2>开黑房间</h2>
          <p>输入房间码和好友组队，赛后一起看战绩。每间房最多 5 人。</p>
        </div>
        <TableArt />
      </section>
      <section className="auth-form-area" aria-labelledby="auth-title">
        <h1 id="auth-title">{register ? '创建账号' : '登录同桌'}</h1>
        <div className="mode-switch" role="group" aria-label="账号操作">
          <button type="button" aria-pressed={!register} onClick={() => switchMode(false)} disabled={!!pending}>登录</button>
          <button type="button" aria-pressed={register} onClick={() => switchMode(true)} disabled={!!pending}>注册</button>
        </div>
        <form key={String(register)} className="auth-form" onSubmit={onSubmit} onChange={clearError}>
          <label htmlFor="username">账号</label>
          <input id="username" name="username" autoComplete="username" autoCapitalize="none" spellCheck={false}
            placeholder={register ? '3–24 位字母、数字或下划线' : '输入账号'} required maxLength={24}
            pattern={register ? '[A-Za-z0-9_]{3,24}' : undefined} />
          {register && <>
            <label htmlFor="nickname">昵称</label>
            <input id="nickname" name="nickname" autoComplete="nickname" placeholder="房间里的朋友会看到这个名字" required maxLength={40} />
          </>}
          <label htmlFor="password">密码</label>
          <div className="password-field">
            <input id="password" name="password" type={showPassword ? 'text' : 'password'} required maxLength={128}
              minLength={register ? 8 : undefined} autoComplete={register ? 'new-password' : 'current-password'}
              placeholder={register ? '至少 8 个字符' : '输入密码'} />
            <button className="button quiet icon-button" type="button" aria-label={showPassword ? '隐藏密码' : '显示密码'}
              onClick={() => setShowPassword(!showPassword)}>
              {showPassword ? <EyeOff aria-hidden="true" /> : <Eye aria-hidden="true" />}
            </button>
          </div>
          {error && <p className="error" role="alert">{error}</p>}
          <button type="submit" className="button primary submit" disabled={!!pending}>
            {pending ? (register ? '正在注册…' : '正在登录…') : (register ? '注册并登录' : '登录')}
            <ArrowRight aria-hidden="true" />
          </button>
        </form>
      </section>
    </main>
  )
}

function Lobby({ code, setCode, pending, error, act, clearError, heading }) {
  function join(event) {
    event.preventDefault()
    act('join', '/rooms/join', { code })
  }

  return (
    <main id="main" className="frame workspace">
      <header className="page-heading">
        <h1 tabIndex={-1} ref={heading}>房间大厅</h1>
        <p>每个房间最多可加入 5 人。</p>
      </header>
      <div className="room-actions">
        <section className="action-panel" aria-labelledby="create-title">
          <div className="action-heading">
            <span className="action-icon"><Plus aria-hidden="true" /></span>
            <div><h2 id="create-title">发起组队</h2><p>建房后，把房间码发给朋友。</p></div>
          </div>
          <button className="button primary" disabled={!!pending} onClick={() => act('create', '/rooms')}>
            {pending === 'create' ? '正在创建…' : '创建房间'}<ArrowRight aria-hidden="true" />
          </button>
        </section>
        <section className="action-panel" aria-labelledby="join-title">
          <div className="action-heading">
            <span className="action-icon"><LogIn aria-hidden="true" /></span>
            <div><h2 id="join-title">加入好友房间</h2><label htmlFor="join-code">输入好友发来的 6 位房间码。</label></div>
          </div>
          <form onSubmit={join}>
            <div className="join-fields">
              <input id="join-code" name="code" className="code-input" maxLength={6} autoCapitalize="characters"
                autoComplete="off" spellCheck={false} placeholder="房间码" value={code} required
                aria-invalid={error?.action === 'join' || undefined} aria-describedby={error?.action === 'join' ? 'join-error' : undefined}
                onChange={(event) => { setCode(event.target.value.toUpperCase().replace(/\s/g, '')); clearError() }} />
              <button className="button secondary" disabled={!!pending}>{pending === 'join' ? '加入中…' : '加入'}</button>
            </div>
            {error?.action === 'join' && <p id="join-error" className="error" role="alert">{error.message}</p>}
          </form>
        </section>
      </div>
      {error && error.action !== 'join' && <p className="error outside-error" role="alert">{error.message}</p>}
    </main>
  )
}

const joinedTime = new Intl.DateTimeFormat('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false })

function Room({ room, user, pending, error, syncError, act, heading, collectorStatus, openSettings }) {
  const [copyStatus, setCopyStatus] = useState('')
  const codeRef = useRef(null)

  async function copy() {
    try {
      await navigator.clipboard.writeText(room.code)
      setCopyStatus('已复制')
    } catch {
      codeRef.current.select()
      setCopyStatus('已选中，请手动复制')
    }
  }

  return (
    <main id="main" className="frame workspace">
      <header className="page-heading page-heading-with-action">
        <h1 tabIndex={-1} ref={heading}>我的房间</h1>
        <button className="button quiet leave-button" onClick={() => act('leave', '/rooms/leave')} disabled={!!pending}>
          <LogOut aria-hidden="true" />{pending === 'leave' ? '正在离开…' : '离开房间'}
        </button>
      </header>
      <section className="invite-panel" aria-labelledby="invite-title">
        <div><h2 id="invite-title">邀请好友</h2><p>分享房间码，好友登录后即可加入。</p></div>
        <div className="invite-code">
          <label htmlFor="room-code">房间码</label>
          <div className="invite-controls">
            <input id="room-code" className="room-code" ref={codeRef} value={room.code} readOnly size={6} />
            <button className="button primary copy-button" type="button" onClick={copy}>
              {copyStatus === '已复制' ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
              {copyStatus === '已复制' ? '已复制' : '复制房间码'}
            </button>
          </div>
          <span className={!copyStatus || copyStatus === '已复制' ? 'visually-hidden' : 'copy-status'} role="status">
            {copyStatus === '已复制' ? '房间码已复制' : copyStatus}
          </span>
        </div>
      </section>
      {user.id === room.ownerId && !syncError && <CollectorNotice status={collectorStatus} />}
      {error && !error.action.startsWith('draft-') && <p className="error outside-error" role="alert">{error.message}</p>}
      {user.id !== room.ownerId && !user.riotId && <div className="collector-notice">
        <p role="status">{user.pendingRiotId ? identityStatus(user) : '填写 Riot ID 后，赛后战绩才能匹配到你。'}</p>
        <button type="button" className="button secondary" onClick={openSettings}>{user.pendingRiotId ? '修改 Riot ID' : '填写 Riot ID'}</button>
      </div>}
      <HexDraft room={room} isOwner={user.id === room.ownerId} pending={pending}
        error={error?.action.startsWith('draft-') ? error : null} act={act} />
      <section className="member-section" aria-labelledby="members-title">
        <div className="member-header">
          <h2 id="members-title">房间成员</h2>
          <span className="member-count" role="status"><UsersRound aria-hidden="true" />{room.members.length} / {room.capacity} 人</span>
        </div>
        {syncError && <p className="error" role="status">连接中断，正在尝试重新同步成员。</p>}
        <ul className="member-list">
          {room.members.map((member) => (
            <li className={`seat${user.id === member.id ? ' own-seat' : ''}`} key={member.id}>
              <Avatar person={member} large />
              <strong className="member-name">{member.nickname}</strong>
              <div className="member-roles">
                {room.ownerId === member.id && <span className="owner">房主</span>}
                {user.id === member.id && <span>我</span>}
                {member.identityVerified === false && <span>待校验</span>}
              </div>
              <time dateTime={new Date(member.joinedAt).toISOString()}>
                <span>{joinedTime.format(member.joinedAt)}</span> <span>加入</span>
              </time>
            </li>
          ))}
          {Array.from({ length: room.capacity - room.members.length }, (_, index) => (
            <li className="seat empty-seat" key={`empty-${index}`}>
              <span className="avatar large empty-avatar"><Plus aria-hidden="true" /></span><span>空位</span>
            </li>
          ))}
        </ul>
      </section>
    </main>
  )
}

function LiveApp({ showHistory, historySelection }) {
  const [state, setState] = useState(null)
  const [pending, setPending] = useState('')
  const [error, setError] = useState(null)
  const [syncError, setSyncError] = useState(false)
  const [code, setCode] = useState('')
  const [settings, setSettings] = useState(false)
  const inFlight = useRef(null)
  const mutating = useRef(false)
  const heading = useRef(null)
  const user = state?.user
  const room = state?.room
  const isOwner = !!room && room.ownerId === user?.id
  const readsHistory = !!user && showHistory && !isOwner && !!(user.riotId || user.pendingRiotId)
  const collectorStatus = useCollectorConnection(isOwner ? room.code : readsHistory ? 'history' : null, state?.collectorStatus, readsHistory)
  const screen = state && (user && showHistory ? 'history' : room ? 'room' : user ? 'lobby' : 'auth')
  const clearError = () => setError(null)
  const logout = () => act('logout', '/auth/logout')
  const openSettings = () => { clearError(); setSettings(true) }
  const closeSettings = () => { clearError(); setSettings(false) }

  const refresh = useCallback(async () => {
    if (mutating.current || inFlight.current) return
    const controller = new AbortController()
    inFlight.current = controller
    try {
      const result = await request('/state', undefined, controller.signal)
      if (!controller.signal.aborted) {
        setState(result)
        setSyncError(false)
      }
    } catch {
      if (!controller.signal.aborted) setSyncError(true)
    } finally {
      if (inFlight.current === controller) inFlight.current = null
    }
  }, [])

  useEffect(() => {
    void refresh()
    return () => inFlight.current?.abort()
  }, [refresh])

  const signedIn = !!user
  useEffect(() => {
    if (!signedIn) return
    function refreshWhenVisible() {
      if (document.visibilityState === 'visible') void refresh()
    }
    const interval = window.setInterval(refreshWhenVisible, 2000)
    document.addEventListener('visibilitychange', refreshWhenVisible)
    return () => {
      window.clearInterval(interval)
      document.removeEventListener('visibilitychange', refreshWhenVisible)
    }
  }, [signedIn, refresh])

  useEffect(() => { heading.current?.focus() }, [screen])

  async function act(action, path, body = {}) {
    if (mutating.current) return
    mutating.current = true
    inFlight.current?.abort()
    setPending(action)
    clearError()
    try {
      const result = await request(path, body)
      setState(result)
      setSyncError(false)
      if (action === 'join' || action === 'logout') setCode('')
      if (action === 'logout') closeSettings()
    } catch (failure) {
      setError({ action, message: failure.message })
      if (user && failure.status === 401) setState({ user: null, room: null })
    } finally {
      mutating.current = false
      setPending('')
    }
  }

  return (
    <>
      <Header user={user} pending={pending} logout={logout} openSettings={openSettings} historyActive={screen === 'history'} />
      {!state && <main id="main" className="frame loading" aria-live="polite">
        <p>{syncError ? '暂时连不上服务。' : '正在连接同桌…'}</p>
        {syncError && <button className="button secondary" onClick={() => void refresh()}>重试</button>}
      </main>}
      {screen === 'auth' && <Auth pending={pending} error={error?.message} clearError={clearError}
        submit={(action, body) => act(action, `/auth/${action}`, body)} />}
      {screen === 'lobby' && <Lobby code={code} setCode={setCode} pending={pending} error={settings ? null : error} act={act} clearError={clearError} heading={heading} />}
      {screen === 'room' && <Room key={room.code} room={room} user={user} pending={pending} error={settings ? null : error} syncError={syncError}
        act={act} heading={heading} collectorStatus={collectorStatus} openSettings={openSettings} />}
      {screen === 'history' && <History key={`history-${user.id}`} selection={historySelection} user={user} collectorStatus={collectorStatus} openSettings={openSettings} />}
      {user && settings && <SettingsDialog key={`settings-${user.id}`} user={user} pending={pending} error={error}
        save={(riotId) => act('bind', '/profile/riot-id', { riotId })} close={closeSettings} clearError={clearError} />}
    </>
  )
}

export default function App() {
  const [hash, setHash] = useState(() => window.location.hash)

  useEffect(() => {
    function onHashChange() { setHash(window.location.hash) }
    window.addEventListener('hashchange', onHashChange)
    return () => window.removeEventListener('hashchange', onHashChange)
  }, [])

  const matched = hash.match(/^#history(?:\/([A-Z0-9_]{1,24}\/\d{1,20}))?\/?$/)
  return <LiveApp showHistory={!!matched} historySelection={matched?.[1]} />
}
