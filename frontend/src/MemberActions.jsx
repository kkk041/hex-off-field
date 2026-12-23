import { useId, useLayoutEffect, useRef, useState } from 'react'
import { ChevronDown, UserMinus } from 'lucide-react'
import Avatar from './Avatar.jsx'
import './friends.css'

export function useMemberPopover() {
  const id = useId()
  const trigger = useRef(null)
  const popover = useRef(null)
  const [open, setOpen] = useState(false)

  useLayoutEffect(() => {
    if (!open) return
    const panel = popover.current
    function position() {
      const box = trigger.current.getBoundingClientRect()
      const right = Math.min(innerWidth, document.body.getBoundingClientRect().right)
      const left = Math.min(box.left, right - panel.offsetWidth - 8)
      const top = box.bottom + panel.offsetHeight + 16 <= innerHeight
        ? box.bottom + 8 : box.top - panel.offsetHeight - 8
      panel.style.left = `${Math.max(8, left)}px`
      panel.style.top = `${Math.max(8, Math.min(top, innerHeight - panel.offsetHeight - 8))}px`
      panel.style.visibility = 'visible'
    }
    function close(event) {
      if (event.target instanceof Node && panel.contains(event.target)) return
      panel.hidePopover()
    }
    position()
    const observer = new ResizeObserver(position)
    observer.observe(panel)
    window.addEventListener('resize', close)
    window.addEventListener('scroll', close, true)
    return () => {
      observer.disconnect()
      panel.style.removeProperty('visibility')
      window.removeEventListener('resize', close)
      window.removeEventListener('scroll', close, true)
    }
  }, [open])

  return { id, trigger, popover, open, setOpen }
}

export default function MemberActions({ teammates, capacity, pending, onRemove }) {
  const { id, trigger, popover, open, setOpen } = useMemberPopover()
  return <>
    <button ref={trigger} type="button" className="room-member-manager" popoverTarget={id}
      title="队员管理 · 移出队友" aria-haspopup="dialog" aria-expanded={open}>
      队员管理 <span>{teammates.length + 1}/{capacity}</span><ChevronDown aria-hidden="true" />
    </button>
    <div ref={popover} id={id} popover="auto" role="dialog" aria-label="队员管理" className="room-member-popover"
      onToggle={event => setOpen(event.newState === 'open')}>
      {open && teammates.map(member => <div className="room-manager-row" key={member.id}>
        <Avatar person={member} />
        <strong>{member.nickname}</strong>
        <button type="button" disabled={!!pending} aria-label={`移出${member.nickname}`} aria-haspopup="dialog"
          onClick={() => { popover.current.hidePopover(); onRemove(member.id) }}>
          <UserMinus aria-hidden="true" />移出
        </button>
      </div>)}
    </div>
  </>
}
