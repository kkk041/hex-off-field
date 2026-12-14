import { desktop } from './api.js'
import { useEffect, useRef, useState } from 'react'
import { ArrowUpRight, Castle, ChartNoAxesCombined, Check, Copy, LogOut, Plus, Sparkles, UserMinus, UserRound, UsersRound, X } from 'lucide-react'
import Avatar from './Avatar.jsx'
import HexDraft from './HexDraft.jsx'
import HexEmblem from './HexEmblem.jsx'
import HexCardAuthor from './HexCardAuthor.jsx'
import HexCardBadge from './HexCardBadge.jsx'
import { appliesImperialBrand, requiresConsent, requiresTarget, targetSelectionClosed } from './card-constraints.js'
import GameflowStatus from './GameflowStatus.jsx'
import { cityEvents, cityRuleDetail, isolatedCityComparison } from './city-events.js'
import { LatestRoomResult } from './History.jsx'
import './room.css'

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

export function BindingInviteDialog({ invite, roundId, sender, pending, error, act }) {
  const dialog = useRef(null)
  useEffect(() => {
    const element = dialog.current
    element.showModal()
    return () => element.close()
  }, [])

  function respond(accept) {
    void act('draft-binding', '/rooms/draft/binding', { roundId, inviteId: invite.id, accept })
  }

  return <dialog ref={dialog} className="identity-dialog" aria-labelledby="binding-invite-title"
    aria-describedby="binding-invite-effect" onCancel={event => event.preventDefault()}>
    <div className="identity-content">
      <h2 id="binding-invite-title">{sender}邀请你绑定</h2>
      <p id="binding-invite-effect">接受后，你们都会锁定「双生花」，已选的牌会被替换。双方按伤害均值结算。若均值为房间最低（含并列），两人各受双倍惩罚。拒绝后可继续自己选牌。</p>
      {error?.action === 'draft-binding' && <p className="error" role="alert">{error.message}</p>}
      <div className="identity-actions">
        <button type="button" className="button quiet" disabled={!!pending} onClick={() => respond(false)}>拒绝</button>
        <button type="button" className="button primary" disabled={!!pending} onClick={() => respond(true)}>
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

function RoomTargets({ members, selections, invite }) {
  const names = new Map(members.map(member => [member.id, member.nickname]))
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
      {invite && <li>
        <strong>双生花 <span>{invite.declined ? '已拒绝' : invite.expired ? '已超时' : '等待回应'}</span></strong>
        <p>{names.get(invite.senderId)} 邀请 {names.get(invite.targetId)}</p>
      </li>}
      {targets.map(({ userId, targetUserId, card }) => <li key={userId}>
        <strong>{card.name} {requiresConsent(card) && <span>已绑定</span>}</strong>
        <p>{appliesImperialBrand(card)
          ? `${names.get(userId)} 给 ${names.get(targetUserId) ?? '已离房的队友'} 打上了臣子烙印`
          : `${names.get(userId)} ${requiresConsent(card) ? '与' : '指定'} ${names.get(targetUserId) ?? '（已离房）'}`}</p>
      </li>)}
    </ul>
  </section>
}

function RoomCityBanner({ draft }) {
  const city = cityEvents[draft?.city]
  const bonus = draft?.citySoloBonusPercent
  const label = draft?.settled ? '上一局城邦' : '本局城邦'
  const roundLabel = draft?.settled ? '上一局' : '本局'
  const title = city?.name ?? (draft ? '未触发' : '待抽取')
  let detail = draft ? `${roundLabel}按普通海克斯规则结算。` : '选牌开始时将抽取本局城邦。'
  if (city) detail = `${city.effect} ${cityRuleDetail(city, draft.cityDamageCapPercent)}`
  if (bonus != null) {
    detail = draft.settled ? `上一局孤立者按当时的规则获得了 ${bonus}% 伤害加成。`
      : `本局孤立者的伤害加成是 ${bonus}%。${isolatedCityComparison}`
  }
  return <section className="room-round-city" data-triggered={!!city} aria-label={label} aria-live="polite">
    <span className="room-round-city-icon"><Castle aria-hidden="true" /></span>
    <div>
      <h2><span>{label}</span><strong>{title}</strong></h2>
      <p>{detail}</p>
    </div>
  </section>
}

function PartyStatus({ joined, verified }) {
  const status = !verified ? 'unverified' : joined == null ? 'pending' : joined ? 'joined' : 'away'
  const label = { joined: '已进 LOL 队伍', away: '未进 LOL 队伍', pending: '队伍待同步', unverified: '游戏账号待确认' }[status]
  return <span className="room-member-party" data-ready={status === 'joined'}>{label}</span>
}

export default function Room({ room, user, pending, error, syncError, act, heading, collectorStatus, openSettings, clearError, incomingBinding, simulationEnabled }) {
  const [copyStatus, setCopyStatus] = useState('')
  const [modalOpen, setModalOpen] = useState(false)
  const [roomView, setRoomView] = useState('prep')
  const [showRules, setShowRules] = useState(false)
  const [confirmLeave, setConfirmLeave] = useState(false)
  const [kickTarget, setKickTarget] = useState(null)
  const kickDialog = useRef(null)
  const codeRef = useRef(null)
  const leaveDialog = useRef(null)
  const lastOpenedRound = useRef(null)
  const lastClosedInvite = useRef(null)
  const latestSeen = useRef(room.latestGame?.gameId)
  const draft = room.draft
  const choosing = !!draft && draft.locked < draft.participants
  const selections = new Map(draft?.selections?.map(selection => [selection.userId, selection]))
  const selected = selections.get(user.id)?.card
  const canChoose = !!draft?.options?.length && !selected && choosing
  const bindingInvite = !targetSelectionClosed(room.gameflow?.phase) ? draft?.bindingInvite : null
  const endedInviteId = draft?.bindingInvite && (draft.bindingInvite.declined || draft.bindingInvite.expired)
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
  const memberToKick = owner && !incomingBinding ? room.members.find(member => member.id === kickTarget) : null
  const canStart = owner && !choosing && !waitingForParty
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
    setShowRules(false)
    if (selected) setModalOpen(false)
  }, [selected?.id, draft?.id])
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
  function startRound(simulation = false) {
    void act('draft-start', '/rooms/draft/start', { roomCode: room.code, previousRoundId: draft?.id ?? null, simulation })
  }

  const flow = <GameflowStatus compact={desktop} gameflow={room.gameflow} latestGame={room.latestGame} syncError={syncError}
        partyCount={knownParty ? inParty : null} memberCount={room.members.length} />
  const invite = <div className="room-invite"><div><label htmlFor="room-code">邀请房间码</label><input id="room-code" ref={codeRef} value={room.code} readOnly /></div><button className="button quiet icon-button" type="button" onClick={copy} aria-label="复制房间码" title="复制房间码">{copyStatus === '已复制' ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}</button><span className="visually-hidden" role="status">{copyStatus}</span></div>
  const targets = <RoomTargets members={room.members} selections={selections} invite={bindingInvite} />
  const roster = <ul className="room-member-rows">{room.members.map(member => {
    const choice = selections.get(member.id)
    const cityMember = citySoloId != null && dealt.has(member.id)
    const citySolo = cityMember && member.id === citySoloId
    const partyStatus = syncError ? null : member.inLolParty
    return <li key={member.id}>
      <Avatar person={member} />
      <div className="room-member-info">
        <div className="room-member-heading">
          <strong>{member.nickname}{member.id === user.id && <small>我</small>}</strong>
          <span className="room-member-role">{member.id === room.ownerId ? '房主' : '队友'}</span>
          {!draft?.settled && draft?.rebelUserId === member.id && <span className="room-member-rebel">反贼</span>}
        </div>
        <PartyStatus joined={partyStatus} verified={member.identityVerified !== false} />
        {draft && <div className={cityMember ? "hex-city-pair" : "room-member-hex-line"}>
          {choice ? <HexCardBadge card={choice.card} automatic={choice.automatic} /> : <span className="room-member-state">{choosing && dealt.has(member.id) ? '正在选牌' : !dealt.has(member.id) ? '本轮轮空' : '待准备'}</span>}
          {cityMember && <span className="hex-city-role" data-solo={citySolo}>{citySolo ? '孤立者' : '团队'}
            {citySolo && citySoloBonus != null ? ` +${citySoloBonus}%` : ''}</span>}
        </div>}
      </div>
      {owner && room.canKickMembers && member.id !== user.id && <button type="button" className="button quiet icon-button room-kick-button"
        aria-label={`将${member.nickname}移出房间`} title="移出房间" aria-haspopup="dialog" disabled={!!pending}
        onClick={() => { clearError(); setKickTarget(member.id) }}><UserMinus aria-hidden="true" /></button>}
    </li>
  })}{desktop && Array.from({ length: openSeats }, (_, seat) => <li className="desktop-empty-seat" key={`open-${seat}`}><span><UserRound aria-hidden="true" /></span><p>空位</p></li>)}</ul>
  const leave = <button type="button" className="button quiet room-leave-button" aria-haspopup="dialog" disabled={!!pending}
              onClick={() => { clearError(); setConfirmLeave(true) }}>
              <LogOut aria-hidden="true" />离开房间
            </button>
  const notice = <div className="room-sidebar-footer">{(owner || desktop) && !room.gameflow && notices[collectorStatus] && <p role="status">{notices[collectorStatus]}</p>}{!user.riotId && <button className="button quiet" onClick={openSettings}>确认游戏账号</button>}</div>
  const actionError = error && !['leave', 'kick', 'draft-binding'].includes(error.action) && <p className="error room-action-error" role="alert">{error.message}</p>
  const equipped = <section className={`room-equipped-card${selected ? ' has-card' : ''}`}>
          <header><h2><Sparkles aria-hidden="true" />我的局外海克斯</h2><span>{selected ? '已锁定' : canChoose ? '待选择' : '待开启'}</span></header>
          {selected ? <><div className="room-equipped-title"><HexEmblem card={selected} /><div><small>{selected.category}</small><h3>{selected.name}</h3></div></div><p>{selected.effect}</p><HexCardAuthor card={selected} /><button className="button quiet" onClick={() => desktop ? setShowRules(true) : setModalOpen(true)}>查看卡牌规则<ArrowUpRight aria-hidden="true" /></button></> : <>
            {!owner && myPartyStatus === false && !canChoose ? <p>回到 LOL 队伍后就能参加选牌。</p> : <>
              <p>{canChoose ? '牌已发好，挑选本局的额外玩法。' : waitingForParty ? '在 LOL 里组队，名单同步后就能发牌。' : desktop ? '进入选人后，三张海克斯会出现在这里。' : '进入英雄选择后，会自动弹出选牌。也可以提前准备。'}</p>
              {(!desktop || canStart) && <button className="button primary" disabled={!!pending || (!canChoose && !canStart)} onClick={canChoose ? () => setModalOpen(true) : () => startRound()}><Sparkles aria-hidden="true" />{canChoose ? '打开选牌' : waitingForParty ? '等待 LOL 队伍' : owner ? '提前选牌' : '等待房主进入选人'}</button>}
            </>}
          </>}
          {requiresTarget(selected) && <p className="room-duel-target">{requiresConsent(selected) ? '已绑定' : '已指定'} {room.members.find(m => m.id === selectedTarget)?.nickname ?? '（队友已离房）'}</p>}
          {canSimulateDraft && <button type="button" className="button secondary room-redeal" onClick={() => startRound(true)} disabled={!!pending}>模拟选牌</button>}
          {selected && canStart && <button className="button secondary room-redeal" onClick={() => startRound()} disabled={!!pending}>{pending === 'draft-start' ? '正在发牌…' : '重新开启一轮选牌'}</button>}
        </section>
  const progress = draft && <div className="room-lock-progress"><span>本轮已准备</span><strong>{draft.locked} / {draft.participants}</strong><i style={{ '--progress': `${draft.locked / Math.max(1, draft.participants) * 100}%` }} /></div>
  const result = room.latestGame && <LatestRoomResult key={room.code} roomCode={room.code} latestGame={room.latestGame} gameflow={room.gameflow} />

  return <main id="main" className={desktop ? 'desktop-room' : 'frame workspace room-page room-studio'}>
    {desktop ? <>
      <header className="desktop-room-header">
        <div><h1 tabIndex={-1} ref={heading}>开黑房间</h1><p>海克斯大乱斗</p></div>
        {invite}
        {leave}
      </header>
      <div className="desktop-room-body">
        <div className="desktop-room-center">
          {flow}
          <nav className="desktop-room-switch" aria-label="房间视图">
            <button type="button" aria-pressed={roomView === 'prep'} onClick={() => setRoomView('prep')}><Sparkles aria-hidden="true" />备战{canChoose && <i aria-label="待选牌" />}</button>
            <button type="button" aria-pressed={roomView === 'results'} onClick={() => setRoomView('results')}><ChartNoAxesCombined aria-hidden="true" />对局结算</button>
          </nav>
          <div className="desktop-room-content">
            {actionError}
            {roomView === 'results' ? result || <section className="desktop-room-empty"><ChartNoAxesCombined aria-hidden="true" /><h2>暂无房间战绩</h2><p>打完一局，原始战绩与海克斯结算会显示在这里。</p></section> : <>
              {!canChoose && !showRules && <RoomCityBanner draft={draft} />}
              {canChoose || (showRules && selected) ? <>
                {selected && <button className="button quiet desktop-rules-back" onClick={() => setShowRules(false)}>返回备战</button>}
                <HexDraft room={room} userId={user.id} isOwner={owner} pending={pending} error={null} act={act} />
              </> : <section className="desktop-prep-panel">{equipped}</section>}
              {notice}
            </>}
          </div>
        </div>
        <aside className="desktop-room-roster" aria-label="房间队伍">
          <header><h2><UsersRound aria-hidden="true" />房间队伍</h2><span>{room.members.length} / {room.capacity}</span></header>
          {roster}
          {progress}
          {targets}
        </aside>
      </div>
    </> : <>
    <h1 className="visually-hidden" tabIndex={-1} ref={heading}>开黑房间</h1>
    <div className="room-studio-grid">
      {flow}
      <aside className="room-sidebar" aria-label="队伍与本局海克斯">
        {equipped}
        <section className="room-team-card"><header><h2><UsersRound aria-hidden="true" />房间队友</h2><span>{room.members.length} / {room.capacity}</span></header>
          {invite}
          {targets}
          {roster}
          {openSeats > 0 && <p className="room-open-seats"><Plus aria-hidden="true" />还可邀请 {openSeats} 位好友</p>}
          {progress}
          <footer className="room-team-footer">
            {leave}
          </footer>
        </section>
        {notice}
      </aside>
      <RoomCityBanner draft={draft} />
      <div className="room-main-stage">
        {actionError}
        {canChoose && <div className="room-selection-reminder"><div><Sparkles aria-hidden="true" /><span>本轮海克斯还没选，进游戏前记得锁定。</span></div><button className="button primary" onClick={() => setModalOpen(true)}>去选牌</button></div>}
        {result || <section className="room-awaiting-game"><div className="room-awaiting-symbol"><Sparkles aria-hidden="true" /></div><span>准备就绪，再开一局</span><h2>{selected ? '你的海克斯已就位' : '先选好牌，再一起上场'}</h2><p>选人时选海克斯，结束后看伤害。<br />原始数据、局外加成与最终排名会一起出现在这里。</p><div className="room-steps"><span>01 选择英雄与海克斯</span><i /><span>02 完成对局</span><i /><span>03 查看伤害结算</span></div></section>}
      </div>
    </div>
    </>}
    <dialog ref={leaveDialog} className="room-leave-dialog" aria-labelledby="room-leave-title" aria-describedby="room-leave-description"
      onCancel={event => { event.preventDefault(); if (!pending) setConfirmLeave(false) }}>
      <h2 id="room-leave-title">确定离开房间？</h2>
      <p id="room-leave-description">{room.members.length === 1 ? '你是最后一位队友，离开后房间会关闭。'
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
    {!desktop && <DraftDialog open={modalOpen && !incomingBinding && !memberToKick && !!(canChoose || selected)} close={() => setModalOpen(false)}><HexDraft room={room} userId={user.id} isOwner={owner} pending={pending} error={error?.action.startsWith('draft-') && error.action !== 'draft-binding' ? error : null} act={act} /></DraftDialog>}
  </main>
}
