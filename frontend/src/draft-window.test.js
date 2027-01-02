import test from 'node:test'
import assert from 'node:assert/strict'
import { checkedRoomState, draftKey, watchDraftDialog } from './draft-window.js'
import { collectorView, collectorAction } from './collector-draft.js'

const user = { id: 1 }
const room = {
  code: 'ABCDEF', members: [{ id: 1, nickname: 'A', email: 'private' }, { id: 2, nickname: 'B' }],
  draft: { id: 72, locked: 1, participants: 2, deadlineAt: 200, serverNow: 120, dealtUserIds: [1, 2],
    options: [{ card: { id: 'fun_002' } }, { card: { id: 'fun_003' }, refreshable: false }] },
}

test('incomplete deals are retried without shifting slots or rejecting waiting rooms', () => {
  for (const value of [null, { room: null }, { room: { members: [] } }, { room },
    { room: { ...room, draft: { ...room.draft, options: [] } } }, collectorView(room, user)]) {
    assert.equal(checkedRoomState(value), value)
  }
  assert.throws(() => checkedRoomState({ room: { ...room, members: null } }))
  for (const change of [{ options: null }, { options: [null, room.draft.options[1]] }, { options: [{}] },
    { dealtUserIds: {} }, { selections: [null] }]) {
    assert.throws(() => checkedRoomState({ room: { ...room, draft: { ...room.draft, ...change } } }))
  }
  const restored = checkedRoomState(collectorView(room, user))
  assert.equal(collectorAction(restored, { kind: 'pick', roundId: 72, slot: 1, cardId: 'fun_003' })[2].slot, 1)
})

test('floating drafts require an open, unexpired deal before the match', () => {
  assert.equal(draftKey(room, user), 'ABCDEF/72/1')
  for (const phase of ['GameStart', 'InProgress', 'InGame', 'Reconnect', 'WaitingForStats', 'PreEndOfGame', 'EndOfGame']) {
    assert.equal(draftKey({ ...room, gameflow: { phase } }, user), null)
    assert.equal(collectorView({ ...room, gameflow: { phase } }, user), null)
  }
  for (const change of [{ serverNow: 200 }, { locked: 2 }, { settled: true }, { simulation: true }, { options: [] }, { selections: [{ userId: 1 }] }]) {
    assert.equal(draftKey({ ...room, draft: { ...room.draft, ...change } }, user), null)
  }
  assert.equal(draftKey({ ...room, spectating: true }, user), null)
})

test('show only after choices mount, restore immediately when they disappear', t => {
  let check, node = null
  const calls = []
  globalThis.MutationObserver = class {
    constructor(cb) { check = cb }
    observe() {}
    disconnect() { calls.push('disconnect') }
  }
  globalThis.document = { querySelector: () => node, getElementById: () => ({}) }
  t.after(() => { delete globalThis.MutationObserver; delete globalThis.document })
  const stop = watchDraftDialog(() => calls.push('open'), () => calls.push('restore'))
  check()
  assert.deepEqual(calls, [])
  const dialog = {}
  node = { closest: () => dialog }
  check()
  check()
  node = null
  check()
  stop()
  assert.deepEqual(calls, ['open', 'restore', 'disconnect'])
})

test('only the current deal and allowed actions cross the web collector bridge', () => {
  const view = collectorView(room, user)
  assert.equal(view.room.members[0].email, undefined)
  const action = { kind: 'pick', roundId: 72, slot: 0, cardId: 'fun_002', targetUserId: 2 }
  assert.equal(collectorAction(view, action)[1], '/rooms/draft/pick')
  assert.equal(collectorAction(view, { ...action, kind: 'refresh' })[1], '/rooms/draft/refresh')
  for (const patch of [{ roundId: 99 }, { kind: 'start' }, { slot: 1 }, { cardId: 'wrong' }, { targetUserId: 5 },
    { kind: 'refresh', slot: 1, cardId: 'fun_003' }]) {
    assert.equal(collectorAction(view, { ...action, ...patch }), null)
  }
})
