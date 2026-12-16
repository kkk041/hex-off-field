import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { desktop, request } from './api.js'

const localCollector = 'http://127.0.0.1:38717'

export function useCollectorConnection(roomCode, serverStatus, history = false, userId) {
  const [localStatus, setLocalStatus] = useState(null)
  const needsConnection = !desktop && !!roomCode && (serverStatus === 'unpaired' || serverStatus === 'offline' || serverStatus === 'accountMismatch')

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
          setLocalStatus({ roomCode, userId, status: observed })
          nextCheck = window.setTimeout(check, 3500)
        }
      }
    }
    void check()
    return () => { lifetime.abort(); window.clearTimeout(nextCheck) }
  }, [needsConnection, roomCode, history, userId])

  if (!needsConnection) return serverStatus
  const observed = localStatus?.roomCode === roomCode && localStatus?.userId === userId ? localStatus.status : 'checking'
  return observed || serverStatus
}

export function useDesktopCollector(user, serverStatus) {
  const [localStatus, setLocalStatus] = useState(null)
  const userId = desktop && (user?.riotId || user?.pendingRiotId || user?.gameAccounts?.length) ? user.id : null

  useEffect(() => {
    if (!userId) return
    const lifetime = new AbortController()
    let timer
    async function check() {
      try {
        const status = await invoke('collector_status', { userId })
        if (lifetime.signal.aborted) return
        setLocalStatus({ userId, status })
        if (status === 'available') {
          const signal = AbortSignal.any([lifetime.signal, AbortSignal.timeout(5000)])
          const { code } = await request('/collector/auto-pair-code', { desktop: true }, signal)
          if (!signal.aborted) await invoke('collector_pair', { userId, code })
        }
      } catch {
        // Retry after the next local client check or a temporary network error.
      } finally {
        if (!lifetime.signal.aborted) timer = window.setTimeout(check, 5000)
      }
    }
    void check()
    return () => {
      lifetime.abort()
      window.clearTimeout(timer)
      void invoke('collector_stop', { userId }).catch(() => {})
    }
  }, [userId])

  if (!userId) return null
  const status = localStatus?.userId === userId ? localStatus.status : 'checking'
  if (status === 'linked') return serverStatus || 'connecting'
  return status === 'available' ? 'connecting' : status
}
