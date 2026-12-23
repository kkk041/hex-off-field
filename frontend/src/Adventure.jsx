import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Anchor, ArrowRight, BookOpen, Check, Compass, Crown, Gift, LockKeyhole, Swords, Wine, X } from 'lucide-react'
import Avatar from './Avatar.jsx'
import ShuffleTransfers from './ShuffleTransfer.jsx'
import useSecondsRemaining from './useSecondsRemaining.js'
import { cityEvents } from './city-events.js'
import './adventure.css'
import './city-outcome.css'


const damage = new Intl.NumberFormat('zh-CN')
const sports = { kills: '击杀数', assists: '助攻数', totalDamageTaken: '承受伤害', totalHeal: '治疗量', timeCCingOthers: '控制得分', goldEarned: '获得金币', largestCriticalStrike: '最高暴击伤害' }
const cityIcons = { onePiece: Anchor, banquet: Wine, treasury: Crown, tournament: Swords, emperor: Crown, deathBook: BookOpen, shuffle: Compass, rebellion: Swords }

export function AdventurePanel({ room, userId, act, pending, error, onPacket }) {
  const draft = room.draft
  const state = draft?.adventure
  const seconds = useSecondsRemaining(state?.deadlineAt, draft?.serverNow, !draft?.settled)
  const toastSeconds = useSecondsRemaining(state?.startedAt + 30_000, draft?.serverNow, draft?.city === 'banquet' && !draft?.settled)
  const banquetSeconds = useSecondsRemaining(Math.min(state?.startedAt + 60_000, state?.deadlineAt), draft?.serverNow, draft?.city === 'banquet' && !draft?.settled)
  const introSeconds = useSecondsRemaining(state?.startedAt + 12_000, draft?.serverNow, draft?.city === 'onePiece' && !draft?.settled)
  if (!draft || draft.settled || !state) return null
  const event = cityEvents[draft.city]
  const Icon = cityIcons[draft.city]
  const own = state.own ?? {}
  const eligible = draft.dealtUserIds.includes(userId)
  const name = id => room.members.find(member => member.id === id)?.nickname ?? '离开的队友'
  const packets = state.packets ?? []
  const interactive = ['onePiece', 'banquet', 'rebellion'].includes(draft.city)
  const banquetStage = banquetSeconds === 0 ? 'closed' : toastSeconds > 0 ? 'toast' : 'swap'
  const toastSource = state.ring?.[(state.ring.indexOf(userId) + state.ring.length - 1) % state.ring.length]
  if (!Icon && !packets.length) return null
  function choose(action, choice) {
    void act(`adventure-${action}`, '/rooms/draft/adventure', { roundId: draft.id, action, choice })
  }
  function options(action, labels) {
    return <div className="adventure-options" role="group" aria-label="你的秘密选择">
      {labels.map((label, value) => <button key={label} type="button" className="button secondary" aria-pressed={own[action] === value}
        disabled={!eligible || !!pending || seconds === 0 || (draft.city === 'banquet' && banquetStage === 'closed') || own[action] != null || (action === 'treasure' && introSeconds > 0)}
        onClick={() => choose(action, value)}>{own[action] === value && <Check size={16} />}{label}</button>)}
      <span className="adventure-private"><LockKeyhole size={14} />{!eligible ? '观众可查看进度，不参与选择' : own[action] != null ? `已选：${labels[own[action]]} · 结算揭晓` : seconds === 0 ? '未操作，将按超时规则结算' : '只有你能看见选择'}</span>
    </div>
  }
  return <section className="adventure-panel" aria-label="本轮城邦互动" data-city={draft.city}>
    {Icon && <header><Icon aria-hidden="true" /><div><h3>{event.name}</h3><p>{event.effect}</p></div>{interactive && eligible && seconds > 0 && (draft.city !== 'banquet' || banquetStage !== 'closed') && <time aria-label="互动剩余时间">{draft.city === 'banquet' ? Math.min(toastSeconds || banquetSeconds, banquetSeconds) : Math.min(seconds, 60)} 秒</time>}</header>}
    {draft.city === 'onePiece' && <div className="adventure-treasure">
      <div><strong>20,000</strong><span>伤害宝藏</span></div>
      {options('treasure', ['一起分', '我全都要'])}
      <p>{introSeconds > 0 ? '大航海即将开始' : '无人独吞就平分，一人全拿，两人各拿一万。三人以上，宝藏沉海，独吞者各扣5%。超时默认一起分。'}</p>
    </div>}
    {draft.city === 'banquet' && <>
      <div className="banquet-phase"><span>{banquetStage === 'toast' ? '第1轮 · 敬酒' : banquetStage === 'swap' ? '第2轮 · 决定换杯' : '互动结束'}</span><small>每轮30秒 · 未操作的选择会随机决定</small></div>
      {eligible ? <div className="banquet-route" aria-label="你的敬酒关系"><span>{name(toastSource)}</span><ArrowRight aria-label="敬酒给" /><span>你</span><ArrowRight aria-label="敬酒给" /><span>{name(state.toastTarget)}</span></div> : <p className="adventure-ring">敬酒顺序：{state.ring?.map(name).join(' → ')} → {name(state.ring?.[0])}</p>}
      {banquetStage === 'toast' ? <><p>{eligible ? '你送出一杯，留下一杯。选毒酒送出，就留下美酒；反之亦然。' : '大家正在秘密决定送出哪杯酒。'}</p>{options('toast', ['敬毒酒', '敬美酒'])}</>
        : banquetStage === 'swap' ? <><p>{eligible ? '对收到的这组酒，你要直接喝，还是和敬酒人换杯？选择不会提前公开。' : '大家正在决定是否换杯。'}</p>{options('swap', ['直接饮下', '换杯'])}</>
        : <p>敬酒与换杯已结束。赛后公开两杯酒的来源、是否换杯和最终加减伤。</p>}
    </>}
    {draft.city === 'emperor' && <><p className="adventure-task"><Crown size={16} />本局皇帝 · {name(state.emperor)}</p><p>原始伤害超过皇帝：你加8%，皇帝少5个百分点。持平不算超过；皇帝最多从+15%降到−5%。</p></>}
    {draft.city === 'tournament' && <><div className="adventure-sports">{state.sports?.map(sport => <span key={sport}>{sports[sport]} · 4,000</span>)}</div><p>每项冠军瓜分4,000伤害，独占全部三项再加4,000。赛后公开每项成绩和获奖者。</p></>}
    {draft.city === 'treasury' && <><div className="adventure-thresholds">{[6000,4800,3600,2400,1200].slice(0, draft.participants).map((prize, i) => <span key={prize}>第{i + 1}名<b>+{damage.format(prize)}</b></span>)}</div><p>并列时平分所占名次的赏赐。金币记录不全时全员不发放。</p></>}
    {draft.city === 'deathBook' && <DeathBookTasks tasks={state.tasks} room={room} userId={userId} />}
    {draft.city === 'shuffle' && (state.shuffled ? <ShuffleTransfers transfers={state.transfers} userId={userId} /> : <div className="shuffle-wait" role="status">
      <div>{draft.dealtUserIds.map(id => <span key={id} data-locked={draft.selections?.some(p => p.userId === id) || undefined} title={name(id)}>
        <Avatar person={room.members.find(member => member.id === id) ?? { id, nickname: name(id) }} />
      </span>)}</div><span>{draft.locked} / {draft.participants} 已锁牌</span>
    </div>)}
    {draft.city === 'rebellion' && <>
      <p>皇帝 {name(state.emperor)} <Swords size={14} /> 反贼 {name(state.rebel)}</p>
      {[state.emperor, state.rebel].includes(userId) ? <p>你是阵营首领，这局不能换边。</p> : options('faction', [`拥护${name(state.emperor)}`, `拥护${name(state.rebel)}`])}
    </>}
    {!!packets.length && <div className="adventure-packets" aria-label="伤害红包">
      {packets.map(({ senderId, claims, deadlineAt }) => {
        const opened = Object.hasOwn(claims, userId)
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
    {seconds === 0 && interactive && draft.city !== 'banquet' && <p className="adventure-private">选择已封存，比赛结束后揭晓。</p>}
  </section>
}

function DeathBookTasks({ tasks = {}, room, userId }) {
  const mine = tasks[userId]
  const others = Object.entries(tasks).filter(([id]) => id !== String(userId))
  if (!mine && !others.length) return <p className="adventure-task" role="status">正在分配任务…</p>
  return <div className="deathbook-tasks" aria-label="生死簿任务与奖励">
    {mine && <div className="deathbook-own">
      <span>我的任务</span><strong>{mine.name}</strong><b>+{mine.bonus}%</b>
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
    !Object.hasOwn(packet.claims, userId) && !shown.current.has(roundKey + ':' + packet.senderId))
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
  const claimed = Object.hasOwn(selected.claims, userId)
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
        {claimed && selected.claims[userId] != null ? <><strong>+{damage.format(selected.claims[userId])}</strong><span>领取的伤害</span></>
          : <span>{claimed ? '已领取，等待赛后开奖' : senderId === userId ? '每位队友领取，你加 4,000 伤害' : '这个红包已过期'}</span>}
      </div>}
    </div>
    {!canOpen && <div className="hex-packet-receipts">
      <p>已领取 {Object.keys(selected.claims).length} / {draft.dealtUserIds.length - 1}</p>
      <ul>{Object.entries(selected.claims).map(([id, amount]) => {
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
