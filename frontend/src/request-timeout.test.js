import test from 'node:test'
import assert from 'node:assert/strict'
import { abortReason, timeoutSignal } from './request-timeout.js'

test('request timeout works without modern AbortSignal methods', async () => {
  const signal = timeoutSignal(10)
  await new Promise(resolve => signal.addEventListener('abort', resolve, { once: true }))
  assert.equal(abortReason(signal).name, 'TimeoutError')
})

test('request cancellation follows an aborted parent before or after creation', () => {
  const parent = new AbortController()
  const pending = timeoutSignal(5000, parent.signal)
  parent.abort()
  assert.equal(pending.aborted, true)
  assert.equal(abortReason(pending).name, 'AbortError')
  assert.equal(timeoutSignal(5000, parent.signal).aborted, true)
})
