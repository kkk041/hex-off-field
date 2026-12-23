import { createContext, memo, useContext, useEffect, useRef, useState } from 'react'
import { ChevronRight, CookingPot, Egg, Gift, PartyPopper, Rose, ShieldCheck, Stamp } from 'lucide-react'
import Avatar from './Avatar.jsx'
import { useMemberPopover } from './MemberActions.jsx'
import './match-reactions.css'

const gifts = {
  rose: { name: '赠送玫瑰', Icon: Rose },
  egg: { name: '丢臭鸡蛋', Icon: Egg },
  seal: { name: '献上玉玺', Icon: Stamp },
  pardon: { name: '发免死金牌', Icon: ShieldCheck },
  pan: { name: '递一口锅', Icon: CookingPot },
  fireworks: { name: '放礼花', Icon: PartyPopper },
}

export const ReactionContext = createContext({ marks: [] })

export function TeammateAvatar({ member, room, act, pending, error }) {
  const { id, trigger, popover, open, setOpen } = useMemberPopover()
  const [choosing, setChoosing] = useState(false)
  const [amount, setAmount] = useState(1)
  const [attempted, setAttempted] = useState(false)
  const game = room.latestGame
  const available = !!game?.participants?.[member.id]
  const label = `与${member.nickname}互动`

  async function send(kind) {
    setAttempted(true)
    const sent = await act('reaction', `/rooms/matches/${game.platformId}/${game.gameId}/reactions`, {
      roomCode: room.code, targetUserId: member.id, kind, amount,
    })
    if (sent) popover.current?.hidePopover()
  }

  return <>
    <button ref={trigger} className="room-member-avatar-button" type="button" popoverTarget={id}
      title={label} aria-label={label} aria-haspopup="dialog" aria-expanded={open}>
      <Avatar person={member} />
      <span className="reaction-corner"><Gift aria-hidden="true" /></span>
    </button>
    <div id={id} ref={popover} className="room-member-popover reaction-picker" role="dialog" aria-label={label}
      data-compact={!choosing || !available || undefined} data-anchor="center"
      popover="auto" onToggle={event => { setOpen(event.newState === 'open'); setChoosing(false); setAmount(1); setAttempted(false) }}>
      {open && <>
        {!available && <p className="reaction-unavailable"><Gift aria-hidden="true" />{game ? '这位队友未参加最近一局' : '首局结算后可互动'}</p>}
        {!choosing && available && <button type="button" className="reaction-open" onClick={() => setChoosing(true)}>
          <PartyPopper aria-hidden="true" />互动<ChevronRight aria-hidden="true" />
        </button>}
        {choosing && available && <>
          <header><strong>{member.nickname}</strong><span>最近一局</span></header>
          <div className="reaction-amount" role="group" aria-label="赠送数量">
            {[1, 10, 20].map(n => <button type="button" key={n} aria-pressed={amount === n}
              onClick={() => setAmount(n)} disabled={!!pending}>×{n}</button>)}
          </div>
          <div className="reaction-options">
            {Object.entries(gifts).map(([kind, { name, Icon }]) => <button type="button" key={kind} data-gift={kind}
              disabled={!!pending} onClick={() => send(kind)}><Icon aria-hidden="true" />{name}</button>)}
          </div>
          {attempted && error?.action === 'reaction' && <p className="error" role="alert">{error.message}</p>}
        </>}
      </>}
    </div>
  </>
}

// Keep completed groups mounted when a poll appends new imprints.
const cellsPerBatch = 20
const ReactionBatch = memo(function ReactionBatch({ seed, kind, start, count }) {
  const { Icon } = gifts[kind]
  return Array.from({ length: count }, (_, index) => {
    const ordinal = start + index
    return <span key={ordinal} data-gift={kind} data-ordinal={ordinal}
      style={landing(seed, ordinal)}><Icon /></span>
  })
})

// Stable scatter across clients and reloads, with jitter inside each cell.
function landing(seed, ordinal) {
  let hash = 0
  for (const char of `${seed}/${Math.floor(ordinal / cellsPerBatch)}`) hash = Math.imul(hash ^ char.charCodeAt(0), 16777619)
  const cell = ((hash >>> 0) + ordinal * 13) % cellsPerBatch
  const random = () => {
    hash = (Math.imul(hash, 1664525) + 1013904223) >>> 0
    return hash / 4294967296
  }
  hash ^= Math.imul(ordinal, 2654435761)
  return {
    left: `${3 + (cell % 10 + random() * .78) * 9.4}%`,
    top: `${14 + Math.floor(cell / 10) * 42 + random() * 29}%`,
    '--tilt': `${random() * 78 - 39}deg`, '--size': `${19 + random() * 11}px`,
  }
}

