import { desktop } from './api.js'
import { lazy, useEffect, useRef, useState } from 'react'
import { ArrowLeftRight, ArrowRight, ArrowUpRight, Castle, ChartNoAxesCombined, Check, Copy, Crown, Eye, LogOut, Plus, Sparkles, UserRound, UsersRound, X } from 'lucide-react'
import Avatar from './Avatar.jsx'
import HexDraft from './HexDraft.jsx'
import HexEmblem from './HexEmblem.jsx'
import HexCardAuthor from './HexCardAuthor.jsx'
import HexCardBadge from './HexCardBadge.jsx'
import { appliesImperialBrand, requiresConsent, requiresTarget, targetSelectionClosed } from './card-constraints.js'
import GameflowStatus from './GameflowStatus.jsx'
import RoomNetworkStatus from './RoomNetworkStatus.jsx'
import { cityEvents, cityRuleDetail, isolatedCityComparison } from './city-events.js'
import DeferredContent from './DeferredContent.jsx'
import useRoomHistoryData from './useRoomHistoryData.js'
import useSecondsRemaining from './useSecondsRemaining.js'
import './room.css'

const roomDamageNumber = new Intl.NumberFormat('zh-CN')

const LatestRoomResult = lazy(() => import('./History.jsx').then(module => ({ default: module.LatestRoomResult })))

function RoomResult({ latestGame, gameflow, lowestDamageEffect }) {
  const { platformId, gameId } = latestGame
  const { data: game, error, retry } = useRoomHistoryData(`/rooms/matches/${platformId}/${gameId}`, { retryErrors: true })
  const preparing = ['ChampSelect', 'Matchmaking', 'ReadyCheck', 'GameStart'].includes(gameflow?.phase)
  const previous = preparing || (gameflow?.gameId && gameflow.gameId !== gameId)

  return <section className="room-latest-result" aria-label={previous ? '上一局赛果' : '本局赛果'}>
    {error && <p className="error" role="status">{error} 正在自动重试。</p>}
    {!game && !error && <p className="room-result-loading" role="status">正在同步本局赛果…</p>}
    <DeferredContent fallback={game ? <p className="room-result-loading" role="status">正在打开赛果…</p> : null}>
      <LatestRoomResult game={game} reload={retry} lowestDamageEffect={lowestDamageEffect} />
    </DeferredContent>
  </section>
}

function DraftDialog({ open, close, children }) {
  const dialog = useRef(null)
  useEffect(() => {
    const element = dialog.current
    if (open && !element.open) { window.dispatchEvent(new Event('room-select-hex')); element.showModal() }
    if (!open && element.open) element.close()
  }, [open])
  return <dialog ref={dialog} className="room-draft-dialog" aria-labelledby="hex-dialog-title" onCancel={event => { event.preventDefault(); close() }}>
    <header className="room-draft-dialog-heading"><div><span>开局准备 / 局外海克斯</span><h2 id="hex-dialog-title">选一张，这局就带它</h2></div><button className="button quiet icon-button" onClick={close} aria-label="暂时收起选牌"><X aria-hidden="true" /></button></header>{children}
  </dialog>
}

