import test from 'node:test'
import assert from 'node:assert/strict'
import { roomAccountMessage } from './room-account-status.js'

test('public account messages distinguish missing evidence from confirmed problems', () => {
  const member = { riotId: '布鲁斯#CN1' }
  const pending = roomAccountMessage({ ...member, identityIssue: 'unconfirmed' })
  assert.match(pending, /布鲁斯#CN1/)
  assert.match(pending, /还没核对/)
  assert.doesNotMatch(pending, /没有查到|不在当前/)
  assert.match(roomAccountMessage({ ...member, identityIssue: 'notFound' }), /没有查到/)
  assert.match(roomAccountMessage({ ...member, identityIssue: 'notInParty' }), /不在当前 LOL 队伍/)
  assert.match(roomAccountMessage({ ...member, identityIssue: 'clientMismatch' }), /该成员电脑/)
  assert.match(roomAccountMessage({ identityIssue: 'missing' }), /还没有选择/)
  assert.match(roomAccountMessage({ identityIssue: 'duplicate' }), /与房间队友重复/)
  assert.equal(roomAccountMessage(member), null)
})