function flyToMark(mark, sender, delay) {
  const end = mark.getBoundingClientRect()
  const x = end.left + end.width / 2
  const y = end.top + end.height / 2
  const projectile = document.createElement('span')
  projectile.className = 'reaction-projectile'
  projectile.dataset.gift = mark.dataset.gift
  projectile.setAttribute('aria-hidden', 'true')
  projectile.append(mark.querySelector('svg').cloneNode(true))
  projectile.style.left = `${x}px`
  projectile.style.top = `${y}px`
  projectile.style.animationDelay = `${delay}ms`
  projectile.style.setProperty('--delay', `${delay}ms`)
  projectile.style.setProperty('--dx', `${sender.left + sender.width / 2 - x}px`)
  projectile.style.setProperty('--dy', `${Math.max(0, sender.top + sender.height / 2) - y}px`)
  document.body.append(projectile)
  projectile.addEventListener('animationend', event => {
    if (event.animationName === 'gift-flight') projectile.remove()
  })
  mark.animate([{ opacity: 0 }, { opacity: 1, scale: 1.4 }, { scale: 1 }], { duration: 330, delay: delay + 450, fill: 'backwards' })
  return projectile
}

export function ReactionField({ participantId }) {
  const { marks, matchKey, viewerId } = useContext(ReactionContext)
  const reactions = marks.filter(item => item.participantId === participantId && Object.hasOwn(gifts, item.kind))
  const field = useRef(null)
  const previous = useRef(marks)
  const flying = useRef(new Set())
  useEffect(() => {
    const active = flying.current
    return () => active.forEach(projectile => projectile.remove())
  }, [])
  useEffect(() => {
    const old = previous.current
    previous.current = marks
    const node = field.current
    if (!viewerId || !node || node.closest('[inert], [hidden]') || !node.getClientRects().length) return
    const active = flying.current
    for (const item of active) if (!item.isConnected) active.delete(item)
    for (const reaction of reactions) {
      const before = old.find(item => item.kind === reaction.kind && item.participantId === participantId)?.count ?? 0
      if (before >= reaction.count) continue
      if (viewerId === reaction.senderId) node.scrollIntoView({ block: 'nearest', behavior: 'instant' })
      const bounds = node.getBoundingClientRect()
      if (bounds.bottom < 0 || bounds.top > innerHeight || matchMedia('(prefers-reduced-motion: reduce)').matches) continue
      const origin = document.querySelector(`[data-member-id="${reaction.senderId}"]`) ?? document.querySelector('.room-header-spectators summary')
      if (!origin) continue
      const sender = origin.getBoundingClientRect()
      const fresh = [...node.querySelectorAll(`[data-gift="${reaction.kind}"]`)].filter(el => Number(el.dataset.ordinal) >= before)
      fresh.forEach((mark, index) => active.add(flyToMark(mark, sender, index * 48)))
    }
  }, [marks, participantId, viewerId])
  if (!reactions.length) return null
  return <span ref={field} className="reaction-field" aria-hidden="true">
    {reactions.flatMap(({ kind, count }) => {
      const seed = `${matchKey}/${participantId}/${kind}`
      return Array.from({ length: Math.ceil(count / cellsPerBatch) }, (_, index) => {
        const start = index * cellsPerBatch
        return <ReactionBatch key={`${seed}/${start}`} seed={seed} kind={kind}
          start={start} count={Math.min(cellsPerBatch, count - start)} />
      })
    })}
  </span>
}

export function ReactionMarks({ participantId, compact = false }) {
  const { marks } = useContext(ReactionContext)
  const reactions = marks.filter(item => item.participantId === participantId && Object.hasOwn(gifts, item.kind))
  if (!reactions.length) return null
  const summary = reactions.map(({kind, count, sender}) => `${gifts[kind].name} ×${count}${sender ? ` · 最近来自${sender}` : ''}`).join('，')
  return <span className="reaction-marks" data-compact={compact || undefined} aria-live="polite" title={summary} aria-label={summary}>
    {compact && reactions.length > 1 ? <span className="reaction-mark" data-gift="mixed">
      <Gift aria-hidden="true" /><b>{reactions.reduce((sum, gift) => sum + gift.count, 0)}</b>
    </span> : reactions.map(({kind, count}) => {
      const { Icon } = gifts[kind]
      return <span className="reaction-mark" data-gift={kind} key={kind}>
        <Icon aria-hidden="true" />{count > 1 && <b>{count}</b>}
      </span>
    })}
  </span>
}
