import { draftKey } from './draft-window.js'
import { targetSelectionClosed } from './card-constraints.js'

export function collectorView(room, user, pending, error) {
  const draft = room?.draft
  if (!user || !draft || draft.settled || draft.simulation || room.spectating ||
      targetSelectionClosed(room.gameflow?.phase)) return null
  const invite = draft.bindingInvite
  const incoming = invite && invite.targetId === user.id && !invite.declined && !invite.expired && invite.expiresAt > draft.serverNow
  if (!incoming && !draftKey(room, user)) return null
  const { id, locked, participants, options, deadlineAt, serverNow, dealtUserIds, city,
    citySoloUserId, citySoloBonusPercent, cityDamageCapPercent, rebelUserId, bindingInvite } = draft
  return {
    roundId: id, userId: user.id, pending, incoming: !!incoming,
    error: error?.roundId === id ? { action: error.action, message: error.message, code: error.code } : null,
    room: {
      code: room.code, members: room.members.map(({ id, nickname }) => ({ id, nickname })),
      draft: { id, locked, participants, options, deadlineAt, serverNow, dealtUserIds, city,
        citySoloUserId, citySoloBonusPercent, cityDamageCapPercent, rebelUserId, bindingInvite,
        introStartedAt: draft.adventure?.startedAt },
    },
  }
}

// Treat responses from the local port as untrusted. The page chooses the endpoint
// and checks the deal, slot and current card again before submitting an action.
export function collectorAction(view, action) {
  if (!view || !action || view.pending || action.roundId !== view.roundId) return null
  const { kind, roundId, slot, cardId, targetUserId, predictedDamage, choice, inviteId, accept } = action
  const draft = view.room.draft
  if (view.incoming) {
    if (kind !== 'binding' || inviteId !== draft.bindingInvite.id || typeof accept !== 'boolean') return null
    return ['draft-binding', '/rooms/draft/binding', { roundId, inviteId, accept }]
  }
  if (!['pick', 'refresh'].includes(kind) || !Number.isInteger(slot) || !draft.options[slot] ||
      cardId !== draft.options[slot].card.id) return null
  if (kind === 'refresh' && (draft.options[slot].refreshed || draft.options[slot].refreshable === false)) return null
  if ([targetUserId, choice].some(id => id != null && (id === view.userId || !draft.dealtUserIds?.includes(id)))) return null
  if (predictedDamage != null && (!Number.isSafeInteger(predictedDamage) || predictedDamage < 0)) return null
  return ['draft-' + kind + '-' + slot, '/rooms/draft/' + kind, { roundId, slot, cardId, targetUserId, predictedDamage, choice }]
}
