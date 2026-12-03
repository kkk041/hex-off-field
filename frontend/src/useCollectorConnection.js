import { useEffect, useState } from 'react'
import { request } from './api.js'

const localCollector = 'http://127.0.0.1:38717'

export function useCollectorConnection(roomCode, serverStatus, history = false) {
  const [localStatus, setLocalStatus] = useState(null)
  const needsConnection = !!roomCode && (serverStatus === 'unpaired' || serverStatus === 'offline')

  useEffect(() => {
    if (!needsConnection) return
    const lifetime = new AbortController()
    let nextCheck
    async function check() {
      const signal = AbortSignal.any([lifetime.signal, AbortSignal.timeout(5000)])
      let observed = null
      try {
        const response = await fetch(`${localCollector}/status`, { signal, cache: 'no-store', redirect: 'error' })
        if (!response.ok) return
        const { status } = await response.json()
        observed = status
        if (status === 'available') {
          const { code } = await request('/collector/auto-pair-code', { history }, signal)
          const accepted = await fetch(`${localCollector}/pair`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ code }), signal, redirect: 'error',
          })
          if (accepted.ok || accepted.status === 409) observed = 'connecting'
        }
      } catch {
        // The helper or network may be temporarily unavailable. Check again on the next poll.
      } finally {
        if (!lifetime.signal.aborted) {
          setLocalStatus({ roomCode, status: observed })
          nextCheck = window.setTimeout(check, 3500)
        }
      }
    }
    void check()
    return () => { lifetime.abort(); window.clearTimeout(nextCheck) }
  }, [needsConnection, roomCode, history])

  if (!needsConnection) return serverStatus
  const observed = localStatus?.roomCode === roomCode ? localStatus.status : 'checking'
  return observed || serverStatus
}
