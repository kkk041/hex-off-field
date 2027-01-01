import { useEffect, useRef } from 'react'
import useSecondsRemaining from './useSecondsRemaining.js'

export function DraftDialog({ open, close, children }) {
  const dialog = useRef(null)
  useEffect(() => {
    const element = dialog.current
    if (open && !element.open) { window.dispatchEvent(new Event('room-select-hex')); element.showModal() }
    if (!open && element.open) element.close()
  }, [open])
  return <dialog ref={dialog} className="room-draft-dialog" aria-labelledby="hex-title" onCancel={event => {
    if (event.target !== event.currentTarget) return
    event.preventDefault()
    close()
  }}>
    {children}
  </dialog>
}

export function BindingInviteDialog({ invite, roundId, serverNow, sender, pending, error, act }) {
  const dialog = useRef(null)
  useEffect(() => {
    const element = dialog.current
    element.showModal()
    return () => element.close()
  }, [])

  const seconds = useSecondsRemaining(invite.expiresAt, serverNow)
  function respond(accept) {
    if (!pending && seconds > 0) void act('draft-binding', '/rooms/draft/binding', { roundId, inviteId: invite.id, accept })
  }

  return <dialog ref={dialog} className="identity-dialog" aria-labelledby="binding-invite-title"
    aria-describedby="binding-invite-effect" onCancel={event => { event.preventDefault(); respond(false) }}>
    <div className="identity-content">
      <h2 id="binding-invite-title">{sender}邀请你绑定</h2>
      <p id="binding-invite-effect">接受后，你们都会锁定「双生花」，已选的牌会被替换。双方按伤害均值结算。若均值为房间最低（含并列），两人各受双倍惩罚。</p>
      <p className="binding-invite-time"><span role="timer" aria-label="邀请剩余时间">{seconds > 0 ? `回应剩余 ${seconds} 秒` : '邀请已到期'}</span> · 拒绝或超时后，未锁牌的人至少有 30 秒改选。</p>
      {error?.action === 'draft-binding' && <p className="error" role="alert">{error.message}</p>}
      <div className="identity-actions">
        <button type="button" className="button quiet" disabled={!!pending || seconds === 0} onClick={() => respond(false)}>拒绝并选牌</button>
        <button type="button" className="button primary" disabled={!!pending || seconds === 0} onClick={() => respond(true)}>
          {pending === 'draft-binding' ? '正在回应…' : '接受绑定'}
        </button>
      </div>
    </div>
  </dialog>
}
