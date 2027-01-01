import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { desktop, request } from './api.js'
import { timeoutSignal } from './request-timeout.js'
import { collectorView, collectorAction } from './collector-draft.js'

const localCollector = 'http://127.0.0.1:38717'

const channelKey = userId => 'hexofffield.collector-tab.' + userId

export function useCollectorDraft(room, user, pending, error, act) {
  const view = !desktop && collectorView(room, user, pending, error)
  const latest = useRef(null)
  latest.current = { view, act }
  const roundId = view?.roundId
  useEffect(() => {
    if (!roundId) return
    const lifetime = new AbortController()
    let timer, channel
    async function exchange() {
      channel = sessionStorage.getItem(channelKey(user.id))
      if (channel) {
        try {
          const response = await fetch(localCollector + '/draft', {
            method: 'POST', headers: { 'Content-Type': 'application/json' }, redirect: 'error',
            body: JSON.stringify({ channel, view: latest.current.view }), signal: timeoutSignal(2000, lifetime.signal),
          })
          if (response.ok) {
            const { action } = await response.json()
            const args = collectorAction(latest.current.view, action)
            if (args && !lifetime.signal.aborted) void latest.current.act(...args)
          }
        } catch { /* A closed collector leaves the browser draft fully usable. */ }
      }
      if (!lifetime.signal.aborted) timer = setTimeout(exchange, channel ? 350 : 1000)
    }
    void exchange()
    return () => {
      lifetime.abort()
      clearTimeout(timer)
      if (channel) void fetch(localCollector + '/draft', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, redirect: 'error',
        body: JSON.stringify({ channel, view: null }), signal: timeoutSignal(1500),
      }).catch(() => {})
    }
  }, [roundId, user?.id])
}

export function useCollectorConnection(roomCode, serverStatus, history = false, userId) {
  const [localStatus, setLocalStatus] = useState(null)
  const needsConnection = !desktop && !!roomCode

  useEffect(() => {
    if (!needsConnection) return
    const lifetime = new AbortController()
    let nextCheck
    async function check() {
      const signal = timeoutSignal(5000, lifetime.signal)
      let observed = null
      try {
        const response = await fetch(`${localCollector}/status`, { signal, cache: 'no-store', redirect: 'error' })
        if (!response.ok) return
        const { status, draftBridge } = await response.json()
        observed = status
        if (status === 'available') {
          const { code } = await request('/collector/auto-pair-code', { history }, signal)
          const channel = draftBridge ? crypto.randomUUID().replaceAll('-', '') : undefined
          const accepted = await fetch(`${localCollector}/pair`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ code, channel }), signal, redirect: 'error',
          })
          if (accepted.ok || accepted.status === 409) observed = 'connecting'
          if (accepted.ok && channel) sessionStorage.setItem(channelKey(userId), channel)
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
  return observed === 'linked' ? serverStatus : observed || serverStatus
}

export function useDesktopCollector(user, serverStatus) {
  const [localStatus, setLocalStatus] = useState(null)
  const userId = desktop && user?.accountStatus !== 'unselected' && (user?.riotId || user?.pendingRiotId || user?.gameAccounts?.length) ? user.id : null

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
          const signal = timeoutSignal(5000, lifetime.signal)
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
