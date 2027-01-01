import { targetSelectionClosed } from './card-constraints.js'

export function draftKey(room, user) {
  const draft = room?.draft
  if (!user || !room?.code || room.spectating || !draft || draft.simulation || draft.settled ||
      targetSelectionClosed(room.gameflow?.phase) || !(draft.locked < draft.participants) ||
      !draft.options?.length || draft.selections?.some(s => s.userId === user.id) ||
      !(draft.deadlineAt > draft.serverNow)) return null
  return [room.code, draft.id, user.id].join('/')
}

// A background route change can mount the room later than the new deal.
// Never resize a native window until the actual choices are in an open dialog.
export function watchDraftDialog(show, restore) {
  let current = null
  const check = () => {
    const next = document.querySelector('.room-draft-dialog[open] .hex-options .hex-pick')
      ?.closest('.room-draft-dialog')
    if (current === next || (!current && !next)) return
    if (current) restore()
    current = next
    if (next) show()
  }
  const observer = new MutationObserver(check)
  observer.observe(document.getElementById('root'), { subtree: true, childList: true, attributes: true, attributeFilter: ['open'] })
  check()
  return () => {
    observer.disconnect()
    if (current) restore()
  }
}
