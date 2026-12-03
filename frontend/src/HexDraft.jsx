import { useEffect, useMemo, useState } from 'react'
import { Check, Clock3, Crosshair, Dice5, RefreshCw, Shield, Sparkles, Swords } from 'lucide-react'
import './hex-draft.css'

const categoryIcons = {
  伤害补偿: Crosshair,
  风险博弈: Dice5,
  对抗博弈: Swords,
  角色定位: Shield,
  搞笑整活: Sparkles,
}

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

function DraftCard({ option, slot, selected, waiting, disabled, onPick, onRefresh }) {
  const { card, refreshed } = option
  const Icon = categoryIcons[card.category]

  return (
    <li className="hex-slot" data-selected={selected || undefined} style={{ '--deal-delay': `${slot * 55}ms` }}>
      <div key={card.id} className={`hex-face${refreshed ? ' is-refreshed' : ''}`} aria-live="polite">
        <span className="hex-category"><Icon aria-hidden="true" />{card.category}</span>
        <h3>{card.name}</h3>
        <p>{card.effect}</p>
        {card.detail && <p className="hex-detail">{card.detail}</p>}
      </div>
      <div className="hex-actions">
        <button type="button" className="button quiet hex-refresh" onClick={onRefresh} disabled={disabled || refreshed}
          aria-label={`${refreshed ? '已刷新' : '刷新'} ${card.name}`}>
          <RefreshCw aria-hidden="true" className={waiting ? 'hex-spinning' : undefined} />
          {waiting ? '刷新中…' : refreshed ? '已刷新' : '刷新'}
        </button>
        <button type="button" className={`button ${selected ? 'primary' : 'secondary'} hex-pick`}
          onClick={onPick} disabled={disabled} aria-label={`${selected ? '已锁定' : '选择'} ${card.name}`}>
          {selected && <Check aria-hidden="true" />}{selected ? '已锁定' : '选择'}
        </button>
      </div>
    </li>
  )
}

export default function HexDraft({ room, isOwner, pending, error, act }) {
  const draft = room.draft
  const roundComplete = draft && draft.locked === draft.participants
  const seconds = useSecondsRemaining(roundComplete ? null : draft?.deadlineAt, draft?.serverNow)
  const selected = draft?.options[draft.selectedSlot]?.card
  const mayStart = isOwner && (!draft || roundComplete)
  const locked = selected || roundComplete || seconds === 0

  function start() {
    void act('draft-start', '/rooms/draft/start', { roomCode: room.code, previousRoundId: draft?.id ?? null })
  }

  function update(action, slot, cardId) {
    void act(`draft-${action}-${slot}`, `/rooms/draft/${action}`, { roundId: draft.id, slot, cardId })
  }

  return (
    <section className="hex-draft" aria-labelledby="hex-title">
      <header className="hex-header">
        <div>
          <h2 id="hex-title"><Sparkles aria-hidden="true" />局外海克斯</h2>
          {!draft && <p>{isOwner ? '每人抽到三张牌，每张可刷新一次。' : '等待房主发起选牌。'}</p>}
          {draft && <p role="status">{roundComplete ? '本轮选牌已结束' : `已锁定 ${draft.locked} / ${draft.participants} 人`}</p>}
        </div>
        {mayStart && <button type="button" className="button primary" onClick={start} disabled={!!pending}>
          {pending === 'draft-start' ? '发牌中…' : draft ? '开始下一轮' : '开始选牌'}
        </button>}
        {draft && !roundComplete && <span className="hex-time" data-urgent={seconds <= 10 || undefined}>
          <Clock3 aria-hidden="true" /><span role="timer" aria-label="选牌剩余时间">{seconds === 60 ? '01:00' : `00:${String(seconds).padStart(2, '0')}`}</span>
        </span>}
      </header>
      {!!draft?.options.length && <>
        {!roundComplete && <div className="hex-time-track" aria-hidden="true"><span style={{ transform: `scaleX(${seconds / 60})` }} /></div>}
        <ul className="hex-options" key={draft.id} aria-label="当前海克斯">
          {draft.options.map((option, slot) => (
            <DraftCard key={slot} option={option} slot={slot} selected={draft.selectedSlot === slot}
              waiting={pending === `draft-refresh-${slot}`} disabled={!!pending || !!locked}
              onPick={() => update('pick', slot, option.card.id)}
              onRefresh={() => update('refresh', slot, option.card.id)} />
          ))}
        </ul>
        <p className="hex-hint" role="status">
          {selected ? `${draft.automatic ? '超时随机锁定' : '已锁定'}「${selected.name}」`
            : seconds === 0 ? '时间到，正在从当前三张牌里随机补选。'
            : '每张牌可刷新一次。超时会从当前三张牌中随机锁定。'}
        </p>
      </>}
      {draft && draft.options.length === 0 && <p className="hex-hint">你将在下一轮收到牌。</p>}
      {error && <p className="error hex-hint" role="alert">{error.message}</p>}
    </section>
  )
}
