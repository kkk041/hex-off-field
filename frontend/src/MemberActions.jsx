import { useId, useLayoutEffect, useRef, useState } from 'react'
import { ChevronDown, Crown, UserMinus } from 'lucide-react'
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
      const center = box.left + box.width / 2
      const anchor = panel.dataset.anchor === 'center' ? center - panel.offsetWidth / 2 : box.left
      const member = panel.hasAttribute('data-compact') ? trigger.current.closest('.room-member-rows > li') : null
      const slot = member?.getBoundingClientRect()
      const stacked = member?.querySelector('.room-member-info')?.getBoundingClientRect().top >= box.bottom
      const bottom = stacked ? slot.bottom : box.bottom
      let left = Math.max(8, Math.min(anchor, right - panel.offsetWidth - 8))
      const below = bottom + panel.offsetHeight + 16 <= innerHeight
      let top = below ? bottom + 8 : box.top - panel.offsetHeight - 8
      let side = below ? 'bottom' : 'top'
      if (member && !stacked) {
        const labels = member.querySelectorAll('.room-member-heading > *, .room-member-hex-line > *, .room-member-city-role, .room-member-prediction')
        const afterLabels = Math.max(box.right, ...Array.from(labels, label => label.getBoundingClientRect().right)) + 12
        if (afterLabels + panel.offsetWidth <= Math.min(slot.right, right - 8)) {
          left = afterLabels
          top = box.top + (box.height - panel.offsetHeight) / 2
          side = 'right'
        }
      }
      panel.dataset.side = side
      panel.style.setProperty('--anchor-x', `${center - left}px`)
      panel.style.left = `${left}px`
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

export default function MemberActions({ teammates, spectators, capacity, pending, onAction }) {
  const { id, trigger, popover, open, setOpen } = useMemberPopover()

  function request(action, member, spectator) {
    popover.current.hidePopover()
    onAction({ action, id: member.id, spectator })
  }

  function group(members, spectator) {
    if (!members.length) return null
    return <section className="room-manager-group">
      <h3>{spectator ? '观战席' : '对战席'}</h3>
      {members.map(member => <div className="room-manager-row" key={member.id}>
        <Avatar person={member} />
        <strong title={member.nickname}>{member.nickname}</strong>
        {!spectator && <button type="button" className="room-transfer-button" disabled={!!pending}
          aria-label={`转让房主给${member.nickname}`} aria-haspopup="dialog" onClick={() => request('transfer-owner', member, false)}>
          <Crown aria-hidden="true" />转让房主
        </button>}
        <button type="button" disabled={!!pending} aria-label={`移出${member.nickname}`} aria-haspopup="dialog"
          onClick={() => request('kick', member, spectator)}>
          <UserMinus aria-hidden="true" />移出
        </button>
      </div>)}
    </section>
  }

  return <>
    <button ref={trigger} type="button" className="room-member-manager" popoverTarget={id}
      title="转让房主、移出队员或观众" aria-haspopup="dialog" aria-expanded={open}>
      队员管理 <span>{teammates.length + 1}/{capacity}</span><ChevronDown aria-hidden="true" />
    </button>
    <div ref={popover} id={id} popover="auto" role="dialog" aria-label="队员管理" className="room-member-popover room-management-panel"
      onToggle={event => setOpen(event.newState === 'open')}>
      {open && group(teammates, false)}
      {open && group(spectators, true)}
    </div>
  </>
}
