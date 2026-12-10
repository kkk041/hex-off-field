import { lazy, useCallback, useEffect, useRef, useState } from 'react'
import {
  ArrowRight, Eye, EyeOff, LogOut, Megaphone, Settings, Swords, UserRound, UsersRound, X,
} from 'lucide-react'
import { request } from './api.js'
import { useCollectorConnection } from './useCollectorConnection.js'
import CollectorDownload from './CollectorDownload.jsx'
import DeferredContent from './DeferredContent.jsx'
import Avatar from './Avatar.jsx'
import Room, { BindingInviteDialog, ImperialBrandDialog } from './Room.jsx'
import { appliesImperialBrand, targetSelectionClosed } from './card-constraints.js'
import './settings.css'

const Admin = lazy(() => import('./Admin.jsx'))
const HexLibrary = lazy(() => import('./HexLibrary.jsx'))
const History = lazy(() => import('./History.jsx'))
const Profile = lazy(() => import('./Profile.jsx'))
const SiteUpdates = lazy(() => import('./SiteUpdates.jsx'))

function Header({ user, pending, logout, openSettings, historyActive, adminActive, libraryActive, profileActive, updatesActive }) {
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
  const heading = useRef(null)
  const status = user.bindingError ? 'error' : user.pendingRiotId ? 'pending' : user.riotId ? 'linked' : 'empty'
  const statusLabel = { error: '待确认', pending: '校验中', linked: '已绑定', empty: '未绑定' }[status]

  useEffect(() => {
    const element = dialog.current
    const opener = document.activeElement
    element.showModal()
    heading.current?.focus()
    return () => {
      element.close()
      if (opener?.isConnected) opener.focus()
    }
  }, [])

  function submit(event) {
    event.preventDefault()
    const riotId = new FormData(event.currentTarget).get('riotId')
    save(riotId)
  }

  return (
    <dialog ref={dialog} className="settings-dialog" aria-labelledby="settings-title"
      onCancel={(event) => { event.preventDefault(); if (!pending) close() }}>
      <header className="settings-header">
        <h2 id="settings-title" ref={heading} tabIndex={-1}>个人设置</h2>
        <button type="button" className="button quiet icon-button settings-close" disabled={!!pending}
          onClick={close} aria-label="关闭个人设置">
          <X aria-hidden="true" />
        </button>
      </header>
      <div className="settings-grid">
        <section className="settings-panel" aria-labelledby="settings-account-title">
          <div className="settings-panel-heading">
            <span className="settings-panel-icon" aria-hidden="true"><UserRound /></span>
            <h3 id="settings-account-title">LOL 游戏账号</h3>
            <span className="settings-status" data-tone={status}>{statusLabel}</span>
          </div>
          <p className="settings-description">绑定国服账号，自动同步对局战绩。</p>
          <form className="settings-form" onSubmit={submit}>
            <label htmlFor="riot-id">游戏昵称和标签</label>
            <input id="riot-id" name="riotId" required maxLength={164} defaultValue={user.pendingRiotId ?? user.riotId ?? ''}
              placeholder="峡谷队友#12345" autoComplete="off" autoCapitalize="none" spellCheck={false} disabled={!!pending}
              aria-invalid={!!error} aria-describedby={error ? 'identity-error' : 'identity-format'} onChange={clearError} />
            {error ? <p id="identity-error" className="error" role="alert">{error.message}</p>
              : <p id="identity-format" className="settings-hint">格式示例：峡谷队友#12345</p>}
            {user.pendingRiotId && <p className="settings-binding-note" data-tone={status} role="status">{identityStatus(user)}</p>}
            <button type="submit" className="button primary settings-save" disabled={!!pending}>
              {pending === 'bind' ? '正在保存…' : user.bindingError ? '重新校验' : '保存账号'}<ArrowRight aria-hidden="true" />
            </button>
          </form>
        </section>
        <CollectorDownload />
      </div>
    </dialog>
  )
}

function identityStatus(user) {
  if (user.bindingError === 'notFound') return '没找到这个游戏账号，检查一下昵称和标签。'
  if (user.bindingError === 'duplicate') return '这个 LOL 账号已经被别人绑定了，检查一下昵称和标签。'
  return '已保存。房主连上 LOL 后，网页会自动确认你的账号。'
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
        <h1 id="auth-title">{register ? '创建账号' : '登录 HexOffField'}</h1>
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
      <div className="room-actions">
        <section className="action-panel" aria-labelledby="create-title">
          <div className="action-heading"><h2 id="create-title">海克斯大乱斗</h2><p>最多五人，进房先选局外海克斯。</p></div>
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
  const [settings, setSettings] = useState(false)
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
  const showBrand = !!brandKey && !settings && !incomingBinding && dismissedBrand !== brandKey
    && sessionStorage.getItem(brandKey) == null
  const isOwner = !!room && room.ownerId === user?.id
  const readsHistory = !!user && showHistory && !isOwner && !!(user.riotId || user.pendingRiotId)
  const collectorStatus = useCollectorConnection(isOwner ? room.code : readsHistory ? 'history' : null, state?.collectorStatus, readsHistory)
  const screen = state && (user && showUpdates ? 'updates' : user && showProfile ? 'profile' : user && showLibrary ? 'cards' : user && showAdmin ? 'admin' : user && showHistory ? 'history' : room ? 'room' : user ? 'lobby' : 'auth')
  const clearError = () => setError(null)
  const logout = () => act('logout', '/auth/logout')
  const openSettings = () => { clearError(); setSettings(true) }
  const closeSettings = () => { clearError(); setSettings(false) }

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
  const drafting = screen === 'room' && room.draft?.locked < room.draft?.participants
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
    const draftAction = action.startsWith('draft-pick-') || action.startsWith('draft-refresh-')
    let syncDraft = false
    try {
      const result = await request(path, body, draftAction ? AbortSignal.timeout(5000) : undefined)
      setState(result)
      setSyncError(false)
      if (action === 'join' || action === 'logout') setCode('')
      if (action === 'logout') closeSettings()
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

  return (
    <>
      <Header user={user} pending={pending} logout={logout} openSettings={openSettings} historyActive={screen === 'history'} adminActive={screen === 'admin'} libraryActive={screen === 'cards'} profileActive={screen === 'profile'} updatesActive={screen === 'updates'} />
      <DeferredContent key={screen} fallback={<main id="main" className="frame loading" role="status">正在打开页面…</main>}>
        {screen === 'updates' && <SiteUpdates key={user.id} heading={heading} />}
        {screen === 'profile' && <Profile key={user.id} user={user} openSettings={openSettings} />}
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
      {screen === 'lobby' && <Lobby code={code} setCode={setCode} pending={pending} error={settings ? null : error} act={act} clearError={clearError} heading={heading} />}
      {screen === 'room' && <Room key={room.code} room={room} user={user} pending={pending} error={settings ? null : error} syncError={syncError} siteResponseMs={siteResponseMs}
        act={act} heading={heading} simulationEnabled={state.simulationEnabled} collectorStatus={collectorStatus} openSettings={openSettings} clearError={clearError} incomingBinding={incomingBinding || showBrand} />}
      {user && settings && <SettingsDialog key={`settings-${user.id}`} user={user} pending={pending} error={error}
        save={(riotId) => act('bind', '/profile/riot-id', { riotId })} close={closeSettings} clearError={clearError} />}
      {incomingBinding && <BindingInviteDialog key={bindingInvite.id} invite={bindingInvite} roundId={room.draft.id}
        sender={room.members.find(member => member.id === bindingInvite.senderId)?.nickname ?? '队友'}
        pending={pending} error={error} act={act} />}
      {showBrand && <ImperialBrandDialog key={brandKey}
        sender={room.members.find(member => member.id === brand.userId)?.nickname ?? '队友'}
        onDismiss={() => {
          sessionStorage.setItem(brandKey, 'seen')
          setDismissedBrand(brandKey)
        }} />}
      {import.meta.env.VITE_ICP_NUMBER && <footer className="site-filing"><a href="https://beian.miit.gov.cn/" target="_blank" rel="noreferrer">{import.meta.env.VITE_ICP_NUMBER}</a></footer>}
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

  const matched = hash.match(/^#(?:history|room-matches)(?:\/([A-Z0-9_]{1,24}\/\d{1,20}))?\/?$/)
  return <LiveApp showHistory={!!matched} historySelection={matched?.[1]} showAdmin={/^#admin\/?$/.test(hash)} showLibrary={/^#cards\/?$/.test(hash)} showProfile={/^#profile\/?$/.test(hash)} showUpdates={/^#updates\/?$/.test(hash)} />
}
