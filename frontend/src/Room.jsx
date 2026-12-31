import { desktop } from './api.js'
import { Fragment, lazy, useEffect, useRef, useState } from 'react'
import { ArrowRight, ArrowUpRight, Castle, Check, ChevronDown, Copy, Crown, Crosshair, Ellipsis, Eye, Flame, Flower2, LogOut, Plus, Radio, Sparkles, Stamp, Swords, UserRoundSearch, UsersRound } from 'lucide-react'
import ThemeIcon from './ThemeIcons.jsx'
import Avatar from './Avatar.jsx'
import MemberActions from './MemberActions.jsx'
import { TeammateAvatar } from './MatchReactions.jsx'
import HexDraft from './HexDraft.jsx'
import { useArchmageGuide } from './ArchmageGuide.jsx'
import { AdventurePanel, RedPacketInbox } from './Adventure.jsx'
import HexCardBadge from './HexCardBadge.jsx'
import { requiresConsent, targetSelectionClosed } from './card-constraints.js'
import GameflowStatus from './GameflowStatus.jsx'
import RoomNetworkStatus from './RoomNetworkStatus.jsx'
import DeferredContent from './DeferredContent.jsx'
import useRoomHistoryData from './useRoomHistoryData.js'
import useSecondsRemaining from './useSecondsRemaining.js'
import { roomAccountMessage } from './room-account-status.js'
import './room.css'
import './room-results.css'

const roomDamageNumber = new Intl.NumberFormat('zh-CN')
const roomTransparencyKey = 'hexofffield.room-transparency'

function readRoomTransparency() {
  try {
    const saved = localStorage.getItem(roomTransparencyKey)
    const value = saved === null ? 40 : Number(saved)
    return Number.isFinite(value) ? Math.min(100, Math.max(0, value)) : 40
  } catch { return 40 }
}

const LatestRoomResult = lazy(() => import('./History.jsx').then(module => ({ default: module.LatestRoomResult })))

function RoomJourney({ room, syncError }) {
  const phase = room.gameflow?.phase
  const stages = [
    ['room', '组队完成'], ['cards', '选海克斯'], ['start', '进入对局'],
    ['battle', '对局进行中'], ['history', '结算复盘'],
  ]
  let active = 0
  if (room.draft && !room.draft.simulation && !room.draft.settled || phase === 'ChampSelect') active = 1
  if (phase === 'GameStart') active = 2
  if (['InProgress', 'InGame', 'Reconnect'].includes(phase)) active = 3
  if (['WaitingForStats', 'PreEndOfGame', 'EndOfGame'].includes(phase)) active = 4
  const connected = !!phase && phase !== 'None' && !syncError
  return <ol className="room-journey" aria-label="本局进度">{stages.map(([icon, label], index) =>
    <li key={label} data-state={connected ? index < active ? 'complete' : index === active ? 'current' : 'waiting' : 'waiting'} aria-current={connected && index === active ? 'step' : undefined}>
      <span className="room-journey-icon">{connected && index < active ? <Check aria-hidden="true" /> : <ThemeIcon name={icon} />}</span><span>{label}</span>
      {index < stages.length - 1 && <span className="room-journey-line" aria-hidden="true"><ArrowRight /></span>}
    </li>)}</ol>
}

const issueLabels = { missing: '未选账号', duplicate: '重复选用', notFound: '账号未找到', clientMismatch: '账号不一致', notInParty: '未入队', unconfirmed: '待核对' }

