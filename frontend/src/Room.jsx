import { useEffect, useRef, useState } from 'react'
import { ArrowUpRight, Castle, Check, Copy, LogOut, Plus, Sparkles, UsersRound, X } from 'lucide-react'
import Avatar from './Avatar.jsx'
import HexDraft from './HexDraft.jsx'
import HexEmblem from './HexEmblem.jsx'
import HexCardAuthor from './HexCardAuthor.jsx'
import HexCardBadge from './HexCardBadge.jsx'
import { requiresConsent, requiresTarget, targetSelectionClosed } from './card-constraints.js'
import GameflowStatus from './GameflowStatus.jsx'
import { cityEvents } from './city-events.js'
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
        <p>{names.get(userId)} {requiresConsent(card) ? '与' : '指定'} {names.get(targetUserId) ?? '（已离房）'}</p>
      </li>)}
    </ul>
  </section>
}

function RoomCityBanner({ draft }) {
  const city = cityEvents[draft?.city]
  const isDorm = draft?.city === 'dormVsSolo'
  const bonus = draft?.citySoloBonusPercent ?? (draft?.participants === 4 ? 25 : 35)
  const title = city?.name ?? (draft ? '未触发' : '待抽取')
  const detail = isDorm
    ? `公狗被女生宿舍孤立，结算伤害增加 ${bonus}%。先算海克斯，再以 ${draft.participants - 1} 人的平均伤害和公狗比拼。`
    : city ? `${city.effect} ${city.detail}` : draft ? '本局按普通海克斯规则结算。' : '选牌开始时将抽取本局城邦。'
  return <section className="room-round-city" data-triggered={!!city} aria-label="本局城邦" aria-live="polite">
    <span className="room-round-city-icon"><Castle aria-hidden="true" /></span>
    <div>
      <h2><span>本局城邦</span><strong>{title}</strong></h2>
      <p>{detail}</p>
    </div>
  </section>
}

