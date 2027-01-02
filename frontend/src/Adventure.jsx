import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Anchor, ArrowRight, BookOpen, Check, Compass, Crown, Gift, LockKeyhole, Swords, Wine, X, Users, Gem, Trophy, Coins, Flag, Target } from 'lucide-react'
import { Banquet } from './Banquet.jsx'
import Avatar from './Avatar.jsx'
import ShuffleTransfers from './ShuffleTransfer.jsx'
import useSecondsRemaining from './useSecondsRemaining.js'
import { cityEvents } from './city-events.js'
import './adventure.css'
import './city-outcome.css'


const damage = new Intl.NumberFormat('zh-CN')
const sports = { kills: '击杀数', assists: '助攻数', totalDamageTaken: '承受伤害', totalHeal: '治疗量', timeCCingOthers: '控制得分', goldEarned: '获得金币', largestCriticalStrike: '最高暴击伤害' }
const cityIcons = { onePiece: Anchor, banquet: Wine, treasury: Crown, tournament: Swords, emperor: Crown, deathBook: BookOpen, shuffle: Compass, rebellion: Swords }

export function AdventurePanel({ room, userId, act, pending, error, onPacket, banquet, visible = true, compact = false }) {
  const draft = room.draft
  const state = draft?.adventure
  const seconds = useSecondsRemaining(state?.deadlineAt, draft?.serverNow, !draft?.settled)
  const introSeconds = useSecondsRemaining(state?.startedAt + 12_000, draft?.serverNow, draft?.city === 'onePiece' && !draft?.settled)
  if (!draft || draft.settled || !state) return null
  const event = cityEvents[draft.city]
  const Icon = cityIcons[draft.city]
  const own = state.own ?? {}
  const dealtUserIds = Array.isArray(draft.dealtUserIds) ? draft.dealtUserIds : []
  const eligible = !room.spectating && dealtUserIds.includes(userId)
  const name = id => room.members.find(member => member.id === id)?.nickname ?? '离开的队友'
  const packets = state.packets ?? []
  const interactive = ['onePiece', 'banquet', 'rebellion'].includes(draft.city)
  const contested = draft.city === 'onePiece' && state.shareContestedTreasure
  if (!Icon && !packets.length) return null
  function choose(action, choice) {
    void act(`adventure-${action}`, '/rooms/draft/adventure', { roundId: draft.id, action, choice })
  }
  function options(action, labels) {
    const leaders = [state.emperor, state.rebel]
    return <div className="city-picks" role="group" aria-label="你的秘密选择">
      {labels.map((label, value) => {
        const Symbol = (action === 'treasure' ? [Users, Gem] : [Crown, Flag])[value]
        const person = action === 'faction' && room.members.find(m => m.id === leaders[value])
        return <button key={value} type="button" aria-pressed={own[action] === value}
          disabled={!eligible || !!pending || seconds === 0 || own[action] != null || (action === 'treasure' && introSeconds > 0)}
          onClick={() => choose(action, value)}>
          <Symbol size={26}/>{person && <Avatar person={person}/>}<span>{label}
            {contested && <small>{value ? '独得 20,000' : '无人抢，全员分'}<br/>{value ? '多人抢，扣 5%' : '多人抢，平分者分'}</small>}</span>
          {own[action] === value && <Check size={16}/>}
        </button>
      })}
      <small><LockKeyhole size={13}/>{!eligible ? '观战中' : own[action] != null ? '已锁定' : seconds === 0 ? '已封存' : contested ? '秘密选择 · 超时平分' : '秘密选择'}</small>
    </div>
  }
  if (compact) {
    const mine = state.tasks?.[userId]
    const person = id => <strong title={name(id)}>{name(id)}</strong>
    return <div className="draft-city-action">
      {draft.city === 'onePiece' && <><b>20,000 伤害</b>{options('treasure', ['一起分', '独吞'])}</>}
      {draft.city === 'rebellion' && ([state.emperor, state.rebel].includes(userId)
        ? <><Crown/>{person(state.emperor)}<Swords/>{person(state.rebel)}<Flag/></>
        : options('faction', [name(state.emperor), name(state.rebel)]))}
      {draft.city === 'banquet' && visible && <Banquet room={room} userId={userId} act={act} pending={pending} {...banquet}/>}
      {draft.city === 'emperor' && <>{person(state.emperor)}<b>+15%</b><span>原伤超过皇帝 +8%，每超一人皇帝扣 5 个百分点</span></>}
      {draft.city === 'deathBook' && (mine ? <><Target/>{mine.name}<b>+{mine.bonus}%</b></> : '正在分配任务…')}
      {draft.city === 'tournament' && <>{state.sports?.map(sport => <span key={sport}>{sports[sport]}</span>)}<b>每项 +4,000</b></>}
      {interactive && draft.city !== 'banquet' && seconds > 0 && <time>{Math.min(seconds, 60)} 秒</time>}
      {error?.action?.startsWith('adventure-') && <span role="alert">{error.message}</span>}
    </div>
  }
  return <section className="adventure-panel" aria-label="本轮城邦互动" data-city={draft.city}>
    {Icon && <header><Icon aria-hidden="true" /><h3>{event.name}</h3>
      {interactive && eligible && seconds > 0 && draft.city !== 'banquet' && <time aria-label="互动剩余时间">{Math.min(seconds, 60)} 秒</time>}
      <details className="city-guide"><summary>规则</summary><p>{draft.city === 'onePiece' && !contested
        ? '无人独吞就平分，一人全拿，两人各拿一万。三人以上宝藏沉海，独吞者各扣5%。超时默认一起分。'
        : event.effect + ' ' + event.detail}</p></details>
    </header>}
    {draft.city === 'onePiece' && <div className="adventure-treasure">
      <div><strong>20,000</strong><span>伤害宝藏</span></div>
      {options('treasure', ['一起分', '独吞'])}
    </div>}
    {draft.city === 'banquet' && visible && <Banquet room={room} userId={userId} act={act} pending={pending} {...banquet}/>}
    {draft.city === 'emperor' && <div className="city-duel">
      <span><Crown/>{name(state.emperor)} +15%</span><Swords/><span>挑战成功 +8%<small>皇帝 −5 个百分点 / 人</small></span>
    </div>}
    {draft.city === 'tournament' && <div className="city-podium">{state.sports?.map(sport => <span key={sport}><Trophy size={18}/>{sports[sport]}<b>+4,000</b></span>)}</div>}
    {draft.city === 'treasury' && <div className="city-duel"><span><Coins/>金币、伤害均低于平均</span><ArrowRight/><span>补助 ≤ 6,000</span></div>}
    {draft.city === 'deathBook' && <DeathBookTasks tasks={state.tasks} room={room} userId={userId} />}
    {draft.city === 'shuffle' && (state.shuffled ? <ShuffleTransfers transfers={state.transfers} userId={userId} /> : <div className="shuffle-wait" role="status">
      <div>{dealtUserIds.map(id => <span key={id} data-locked={draft.selections?.some(p => p.userId === id) || undefined} title={name(id)}>
        <Avatar person={room.members.find(member => member.id === id) ?? { id, nickname: name(id) }} />
      </span>)}</div><span>{draft.locked} / {draft.participants} 已锁牌</span>
    </div>)}
    {draft.city === 'rebellion' && <>
      {[state.emperor, state.rebel].includes(userId) ? <div className="city-duel"><span><Crown/>{name(state.emperor)}</span><Swords/><span><Flag/>{name(state.rebel)}</span></div> : options('faction', [name(state.emperor), name(state.rebel)])}
    </>}
    {!!packets.length && <div className="adventure-packets" aria-label="伤害红包">
      {packets.map(({ senderId, claims, deadlineAt }) => {
        const opened = Object.prototype.hasOwnProperty.call(claims ?? {}, userId)
        const expired = deadlineAt <= draft.serverNow
        return <div key={senderId}>
          <Gift aria-hidden="true" /><span>{senderId === userId ? '你发出的伤害红包' : name(senderId) + '的伤害红包'}</span>
          <button type="button" className="button secondary" onClick={() => onPacket(senderId)}>
            {opened || senderId === userId ? '查看领取' : expired ? '查看红包' : '打开红包'}
          </button>
        </div>
      })}
    </div>}
    {error?.action?.startsWith('adventure-') && !error.action.startsWith('adventure-packet-') && <p className="error" role="alert">{error.message}</p>}
  </section>
}

