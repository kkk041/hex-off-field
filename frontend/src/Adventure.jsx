import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Anchor, BookOpen, Check, Compass, Crown, Gift, LockKeyhole, Swords, Wine, X } from 'lucide-react'
import useSecondsRemaining from './useSecondsRemaining.js'
import { cityEvents } from './city-events.js'
import './adventure.css'

const tasks = { allOnce: '亲手击杀敌方每人一次 · +10%', triple: '完成一次三杀 · +15%', assists: '达到30次助攻 · +12%', spree: '连续击杀五人 · +12%', firsts: '参与一血和一塔 · +15%', allTwice: '亲手击杀敌方每人两次 · +18%' }
const sports = { kills: '击杀数', assists: '助攻数', totalDamageTaken: '承受伤害', totalHeal: '治疗量', timeCCingOthers: '控制得分', goldEarned: '获得金币', largestCriticalStrike: '最高暴击伤害' }
const cityIcons = { onePiece: Anchor, banquet: Wine, treasury: Crown, tournament: Swords, emperor: Crown, deathBook: BookOpen, shuffle: Compass, rebellion: Swords }

export function AdventurePanel({ room, userId, act, pending, error }) {
  const draft = room.draft
  const state = draft?.adventure
  const seconds = useSecondsRemaining(state?.deadlineAt, draft?.serverNow, !draft?.settled)
  const toastSeconds = useSecondsRemaining(state?.startedAt + 30_000, draft?.serverNow, draft?.city === 'banquet' && !draft?.settled)
  const introSeconds = useSecondsRemaining(state?.startedAt + 12_000, draft?.serverNow, draft?.city === 'onePiece' && !draft?.settled)
  if (!draft || draft.settled || !state) return null
  const event = cityEvents[draft.city]
  const Icon = cityIcons[draft.city]
  const own = state.own ?? {}
  const eligible = draft.dealtUserIds.includes(userId)
  const name = id => room.members.find(member => member.id === id)?.nickname ?? '离开的队友'
  const packets = draft.selections.filter(selection => selection.card.rule?.variant === 'redPacket' && selection.userId !== userId)
  if (!Icon && !packets.length) return null
  function choose(action, choice) {
    void act(`adventure-${action}`, '/rooms/draft/adventure', { roundId: draft.id, action, choice })
  }
  function options(action, labels) {
    return <div className="adventure-options" role="group" aria-label="你的秘密选择">
      {labels.map((label, value) => <button key={label} type="button" className="button secondary" aria-pressed={own[action] === value}
        disabled={!eligible || !!pending || seconds === 0 || own[action] != null || (action === 'treasure' && introSeconds > 0)}
        onClick={() => choose(action, value)}>{own[action] === value && <Check size={16} />}{label}</button>)}
      <span className="adventure-private"><LockKeyhole size={14} />{own[action] != null ? '已封存，结算揭晓' : '只有你能看见选择'}</span>
    </div>
  }
  return <section className="adventure-panel" aria-label="本轮城邦互动" data-city={draft.city}>
    {Icon && <header><Icon aria-hidden="true" /><div><h3>{event.name}</h3><p>{event.effect}</p></div>{eligible && seconds > 0 && <time aria-label="互动剩余时间">{draft.city === 'banquet' ? toastSeconds || seconds : Math.min(seconds, 60)} 秒</time>}</header>}
    {draft.city === 'onePiece' && <div className="adventure-treasure">
      <div><strong>20,000</strong><span>伤害宝藏</span></div>
      {options('treasure', ['一起分', '我全都要'])}
      <p>{introSeconds > 0 ? '大航海即将开始' : '无人独吞就平分，一人全拿，两人各拿一万。三人以上，宝藏沉海，独吞者各扣5%。超时默认一起分。'}</p>
    </div>}
    {draft.city === 'banquet' && <>
      <p className="adventure-ring">{state.ring?.map(name).join(' → ')}{state.ring?.length ? ` → ${name(state.ring[0])}` : ''}</p>
      <p>{toastSeconds > 0 ? `你向${name(state.toastTarget)}敬酒，另一杯留给自己。` : '轮到你赴宴。喝下收到的酒，还是与敬酒人换杯？'}</p>
      {toastSeconds > 0 ? options('toast', ['敬毒酒', '敬美酒']) : options('swap', ['直接饮下', '换杯'])}
    </>}
    {draft.city === 'emperor' && <p className="adventure-task"><Crown size={16} />本局皇帝 · {name(state.emperor)}</p>}
    {draft.city === 'tournament' && <div className="adventure-sports">{state.sports?.map(sport => <span key={sport}>{sports[sport]}</span>)}</div>}
    {draft.city === 'deathBook' && <p className="adventure-task"><LockKeyhole size={16} />{eligible ? tasks[state.task] ?? '英雄锁定后，你的秘密任务会出现在这里。' : '每位参赛者持有不同的秘密任务。'}</p>}
    {draft.city === 'shuffle' && <p>{state.shuffled ? `海克斯已经向${state.direction === 'left' ? '左' : '右'}传递，看看你收到的牌。` : '大家全部锁牌后，海克斯会向左或向右传递一位。'}</p>}
    {draft.city === 'rebellion' && <>
      <p>皇帝 {name(state.emperor)} <Swords size={14} /> 反贼 {name(state.rebel)}</p>
      {[state.emperor, state.rebel].includes(userId) ? <p>你是阵营首领，这局不能换边。</p> : options('faction', [`拥护${name(state.emperor)}`, `拥护${name(state.rebel)}`])}
    </>}
    {!!packets.length && <div className="adventure-packets">{packets.map(packet => <div key={packet.userId}>
      <Gift aria-hidden="true" /><span>{name(packet.userId)}发来拼手气红包</span>
      <button type="button" className="button secondary" disabled={!eligible || !!pending || !seconds || own[`packet-${packet.userId}`] != null}
        onClick={() => choose(`packet-${packet.userId}`, 1)}>{own[`packet-${packet.userId}`] ? '已领取，等待开奖' : '领取红包'}</button>
    </div>)}</div>}
    {error?.action?.startsWith('adventure-') && <p className="error" role="alert">{error.message}</p>}
    {seconds === 0 && <p className="adventure-private">选择已封存，比赛结束后揭晓。</p>}
  </section>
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
