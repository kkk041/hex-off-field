import { useEffect, useState } from 'react'
import { request } from './api.js'

export const hasPendingReview = game => game?.settlement?.players.some(player => player.manualReview === 'pending' || player.claimVote?.pending)

export default function useRoomHistoryData(path, { poll = false, retryErrors = false } = {}) {
  const [data, setData] = useState(null)
  const [failure, setFailure] = useState(null)
  const [revision, setRevision] = useState(0)

  useEffect(() => {
    if (!path) return
    const controller = new AbortController()
    let timer
    let waitingForReview = false
    async function load() {
      let failed = false
      try {
        const value = await request(path, undefined, controller.signal)
        if (controller.signal.aborted) return
        waitingForReview = hasPendingReview(value)
        setFailure(null)
        setData({ path, value })
      } catch (error) {
        failed = true
        if (!controller.signal.aborted) setFailure({ path, message: error.message })
      } finally {
        if ((poll || waitingForReview || retryErrors && failed) && !controller.signal.aborted) {
          timer = window.setTimeout(load, poll ? 3000 : 2000)
        }
      }
    }
    setFailure(null)
    void load()
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [path, poll, retryErrors, revision])

  return {
    data: data?.path === path ? data.value : null,
    error: failure?.path === path ? failure.message : null,
    retry: () => setRevision(value => value + 1),
  }
}