export function BindingInviteDialog({ invite, roundId, serverNow, sender, pending, error, act }) {
  const dialog = useRef(null)
  useEffect(() => {
    const element = dialog.current
    element.showModal()
    return () => element.close()
  }, [])

  const seconds = useSecondsRemaining(invite.expiresAt, serverNow)
  function respond(accept) {
    if (!pending && seconds > 0) void act('draft-binding', '/rooms/draft/binding', { roundId, inviteId: invite.id, accept })
  }

  return <dialog ref={dialog} className="identity-dialog" aria-labelledby="binding-invite-title"
    aria-describedby="binding-invite-effect" onCancel={event => { event.preventDefault(); respond(false) }}>
    <div className="identity-content">
      <h2 id="binding-invite-title">{sender}邀请你绑定</h2>
      <p id="binding-invite-effect">接受后，你们都会锁定「双生花」，已选的牌会被替换。双方按伤害均值结算。若均值为房间最低（含并列），两人各受双倍惩罚。</p>
      <p className="binding-invite-time"><span role="timer" aria-label="邀请剩余时间">{seconds > 0 ? `回应剩余 ${seconds} 秒` : '邀请已到期'}</span> · 拒绝或超时后，未锁牌的人至少有 30 秒改选。</p>
      {error?.action === 'draft-binding' && <p className="error" role="alert">{error.message}</p>}
      <div className="identity-actions">
        <button type="button" className="button quiet" disabled={!!pending || seconds === 0} onClick={() => respond(false)}>拒绝并选牌</button>
        <button type="button" className="button primary" disabled={!!pending || seconds === 0} onClick={() => respond(true)}>
          {pending === 'draft-binding' ? '正在回应…' : '接受绑定'}
        </button>
      </div>
    </div>
  </dialog>
}

export function ImperialBrandDialog({ sender, onDismiss }) {
  const dialog = useRef(null)
  useEffect(() => {
    const element = dialog.current
    element.showModal()
    return () => element.close()
  }, [])

  return <dialog ref={dialog} className="identity-dialog" aria-labelledby="imperial-brand-title"
    aria-describedby="imperial-brand-effect" onCancel={event => { event.preventDefault(); onDismiss() }}>
    <div className="identity-content">
      <h2 id="imperial-brand-title">已被打上臣子烙印</h2>
      <p id="imperial-brand-effect">{sender}对你用了「为朕而死，岂不应当？」。第二件成装买骑士之誓加 5% 伤害，否则视为反贼，扣 8%。鞋子、散件和消耗品不计，赛后由房主确认。若臣子未达标，且继续参加同一房间的下一场对局，就会被打上「反贼」标签，供众人群起讨伐。</p>
      <div className="identity-actions">
        <button type="button" className="button primary" onClick={onDismiss}>知道了</button>
      </div>
    </div>
  </dialog>
}

function TargetLink({ from, to, card, label, kind = 'target' }) {
  const Arrow = kind === 'bound' ? ArrowLeftRight : ArrowRight
  return <li className="room-target-link" data-kind={kind}>
    <div className="room-target-link-meta"><strong>{card}</strong>{label && <span>{label}</span>}</div>
    <div className="room-target-link-people">
      <span>{from}</span>
      <Arrow aria-hidden="true" />
      <span className="visually-hidden">{kind === 'bound' ? '与' : '指向'}</span>
      <span>{to}</span>
    </div>
  </li>
}

function RoomTargets({ members, selections, invite }) {
  const names = new Map(members.map(member => [member.id, member.nickname]))
  const nameOf = id => names.get(id) ?? '已离房'
  const targets = [...selections.values()].filter(choice => {
    if (choice.targetUserId == null) return false
    if (!requiresConsent(choice.card)) return true
    const partner = selections.get(choice.targetUserId)
    return !requiresConsent(partner?.card) || partner.targetUserId !== choice.userId || choice.userId < partner.userId
  })
  if (!invite && !targets.length) return null

  return <section className="room-targets" aria-label="本轮指定关系">
    <h3>本轮指定关系</h3>
    <ul>
      {invite && <TargetLink from={nameOf(invite.senderId)} to={nameOf(invite.targetId)} card="双生花"
        kind={invite.declined || invite.expired ? 'closed' : 'pending'}
        label={invite.declined ? '已拒绝' : invite.expired ? '已超时' : '等待回应'} />}
      {targets.map(({ userId, targetUserId, card }) => (
        <TargetLink key={userId} from={nameOf(userId)} to={nameOf(targetUserId)} card={card.name}
          kind={requiresConsent(card) ? 'bound' : 'target'}
          label={requiresConsent(card) ? '已绑定' : appliesImperialBrand(card) ? '臣子烙印' : null} />
      ))}
    </ul>
  </section>
}