export function DeathBookTasks({ tasks = {}, room, userId }) {
  const mine = tasks[userId]
  const others = Object.entries(tasks).filter(([id]) => id !== String(userId))
  if (!mine && !others.length) return <p className="adventure-task" role="status">正在分配任务…</p>
  return <div className="deathbook-tasks" aria-label="生死簿任务与奖励">
    {mine && <div className="deathbook-own">
      <Target size={20} aria-label="我的任务"/><strong>{mine.name}</strong><b>+{mine.bonus}%</b>
    </div>}
    {!!others.length && <details open={!mine}>
      <summary>{mine ? '队友任务' : '全员任务'} · {others.length} 人</summary>
      <ul>{others.map(([id, task]) => {
        const member = room.members.find(member => String(member.id) === id)
        return <li key={id}><span>{member && <Avatar person={member} />}{member?.nickname ?? '离开的队友'}</span>
          <strong>{task.name}</strong><b>+{task.bonus}%</b></li>
      })}</ul>
    </details>}
  </div>
}

export function RedPacketInbox({ room, userId, senderId, select, onClose, blocked, pending, error, act }) {
  const draft = room.draft
  const packets = draft?.adventure?.packets ?? []
  const selected = packets.find(packet => packet.senderId === senderId)
  const active = useRef(null)
  const shown = useRef(new Set())
  const roundKey = room.code + ':' + draft?.id
  const introDeadline = draft?.city === 'onePiece' ? draft?.adventure?.startedAt + 12_000 : null
  const intro = useSecondsRemaining(introDeadline, draft?.serverNow)
  const seconds = useSecondsRemaining(selected?.deadlineAt, draft?.serverNow)
  const canShow = !blocked && !intro
  const incoming = packets.find(packet => packet.senderId !== userId && packet.deadlineAt > draft.serverNow &&
    !Object.prototype.hasOwnProperty.call(packet.claims ?? {}, userId) && !shown.current.has(roundKey + ':' + packet.senderId))
  useEffect(() => {
    if (canShow && senderId == null && incoming) {
      shown.current.add(roundKey + ':' + incoming.senderId)
      select(incoming.senderId)
    }
  }, [canShow, senderId, incoming, roundKey, select])
  useEffect(() => { if (senderId != null && !selected) onClose() }, [selected, senderId, onClose])
  const show = !!selected && canShow
  useEffect(() => {
    if (!show) return
    const dialog = active.current
    const frame = requestAnimationFrame(() => { if (!dialog.open) dialog.showModal() })
    return () => {
      cancelAnimationFrame(frame)
      if (dialog.open) dialog.close()
    }
  }, [show, senderId])
  if (!selected || !canShow) return null

  const sender = room.members.find(member => member.id === senderId)
  const claims = selected.claims ?? {}
  const claimed = Object.prototype.hasOwnProperty.call(claims, userId)
  const recipients = Math.max(0, (draft.dealtUserIds?.length ?? draft.participants ?? 1) - 1)
  const canOpen = senderId !== userId && !claimed && seconds > 0
  const action = 'packet-' + senderId
  const dismiss = () => { shown.current.add(roundKey + ':' + senderId); onClose() }
  return createPortal(<dialog ref={active} className="hex-packet-dialog" data-opened={!canOpen || undefined} aria-labelledby="hex-packet-title"
    onCancel={event => { event.preventDefault(); dismiss() }}>
    <button type="button" className="hex-packet-close" aria-label="关闭红包" onClick={dismiss}><X size={20} /></button>
    <div className="hex-packet-face">
      {sender ? <Avatar person={sender} /> : <Gift size={24} aria-hidden="true" />}
      <p>{sender?.nickname ?? '队友'}发出的</p>
      <h2 id="hex-packet-title">拼手气伤害红包</h2>
      {canOpen ? <><span>还可领取 {seconds} 秒</span>
        <button type="button" className="hex-packet-open" aria-label="开红包" disabled={!!pending}
          onClick={() => void act('adventure-' + action, '/rooms/draft/adventure', { roundId: draft.id, action, choice: 1 })}>
          {pending === 'adventure-' + action ? '…' : '开'}
        </button></> : <div className="hex-packet-result" role="status">
        {claimed && claims[userId] != null ? <><strong>+{damage.format(claims[userId])}</strong><span>领取的伤害</span></>
          : <span>{claimed ? '已领取，等待赛后开奖' : senderId === userId ? '每位队友领取，你加 4,000 伤害' : '这个红包已过期'}</span>}
      </div>}
    </div>
    {!canOpen && <div className="hex-packet-receipts">
      <p>已领取 {Object.keys(claims).length} / {recipients}</p>
      <ul>{Object.entries(claims).map(([id, amount]) => {
        const member = room.members.find(player => String(player.id) === id)
        return <li key={id}>{member && <Avatar person={member} />}<span>{member?.nickname ?? '离开的队友'}</span><b>{amount == null ? '已领取' : '+' + damage.format(amount)}</b></li>
      })}</ul>
    </div>}
    {error?.action === 'adventure-' + action && <p className="hex-packet-error" role="alert">{error.message}</p>}
  </dialog>, document.body)
}