export default function Room({ room, user, pending, error, syncError, act, heading, collectorStatus, openSettings, clearError, incomingBinding }) {
  const [copyStatus, setCopyStatus] = useState('')
  const [modalOpen, setModalOpen] = useState(false)
  const [confirmLeave, setConfirmLeave] = useState(false)
  const [kickTarget, setKickTarget] = useState(null)
  const codeRef = useRef(null)
  const leaveDialog = useRef(null)
  const lastOpenedRound = useRef(null)
  const lastClosedInvite = useRef(null)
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
  const citySoloBonus = draft?.citySoloBonusPercent ?? (draft?.participants === 4 ? 25 : 35)
  const owner = user.id === room.ownerId
  const openSeats = room.capacity - room.members.length
  const canStart = owner && !choosing
  const notices = { unpaired: '在游戏电脑上启动采集器，即可自动识别对局。', offline: '采集器已离线，连接恢复后继续同步。', waitingForLol: '等待国服 LOL 客户端登录。', accountMismatch: '当前 LOL 账号与绑定账号不同。', identityConflict: '请检查游戏昵称和标签。' }
  useEffect(() => {
    if (!confirmLeave && canChoose && lastOpenedRound.current !== draft.id) {
      lastOpenedRound.current = draft.id
      setModalOpen(true)
    }
  }, [confirmLeave, canChoose, draft?.id])
  useEffect(() => {
    if (!confirmLeave && canChoose && endedInviteId != null && lastClosedInvite.current !== endedInviteId) {
      lastClosedInvite.current = endedInviteId
      setModalOpen(true)
    }
  }, [canChoose, confirmLeave, endedInviteId])
  useEffect(() => {
    if (!confirmLeave) return
    const element = leaveDialog.current
    element.showModal()
    return () => element.close()
  }, [confirmLeave])
  useEffect(() => { if (selected) setModalOpen(false) }, [selected?.id])
  useEffect(() => {
    if (!owner || !room.members.some(member => member.id === kickTarget)) setKickTarget(null)
  }, [owner, room.members, kickTarget])
  async function copy() {
    try { await navigator.clipboard.writeText(room.code); setCopyStatus('已复制') }
    catch { codeRef.current.select(); setCopyStatus('已选中，请手动复制') }
  }
  function startRound() { void act('draft-start', '/rooms/draft/start', { roomCode: room.code, previousRoundId: draft?.id ?? null }) }

  return <main id="main" className="frame workspace room-page room-studio">
    <h1 className="visually-hidden" tabIndex={-1} ref={heading}>开黑房间</h1>
    <div className="room-studio-grid">
      <aside className="room-sidebar" aria-label="队伍与本局海克斯">
        <GameflowStatus gameflow={room.gameflow} latestGame={room.latestGame} syncError={syncError} />
        <section className="room-team-card"><header><h2><UsersRound aria-hidden="true" />同桌队友</h2><span>{room.members.length} / {room.capacity}</span></header>
          <div className="room-invite"><div><label htmlFor="room-code">邀请房间码</label><input id="room-code" ref={codeRef} value={room.code} readOnly /></div><button className="button quiet icon-button" type="button" onClick={copy} aria-label="复制房间码" title="复制房间码">{copyStatus === '已复制' ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}</button><span className="visually-hidden" role="status">{copyStatus}</span></div>
          <RoomTargets members={room.members} selections={selections} invite={bindingInvite} />
          <ul className="room-member-rows">{room.members.map(member => {
            const choice = selections.get(member.id)
            const cityMember = citySoloId != null && dealt.has(member.id)
            const citySolo = cityMember && member.id === citySoloId
            return <li key={member.id}>
              <Avatar person={member} />
              <div className="room-member-info">
                <div className="room-member-heading">
                  <strong>{member.nickname}{member.id === user.id && <small>我</small>}</strong>
                  <span className="room-member-role">{member.id === room.ownerId ? '房主' : '队友'}</span>
                </div>
                {member.identityVerified === false && <span className="room-member-unverified">账号待确认</span>}
                <div className={cityMember ? "hex-city-pair" : "room-member-hex-line"}>
                  {choice ? <HexCardBadge card={choice.card} automatic={choice.automatic} /> : <span className="room-member-state">{dealt.has(member.id) ? '正在选牌' : '待准备'}</span>}
                  {cityMember && <span className="hex-city-role" data-solo={citySolo}>{citySolo ? `公狗 +${citySoloBonus}%` : '女生宿舍'}</span>}
                </div>
              </div>
              {owner && room.canKickMembers && member.id !== user.id && <button type="button" className="room-kick-button" aria-label={`将${member.nickname}移出房间`} disabled={!!pending} onClick={() => setKickTarget(member.id)}>移出</button>}
              {kickTarget === member.id && <div className="room-kick-confirm" role="group" aria-label={`确认移出${member.nickname}`}>
                <p>将 {member.nickname} 移出房间？</p><span>对方将返回大厅，仍可凭房间码重新加入。</span>
                <div><button type="button" className="button quiet" disabled={!!pending} onClick={() => setKickTarget(null)}>取消</button><button type="button" className="button secondary" disabled={!!pending} onClick={async () => { await act('kick', '/rooms/kick', { roomCode: room.code, userId: member.id }); setKickTarget(null) }}>{pending === 'kick' ? '正在移出…' : '确认移出'}</button></div>
              </div>}
            </li>
          })}</ul>
          {openSeats > 0 && <p className="room-open-seats"><Plus aria-hidden="true" />还可邀请 {openSeats} 位好友</p>}
          {draft && <div className="room-lock-progress"><span>本轮已准备</span><strong>{draft.locked} / {draft.participants}</strong><i style={{ '--progress': `${draft.locked / Math.max(1, draft.participants) * 100}%` }} /></div>}
          <footer className="room-team-footer">
            <button type="button" className="button quiet room-leave-button" aria-haspopup="dialog" disabled={!!pending}
              onClick={() => { clearError(); setConfirmLeave(true) }}>
              <LogOut aria-hidden="true" />离开房间
            </button>
          </footer>
        </section>
        <section className={`room-equipped-card${selected ? ' has-card' : ''}`}>
          <header><h2><Sparkles aria-hidden="true" />我的局外海克斯</h2><span>{selected ? '已锁定' : canChoose ? '待选择' : '待开启'}</span></header>
          {selected ? <><div className="room-equipped-title"><HexEmblem card={selected} /><div><small>{selected.category}</small><h3>{selected.name}</h3></div></div><p>{selected.effect}</p><HexCardAuthor card={selected} /><button className="button quiet" onClick={() => setModalOpen(true)}>查看卡牌规则<ArrowUpRight aria-hidden="true" /></button></> : <><p>{canChoose ? '牌已发好，挑选本局的额外玩法。' : '进入英雄选择后，会自动弹出选牌。也可以提前准备。'}</p><button className="button primary" disabled={!!pending || (!canChoose && !canStart)} onClick={canChoose ? () => setModalOpen(true) : startRound}><Sparkles aria-hidden="true" />{canChoose ? '打开选牌' : owner ? '提前选牌' : '等待房主进入选人'}</button></>}
          {requiresTarget(selected) && <p className="room-duel-target">{requiresConsent(selected) ? '已绑定' : '已指定'} {room.members.find(m => m.id === selectedTarget)?.nickname ?? '（队友已离房）'}</p>}
          {selected && canStart && <button className="button secondary room-redeal" onClick={startRound} disabled={!!pending}>{pending === 'draft-start' ? '正在发牌…' : '重新开启一轮选牌'}</button>}
        </section>
        <div className="room-sidebar-footer">{owner && notices[collectorStatus] && <p role="status">{notices[collectorStatus]}</p>}{!user.riotId && <button className="button quiet" onClick={openSettings}>确认游戏账号</button>}</div>
      </aside>
      <RoomCityBanner draft={draft} />
      <div className="room-main-stage">
        {error && !['leave', 'draft-binding'].includes(error.action) && <p className="error room-action-error" role="alert">{error.message}</p>}
        {canChoose && <div className="room-selection-reminder"><div><Sparkles aria-hidden="true" /><span>本轮海克斯还没选，进游戏前记得锁定。</span></div><button className="button primary" onClick={() => setModalOpen(true)}>去选牌</button></div>}
        {room.latestGame ? <LatestRoomResult key={room.code} roomCode={room.code} latestGame={room.latestGame} gameflow={room.gameflow} /> : <section className="room-awaiting-game"><div className="room-awaiting-symbol"><Sparkles aria-hidden="true" /></div><span>准备就绪，再开一局</span><h2>{selected ? '你的海克斯已就位' : '先选好牌，再一起上场'}</h2><p>选人时选海克斯，结束后看伤害。<br />原始数据、局外加成与最终排名会一起出现在这里。</p><div className="room-steps"><span>01 选择英雄与海克斯</span><i /><span>02 完成对局</span><i /><span>03 查看伤害结算</span></div></section>}
      </div>
    </div>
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
    <DraftDialog open={modalOpen && !incomingBinding} close={() => setModalOpen(false)}><HexDraft room={room} userId={user.id} isOwner={owner} pending={pending} error={error?.action.startsWith('draft-') && error.action !== 'draft-binding' ? error : null} act={act} /></DraftDialog>
  </main>
}
