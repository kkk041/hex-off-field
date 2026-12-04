import { useEffect, useMemo, useState } from 'react'
import { Check, Clock3, RefreshCw, Sparkles } from 'lucide-react'
import './hex-draft.css'

function useSecondsRemaining(deadlineAt, serverNow) {
  const deadline = useMemo(() => {
    if (!deadlineAt) return null
    return performance.now() + deadlineAt - serverNow
  }, [deadlineAt, serverNow])
  const [sample, setSample] = useState(() => performance.now())

  useEffect(() => {
    if (deadline === null) return
    function update() { setSample(performance.now()) }
    update()
    const ticker = window.setInterval(update, 200)
    return () => window.clearInterval(ticker)
  }, [deadline])

  return deadline === null ? 0 : Math.min(60, Math.max(0, Math.ceil((deadline - sample) / 1000)))
}

function CardFace({ card, outgoing = false }) {
  return <div className={`hex-face${outgoing ? ' hex-face-outgoing' : ''}`}
    aria-hidden={outgoing || undefined} data-category={card.id.split('_')[0]}>
    <span className="hex-emblem" aria-hidden="true" />
    <span className="hex-category">{card.category}</span>
    <h3>{card.name}</h3>
    <p>{card.effect}</p>
    {card.detail && <p className="hex-detail">{card.detail}</p>}
  </div>
}

function DraftCard({ option, slot, waiting, disabled, teammates, onPick, onRefresh }) {
  const { card, refreshed } = option
  const [reveal, setReveal] = useState({ current: card, previous: null })
  const [target, setTarget] = useState('')
  const needsTarget = ['fun_002', 'fun_003'].includes(card.id)
  const targetUserId = teammates.find(member => String(member.id) === target)?.id
  if (reveal.current.id !== card.id) {
    setReveal({ current: card, previous: reveal.current })
    setTarget('')
  }

  return (
    <li className="hex-slot" style={{ '--deal-delay': `${slot * 85}ms` }}>
      <div className="hex-reveal">
        <div key={card.id} className={`hex-rotor${reveal.previous ? ' hex-reroll' : ''}`}>
          <div className="hex-card-back" aria-hidden="true"><Sparkles /></div>
          {reveal.previous && <CardFace card={reveal.previous} outgoing />}
          <CardFace card={card} />
        </div>
      </div>
      {needsTarget && !!teammates.length && <select className="hex-target" aria-label={`${card.name}的队友`}
        value={targetUserId ? target : ''} disabled={disabled} onChange={event => setTarget(event.target.value)}>
        <option value="">选一位队友</option>
        {teammates.map(member => <option value={member.id} key={member.id}>{member.nickname}</option>)}
      </select>}
      <div className="hex-actions">
        <button type="button" className="button quiet hex-refresh" onClick={onRefresh} disabled={disabled || refreshed}
          aria-label={`${refreshed ? '已刷新' : '刷新'} ${card.name}`}>
          <RefreshCw aria-hidden="true" className={waiting ? 'hex-spinning' : undefined} />
          {waiting ? '刷新中…' : refreshed ? '已刷新' : '刷新'}
        </button>
        <button type="button" className="button secondary hex-pick"
          onClick={() => onPick(needsTarget ? targetUserId : undefined)}
          disabled={disabled || (needsTarget && teammates.length > 0 && !targetUserId)} aria-label={`选择 ${card.name}`}>
          选择
        </button>
      </div>
    </li>
  )
}

export default function HexDraft({ room, userId, isOwner, pending, error, act }) {
  const draft = room.draft
  const roundComplete = draft && draft.locked === draft.participants
  const seconds = useSecondsRemaining(roundComplete ? null : draft?.deadlineAt, draft?.serverNow)
  const selected = draft?.options[draft.selectedSlot]?.card
  const mayStart = isOwner && (!draft || roundComplete)
  const locked = selected || roundComplete || seconds === 0
  const teammates = room.members.filter(member => member.id !== userId && draft?.dealtUserIds?.includes(member.id))

  function start() {
    void act('draft-start', '/rooms/draft/start', { roomCode: room.code, previousRoundId: draft?.id ?? null })
  }

  function update(action, slot, cardId, targetUserId) {
    void act(`draft-${action}-${slot}`, `/rooms/draft/${action}`, { roundId: draft.id, slot, cardId, targetUserId })
  }

  return (
    <section className="hex-draft" aria-labelledby="hex-title" data-state={selected ? 'locked' : draft ? 'dealt' : 'waiting'}>
      <header className="hex-header">
        <div>
          <h2 id="hex-title">{draft && !selected && !roundComplete && draft.options.length ? '选一张局外海克斯' : '局外海克斯'}</h2>
          {draft && <p role="status">{roundComplete ? '本轮选牌已结束' : `已锁定 ${draft.locked} / ${draft.participants} 人`}</p>}
        </div>
        {mayStart && !!draft && <button type="button" className="button primary" onClick={start} disabled={!!pending}>
          {pending === 'draft-start' ? '发牌中…' : '开始下一轮'}
        </button>}
        {draft && !roundComplete && <span className="hex-time" data-urgent={seconds <= 10 || undefined}>
          <Clock3 aria-hidden="true" /><span role="timer" aria-label="选牌剩余时间">{seconds === 60 ? '01:00' : `00:${String(seconds).padStart(2, '0')}`}</span>
        </span>}
      </header>
      {!draft && <div className="hex-waiting">
        {isOwner && <button type="button" className="button primary" onClick={start} disabled={!!pending}>
          {pending === 'draft-start' ? '发牌中…' : '开始选牌'}
        </button>}
        <p>{isOwner ? '每人三张牌，每张可刷新一次。' : '等待房主发起选牌。'}</p>
      </div>}
      {selected && <div className="hex-result" role="status">
        <span className="hex-result-mark"><Check aria-hidden="true" /></span>
        <div>
          <p>{draft.automatic ? '超时随机锁定' : '已锁定'}</p>
          <h3>{selected.name}</h3>
          <p>{selected.effect}</p>
          {selected.detail && <p>{selected.detail}</p>}
        </div>
      </div>}
      {!selected && !!draft?.options.length && <>
        {!roundComplete && <div className="hex-time-track" aria-hidden="true"><span style={{ transform: `scaleX(${seconds / 60})` }} /></div>}
        <ul className="hex-options" key={draft.id} aria-label="当前海克斯">
          {draft.options.map((option, slot) => (
            <DraftCard key={slot} option={option} slot={slot} teammates={teammates}
              waiting={pending === `draft-refresh-${slot}`} disabled={!!pending || !!locked}
              onPick={target => update('pick', slot, option.card.id, target)}
              onRefresh={() => update('refresh', slot, option.card.id)} />
          ))}
        </ul>
        <p className="hex-hint" role="status">
          {seconds === 0 ? '时间到，正在从当前三张牌里随机补选。'
            : '每张牌可刷新一次。超时会从当前三张牌中随机锁定。'}
        </p>
      </>}
      {draft && draft.options.length === 0 && <p className="hex-hint">你将在下一轮收到牌。</p>}
      {error && <p className="error hex-hint" role="alert">{error.message}</p>}
    </section>
  )
}
