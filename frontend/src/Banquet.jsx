import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { ArrowRight, ArrowRightLeft, Check, CirclePlay, LockKeyhole, RotateCcw, SkipForward, Wine, X } from 'lucide-react'
import Avatar from './Avatar.jsx'
import useSecondsRemaining from './useSecondsRemaining.js'
import { signedPercent } from './city-outcomes.js'
import './banquet.css'

export function Goblet({ wine, size = 29 }) {
  const good = wine === '美酒'
  const poison = wine === '毒酒'
  const title = good ? '美酒 +8%' : poison ? '毒酒 −4%' : '尚未揭晓'
  return <svg className="feast-cup" data-kind={good ? 'gold' : poison ? 'jade' : 'sealed'} role="img" aria-label={title}
    viewBox="0 0 64 64" style={{ '--cup-size': size + 'px' }} fill="none" strokeLinejoin="round" strokeLinecap="round">
    <title>{title}</title>
    <ellipse cx="32" cy="56" rx="19" ry="4" fill="#060715" opacity=".35" />
    <g stroke="currentColor" strokeWidth="2.5">
      <path d="M30 35v12l-10 6h24l-10-6V35" fill="#583126" />
      <path d="M13 16H5q-1 14 13 13m33-13h8q1 14-13 13" />
      <path d={poison ? 'M12 12h40l-4 18-16 11-16-11Z' : 'M11 12h42Q51 39 32 40 13 39 11 12Z'} fill="var(--liquid)" />
      <path d="M16 16h9l3 20-8-7Z" fill="#fff" opacity=".23" stroke="none" />
      <ellipse cx="32" cy="12" rx="21" ry="5" fill="var(--surface)" />
      <path d="M20 11q5-2 13-2" stroke="#fff" opacity=".8" />
    </g>
    {poison ? <g fill="#e8fff9"><path d="M25 29a8 7 0 1 1 14 0l-3 2v3h-8v-3Z" /><path stroke="#134339" strokeWidth="3.6" d="M29 26h.2m5.6 0h.2"/></g>
      : good ? <path fill="#fff1bc" d="m32 18 3 7 6 2-6 2-3 7-3-7-6-2 6-2Z"/>
        : <path d="M28 23c2-6 11-3 8 2l-4 4m0 4v.2" stroke="#fff" strokeWidth="3"/>}
  </svg>
}

export function Cups({ result }) {
  return <span className="feast-score" data-minus={result.percent < 0}>
    {result.cups.map((cup, i) => <Goblet key={i} wine={cup.wine} />)}
    <span>{signedPercent(result.percent)}</span>
  </span>
}

function FeastDialog({ title, close, children, replay = false }) {
  const ref = useRef(null)
  useEffect(() => {
    const dialog = ref.current
    const frame = requestAnimationFrame(() => dialog.showModal())
    return () => { cancelAnimationFrame(frame); dialog.close() }
  }, [])
  return createPortal(<dialog className="feast-dialog" data-replay={replay || undefined} aria-label={title} ref={ref}
    onCancel={event => { event.preventDefault(); close() }}>
    <button className="feast-close" aria-label="关闭酒宴" type="button" onClick={close}><X size={20}/></button>
    <h2>{title}</h2>{children}
  </dialog>, document.body)
}

function Exchange({ swap, offered, active, size = 42 }) {
  const kept = offered === '美酒' ? '毒酒' : offered === '毒酒' ? '美酒' : undefined
  return <span className="feast-exchange" data-move={active ? swap ? 'cross' : 'drink' : undefined}>
    <Goblet wine={kept} size={size} />
    {swap ? <ArrowRightLeft size={16} /> : <ArrowRight size={16} />}
    <Goblet wine={offered} size={size} />
  </span>
}