export function OnePieceArrival({ room }) {
  const draft = room?.draft
  const at = draft?.adventure?.startedAt
  const dialog = useRef(null)
  const [scene, setScene] = useState(null)
  useEffect(() => {
    setScene(null)
    if (draft?.city !== 'onePiece' || !at || draft.settled) return
    const elapsed = Math.max(0, draft.serverNow - at)
    if (elapsed >= 12_000) return
    const key = `hexofffield.arrival.${room.code}:${at}`
    try {
      if (sessionStorage.getItem(key)) return
      sessionStorage.setItem(key, 'seen')
    } catch { /* The current mount still plays once. */ }
    setScene({ elapsed })
    const timer = setTimeout(() => setScene(null), 12_000 - elapsed)
    return () => clearTimeout(timer)
  }, [room?.code, at, draft?.city, draft?.settled])
  useEffect(() => {
    if (!scene || !dialog.current) return
    const frame = requestAnimationFrame(() => dialog.current?.showModal())
    return () => cancelAnimationFrame(frame)
  }, [scene])
  if (!scene) return null
  return createPortal(<dialog ref={dialog} className="onepiece-arrival" aria-labelledby="arrival-title"
    onCancel={event => { event.preventDefault(); setScene(null) }} style={{ '--arrival-delay': `${-scene.elapsed}ms` }}>
    <div className="arrival-ocean" />
    <div className="arrival-map"><Compass aria-hidden="true" /><div className="arrival-course" /></div>
    <blockquote>我的宝藏？<br />想要的话就去拿吧！</blockquote>
    <div className="arrival-treasure" aria-hidden="true">
      <Swords className="arrival-swords" />
      <div className="treasure-chest"><div className="treasure-lid" /><div className="treasure-gold" /><div className="treasure-box"><i /></div></div>
      {Array.from({ length: 12 }, (_, i) => <i className="arrival-coin" key={i} style={{ '--coin-x': `${(i - 6) * 27}px`, '--coin-y': `${-50 - i % 3 * 24}px` }} />)}
    </div>
    <div className="arrival-title"><h2 id="arrival-title">ONE PIECE</h2><p>大航海时代，正式开启。</p></div>
    <button type="button" className="arrival-skip" onClick={() => setScene(null)}><X size={16} />跳过开场</button>
  </dialog>, document.body)
}