function RoomDiagnostics({ connection, collectorStatus, members, userId, openSettings }) {
  const issues = members.filter(member => roomAccountMessage(member))
  if (!connection && !issues.length) return null
  const groups = new Map()
  for (const { nickname, identityIssue } of issues) {
    if (!groups.has(identityIssue)) groups.set(identityIssue, [])
    groups.get(identityIssue).push(nickname)
  }
  const download = !desktop && ['offline', 'unpaired'].includes(collectorStatus)
  return <details className="room-diagnostics" data-dismiss-outside>
    <summary>
      {connection && <span><Radio aria-hidden="true" />等待连接 LOL</span>}
      {!!issues.length && <span aria-live="polite"><UserRoundSearch aria-hidden="true" />
        {[...groups].map(([key, names]) => <span key={key}>{names.join('、')} <b>{issueLabels[key]}</b></span>)}
      </span>}
      <ChevronDown aria-hidden="true" />
    </summary>
    {connection && <section aria-label="自动发牌提醒">
      <p>{connection} {download && <a href="/downloads/HexOffField-Collector.cmd" download>下载房主采集器</a>}</p>
      <button type="button" className="button quiet" onClick={openSettings}>检查连接</button>
    </section>}
    {!!issues.length && <section aria-label="房间游戏账号提醒">
      <ul>{issues.map(member => <li key={member.id}><strong>{member.nickname}{member.id === userId ? '（我）' : ''}</strong> {roomAccountMessage(member)}</li>)}</ul>
      <button type="button" className="button quiet" onClick={openSettings}>我的游戏账号</button>
    </section>}
  </details>
}

function RoomResult({ latestGame, gameflow, lowestDamageEffect, viewerId }) {
  const { platformId, gameId } = latestGame
  const { data: game, error, retry } = useRoomHistoryData(`/rooms/matches/${platformId}/${gameId}`, { retryErrors: true })
  const preparing = ['ChampSelect', 'Matchmaking', 'ReadyCheck', 'GameStart'].includes(gameflow?.phase)
  const previous = preparing || (gameflow?.gameId && gameflow.gameId !== gameId)

  return <>
    <section id="room-result-detail" className="room-latest-result" aria-label={previous ? '上一局赛果' : '本局赛果'}>
      <header className="room-detail-heading">
        <h2>{previous ? '上一局战绩' : '最近一局战绩'}</h2>
        <a href="#history">全部战绩<ArrowUpRight aria-hidden="true" /></a>
      </header>
      {error && <p className="error" role="status">{error} 正在自动重试。</p>}
      {!game && !error && <p className="room-result-loading" role="status">正在同步本局赛果…</p>}
      <DeferredContent fallback={game ? <p className="room-result-loading" role="status">正在打开赛果…</p> : null}>
        <LatestRoomResult key={`${platformId}/${gameId}`} game={game} latest={latestGame} viewerId={viewerId} reload={retry} lowestDamageEffect={lowestDamageEffect} />
      </DeferredContent>
    </section>
  </>
}

