import { invoke } from '@tauri-apps/api/core'
import { useDraftWindow } from './DesktopOptions.jsx'
import { checkedRoomState } from './draft-window.js'
import { useCollectorDraft } from './useCollectorConnection.js'
import useDismissibleMenus from './useDismissibleMenus.js'
import ValidatedForm from './ValidatedForm.jsx'
import { EmailFields, SecurityForm } from './AccountSecurity.jsx'
import { lazy, useCallback, useEffect, useRef, useState } from 'react'
import {
  ArrowRight, Download, Eye, EyeOff, LogOut, UsersRound,
} from 'lucide-react'
import { desktop, request } from './api.js'
import { timeoutSignal } from './request-timeout.js'
import DesktopShell from './DesktopShell.jsx'
import { useCollectorConnection, useDesktopCollector } from './useCollectorConnection.js'
import DeferredContent from './DeferredContent.jsx'
import Avatar from './Avatar.jsx'
import { BindingInviteDialog } from './DraftDialogs.jsx'
import Room, { ImperialBrandDialog } from './Room.jsx'
import { useArchmageGuide } from './ArchmageGuide.jsx'
import { MusicControls, RoomMusicProvider } from './RoomMusic.jsx'
import { OnePieceArrival } from './Adventure.jsx'
import { appliesImperialBrand, targetSelectionClosed } from './card-constraints.js'
import useSiteAppearance from './useSiteAppearance.js'
import ThemeIcon, { ThemeContext } from './ThemeIcons.jsx'

const Admin = lazy(() => import('./Admin.jsx'))
const HexLibrary = lazy(() => import('./HexLibrary.jsx'))
const History = lazy(() => import('./History.jsx'))
const Profile = lazy(() => import('./Profile.jsx'))
const FriendsDrawer = lazy(() => import('./FriendsDrawer.jsx'))
const SiteUpdates = lazy(() => import('./SiteUpdates.jsx'))

function ArchmagePreview() {
  const room = { code: 'LOCAL-PREVIEW', gameflow: { phase: 'Loading' }, spectating: false }
  const guide = useArchmageGuide(room, 'local-preview', false)
  return <main className="frame workspace archmage-preview-page">
    <header className="page-heading">
      <h1>大法师匹配预览</h1>
      <p>本地开发预览，真实房间会在选人阶段匹配到已收录英雄时出现。</p>
    </header>
    {guide}
  </main>
}

function DesktopDownload({ compact = false }) {
  const links = <div className="win-downloads">{['x64','x86'].map((arch,i) =>
    <a className={i ? 'button secondary' : 'button primary'} key={arch}
       href={`/downloads/HexOffField-Setup-${arch}.exe`} download>
      <Download aria-hidden="true" /> Windows {i ? 32 : 64} 位
    </a>)}</div>
  return compact ? <details className="win-menu"><summary className="button quiet icon-button" title="下载 Windows 安装程序" aria-label="下载 Windows 安装程序"><Download /></summary>{links}</details> : links
}

