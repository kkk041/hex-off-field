import { lazy, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import {
  ArrowRight, Eye, EyeOff, LogOut, Megaphone, SlidersHorizontal, Swords, UsersRound,
} from 'lucide-react'
import { desktop, request } from './api.js'
import DesktopShell from './DesktopShell.jsx'
import { useCollectorConnection, useDesktopCollector } from './useCollectorConnection.js'
import DeferredContent from './DeferredContent.jsx'
import Avatar from './Avatar.jsx'
import Room, { BindingInviteDialog, ImperialBrandDialog } from './Room.jsx'
import { appliesImperialBrand, targetSelectionClosed } from './card-constraints.js'

const Admin = lazy(() => import('./Admin.jsx'))
const HexLibrary = lazy(() => import('./HexLibrary.jsx'))
const History = lazy(() => import('./History.jsx'))
const Profile = lazy(() => import('./Profile.jsx'))
const SiteUpdates = lazy(() => import('./SiteUpdates.jsx'))

const surfaceTransparencyKey = 'hexofffield.room-transparency'

function SiteTransparency() {
  const [value, setValue] = useState(() => {
    try {
      const saved = localStorage.getItem(surfaceTransparencyKey)
      if (saved != null && /^\d+$/.test(saved)) return Math.min(100, Number(saved))
    } catch { /* Storage can be unavailable. */ }
    return 70
  })

  useLayoutEffect(() => {
    document.documentElement.style.setProperty('--site-surface-opacity', (100 - value) + '%')
    try { localStorage.setItem(surfaceTransparencyKey, String(value)) } catch { /* Keep the current value. */ }
  }, [value])

  return <label className="site-transparency" title="调整全站透明度">
    <SlidersHorizontal aria-hidden="true" />
    <input type="range" min="0" max="100" step="1" value={value} aria-label="全站透明度" aria-valuetext={value + '%'}
      onChange={event => setValue(event.currentTarget.valueAsNumber)} />
    <output aria-hidden="true">{value}%</output>
  </label>
}

function Header({ user, pending, logout, historyActive, adminActive, libraryActive, profileActive, updatesActive }) {
  return (
    <header className="topbar">
      <div className="frame topbar-inner">
        <a className="brand" href="#" aria-label="HexOffField首页"><img className="brand-logo" src={`${import.meta.env.BASE_URL}hexofffield-logo.png`} width="36" height="36" alt="" /><span className="brand-name">HexOffField<small>局外海克斯 · 伤害论英雄</small></span></a>
        {user && <nav className="site-nav" aria-label="主导航">
          <a href="#" aria-current={!historyActive && !adminActive && !libraryActive && !profileActive && !updatesActive ? 'page' : undefined}><UsersRound aria-hidden="true" />房间</a>
          <a href="#cards" aria-current={libraryActive ? 'page' : undefined}>海克斯牌库</a>
          <a href="#history" aria-current={historyActive ? 'page' : undefined}><Swords aria-hidden="true" />对局战绩</a>
          <a href="#profile" aria-current={profileActive ? 'page' : undefined}>个人中心</a>
          {user.isAdmin && <a href="#admin" aria-current={adminActive ? 'page' : undefined}>管理后台</a>}
          <a href="#updates" aria-current={updatesActive ? 'page' : undefined}><Megaphone aria-hidden="true" />更新公告</a>
        </nav>}
        <div className="account">
          <SiteTransparency />
          {user && <>
            <Avatar person={user} /><span className="account-name">{user.nickname}</span>
            {logout && <button className="button quiet icon-button" onClick={logout} disabled={!!pending} aria-label="退出登录" title="退出登录">
              <LogOut aria-hidden="true" />
            </button>}
          </>}
        </div>
      </div>
    </header>
  )
}

const identityErrors = {
  400: '请把游戏昵称和标签一起填上，例如 峡谷队友#12345。',
  409: '这个 LOL 账号已经被别人绑定了，检查一下昵称和标签。',
}

function Auth({ pending, error, submit, clearError, requiresInvite }) {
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
          <h2>五个人，<br />一起开打。</h2>
          <p>和朋友进同一间房，开局选海克斯，打完查战绩。</p>
        </div>
      </section>
      <section className="auth-form-area" aria-labelledby="auth-title">
        {desktop && <div className="desktop-auth-brand"><img src={`${import.meta.env.BASE_URL}hexofffield-logo.png`} width="44" height="44" alt="" />HexOffField</div>}
        <h1 id="auth-title">{register ? '创建账号' : desktop ? '登录' : '登录 HexOffField'}</h1>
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
          {register && requiresInvite && <><label htmlFor="invite-code">注册邀请码</label><input id="invite-code" name="inviteCode" type="text" inputMode="numeric" pattern="[0-9]{6}" required maxLength={6} autoComplete="off" placeholder="向超级管理员获取 6 位验证码" /></>}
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
    <main id="main" className="frame workspace lobby-page">
      <header className="page-heading">
        <h1 tabIndex={-1} ref={heading}>房间大厅</h1>
      </header>
      {desktop && <div className="desktop-lobby-cover"><Swords aria-hidden="true" /><h2>海克斯大乱斗</h2></div>}
      <div className="room-actions">
        <section className="action-panel" aria-labelledby="create-title">
          <div className="action-heading"><h2 id="create-title">{desktop ? '发起开黑' : '海克斯大乱斗'}</h2><p>最多五人，进房先选局外海克斯。</p></div>
          <button className="button primary" disabled={!!pending} onClick={() => act('create', '/rooms')}>
            {pending === 'create' ? '正在创建…' : '创建房间'}<ArrowRight aria-hidden="true" />
          </button>
        </section>
        <section className="action-panel" aria-labelledby="join-title">
          <div className="action-heading">
            <h2 id="join-title">加入好友房间</h2><label htmlFor="join-code">输入好友发来的 6 位房间码。</label>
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

function LiveApp({ showHistory, historySelection, showAdmin, showLibrary, showProfile, showUpdates }) {
  const [state, setState] = useState(null)
  const [pending, setPending] = useState('')
  const [error, setError] = useState(null)
  const [syncError, setSyncError] = useState(false)
  const [siteResponseMs, setSiteResponseMs] = useState(null)
  const [code, setCode] = useState('')
  const [dismissedBrand, setDismissedBrand] = useState(null)
  const inFlight = useRef(null)
  const mutating = useRef(false)
  const heading = useRef(null)
  const user = state?.user
  const room = state?.room
  const bindingInvite = room?.draft?.bindingInvite
  const incomingBinding = bindingInvite && !bindingInvite.declined && !bindingInvite.expired && bindingInvite.targetId === user?.id
    && !targetSelectionClosed(room?.gameflow?.phase)
  const brand = !room?.draft?.settled && room?.draft?.selections?.find(
    choice => appliesImperialBrand(choice.card) && choice.targetUserId === user?.id,
  )
  const brandKey = brand && `imperial-brand:${room.code}:${room.draft.id}:${brand.userId}:${user.id}`
  const showBrand = !!brandKey && !incomingBinding && dismissedBrand !== brandKey
    && sessionStorage.getItem(brandKey) == null
  const isOwner = !!room && room.ownerId === user?.id
  const readsHistory = !!user && showHistory && !isOwner && !!(user.riotId || user.pendingRiotId)
  const desktopCollectorStatus = useDesktopCollector(user, state?.collectorStatus)
  const webCollectorStatus = useCollectorConnection(isOwner ? room.code : readsHistory ? 'history' : null, state?.collectorStatus, readsHistory)
  const collectorStatus = desktopCollectorStatus ?? webCollectorStatus
  const screen = state && (user && showUpdates ? 'updates' : user && showProfile ? 'profile' : user && showLibrary ? 'cards' : user && showAdmin ? 'admin' : user && showHistory ? 'history' : room ? 'room' : user ? 'lobby' : 'auth')
  const clearError = () => setError(null)
  const logout = () => act('logout', '/auth/logout')
  const openSettings = () => { clearError(); window.location.hash = "profile" }

  const refresh = useCallback(async () => {
    if (mutating.current || inFlight.current) return
    const controller = new AbortController()
    inFlight.current = controller
    try {
      const signal = AbortSignal.any([controller.signal, AbortSignal.timeout(5000)])
      const startedAt = performance.now()
      const result = await request('/state', undefined, signal)
      if (!controller.signal.aborted) {
        const sample = performance.now() - startedAt
        setSiteResponseMs(previous => previous == null ? sample : (previous + sample) / 2)
        setState(result)
        setSyncError(false)
      }
    } catch {
      if (!controller.signal.aborted) {
        setSiteResponseMs(null)
        setSyncError(true)
      }
    } finally {
      if (inFlight.current === controller) inFlight.current = null
    }
  }, [])

  useEffect(() => {
    void refresh()
    return () => inFlight.current?.abort()
  }, [refresh])

  const signedIn = !!user
  const drafting = screen === 'room' && !room.spectating && room.draft?.locked < room.draft?.participants
  const refreshInterval = drafting ? 1000 : 2000
  useEffect(() => {
    if (!signedIn) return
    function refreshWhenVisible() {
      if (document.visibilityState === 'visible') void refresh()
    }
    const interval = window.setInterval(refreshWhenVisible, refreshInterval)
    document.addEventListener('visibilitychange', refreshWhenVisible)
    window.addEventListener('online', refreshWhenVisible)
    return () => {
      window.clearInterval(interval)
      document.removeEventListener('visibilitychange', refreshWhenVisible)
      window.removeEventListener('online', refreshWhenVisible)
    }
  }, [signedIn, refresh, refreshInterval])

  useEffect(() => { heading.current?.focus() }, [screen])

  async function act(action, path, body = {}) {
    if (mutating.current) return
    mutating.current = true
    inFlight.current?.abort()
    inFlight.current = null
    setPending(action)
    clearError()
    const draftAction = action === 'draft-binding' || action.startsWith('draft-pick-') || action.startsWith('draft-refresh-')
    let syncDraft = false
    try {
      const result = await request(path, body, draftAction ? AbortSignal.timeout(5000) : undefined)
      setState(result)
      setSyncError(false)
      if (action === 'join' || action === 'logout') setCode('')
      return true
    } catch (failure) {
      const identityError = action === 'bind' ? identityErrors[failure.status] : null
      setError({ action, code: failure.code, roundId: draftAction ? body.roundId : undefined, message: identityError ?? failure.message })
      syncDraft = draftAction && failure.status !== 401
      if (user && failure.status === 401) setState({ user: null, room: null })
    } finally {
      mutating.current = false
      setPending('')
      if (syncDraft) void refresh()
    }
  }

  const content = <>
      {!desktop && <Header user={user} pending={pending} logout={logout} historyActive={screen === 'history'} adminActive={screen === 'admin'} libraryActive={screen === 'cards'} profileActive={screen === 'profile'} updatesActive={screen === 'updates'} />}
      <DeferredContent key={screen} fallback={<main id="main" className="frame loading" role="status">正在打开页面…</main>}>
        {screen === 'updates' && <SiteUpdates key={user.id} heading={heading} />}
        {screen === 'profile' && <Profile key={user.id} user={user} pending={pending} error={error} heading={heading} clearError={clearError}
          saveProfile={body => act('profile', '/profile/details', body)}
          saveAppearance={lowestDamageEffect => act('appearance', '/profile/appearance', { lowestDamageEffect })} saveRiot={riotId => act('bind', '/profile/riot-id', { riotId })} />}
        {screen === 'cards' && <HexLibrary />}
        {screen === 'admin' && (user.isAdmin ? <Admin currentUser={user} registrationRequiresInvite={state.registrationRequiresInvite} /> : <main id="main" className="frame workspace"><p>需要管理员权限。</p><a href="#">返回房间</a></main>)}
        {screen === 'history' && <History key={`history-${user.id}`} selection={historySelection} user={user} collectorStatus={collectorStatus} openSettings={openSettings} hasRoom={!!room} />}
      </DeferredContent>
      {!state && screen !== 'updates' && <main id="main" className="frame loading" aria-live="polite">
        <p>{syncError ? '暂时打不开页面，请重试。' : '正在打开 HexOffField…'}</p>
        {syncError && <button className="button secondary" onClick={() => void refresh()}>重试</button>}
      </main>}
      {screen === 'auth' && <Auth pending={pending} error={error?.message} clearError={clearError} requiresInvite={state.registrationRequiresInvite}
        submit={(action, body) => act(action, `/auth/${action}`, body)} />}
      {screen === 'lobby' && <Lobby code={code} setCode={setCode} pending={pending} error={error} act={act} clearError={clearError} heading={heading} />}
      {screen === 'room' && <Room key={room.code} room={room} user={user} pending={pending} error={error} syncError={syncError} siteResponseMs={siteResponseMs}
        act={act} heading={heading} simulationEnabled={state.simulationEnabled} collectorStatus={collectorStatus} openSettings={openSettings} clearError={clearError} incomingBinding={incomingBinding || showBrand} />}
      {incomingBinding && <BindingInviteDialog key={bindingInvite.id} invite={bindingInvite} roundId={room.draft.id} serverNow={room.draft.serverNow}
        sender={room.members.find(member => member.id === bindingInvite.senderId)?.nickname ?? '队友'}
        pending={pending} error={error} act={act} />}
      {showBrand && <ImperialBrandDialog key={brandKey}
        sender={room.members.find(member => member.id === brand.userId)?.nickname ?? '队友'}
        onDismiss={() => {
          sessionStorage.setItem(brandKey, 'seen')
          setDismissedBrand(brandKey)
        }} />}
      {!desktop && import.meta.env.VITE_ICP_NUMBER && <footer className="site-filing"><a href="https://beian.miit.gov.cn/" target="_blank" rel="noreferrer">{import.meta.env.VITE_ICP_NUMBER}</a></footer>}
    </>

  return desktop
    ? <DesktopShell screen={screen} user={user} room={room} pending={pending} collectorStatus={collectorStatus} logout={logout} openSettings={openSettings}>{content}</DesktopShell>
    : content
}

export default function App() {
  const [hash, setHash] = useState(() => window.location.hash)

  useEffect(() => {
    function onHashChange() { setHash(window.location.hash) }
    window.addEventListener('hashchange', onHashChange)
    return () => window.removeEventListener('hashchange', onHashChange)
  }, [])

  const matched = hash.match(/^#(?:history|room-matches)(?:\/([A-Z0-9_]{1,24}\/\d{1,20}))?\/?$/)
  return <LiveApp showHistory={!!matched} historySelection={matched?.[1]} showAdmin={/^#admin\/?$/.test(hash)} showLibrary={/^#cards\/?$/.test(hash)} showProfile={/^#profile\/?$/.test(hash)} showUpdates={/^#updates\/?$/.test(hash)} />
}
