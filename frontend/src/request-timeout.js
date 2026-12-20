// Older browsers support AbortController but not AbortSignal.any/timeout or abort reasons.
const reasons = new WeakMap()

export function abortReason(signal) {
  return reasons.get(signal) ?? signal.reason ?? new DOMException('请求已取消', 'AbortError')
}

export function timeoutSignal(milliseconds, parent) {
  const controller = new AbortController()
  const { signal } = controller
  let timer

  function cancel(reason) {
    if (signal.aborted) return
    clearTimeout(timer)
    parent?.removeEventListener('abort', parentAborted)
    reasons.set(signal, reason)
    controller.abort(reason)
  }
  function parentAborted() {
    cancel(abortReason(parent))
  }

  if (parent?.aborted) {
    parentAborted()
  } else {
    parent?.addEventListener('abort', parentAborted, { once: true })
    timer = setTimeout(() => cancel(new DOMException('请求超时', 'TimeoutError')), milliseconds)
  }
  return signal
}
