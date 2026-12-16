import { useEffect, useRef, useState } from 'react'
import FriendsPanel from './FriendsPanel.jsx'

export default function FriendsDrawer({ user, room, close }) {
  const dialog = useRef(null)
  const dismissingPopover = useRef(false)
  const [closing, setClosing] = useState(false)
  useEffect(() => {
    const element = dialog.current
    const previousFocus = document.activeElement
    element.showModal()
    return () => {
      element.close()
      if (previousFocus instanceof HTMLElement && previousFocus.isConnected) previousFocus.focus({ preventScroll: true })
    }
  }, [])
  useEffect(() => {
    if (!closing) return
    const timer = setTimeout(close, 240)
    return () => clearTimeout(timer)
  }, [closing, close])
  function dismiss() {
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) close()
    else setClosing(true)
  }
  return <dialog ref={dialog} className="friends-dialog friends-drawer" data-closing={closing || undefined} aria-label="好友"
    onKeyDownCapture={event => {
      if (event.key !== 'Escape') return
      const popover = dialog.current.querySelector(':popover-open')
      dismissingPopover.current = Boolean(popover)
      if (popover) {
        event.preventDefault()
        event.stopPropagation()
        popover.hidePopover()
      }
    }}
    onCancel={event => { event.preventDefault(); if (!dismissingPopover.current) dismiss(); dismissingPopover.current = false }}
    onAnimationEnd={event => { if (closing && event.target === event.currentTarget) close() }}
    onClick={event => { if (event.target === event.currentTarget) dismiss() }}>
    <FriendsPanel user={user} room={room} onClose={dismiss} />
  </dialog>
}
