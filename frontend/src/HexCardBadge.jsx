import { hexCategory } from './hex-categories.js'
import { useId, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import HexEmblem from './HexEmblem.jsx'
import HexCardAuthor from './HexCardAuthor.jsx'
import { isUniqueCard } from './card-constraints.js'
import './hex-card-badge.css'

export default function HexCardBadge({ card, automatic = false, iconOnly = false }) {
  const [open, setOpen] = useState(false)
  const [position, setPosition] = useState(null)
  const anchor = useRef(null)
  const tooltip = useRef(null)
  const id = useId()
  useLayoutEffect(() => {
    if (!open || !card) return
    function place() {
      const box = anchor.current?.getBoundingClientRect()
      if (!box || !tooltip.current) return
      const width = tooltip.current.offsetWidth
      const height = tooltip.current.offsetHeight
      setPosition({ left: Math.max(8, Math.min(box.left, window.innerWidth - width - 8)), top: Math.max(8, box.bottom + 9 + height <= window.innerHeight - 8 ? box.bottom + 9 : box.top - height - 9) })
    }
    place()
    window.addEventListener('resize', place)
    window.addEventListener('scroll', place, true)
    return () => { window.removeEventListener('resize', place); window.removeEventListener('scroll', place, true) }
  }, [open, card?.id])
  if (!card) return <span className="hex-card-unselected">未选择海克斯</span>
  const category = hexCategory(card)
  function hide() { setOpen(false); setPosition(null) }
  return <>
    <button type="button" ref={anchor} className={`hex-card-badge${iconOnly ? ' icon-only' : ''}`} data-category={category} aria-label={`${card.name}：查看海克斯效果`} aria-describedby={open ? id : undefined}
      onMouseEnter={() => setOpen(true)} onMouseLeave={hide} onFocus={() => setOpen(true)} onBlur={hide} onClick={() => setOpen(true)} onKeyDown={event => { if (event.key === 'Escape') { hide(); event.stopPropagation() } }}>
      <HexEmblem card={card} className="hex-badge-emblem" />{!iconOnly && <span>{card.name}</span>}{automatic && !iconOnly && <small>自动</small>}
    </button>
    {open && createPortal(<div ref={tooltip} id={id} role="tooltip" className="hex-card-tooltip" style={{ left: position?.left ?? 0, top: position?.top ?? 0, visibility: position ? 'visible' : 'hidden' }}>
      <header><HexEmblem card={card} /><div><span>{[category, isUniqueCard(card) && '全房唯一', '局外海克斯'].filter(Boolean).join(' · ')}</span><strong>{card.name}</strong></div></header><p>{card.effect}</p>{card.detail && <p className="hex-tooltip-detail">{card.detail}</p>}
      <HexCardAuthor card={card} />
    </div>, anchor.current?.closest('dialog[open]') ?? document.body)}
  </>
}