function Header({ user, pending, logout, historyActive, adminActive, libraryActive, profileActive, updatesActive, openFriends }) {
  return (
    <header className="topbar">
      <div className="frame topbar-inner">
        <a className="brand" href="#" aria-label="HexOffField首页"><img className="brand-logo" src={`${import.meta.env.BASE_URL}hexofffield-logo.png`} width="36" height="36" alt="" /><span className="brand-name">HexOffField</span></a>
        {user && <nav className="site-nav" aria-label="主导航">
          <a href="#" aria-current={!historyActive && !adminActive && !libraryActive && !profileActive && !updatesActive ? 'page' : undefined}><ThemeIcon name="room" />开黑房间</a>
          <a href="#cards" aria-current={libraryActive ? 'page' : undefined}><ThemeIcon name="cards" />海克斯牌库</a>
          <a href="#history" aria-current={historyActive ? 'page' : undefined}><ThemeIcon name="history" />对局战绩</a>
          <a href="#profile" aria-current={profileActive ? 'page' : undefined}><ThemeIcon name="profile" />个人中心</a>
          {user.isAdmin && <a href="#admin" aria-current={adminActive ? 'page' : undefined}><ThemeIcon name="admin" />管理后台</a>}
        </nav>}
        <MusicControls />
        <div className="account">
          {user && <>
            <DesktopDownload compact />
            <a className="button quiet icon-button site-announcements" href="#updates" aria-label="更新公告" title="更新公告" aria-current={updatesActive ? 'page' : undefined}><ThemeIcon name="updates" /></a>
            <button className="button quiet icon-button" onClick={openFriends} aria-label="好友" title="好友"><UsersRound aria-hidden="true" /></button>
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
}

function AccountConflictDialog({ close, openSettings }) {
  const ref = useRef(null)
  useEffect(() => { const dialog = ref.current; dialog.showModal(); return () => dialog.close() }, [])
  return <dialog ref={ref} className="identity-dialog" aria-labelledby="account-conflict-title" onCancel={close}>
    <div className="identity-content"><h2 id="account-conflict-title">游戏账号重复了</h2>
      <p>房间里已有队友使用这个游戏账号。请到个人中心添加或选择其他账号，再回来继续开黑。</p>
      <div className="profile-binding-actions"><button className="button quiet" onClick={close}>稍后设置</button>
        <button className="button primary" onClick={() => { close(); openSettings() }}>去个人中心</button></div>
    </div>
  </dialog>
}

function Auth({ pending, error, submit, clearError }) {
  const [reset, setReset] = useState(false)
  const [changed, setChanged] = useState(() => !!sessionStorage.getItem('password-changed'))
  useEffect(() => { sessionStorage.removeItem('password-changed') }, [])
  const [register, setRegister] = useState(false)
  const [showPassword, setShowPassword] = useState(false)
  const [remember, setRemember] = useState(false)
  const [saved, setSaved] = useState(null)
  const touched = useRef(false)
  useEffect(() => {
    try { localStorage.removeItem('hexofffield.saved-login') } catch {}
    if (!desktop || changed) return
    let alive = true
    invoke('credentials', { action: 'read' }).then(value => {
      if (alive && value && !touched.current && value.expires * 1000 > Date.now()) {
        setSaved(value)
        setRemember(true)
      }
    }).catch(() => {})
    return () => { alive = false }
  }, [changed])
  useEffect(() => {
    if (!saved) return
    let timer
    function checkExpiry() {
      const remaining = saved.expires * 1000 - Date.now()
      if (remaining > 0) {
        timer = setTimeout(checkExpiry, Math.min(86400000, remaining))
        return
      }
      setSaved(null)
      setRemember(false)
      void invoke('credentials', { action: 'read' }).catch(() => {})
    }
    checkExpiry()
    return () => clearTimeout(timer)
  }, [saved])

  function switchMode(next) {
    if (register === next) return
    setChanged(false)
    clearError()
    setShowPassword(false)
    setRegister(next)
  }

  function onSubmit(event) {
    event.preventDefault()
    void submit(register ? 'register' : 'login', Object.fromEntries(new FormData(event.currentTarget)), remember)
  }

  return (
    <main id="main" className="frame auth-layout auth-home">
      <section className="auth-art">
        <div className="auth-intro">
          <h2>HexOffField</h2>
          <p>鹅毛山见，今晚谁登顶？</p>
          {!desktop && <div className="win-install"><h3>下载桌面客户端</h3><small>内置采集器 · 选牌自动提醒</small><DesktopDownload /></div>}
        </div>
      </section>
      <section className="auth-form-area" aria-labelledby="auth-title">
        <h1 id="auth-title">{reset ? '找回密码' : register ? '创建账号' : '登录 HexOffField'}</h1>
        {reset ? <SecurityForm purpose="reset" back={() => setReset(false)}
          done={() => { setReset(false); setChanged(true) }} /> : <>
        {changed && <p role="status" className="security-note">密码已更新，请用新密码登录。</p>}
        <div className="mode-switch" role="group" aria-label="账号操作">
          <button type="button" aria-pressed={!register} onClick={() => switchMode(false)} disabled={!!pending}>登录</button>
          <button type="button" aria-pressed={register} onClick={() => switchMode(true)} disabled={!!pending}>注册</button>
        </div>
        <ValidatedForm key={String(register) + (!register && !!saved)} className="auth-form" onInput={e => { touched.current = true; if (saved && e.target.name === "username") { e.currentTarget.elements.password.value = "" } }} onSubmit={onSubmit} onChange={clearError}>
          <label htmlFor="username">账号</label>
          <input id="username" name="username" defaultValue={register ? '' : saved?.username ?? ''} autoComplete="username" autoCapitalize="none" spellCheck={false}
            placeholder={register ? '3–24 位字母、数字或下划线' : '输入账号'} required maxLength={24}
            pattern={register ? '[A-Za-z0-9_]{3,24}' : undefined} />
          {register && <>
            <label htmlFor="nickname">昵称</label>
            <input id="nickname" name="nickname" autoComplete="nickname" placeholder="房间里的朋友会看到这个名字" required maxLength={40} />
            <EmailFields purpose="register" pending={pending} />
            <label htmlFor="signup-game">游戏 ID（选填）</label>
            <input id="signup-game" name="riotId" autoComplete="off" placeholder="昵称#TAG，进入游戏后核实" maxLength={64}
              pattern="[^#]+#[^#]+" data-pattern-message="游戏 ID 请填写 昵称#TAG，或留空。" />
            <label htmlFor="invite-code">邀请码（选填）</label>
            <input id="invite-code" name="inviteCode" inputMode="numeric" pattern="\s*([0-9]{6})?\s*"
              data-pattern-message="请输入 6 位数字邀请码，或留空注册。" autoComplete="off" placeholder="6 位数字，可留空" />
          </>}
          <div className="security-label"><label htmlFor="password">密码</label>
            {!register && <button type="button" disabled={!!pending} onClick={() => { setReset(true); clearError(); setChanged(false); setShowPassword(false) }}>忘记密码？</button>}
          </div>
          <div className="password-field">
            <input id="password" name="password" defaultValue={!register ? saved?.password ?? '' : ''} type={showPassword ? 'text' : 'password'} required maxLength={128}
              minLength={register ? 8 : undefined} autoComplete={register ? 'new-password' : 'current-password'}
              placeholder={register ? '至少 8 个字符' : '输入密码'} />
            <button className="button quiet icon-button" type="button" aria-label={showPassword ? '隐藏密码' : '显示密码'}
              onClick={() => setShowPassword(!showPassword)}>
              {showPassword ? <EyeOff aria-hidden="true" /> : <Eye aria-hidden="true" />}
            </button>
          </div>
          {desktop && !register && <label className="remember-login"><input type="checkbox" checked={remember} onChange={event => {
            setRemember(event.target.checked)
            if (!event.target.checked) void invoke('credentials', { action: 'clear' }).catch(() => {})
          }} />记住密码 30 天</label>}
          {error && <p className="error" role="alert">{error}</p>}
          <button type="submit" className="button primary submit" disabled={!!pending}>
            {pending ? (register ? '正在注册…' : '正在登录…') : (register ? '注册并登录' : '登录')}
            <ArrowRight aria-hidden="true" />
          </button>
        </ValidatedForm>
        </>}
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
          <div className="action-heading"><h2 id="create-title"><ThemeIcon name="room" />海克斯大乱斗</h2><p>最多五人，进房先选局外海克斯。</p></div>
          <button className="button primary" disabled={!!pending} onClick={() => act('create', '/rooms')}>
            {pending === 'create' ? '正在创建…' : '创建房间'}<ArrowRight aria-hidden="true" />
          </button>
        </section>
        <section className="action-panel" aria-labelledby="join-title">
          <div className="action-heading">
            <h2 id="join-title"><ThemeIcon name="join" />加入好友房间</h2><label htmlFor="join-code">输入好友发来的 6 位房间码。</label>
          </div>
          <ValidatedForm onSubmit={join}>
            <div className="join-fields">
              <input id="join-code" name="code" className="code-input" maxLength={6} autoCapitalize="characters"
                autoComplete="off" spellCheck={false} placeholder="房间码" value={code} required
                aria-invalid={error?.action === 'join' || undefined} aria-describedby={error?.action === 'join' ? 'join-error' : undefined}
                onChange={(event) => { setCode(event.target.value.toUpperCase().replace(/\s/g, '')); clearError() }} />
              <button className="button secondary" disabled={!!pending}>{pending === 'join' ? '加入中…' : '加入'}</button>
            </div>
            {error?.action === 'join' && <p id="join-error" className="error" role="alert">{error.message}</p>}
          </ValidatedForm>
        </section>
      </div>
      {error && error.action !== 'join' && <p className="error outside-error" role="alert">{error.message}</p>}
    </main>
  )
}

function LiveApp({ showHistory, historySelection, showAdmin, showLibrary, showProfile, showUpdates }) {
  const [state, setState] = useState(null)
  const [friendsOpen, setFriendsOpen] = useState(false)
  const appearance = useSiteAppearance(!!state?.user)
  const [pending, setPending] = useState('')
  const [error, setError] = useState(null)
  const [syncError, setSyncError] = useState(false)
  const [siteResponseMs, setSiteResponseMs] = useState(null)
  const [code, setCode] = useState('')
  const [dismissedBrand, setDismissedBrand] = useState(null)
  const [dismissedAccountConflict, setDismissedAccountConflict] = useState(null)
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
  const isRoomMember = !!room?.members?.some(member => member.id === user?.id)
  const canPair = !!user && user.accountStatus !== 'unselected'
  const readsHistory = canPair && (showHistory || showProfile) && !isRoomMember && !!(user.riotId || user.pendingRiotId || user.gameAccounts?.length)
  const desktopCollectorStatus = useDesktopCollector(user, state?.collectorStatus)
  const webCollectorStatus = useCollectorConnection(isRoomMember && canPair ? room.code : readsHistory ? 'history' : null, state?.collectorStatus, readsHistory, user?.id)
  const collectorStatus = desktopCollectorStatus ?? webCollectorStatus
  useEffect(() => { if (!user?.accountStatus) setDismissedAccountConflict(null) }, [user?.accountStatus])
  useEffect(() => { setFriendsOpen(false) }, [user?.id, incomingBinding, showBrand])
  useEffect(() => {
    const close = () => setFriendsOpen(false)
    window.addEventListener('room-select-hex', close)
    return () => window.removeEventListener('room-select-hex', close)
  }, [])
  const screen = state && (user && showUpdates ? 'updates' : user && showProfile ? 'profile' : user && showLibrary ? 'cards' : user && showAdmin ? 'admin' : user && showHistory ? 'history' : room ? 'room' : user ? 'lobby' : 'auth')
  useDraftWindow(room, user, screen)
  useCollectorDraft(room, user, pending, error, act)
  const clearError = () => setError(null)
  const logout = () => act('logout', '/auth/logout')
  const openSettings = () => { clearError(); window.location.hash = "profile" }

  const refresh = useCallback(async () => {
    if (mutating.current || inFlight.current) return
    const controller = new AbortController()
    inFlight.current = controller
    try {
      const signal = timeoutSignal(5000, controller.signal)
      const startedAt = performance.now()
      const result = await request('/state', undefined, signal)
      if (!controller.signal.aborted) {
        const sample = performance.now() - startedAt
        setSiteResponseMs(previous => previous == null ? sample : (previous + sample) / 2)
        setState(checkedRoomState(result))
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

  // Recover the first state request automatically after a brief service interruption.
  useEffect(() => {
    if (state || !syncError) return
    const retry = window.setInterval(() => void refresh(), 3000)
    return () => window.clearInterval(retry)
  }, [state, syncError, refresh])

  const signedIn = !!user
  useEffect(() => {
    if (!signedIn) return
    const controller = new AbortController()
    const heartbeat = () => request('/presence', {}, timeoutSignal(5000, controller.signal)).catch(() => {})
    void heartbeat()
    const timer = setInterval(heartbeat, 20000)
    return () => { controller.abort(); clearInterval(timer) }
  }, [signedIn, user?.id])

  const drafting = screen === 'room' && !room.spectating && room.draft?.locked < room.draft?.participants
  const refreshInterval = drafting ? 1000 : 2000
  const hasRoom = !!room
  useEffect(() => {
    if (!signedIn) return
    function refreshWhenRelevant() {
      if (hasRoom || document.visibilityState === 'visible') void refresh()
    }
    const interval = window.setInterval(refreshWhenRelevant, refreshInterval)
    document.addEventListener('visibilitychange', refreshWhenRelevant)
    window.addEventListener('online', refreshWhenRelevant)
    return () => {
      window.clearInterval(interval)
      document.removeEventListener('visibilitychange', refreshWhenRelevant)
      window.removeEventListener('online', refreshWhenRelevant)
    }
  }, [signedIn, hasRoom, refresh, refreshInterval])

  useEffect(() => { heading.current?.focus() }, [screen])

  async function act(action, path, body = {}, remember = false) {
    if (mutating.current) return
    mutating.current = true
    inFlight.current?.abort()
    inFlight.current = null
    setPending(action)
    clearError()
    const draftAction = action === 'draft-binding' || action.startsWith('adventure-packet-') || action.startsWith('draft-pick-') || action.startsWith('draft-refresh-')
    let syncDraft = false
    try {
      const result = await request(path, body, draftAction ? timeoutSignal(5000) : undefined)
      setState(checkedRoomState(result))
      setSyncError(false)
      if (desktop && action === 'login') {
        await invoke('credentials', remember ? { action: 'save', username: body.username, password: body.password } : { action: 'clear' })
          .catch(() => setError({ action, message: 'Windows 凭据管理器不可用，登录偏好未保存。' }))
      }
      if (action === 'join' || action === 'logout') setCode('')
      return true
    } catch (failure) {
      if (desktop && action === 'login' && failure.status === 401) await invoke('credentials', { action: 'clear' }).catch(() => {})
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
      {!desktop && <Header openFriends={() => setFriendsOpen(true)} user={user} pending={pending} logout={logout} historyActive={screen === 'history'} adminActive={screen === 'admin'} libraryActive={screen === 'cards'} profileActive={screen === 'profile'} updatesActive={screen === 'updates'} />}
      <DeferredContent key={screen} fallback={<main id="main" className="frame loading" role="status">正在打开页面…</main>}>
        {screen === 'updates' && <SiteUpdates key={user.id} heading={heading} />}
        {screen === 'profile' && <Profile key={user.id} user={user} pending={pending} error={error} heading={heading} clearError={clearError}
          appearance={appearance}
          saveProfile={body => act('profile', '/profile/details', body)}
          saveAppearance={lowestDamageEffect => act('appearance', '/profile/appearance', { lowestDamageEffect })}
          saveRiot={riotId => act('bind', '/profile/riot-id', { riotId })}
          selectGameAccount={accountId => act('select-account', '/profile/game-account', { accountId })}
          deleteGameAccount={accountId => act('delete-account', '/profile/game-account/delete', { accountId })} />}
        {screen === 'cards' && <HexLibrary />}
        {screen === 'admin' && (user.isAdmin ? <Admin currentUser={user} /> : <main id="main" className="frame workspace"><p>需要管理员权限。</p><a href="#">返回房间</a></main>)}
        {screen === 'history' && <History key={`history-${user.id}`} selection={historySelection} user={user} collectorStatus={collectorStatus} openSettings={openSettings} hasRoom={!!room} />}
      </DeferredContent>
      {!state && screen !== 'updates' && <main id="main" className="frame loading" aria-live="polite">
        <p>{syncError ? '暂时打不开页面，请重试。' : '正在打开 HexOffField…'}</p>
        {syncError && <button className="button secondary" onClick={() => void refresh()}>重试</button>}
      </main>}
      {screen === 'auth' && <Auth pending={pending} error={error?.message} clearError={clearError}
        submit={(action, body, remember) => act(action, `/auth/${action}`, body, remember)} />}
      {screen === 'lobby' && <Lobby code={code} setCode={setCode} pending={pending} error={error} act={act} clearError={clearError} heading={heading} />}
      {screen === 'room' && <Room key={room.code} room={room} user={user} pending={pending} error={error} syncError={syncError} siteResponseMs={siteResponseMs}
        act={act} openFriends={() => setFriendsOpen(true)} heading={heading} collectorStatus={collectorStatus} openSettings={openSettings} clearError={clearError} incomingBinding={incomingBinding || showBrand} />}
      {user && <button className="room-friends-tab" aria-expanded={friendsOpen} data-pending-requests={state.hasIncomingFriendRequests || undefined} aria-label={state.hasIncomingFriendRequests ? "打开好友抽屉，有待处理的好友申请" : "打开好友抽屉"} onClick={() => setFriendsOpen(true)}><UsersRound aria-hidden="true" /><span>好友</span></button>}
      {user && friendsOpen && !incomingBinding && !showBrand && <DeferredContent fallback={null}><FriendsDrawer key={user.id} user={user} room={room} close={() => setFriendsOpen(false)} /></DeferredContent>}
      {user && state?.roomInvitations?.length > 0 && <aside className="room-invitations" aria-label="收到的房间邀请">
        <details><summary>收到 {state.roomInvitations.length} 条开黑邀请</summary>
        {state.roomInvitations.map(invite => <div key={invite.id} className="room-invitation">
          <p><strong>{invite.senderName}</strong> 邀请你加入房间 {invite.roomCode}</p><small>{invite.memberCount >= 5 ? '对战席已满，加入后先观战' : `${invite.memberCount} / 5 人`}</small>
          {room && room.code !== invite.roomCode && <p>先离开当前房间，再接受邀请。</p>}
          <div><button className="button quiet" disabled={!!pending} onClick={() => act('room-invite', '/rooms/invitations/respond', { invitationId: invite.id, accept: false })}>拒绝</button>
          <button className="button primary" disabled={!!pending || !!room && room.code !== invite.roomCode} onClick={async () => { if (await act('room-invite', '/rooms/invitations/respond', { invitationId: invite.id, accept: true })) window.location.hash = '' }}>接受邀请</button></div>
        </div>)}
        {error?.action === 'room-invite' && <p className="error" role="alert">{error.message}</p>}
        </details>
      </aside>}
      {(error?.code === 'ROOM_GAME_ACCOUNT_CONFLICT' || (user?.accountStatus === 'roomConflict' && dismissedAccountConflict !== user.id)) && <AccountConflictDialog
        close={() => { clearError(); setDismissedAccountConflict(user?.id) }} openSettings={openSettings} />}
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

  return <RoomMusicProvider room={room} loginScreen={screen === 'auth'}>
    <ThemeContext.Provider key={user?.id ?? 'guest'} value={appearance.theme.id}>
      {desktop
        ? <DesktopShell screen={screen} user={user} room={room} pending={pending} collectorStatus={collectorStatus} logout={logout} openSettings={openSettings}>{content}</DesktopShell>
        : content}
      <OnePieceArrival room={room} />
    </ThemeContext.Provider>
  </RoomMusicProvider>
}

export default function App() {
  const localArchmagePreview = import.meta.env.DEV && new URLSearchParams(window.location.search).has('archmagePreview')
  useDismissibleMenus()
  const [hash, setHash] = useState(() => window.location.hash)

  useEffect(() => {
    function onHashChange() { setHash(window.location.hash) }
    window.addEventListener('hashchange', onHashChange)
    return () => window.removeEventListener('hashchange', onHashChange)
  }, [])

  if (localArchmagePreview) return <ArchmagePreview />

  const matched = hash.match(/^#(?:history|room-matches)(?:\/([A-Z0-9_]{1,24}\/\d{1,20}))?\/?$/)
  return <LiveApp showHistory={!!matched} historySelection={matched?.[1]} showAdmin={/^#admin\/?$/.test(hash)} showLibrary={/^#cards\/?$/.test(hash)} showProfile={/^#profile\/?$/.test(hash)} showUpdates={/^#updates\/?$/.test(hash)} />
}