function RoomCityBanner({ draft }) {
  const city = cityEvents[draft?.city]
  if (!city) return null

  const bonus = draft.citySoloBonusPercent
  const label = draft.settled ? '上一局城邦' : '本局城邦'
  let detail = `${city.effect} ${cityRuleDetail(city, draft.cityDamageCapPercent)}`
  if (bonus != null) {
    detail = draft.settled ? `上一局孤立者按当时的规则获得了 ${bonus}% 伤害加成。`
      : `本局孤立者的伤害加成是 ${bonus}%。${isolatedCityComparison}`
  }
  return <section className="room-round-city" aria-label={label} aria-live="polite">
    <span className="room-round-city-icon"><Castle aria-hidden="true" /></span>
    <div>
      <h2><span>{label}</span><strong>{city.name}</strong></h2>
      <p>{detail}</p>
    </div>
  </section>
}

function SpectatorSeats({ spectators, spectating, openSeats, roomCode, pending, act, viewerId }) {
  return <section className="room-spectators" aria-labelledby="spectator-title">
    <div className="room-spectator-heading">
      <h2 id="spectator-title"><Eye aria-hidden="true" />观众席 <span>{spectators.length}</span></h2>
      {spectating && <button type="button" className="button primary room-seat-button"
        disabled={openSeats === 0 || !!pending}
        onClick={() => act('seat', '/rooms/seat', { code: roomCode })}>
        {pending === 'seat' ? '正在加入…' : openSeats ? '加入对战席' : '对战席已满'}
      </button>}
    </div>
    {spectators.length > 0 ? <ul className="room-spectator-list">
      {spectators.map(person => <li key={person.id} data-self={person.id === viewerId || undefined}>
        <Avatar person={person} /><span>{person.nickname}</span>
        {person.id === viewerId && <small>观战中</small>}
      </li>)}
    </ul> : <p className="room-spectator-empty">暂无观众</p>}
  </section>
}

function PartyStatus({ inMatch, joined, verified }) {
  const status = inMatch ? 'playing' : !verified ? 'unverified' : joined == null ? 'pending' : joined ? 'joined' : 'away'
  const label = { playing: '对局中', joined: '已进 LOL 队伍', away: '未进 LOL 队伍', pending: '队伍待同步', unverified: '游戏账号待确认' }[status]
  return <span className="room-member-party" data-ready={status === 'playing' || status === 'joined'}>{label}</span>
}