export function Banquet({ room, userId, pending, act, error, blocked, dismissed, setDismissed }) {
  const { draft } = room
  const { startedAt, deadlineAt, own, ring = [], toastTarget } = draft.adventure
  const toast = useSecondsRemaining(startedAt + 30000, draft.serverNow)
  const left = useSecondsRemaining(Math.min(startedAt + 60000, deadlineAt), draft.serverNow)
  const stage = !left ? 'closed' : toast ? 'toast' : 'swap'
  const isToast = stage === 'toast'
  const seconds = Math.min(toast || left, left)
  const dealtUserIds = Array.isArray(draft.dealtUserIds) ? draft.dealtUserIds : []
  const eligible = !room.spectating && dealtUserIds.includes(userId) && ring.includes(userId)
  const source = ring[(ring.indexOf(userId) + ring.length - 1) % ring.length]
  const member = id => room.members.find(m => m.id === id) ?? { id, nickname: '离开的队友' }
  const value = own?.[stage]
  const label = !left ? '等待揭晓' : isToast ? '敬酒' : '换杯'
  const key = [room.code, draft.id, userId, stage].join(':')
  const [sent, setSent] = useState(null)
  const visible = eligible && !blocked && left > 0 && dismissed !== key && (value == null || sent === key)
  useEffect(() => {
    if (visible && value != null) {
      const timer = setTimeout(() => setDismissed(key), 1250)
      return () => clearTimeout(timer)
    }
  }, [key, visible, value, setDismissed])
  function choose(choice) {
    setSent(key)
    void act('adventure-' + stage, '/rooms/draft/adventure', { roundId: draft.id, action: stage, choice })
  }
  return <>
    <div className="feast-route">
      {ring.map(id => <span key={id} data-you={id === userId} title={member(id).nickname}>
        <Avatar person={member(id)} /><span>{id === userId ? '你' : member(id).nickname}</span><ArrowRight size={14} />
      </span>)}
      <RotateCcw size={15} aria-label="回到首位"/>
      {eligible && left > 0 && value == null ? <button type="button" onClick={() => setDismissed(null)}><Wine size={17}/>{label} · {seconds}s</button>
        : <small>{value != null && <Check size={16}/>}{label}{left > 0 && ' · ' + seconds + 's'}</small>}
    </div>
    {visible && <FeastDialog key={key} title={isToast ? '鸿门宴 · 敬酒' : '推杯换盏'} close={() => setDismissed(key)}>
      <div className="feast-time">{isToast ? '第一轮' : '第二轮'} · {seconds} 秒</div>
      <div className="feast-pair">
        {[isToast ? userId : source, isToast ? toastTarget : userId].map((id, i) =>
          <span key={id}><Avatar person={member(id)}/>{id === userId ? '你' : member(id).nickname}</span>)}
        {isToast ? <ArrowRight size={32}/> : <Exchange active={value != null} swap={value !== 0} />}
      </div>
      <div className="feast-choices">
        {(isToast ? ['敬毒酒','敬美酒'] : ['直接喝','换一杯']).map((name, i) =>
          <button type="button" key={name} disabled={!!pending || value != null} aria-pressed={value === i} onClick={() => choose(i)}>
            {isToast ? <Goblet wine={i ? '美酒' : '毒酒'} size={66}/> : i ? <ArrowRightLeft size={38}/> : <Wine size={38}/>}
            {name}{isToast && <small>{i ? '留毒酒 −4%' : '留美酒 +8%'}</small>}
          </button>)}
      </div>
      <p role="status"><LockKeyhole size={14}/>{value != null ? '已锁定 · 赛后揭晓' : '秘密选择 · 超时随机'}</p>
      {error?.action === 'adventure-' + stage && <p role="alert">{error.message}</p>}
    </FeastDialog>}
  </>
}

function ReplayStage({ rows, close }) {
  const [position, setPosition] = useState(() => window.matchMedia('(prefers-reduced-motion: reduce)').matches ? rows.length : 0)
  const [pass, setPass] = useState(0)
  const current = rows[position]
  function playFrom(index) {
    setPosition(index)
    setPass(v => v + 1)
  }
  return <FeastDialog title="推杯换盏" close={close} replay>
    <div className="feast-legend"><Goblet wine="美酒"/>美酒 +8% <Goblet wine="毒酒"/>毒酒 −4%</div>
    {current && <div key={pass + ':' + position} className="feast-stage">
      <div className="feast-duo">
        <span title={current.from}><small>敬酒</small>{current.from}</span>
        <Exchange active offered={current.cup.offeredWine} swap={current.cup.swapped} size={68}/>
        <span title={current.player.nickname}><small>接酒</small>{current.player.nickname}</span>
      </div>
      <div className="feast-decision">{current.cup.swapAutomatic && '随机 · '}{current.cup.swapped ? '换杯' : '直接饮下'}</div>
      <div className="feast-beat" onAnimationEnd={() => setPosition(position + 1)} />
    </div>}
    <div className="feast-film">
      {rows.map(({ player, result, cup, from }, i) =>
        <button type="button" key={player.participantId} aria-current={i === position ? 'step' : undefined}
          title={from + ' 敬给 ' + player.nickname + ' · 重看'} onClick={() => playFrom(i)}>
          <span>{from}</span>
          <span className="feast-step">{cup.swapped ? <ArrowRightLeft/> : <ArrowRight/>}{cup.swapped ? '换杯' : '直接喝'}</span>
          <span>{player.nickname}</span>
          {i < position ? <Cups result={result}/> : <span className="feast-pending" aria-label="等待揭晓"><Goblet/><Goblet/></span>}
        </button>)}
    </div>
    <div className="feast-controls">
      <button type="button" className="feast-replay" onClick={() => playFrom(0)}><RotateCcw size={16}/>再看一次</button>
      {current && <button type="button" className="feast-replay" onClick={() => setPosition(rows.length)}><SkipForward/>直接看结果</button>}
    </div>
  </FeastDialog>
}

export function BanquetReplay({ players }) {
  const [open, setOpen] = useState(false)
  const rows = players.map(player => {
    const result = player.postGame?.story?.cityResult
    const cup = result?.cups?.find(c => c.received ?? (c.label?.startsWith('收到') && c.label.endsWith('的酒')))
    const from = cup?.fromNickname ?? cup?.label?.slice(2, -2)
    if (!from || !cup.offeredWine || cup.swapped == null || result.cups.length !== 2) return null
    return { player, result, cup, from }
  })
  if (!rows.length || rows.some(row => !row)) return null
  if (rows.every(row => Number.isInteger(row.cup.seat))) rows.sort((a, b) => a.cup.seat - b.cup.seat)
  return <>
    <button type="button" className="feast-replay" onClick={() => setOpen(true)}><CirclePlay size={18}/>换杯回放</button>
    {open && <ReplayStage rows={rows} close={() => setOpen(false)}/>}
  </>
}
