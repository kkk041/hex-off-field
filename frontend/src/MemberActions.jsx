import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { UserMinus } from 'lucide-react'
import Avatar from './Avatar.jsx'
import './friends.css'

export default function MemberActions({ member, pending, onRemove }) {
  const trigger = useRef(null)
  const popover = useRef(null)
  const [open, setOpen] = useState(false)
  const [position, setPosition] = useState({ left: 0, top: 0 })

  useEffect(() => {
    if (!open) return
    function close() { popover.current?.hidePopover() }
    window.addEventListener('resize', close)
    window.addEventListener('scroll', close, true)
    return () => { window.removeEventListener('resize', close); window.removeEventListener('scroll', close, true) }
  }, [open])

  function toggle() {
    if (open) { popover.current.hidePopover(); return }
    const box = trigger.current.getBoundingClientRect()
    setPosition({ left: Math.max(8, Math.min(box.left, innerWidth - 204)), top: Math.max(8, Math.min(box.bottom + 8, innerHeight - 152)) })
    popover.current.showPopover()
  }

  return <>
    <button ref={trigger} type="button" className="room-member-avatar-button" title="点击头像管理队员" aria-label={`${member.nickname}的队员操作`} aria-expanded={open} aria-haspopup="dialog" onClick={toggle}><Avatar person={member} /></button>
    {createPortal(<div ref={popover} popover="auto" role="dialog" aria-label={`${member.nickname}的队员操作`} className="room-member-popover" style={position} onToggle={event => setOpen(event.newState === 'open')}>
      <header><strong>{member.nickname}</strong></header>
      <button type="button" disabled={!!pending} onClick={() => { popover.current.hidePopover(); onRemove() }}><UserMinus aria-hidden="true" /><span>移出房间</span></button>
    </div>, document.body)}
  </>
}