export default function Room({ room, user, pending, error: actionError, syncError, siteResponseMs, act, heading, collectorStatus, openSettings, clearError, incomingBinding, simulationEnabled }) {
  const [copyStatus, setCopyStatus] = useState('')
  const [modalOpen, setModalOpen] = useState(false)
  const [roomView, setRoomView] = useState('prep')
  const [showRules, setShowRules] = useState(false)
  const [confirmLeave, setConfirmLeave] = useState(false)
  const [confirmFarewell, setConfirmFarewell] = useState(false)
  const farewellDialog = useRef(null)
  const [managingMembers, setManagingMembers] = useState(false)
  const [kickTarget, setKickTarget] = useState(null)
  const kickDialog = useRef(null)
  const codeRef = useRef(null)
  const leaveDialog = useRef(null)
  const lastOpenedRound = useRef(null)
  const lastClosedInvite = useRef(null)
  const latestSeen = useRef(room.latestGame?.gameId)
  const draft = room.draft
  const spectating = room.spectating === true
  const error = actionError?.roundId == null || actionError.roundId === draft?.id ? actionError : null
  const choosing = !!draft && draft.locked < draft.participants
  const selections = new Map(draft?.selections?.map(selection => [selection.userId, selection]))
  const selected = spectating ? null : selections.get(user.id)?.card
  const canChoose = !spectating && !!draft?.options?.length && !selected && choosing
  const bindingInvite = !targetSelectionClosed(room.gameflow?.phase) ? draft?.bindingInvite : null
  const endedInviteId = draft?.bindingInvite && (draft.bindingInvite.declined || draft.bindingInvite.expired || targetSelectionClosed(room.gameflow?.phase))
    && [draft.bindingInvite.senderId, draft.bindingInvite.targetId].includes(user.id) ? draft.bindingInvite.id : null
  const selectedTarget = selections.get(user.id)?.targetUserId
  const dealt = new Set(draft?.dealtUserIds)
  const citySoloId = draft?.city === 'dormVsSolo' ? draft.citySoloUserId : null
  const citySoloBonus = draft?.citySoloBonusPercent
  const owner = user.id === room.ownerId
  const openSeats = room.capacity - room.members.length
  const myPartyStatus = room.members.find(member => member.id === user.id)?.inLolParty
  const waitingForParty = owner && (syncError || myPartyStatus !== true)
  const canSimulateDraft = simulationEnabled && waitingForParty && !room.gameflow && !choosing
  const knownParty = room.members.some(member => member.inLolParty != null)
  const inParty = room.members.filter(member => member.inLolParty === true).length
  const canManageMembers = owner && room.canKickMembers && !incomingBinding && room.members.length > 1
  const showMemberActions = canManageMembers && managingMembers
  const memberToKick = showMemberActions ? room.members.find(member => member.id === kickTarget) : null
  const canStart = owner && !choosing && !draft?.prepared && !targetSelectionClosed(room.gameflow?.phase)
  const farewellActive = draft?.city === 'perfectFarewell' && !draft.settled
  const notices = { unpaired: desktop ? '确认游戏账号后，即可自动同步对局。' : '同局队友开着桌面版，就能同步战绩。全员用网页时，由房主启动采集器。', offline: '暂时连不上游戏客户端，恢复后会继续同步。', waitingForLol: '等待国服 LOL 客户端登录。', accountMismatch: '当前 LOL 账号与绑定账号不同。', identityConflict: '请检查游戏昵称和标签。' }
  useEffect(() => {
    if (!confirmLeave && !memberToKick && canChoose && lastOpenedRound.current !== draft.id) {
      lastOpenedRound.current = draft.id
      if (desktop) setRoomView('prep')
      else setModalOpen(true)
    }
  }, [confirmLeave, canChoose, draft?.id, memberToKick?.id])
  useEffect(() => {
    if (!confirmLeave && !memberToKick && canChoose && endedInviteId != null && lastClosedInvite.current !== endedInviteId) {
      lastClosedInvite.current = endedInviteId
      if (desktop) setRoomView('prep')
      else setModalOpen(true)
    }
  }, [canChoose, confirmLeave, endedInviteId, memberToKick?.id])
  useEffect(() => {
    if (!confirmLeave) return
    const element = leaveDialog.current
    element.showModal()
    return () => element.close()
  }, [confirmLeave])
  useEffect(() => {
    if (!confirmFarewell || !owner) return
    const element = farewellDialog.current
    element.showModal()
    return () => element.close()
  }, [confirmFarewell, owner])
  useEffect(() => {
    setShowRules(false)
    if (selected) setModalOpen(false)
  }, [selected?.id, draft?.id])
  useEffect(() => { if (!canManageMembers) setManagingMembers(false) }, [canManageMembers])
  useEffect(() => {
    if (kickTarget != null && !memberToKick) setKickTarget(null)
  }, [kickTarget, memberToKick])
  useEffect(() => {
    if (memberToKick?.id == null) return
    const element = kickDialog.current
    element.showModal()
    return () => element.close()
  }, [memberToKick?.id])
  useEffect(() => {
    const gameId = room.latestGame?.gameId
    if (desktop && gameId && gameId !== latestSeen.current && !canChoose) setRoomView('results')
    latestSeen.current = gameId
  }, [room.latestGame?.gameId, canChoose])
  function closeKick() { clearError(); setKickTarget(null) }
  async function copy() {
    try { await navigator.clipboard.writeText(room.code); setCopyStatus('已复制') }
    catch { codeRef.current?.select(); setCopyStatus('已选中，请手动复制') }
  }
  function closeFarewell() { clearError(); setConfirmFarewell(false) }
  async function enableFarewell() {
    if (await act('farewell', '/rooms/cities/perfect-farewell', { roomCode: room.code, confirmed: true })) closeFarewell()
  }
  function startRound(simulation = false) {
    void act('draft-start', '/rooms/draft/start', { roomCode: room.code, previousRoundId: draft?.id ?? null, manual: !simulation, simulation })
  }

  const flow = <GameflowStatus gameflow={room.gameflow} latestGame={room.latestGame} syncError={syncError}
        partyCount={knownParty ? inParty : null} memberCount={room.members.length} />
  const invite = <div className="room-invite"><div><label htmlFor="room-code">邀请房间码</label><input id="room-code" ref={codeRef} value={room.code} readOnly /></div><button className="button quiet icon-button" type="button" onClick={copy} aria-label="复制房间码" title="复制房间码">{copyStatus === '已复制' ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}</button><span className="visually-hidden" role="status">{copyStatus}</span></div>
  const targets = <RoomTargets members={room.members} selections={selections} invite={bindingInvite} />
  const memberActions = (
    <div className="room-team-header-actions"><span>{room.members.length} / {room.capacity}</span>
      {canManageMembers && <button type="button" className="button secondary room-manage-members"
        aria-expanded={showMemberActions} aria-controls="room-member-rows" disabled={!!pending}
        onClick={() => setManagingMembers(value => !value)}>{showMemberActions ? '完成' : '管理'}</button>}
    </div>
  )
  const roster = <ul id="room-member-rows" className="room-member-rows">{room.members.map(member => {
    const choice = selections.get(member.id)
    const cityMember = citySoloId != null && dealt.has(member.id)
    const citySolo = cityMember && member.id === citySoloId
    const partyStatus = syncError ? null : member.inLolParty
    return <li key={member.id}>
      <Avatar person={member} />
      <div className="room-member-info">
        <div className="room-member-heading">
          <strong>{member.nickname}{member.id === user.id && <small>我</small>}</strong>
          <span className="room-member-meta">
            {member.id === room.ownerId && <span className="room-member-owner"><Crown aria-hidden="true" />房主</span>}
            <PartyStatus inMatch={!syncError && member.inMatch} joined={partyStatus} verified={member.identityVerified !== false} />
          </span>
          {!draft?.settled && draft?.rebelUserId === member.id && <span className="room-member-rebel">反贼</span>}
        </div>
        {draft && <div className={cityMember ? "hex-city-pair" : "room-member-hex-line"}>
          {choice ? <HexCardBadge card={choice.card} automatic={choice.automatic} /> : <span className="room-member-state">{choosing && dealt.has(member.id) ? '正在选牌' : !dealt.has(member.id) ? '本轮轮空' : '待准备'}</span>}
          {cityMember && <span className="hex-city-role" data-solo={citySolo}>{citySolo ? '孤立者' : '团队'}
            {citySolo && citySoloBonus != null ? ` +${citySoloBonus}%` : ''}</span>}
        </div>}
        {choice?.predictedDamage != null && <p className="room-member-prediction">预估伤害 {roomDamageNumber.format(choice.predictedDamage)}</p>}
      </div>
      {showMemberActions && member.id !== user.id && <button type="button" className="button quiet room-kick-button"
        aria-label={`将${member.nickname}移出房间`} title="移出房间" aria-haspopup="dialog" disabled={!!pending}
        onClick={() => { clearError(); setKickTarget(member.id) }}>移出</button>}
    </li>
  })}{desktop && Array.from({ length: openSeats }, (_, seat) => <li className="desktop-empty-seat" key={`open-${seat}`}><span><UserRound aria-hidden="true" /></span><p>空位</p></li>)}</ul>
  const leave = <button type="button" className="button quiet room-leave-button" aria-haspopup="dialog" disabled={!!pending}
              onClick={() => { clearError(); setConfirmLeave(true) }}>
              <LogOut aria-hidden="true" />离开房间
            </button>
  const notice = <div className="room-sidebar-footer">{(owner || desktop) && !room.gameflow && notices[collectorStatus] && <p role="status">{notices[collectorStatus]}</p>}{!spectating && !user.riotId && <button className="button quiet" onClick={openSettings}>确认游戏账号</button>}</div>
  const roomActionError = error && !['leave', 'kick', 'draft-start', 'draft-binding', 'farewell'].includes(error.action) && <p className="error room-action-error" role="alert">{error.message}</p>
  const equipped = !spectating && <section className={`room-equipped-card${selected ? ' has-card' : ''}`}>
    <header><h2><Sparkles aria-hidden="true" />我的局外海克斯</h2><span>{selected ? '已锁定' : canChoose ? '待选择' : '待开启'}</span></header>
    {selected ? <><div className="room-equipped-title"><HexEmblem card={selected} /><div><small>{selected.category}</small><h3>{selected.name}</h3></div></div><p>{selected.effect}</p><HexCardAuthor card={selected} /><button className="button quiet" onClick={() => desktop ? setShowRules(true) : setModalOpen(true)}>查看卡牌规则<ArrowUpRight aria-hidden="true" /></button></> : <>
      <p>{canChoose ? '牌已发好，挑选本局的额外玩法。'
        : !owner && myPartyStatus === false ? '回到 LOL 队伍后就能参加选牌。'
        : owner ? (canStart ? '自动选牌没弹出时，可在开局前手动发牌。' : '等待下一局发牌。')
        : '进入英雄选择后，会自动弹出选牌。'}</p>
      {!desktop && canChoose && <button type="button" className="button primary" disabled={!!pending} onClick={() => setModalOpen(true)}><Sparkles aria-hidden="true" />打开选牌</button>}
    </>}
    {requiresTarget(selected) && <p className="room-duel-target">{requiresConsent(selected) ? '已绑定' : '已指定'} {room.members.find(m => m.id === selectedTarget)?.nickname ?? '（队友已离房）'}</p>}
    {canSimulateDraft && <button type="button" className="button secondary room-redeal" onClick={() => startRound(true)} disabled={!!pending}>模拟选牌</button>}
    {canStart && <button type="button" className="button primary" onClick={() => startRound()} disabled={!!pending}><Sparkles aria-hidden="true" />{pending === 'draft-start' ? '正在发牌…' : '手动发牌'}</button>}
    {error?.action === 'draft-start' && <p className="error" role="alert">{error.message}</p>}
  </section>
  const progress = draft && <div className="room-lock-progress"><span>本轮已准备</span><strong>{draft.locked} / {draft.participants}</strong><i style={{ '--progress': `${draft.locked / Math.max(1, draft.participants) * 100}%` }} /></div>
  const result = room.latestGame && <RoomResult key={`${room.code}/${room.latestGame.platformId}/${room.latestGame.gameId}`}
    latestGame={room.latestGame} gameflow={room.gameflow} lowestDamageEffect={user.lowestDamageEffect} />
  const spectatorSeats = <SpectatorSeats spectators={room.spectators ?? []} spectating={spectating} openSeats={openSeats}
    roomCode={room.code} pending={pending} act={act} viewerId={user.id} />
  const spectatorWaiting = <section className="room-awaiting-game"><div className="room-awaiting-symbol"><Eye aria-hidden="true" /></div><h2>你正在观战</h2><p>房间打完后，这里会显示赛果。</p></section>
  const network = <div className="room-studio-network"><RoomNetworkStatus responseMs={siteResponseMs} syncError={syncError} /></div>
  const queuedFarewell = room.farewellQueued && <div className="room-selection-reminder" role="status"><div><Castle aria-hidden="true" /><span>完美谢幕已预约，将在下一局生效。</span></div></div>
  const farewell = owner && !farewellActive && !room.farewellQueued && <button type="button" className="button quiet room-farewell-button"
    aria-haspopup="dialog" disabled={!!pending} onClick={() => { clearError(); setConfirmFarewell(true) }}>
    <Castle aria-hidden="true" />开启完美谢幕
  </button>
  const draftError = error?.action.startsWith('draft-') && error.action !== 'draft-binding' ? error : null

  return <main id="main" className={desktop ? 'desktop-room' : 'frame workspace room-page room-studio'}>
    {desktop ? <>
      <header className="desktop-room-header">
        <div><h1 tabIndex={-1} ref={heading}>开黑房间</h1><p>海克斯大乱斗</p></div>
        {invite}
        {farewell}
        {leave}
      </header>
      <div className="desktop-room-body">
        <div className="desktop-room-center">
          {flow}
          {network}
          <nav className="desktop-room-switch" aria-label="房间视图">
            <button type="button" aria-pressed={roomView === 'prep'} onClick={() => setRoomView('prep')}><Sparkles aria-hidden="true" />备战{canChoose && <i aria-label="待选牌" />}</button>
            <button type="button" aria-pressed={roomView === 'results'} onClick={() => setRoomView('results')}><ChartNoAxesCombined aria-hidden="true" />对局结算</button>
          </nav>
          <div className="desktop-room-content">
            {roomActionError}
            {queuedFarewell}
            {roomView === 'results' ? result || <section className="desktop-room-empty"><ChartNoAxesCombined aria-hidden="true" /><h2>暂无房间战绩</h2><p>打完一局，原始战绩与海克斯结算会显示在这里。</p></section> : <>
              {!canChoose && !showRules && <RoomCityBanner draft={draft} />}
              {canChoose || (showRules && selected) ? <>
                {selected && <button className="button quiet desktop-rules-back" onClick={() => setShowRules(false)}>返回备战</button>}
                <HexDraft room={room} userId={user.id} isOwner={owner} pending={pending} error={draftError} act={act} />
              </> : <section className="desktop-prep-panel">{spectating ? spectatorWaiting : equipped}</section>}
              {notice}
            </>}
          </div>
        </div>
        <aside className="desktop-room-roster" aria-label="房间队伍">
          <header><h2><UsersRound aria-hidden="true" />房间队伍</h2>{memberActions}</header>
          {roster}
          {progress}
          {targets}
          {spectatorSeats}
        </aside>
      </div>
    </> : <>
    <header className="room-studio-heading">
      <div className="room-studio-title">
        <h1 tabIndex={-1} ref={heading}>开黑房间</h1>
        {flow}
      </div>
      {spectatorSeats}
      {network}
    </header>
    <div className="room-studio-grid">
      <aside className="room-sidebar" aria-label="队伍与本局海克斯">
        {equipped}
        <section className="room-team-card"><header><h2><UsersRound aria-hidden="true" />房间队友</h2>{memberActions}</header>
          {invite}
          {targets}
          {roster}
          {openSeats > 0 && <p className="room-open-seats"><Plus aria-hidden="true" />还可邀请 {openSeats} 位好友</p>}
          {progress}
          <footer className="room-team-footer">
            {farewell}
            {leave}
          </footer>
        </section>
        {notice}
      </aside>
      <div className="room-main-stage">
        {queuedFarewell}
        <RoomCityBanner draft={draft} />
        {roomActionError}
        {canChoose && <div className="room-selection-reminder"><div><Sparkles aria-hidden="true" /><span>本轮海克斯还没选，进游戏前记得锁定。</span></div><button className="button primary" onClick={() => setModalOpen(true)}>去选牌</button></div>}
        {result || (spectating ? spectatorWaiting : <section className="room-awaiting-game"><div className="room-awaiting-symbol"><Sparkles aria-hidden="true" /></div><span>准备就绪，再开一局</span><h2>{selected ? '你的海克斯已就位' : '先选好牌，再一起上场'}</h2><p>选人时选海克斯，结束后看伤害。<br />原始数据、局外加成与最终排名会一起出现在这里。</p><div className="room-steps"><span>01 选择英雄与海克斯</span><i /><span>02 完成对局</span><i /><span>03 查看伤害结算</span></div></section>)}
      </div>
    </div>
    </>}
    <dialog ref={leaveDialog} className="room-leave-dialog" aria-labelledby="room-leave-title" aria-describedby="room-leave-description"
      onCancel={event => { event.preventDefault(); if (!pending) setConfirmLeave(false) }}>
      <h2 id="room-leave-title">确定离开房间？</h2>
      <p id="room-leave-description">{spectating ? '离开观众席并返回大厅。' : room.members.length === 1 ? '你是最后一位队友，离开后房间会关闭。'
        : owner ? '离开后，房主会交给另一位队友。' : '离开后，可以用房间码重新加入。'}</p>
      {error?.action === 'leave' && <p className="error" role="alert">{error.message}</p>}
      <div className="room-leave-actions">
        <button type="button" className="button quiet" disabled={!!pending} onClick={() => setConfirmLeave(false)}>取消</button>
        <button type="button" className="button room-confirm-leave" disabled={!!pending} onClick={() => act('leave', '/rooms/leave')}>
          {pending === 'leave' ? '正在离开…' : '确认离开'}
        </button>
      </div>
    </dialog>
    {memberToKick && <dialog ref={kickDialog} className="room-leave-dialog room-kick-dialog" aria-labelledby="room-kick-title" aria-describedby="room-kick-description"
      onCancel={event => { event.preventDefault(); if (!pending) closeKick() }}>
      <h2 id="room-kick-title">将 {memberToKick.nickname} 移出房间？</h2>
      <p id="room-kick-description">对方会返回大厅，仍可凭房间码重新加入。</p>
      {error?.action === 'kick' && <p className="error" role="alert">{error.message}</p>}
      <div className="room-leave-actions">
        <button type="button" className="button quiet" autoFocus disabled={!!pending} onClick={closeKick}>取消</button>
        <button type="button" className="button room-confirm-leave" disabled={!!pending}
          onClick={() => act('kick', '/rooms/kick', { roomCode: room.code, userId: memberToKick.id })}>
          {pending === 'kick' ? '正在移出…' : '确认移出'}
        </button>
      </div>
    </dialog>}
    {owner && confirmFarewell && <dialog ref={farewellDialog} className="room-leave-dialog" aria-labelledby="room-farewell-title"
      aria-describedby="room-farewell-description" onCancel={event => { event.preventDefault(); if (!pending) closeFarewell() }}>
      <h2 id="room-farewell-title">确定开启完美谢幕？</h2>
      <div id="room-farewell-description">
        <p>开启之后本局如果正在进行中也生效，如果已经对局结束那么会从下一局开始生效。</p>
        <p>最后一把打完，把每个人在这个房间打过的伤害算个平均，再按平均伤害排。最后一把也算进去。</p>
      </div>
      {error?.action === 'farewell' && <p className="error" role="alert">{error.message}</p>}
      <div className="room-leave-actions">
        <button type="button" className="button quiet" autoFocus disabled={!!pending} onClick={closeFarewell}>取消</button>
        <button type="button" className="button primary" disabled={!!pending} onClick={enableFarewell}>
          {pending === 'farewell' ? '正在开启…' : '确认开启'}
        </button>
      </div>
    </dialog>}
    {!desktop && !spectating && <DraftDialog open={modalOpen && !confirmFarewell && !incomingBinding && !memberToKick && !!(canChoose || selected)} close={() => setModalOpen(false)}><HexDraft room={room} userId={user.id} isOwner={owner} pending={pending} error={draftError} act={act} /></DraftDialog>}
  </main>
}