function DraftDialog({ open, close, children }) {
  const dialog = useRef(null)
  useEffect(() => {
    const element = dialog.current
    if (open && !element.open) { window.dispatchEvent(new Event('room-select-hex')); element.showModal() }
    if (!open && element.open) element.close()
  }, [open])
  return <dialog ref={dialog} className="room-draft-dialog" aria-labelledby="hex-title" onCancel={event => { event.preventDefault(); close() }}>
    {children}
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

const targetStyles = {
  consorts: [Crown, '皇帝', '妃子'],
  prophecy: [Crosshair, '预言者', '看好的队友'],
  undercover: [Eye, '卧底', '接头人'],
  duel: [Swords, '挑战者', '对手'],
  twin: [Flower2, '已绑定', '已绑定'],
  hatred: [Flame, '施放者', '被封印'],
  imperialBrand: [Stamp, '君主', '臣子'],
  rebelHunt: [Crosshair, '讨伐者', '反贼'],
}

function TargetPlayer({ member, role }) {
  const name = member?.nickname ?? '已离房'
  return <div className="target-player">
    {member && <Avatar person={member} />}
    <div><strong title={name}>{name}</strong>{role && <small>{role}</small>}</div>
  </div>
}

function TargetLink({ from, to, name, variant, response }) {
  const [Icon, sourceRole, targetRole] = targetStyles[variant] ?? [Crosshair, '发起者', '目标']
  return <li className="room-target-link" data-variant={variant} data-closed={response && response !== '等待回应'}>
    <TargetPlayer member={from} role={response ? '发起邀请' : sourceRole} />
    <div className="target-emblem" title={name}>
      <Icon aria-hidden="true" />
      <span>{variant === 'imperialBrand' ? '臣子烙印' : name}</span>
    </div>
    <TargetPlayer member={to} role={response || targetRole} />
  </li>
}

function RoomTargets({ members, selections, invite, adventure }) {
  const byId = new Map(members.map(member => [member.id, member]))
  const targets = [...selections.values()].filter(choice => {
    if (choice.targetUserId == null) return false
    if (!requiresConsent(choice.card)) return true
    const partner = selections.get(choice.targetUserId)
    return !requiresConsent(partner?.card) || partner.targetUserId !== choice.userId || choice.userId < partner.userId
  })
  if (!invite && !targets.length) return null

  return <section className="room-targets" aria-label="本轮指定关系">
    <ul>
      {invite && <TargetLink from={byId.get(invite.senderId)} to={byId.get(invite.targetId)} name="双生花" variant="twin"
        response={invite.declined ? '已拒绝' : invite.expired ? '已超时' : '等待回应'} />}
      {targets.map(({ userId, targetUserId, card }) => (
        <Fragment key={userId}>
          <TargetLink from={byId.get(userId)} to={byId.get(targetUserId)} name={card.name} variant={card.rule?.variant} />
          {card.rule?.variant === 'consorts' && adventure?.secondTargets?.[userId] && <TargetLink from={byId.get(userId)} to={byId.get(adventure.secondTargets[userId])} name={card.name} variant="consorts" />}
        </Fragment>
      ))}
    </ul>
  </section>
}

function SpectatorSeats({ spectators, spectating, owner, openSeats, roomCode, pending, act, viewerId }) {
  async function changeSeat(event) {
    const menu = event.currentTarget.closest('details')
    const action = spectating ? 'seat' : 'spectate'
    if (await act(action, `/rooms/${action}`, { code: roomCode })) menu.open = false
  }
  return <section className="room-spectators" aria-labelledby="spectator-title">
    <div className="room-spectator-heading">
      <h2 id="spectator-title"><Eye aria-hidden="true" />观战席 <span>{spectators.length}</span></h2>
      {!owner && <button type="button" className="button primary room-seat-button"
        disabled={(spectating && openSeats === 0) || !!pending} onClick={changeSeat}>
        {spectating ? (pending === 'seat' ? '正在加入…' : openSeats ? '加入对战席' : '对战席已满')
          : (pending === 'spectate' ? '正在切换…' : '进入观战席')}
      </button>}
    </div>
    {owner && <p className="room-spectator-empty">房主需先转让房主身份才能观战。</p>}
    {spectators.length > 0 ? <ul className="room-spectator-list">
      {spectators.map(person => <li key={person.id} data-self={person.id === viewerId || undefined}>
        <Avatar person={person} /><span>{person.nickname}</span>
        {person.id === viewerId && <small>观战中</small>}
      </li>)}
    </ul> : <p className="room-spectator-empty">暂无观众</p>}
  </section>
}

function PartyStatus({ inMatch, joined, verified, issue }) {
  const status = issue ? 'issue' : inMatch ? 'playing' : !verified ? 'unverified' : joined == null ? 'pending' : joined ? 'joined' : 'away'
  const label = issue || { playing: '对局中', joined: '已进 LOL 队伍', away: '未进 LOL 队伍', pending: '队伍待同步', unverified: '尚未核对游戏账号' }[status]
  return <span className="room-member-party" data-ready={status === 'playing' || status === 'joined'} title={label} aria-label={label}><span>{label}</span></span>
}

export default function Room({ room, user, pending, error: actionError, syncError, siteResponseMs, act, heading, collectorStatus, openSettings, clearError, incomingBinding, openFriends }) {
  const [copyStatus, setCopyStatus] = useState('')
  const [roomTransparency, setRoomTransparency] = useState(readRoomTransparency)
  const [modalOpen, setModalOpen] = useState(false)
  const [packetSender, setPacketSender] = useState(null)
  const [dismissed, setDismissed] = useState(null)
  const [confirmLeave, setConfirmLeave] = useState(false)
  const [confirmFarewell, setConfirmFarewell] = useState(false)
  const farewellDialog = useRef(null)
  const [memberAction, setMemberAction] = useState(null)
  const memberDialog = useRef(null)
  const codeRef = useRef(null)
  const leaveDialog = useRef(null)
  const lastOpenedRound = useRef(null)
  const lastClosedInvite = useRef(null)
  const draft = room.draft?.simulation ? null : room.draft
  const spectating = room.spectating === true
  const error = actionError?.roundId == null || actionError.roundId === draft?.id ? actionError : null
  const choosing = !!draft && draft.locked < draft.participants
  const selections = new Map(draft?.selections?.map(selection => [selection.userId, selection]))
  const selected = spectating ? null : selections.get(user.id)?.card
  const canChoose = !spectating && !!draft?.options?.length && !selected && choosing
  const bindingInvite = !targetSelectionClosed(room.gameflow?.phase) ? draft?.bindingInvite : null
  const endedInviteId = draft?.bindingInvite && (draft.bindingInvite.declined || draft.bindingInvite.expired || targetSelectionClosed(room.gameflow?.phase))
    && [draft.bindingInvite.senderId, draft.bindingInvite.targetId].includes(user.id) ? draft.bindingInvite.id : null
  const dealt = new Set(draft?.dealtUserIds)
  const citySoloId = draft?.city === 'dormVsSolo' ? draft.citySoloUserId : null
  const citySoloBonus = draft?.citySoloBonusPercent
  const owner = user.id === room.ownerId
  const openSeats = room.capacity - room.members.length
  const knownParty = room.members.some(member => member.inLolParty != null)
  const inParty = room.members.filter(member => member.inLolParty === true).length
  const spectators = room.spectators ?? []
  const canManageMembers = owner && room.canKickMembers && !incomingBinding && (room.members.length > 1 || spectators.length > 0)
  const teammates = canManageMembers ? room.members.filter(member => member.id !== user.id) : []
  const managedMember = canManageMembers && memberAction && (memberAction.spectator ? spectators : teammates)
    .find(member => member.id === memberAction.id)
  const transferring = memberAction?.action === 'transfer-owner'
  function requestMemberAction(action) {
    clearError()
    setMemberAction(action)
  }
  const canStart = owner && !choosing && !draft?.prepared && !targetSelectionClosed(room.gameflow?.phase)
  const farewellActive = room.farewellActive || (draft?.city === 'perfectFarewell' && !draft.settled)
  const notices = { unpaired: desktop ? '确认游戏账号后，即可自动同步对局。' : '同局队友开着桌面版，就能同步战绩。全员用网页时，由房主启动采集器。', offline: '暂时连不上游戏客户端，恢复后会继续同步。', waitingForLol: '等待国服 LOL 客户端登录。', accountMismatch: '当前 LOL 账号与所选账号不同，请到个人中心切换。', identityConflict: '请检查游戏昵称和标签。' }
  useEffect(() => {
    if (!confirmLeave && !managedMember && canChoose && lastOpenedRound.current !== draft.id) {
      lastOpenedRound.current = draft.id
      setModalOpen(true)
    }
  }, [confirmLeave, canChoose, draft?.id, managedMember?.id])
  useEffect(() => {
    if (!confirmLeave && !managedMember && canChoose && endedInviteId != null && lastClosedInvite.current !== endedInviteId) {
      lastClosedInvite.current = endedInviteId
      setModalOpen(true)
    }
  }, [canChoose, confirmLeave, endedInviteId, managedMember?.id])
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
    if (selected) setModalOpen(false)
  }, [selected?.id, draft?.id])
  useEffect(() => {
    if (memberAction && !managedMember) setMemberAction(null)
  }, [memberAction, managedMember])
  useEffect(() => {
    if (managedMember?.id == null) return
    const element = memberDialog.current
    element.showModal()
    return () => element.close()
  }, [managedMember?.id])
  function closeMemberDialog() { clearError(); setMemberAction(null) }
  async function confirmMemberAction() {
    const { action, id } = memberAction
    if (await act(action, `/rooms/${action}`, { roomCode: room.code, userId: id })) setMemberAction(null)
  }
  async function copy() {
    try { await navigator.clipboard.writeText(room.code); setCopyStatus('已复制') }
    catch { codeRef.current?.select(); setCopyStatus('已选中，请手动复制') }
  }
  function closeFarewell() { clearError(); setConfirmFarewell(false) }
  async function enableFarewell() {
    if (await act('farewell', '/rooms/cities/perfect-farewell', { roomCode: room.code, confirmed: true })) closeFarewell()
  }
  function startRound() {
    void act('draft-start', '/rooms/draft/start', { roomCode: room.code, previousRoundId: room.draft?.id ?? null, manual: true })
  }

  const flow = <GameflowStatus gameflow={room.gameflow} latestGame={room.latestGame} syncError={syncError}
        partyCount={knownParty ? inParty : null} memberCount={room.members.length} />
  const invite = <div className="room-invite"><div><label htmlFor="room-code">房间码</label><input id="room-code" ref={codeRef} value={room.code} readOnly /></div><button className="button quiet icon-button" type="button" onClick={copy} aria-label="复制房间码" title="复制房间码">{copyStatus === '已复制' ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}</button><span className="visually-hidden" role="status">{copyStatus}</span></div>
  const targets = <RoomTargets members={room.members} selections={selections} invite={bindingInvite} adventure={draft?.adventure} />
  const roster = <ul id="room-member-rows" className="room-member-rows">{room.members.map(member => {
    const choice = selections.get(member.id)
    const cityMember = citySoloId != null && dealt.has(member.id)
    const citySolo = cityMember && member.id === citySoloId
    const partyStatus = syncError ? null : member.inLolParty
    return <li key={member.id} data-self={member.id === user.id || undefined}>
      <div className="room-member-avatar-wrap" data-member-id={member.id}>
      {member.id === room.ownerId && <span className="room-member-owner" title="房主"><Crown aria-hidden="true" /><span className="visually-hidden">房主</span></span>}
      {member.id === user.id ? <Avatar person={member} /> :
        <TeammateAvatar key={`${room.latestGame?.platformId}/${room.latestGame?.gameId}`} member={member}
          room={room} pending={pending} act={act} error={error} />}
      </div>
      <div className="room-member-info">
        <div className="room-member-heading">
          <strong title={member.nickname}>{member.nickname}</strong>
          {member.id === user.id && <small className="room-self-label">我</small>}
          <span className="room-member-meta">
            <PartyStatus inMatch={!syncError && member.inMatch} joined={partyStatus} verified={member.identityVerified !== false} issue={roomAccountMessage(member)} />
          </span>
          {!draft?.settled && draft?.rebelUserId === member.id && <span className="room-member-rebel">反贼</span>}
        </div>
        {draft && <div className="room-member-hex-line">
          {choice ? <HexCardBadge card={choice.card} /> : <span className="room-member-state">{choosing && dealt.has(member.id) ? '正在选牌' : !dealt.has(member.id) ? '本轮轮空' : '待准备'}</span>}
        </div>}
        {cityMember && <span className="room-member-city-role" data-solo={citySolo}>{citySolo ? '孤立者' : '团队'}
          {citySolo && citySoloBonus != null ? ` +${citySoloBonus}%` : ''}</span>}
        {choice?.predictedDamage != null && <p className="room-member-prediction">预估伤害 {roomDamageNumber.format(choice.predictedDamage)}</p>}
      </div>
    </li>
  })}{Array.from({ length: openSeats }, (_, index) => <li className="room-member-seat is-empty" key={`empty-${index}`} aria-label="空席位">
    <button type="button" className="room-empty-seat-button" disabled={!!pending} onClick={() => spectating ? act('seat', '/rooms/seat', { code: room.code }) : openFriends()} aria-label={spectating ? '加入对战席' : '邀请好友'}><span className="room-empty-avatar" aria-hidden="true"><Plus /></span><strong>{spectating ? '加入对战席' : '邀请好友'}</strong></button>
  </li>)}</ul>
  const leave = <button type="button" className="button quiet room-leave-button" aria-label="离开房间" title="离开房间" aria-haspopup="dialog" disabled={!!pending}
              onClick={() => { clearError(); setConfirmLeave(true) }}>
              <LogOut aria-hidden="true" /><span>离开房间</span>
            </button>
  const notice = <details className="room-sidebar-footer"><summary>同步帮助</summary>{(owner || desktop) && !room.gameflow && notices[collectorStatus] && <p role="status">{notices[collectorStatus]}</p>}{!spectating && !user.riotId && <button className="button quiet" onClick={openSettings}>确认游戏账号</button>}</details>
  const roomActionError = error && !['leave', 'kick', 'transfer-owner', 'draft-start', 'draft-binding', 'farewell', 'reaction'].includes(error.action) && <p className="error room-action-error" role="alert">{error.message}</p>
  const progress = draft && <div className="room-lock-progress"><span>本轮已准备</span><strong>{draft.locked} / {draft.participants}</strong><i style={{ '--progress': `${draft.locked / Math.max(1, draft.participants) * 100}%` }} /></div>
  const result = room.latestGame && <RoomResult key={`${room.code}/${room.latestGame.platformId}/${room.latestGame.gameId}`}
    latestGame={room.latestGame} viewerId={user.id} gameflow={room.gameflow} lowestDamageEffect={user.lowestDamageEffect} />
  const spectatorSeats = <SpectatorSeats spectators={spectators} owner={owner} spectating={spectating} openSeats={openSeats}
    roomCode={room.code} pending={pending} act={act} viewerId={user.id} />
  const spectatorWaiting = <section className="room-awaiting-game"><div className="room-awaiting-symbol"><Eye aria-hidden="true" /></div><h2>你正在观战</h2><p>房间打完后，这里会显示赛果。</p></section>
  const network = <div className="room-studio-network"><RoomNetworkStatus responseMs={siteResponseMs} syncError={syncError} /></div>
  const farewellMessage = room.farewellActive ? '完美谢幕已开启，这一局打完就按原始平均伤害排名。'
    : room.farewellQueued ? '完美谢幕已预约，下一局生效。' : null
  const farewell = owner && !farewellActive && !room.farewellQueued && <button type="button" className="button quiet room-farewell-button"
    aria-haspopup="dialog" disabled={!!pending} onClick={() => { clearError(); setConfirmFarewell(true) }}>
    <Castle aria-hidden="true" />开启完美谢幕
  </button>
  const draftError = error?.action.startsWith('draft-') && error.action !== 'draft-binding' ? error : null

  const draftVisible = modalOpen && !confirmLeave && !confirmFarewell && !incomingBinding && !managedMember && !!(canChoose || selected)
  const archmage = useArchmageGuide(room, user.id, syncError)
  const banquet = { dismissed, setDismissed, error, blocked: !!(incomingBinding || confirmLeave || confirmFarewell || managedMember || packetSender != null) }

  return <main id="main" className="frame workspace room-page room-studio">
    <h1 className="visually-hidden" tabIndex={-1} ref={heading}>开黑房间</h1>
    <div className="room-studio-grid" style={{ '--room-panel-opacity': `${100 - roomTransparency}%`, '--room-panel-blur': `${(100 - roomTransparency) * .16}px` }}>
      <section className="room-team-card" data-compact aria-label="开黑队伍">
        <header>
          {flow}{invite}
          {canManageMembers
            ? <MemberActions teammates={teammates} spectators={spectators} capacity={room.capacity} pending={pending} onAction={requestMemberAction} />
            : <span className="room-member-count">{room.members.length} / {room.capacity}</span>}
          <div className="room-header-status">
            <details data-dismiss-outside className="room-header-spectators">
              <summary><Eye aria-hidden="true" /><span>观战席</span><span>{room.spectators?.length ?? 0}</span></summary>
              {spectatorSeats}
            </details>
            {network}
          </div>
          <div className="room-team-command-actions">
            {!spectating && <button className="button secondary" onClick={() => openFriends()}><UsersRound aria-hidden="true" />邀请好友</button>}
            <details data-dismiss-outside className="room-options"><summary aria-label="房间更多操作"><Ellipsis aria-hidden="true" /></summary><div>
            <label className="room-transparency-control">
              <span>面板透明度<output>{roomTransparency}%</output></span>
              <input type="range" min="0" max="100" step="1" value={roomTransparency} aria-label="房间面板透明度"
                aria-valuetext={`背景透出 ${roomTransparency}%`} style={{ '--range-progress': `${roomTransparency}%` }}
                onChange={event => {
                  const value = Number(event.target.value)
                  setRoomTransparency(value)
                  try { localStorage.setItem(roomTransparencyKey, String(value)) } catch { /* Apply for this session. */ }
                }} />
              <span className="room-transparency-ends"><span>清晰</span><span>通透</span></span>
            </label>
            {owner && <RoomRules key={room.code} code={room.code}/>}
            {farewell}{notice}
            </div></details>
            {canStart && <button type="button" className="button primary" onClick={() => startRound()} disabled={!!pending}><ThemeIcon name="cards" />{pending === 'draft-start' ? '正在发牌…' : '手动发牌'}</button>}
            {canChoose && <button type="button" className="button primary" onClick={() => setModalOpen(true)}>选择海克斯</button>}{leave}</div>
        </header>
        {choosing && <div className="room-team-flow">{progress}</div>}
        {targets}
        <AdventurePanel room={room} userId={user.id} act={act} pending={pending} error={error} onPacket={setPacketSender} banquet={banquet} visible={!draftVisible} />
        {roster}
        <RoomJourney room={room} syncError={syncError} />
      </section>
      <div className="room-session-notices">
        {!draftVisible && archmage}
        <RoomDiagnostics connection={owner && !syncError && !room.gameflow && !choosing && notices[collectorStatus]}
          collectorStatus={collectorStatus} members={room.members} userId={user.id} openSettings={openSettings} />
        {farewellMessage && <div className="room-selection-reminder" role="status"><div><Castle aria-hidden="true" /><span>{farewellMessage}</span></div></div>}
        {roomActionError}
        {error?.action === 'draft-start' && <p className="error" role="alert">{error.message}</p>}
        {canChoose && <div className="room-selection-reminder"><div><Sparkles aria-hidden="true" /><span>本轮海克斯还没选，进游戏前记得锁定。</span></div><button className="button primary" onClick={() => setModalOpen(true)}>去选牌</button></div>}
      </div>
      <div className="room-session-layout">
        {result || (spectating ? spectatorWaiting : <section className="room-awaiting-game"><div className="room-awaiting-symbol"><ThemeIcon name="room" /></div><h2>{selected ? '你的海克斯已就位' : '先选好牌，再一起上场'}</h2><p>对局结束后，这里会显示大家的伤害与排名。</p></section>)}
      </div>
    </div>
    <dialog ref={leaveDialog} className="room-leave-dialog" aria-labelledby="room-leave-title" aria-describedby="room-leave-description"
      onCancel={event => { event.preventDefault(); if (!pending) setConfirmLeave(false) }}>
      <h2 id="room-leave-title">确定离开房间？</h2>
      <p id="room-leave-description">{spectating ? '离开观战席并返回大厅。' : room.members.length === 1 ? '你是最后一位队友，离开后房间会关闭。'
        : owner ? '离开后，房主会交给另一位队友。' : '离开后，可以用房间码重新加入。'}</p>
      {error?.action === 'leave' && <p className="error" role="alert">{error.message}</p>}
      <div className="room-leave-actions">
        <button type="button" className="button quiet" disabled={!!pending} onClick={() => setConfirmLeave(false)}>取消</button>
        <button type="button" className="button room-confirm-leave" disabled={!!pending} onClick={() => act('leave', '/rooms/leave')}>
          {pending === 'leave' ? '正在离开…' : '确认离开'}
        </button>
      </div>
    </dialog>
    {managedMember && <dialog ref={memberDialog} className="room-leave-dialog room-kick-dialog" aria-labelledby="room-member-title" aria-describedby="room-member-description"
      onCancel={event => { event.preventDefault(); if (!pending) closeMemberDialog() }}>
      <div className="room-kick-identity"><Avatar person={managedMember} /><h2 id="room-member-title">
        {transferring ? `将房主转让给 ${managedMember.nickname}？` : `将${memberAction.spectator ? '观众' : '队员'} ${managedMember.nickname} 移出房间？`}
      </h2></div>
      <p id="room-member-description">{transferring ? '你将留在对战席，房间管理权限交给对方。' : '对方会回到大厅，之后仍可凭房间码加入。'}</p>
      {error?.action === memberAction.action && <p className="error" role="alert">{error.message}</p>}
      <div className="room-leave-actions">
        <button type="button" className="button quiet" autoFocus disabled={!!pending} onClick={closeMemberDialog}>取消</button>
        <button type="button" className={transferring ? 'button primary' : 'button room-confirm-leave'} disabled={!!pending} onClick={confirmMemberAction}>
          {transferring ? (pending === 'transfer-owner' ? '正在转让…' : '确认转让') : (pending === 'kick' ? '正在移出…' : '确认移出')}
        </button>
      </div>
    </dialog>}
    {owner && confirmFarewell && <dialog ref={farewellDialog} className="room-leave-dialog" aria-labelledby="room-farewell-title"
      aria-describedby="room-farewell-description" onCancel={event => { event.preventDefault(); if (!pending) closeFarewell() }}>
      <h2 id="room-farewell-title">确定开启完美谢幕？</h2>
      <div id="room-farewell-description">
        <p>正在打就这把生效，已经打完就约下一把。</p>
        <p>打完后，每个人把自己在这个房间打过的全部有效对局原始伤害算个平均，再进行排名。这把也算，局外海克斯加成不计入平均。</p>
      </div>
      {error?.action === 'farewell' && <p className="error" role="alert">{error.message}</p>}
      <div className="room-leave-actions">
        <button type="button" className="button quiet" autoFocus disabled={!!pending} onClick={closeFarewell}>取消</button>
        <button type="button" className="button primary" disabled={!!pending} onClick={enableFarewell}>
          {pending === 'farewell' ? '正在开启…' : '确认开启'}
        </button>
      </div>
    </dialog>}
    {!spectating && <DraftDialog open={draftVisible} close={() => setModalOpen(false)}>
      {draftVisible && archmage}
      <HexDraft room={room} userId={user.id} isOwner={owner} pending={pending} error={draftError} act={act} visible={draftVisible} onPacket={setPacketSender} banquet={banquet} onClose={() => setModalOpen(false)} />
    </DraftDialog>}
    {!spectating && <RedPacketInbox key={draft?.id} room={room} userId={user.id} senderId={packetSender} select={setPacketSender}
      onClose={() => setPacketSender(null)} blocked={!!(incomingBinding || confirmLeave || confirmFarewell || managedMember)}
      pending={pending} error={error} act={act} />}
  </main>
}
import RoomRules from './RoomRules.jsx'
