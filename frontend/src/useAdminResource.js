import { useEffect, useState } from 'react'
import { request } from './api.js'

// Tag every response with its request so a previous module/page can never render
// as the next one, including the render before effect cleanup runs.
export default function useAdminResource(path, revision = 0) {
  const [attempt, setAttempt] = useState(0)
  const [result, setResult] = useState(null)
  const key = path ? JSON.stringify([path, revision, attempt]) : null
  useEffect(() => {
    if (!path) return
    const controller = new AbortController()
    request(path, undefined, controller.signal).then(data => {
      if (!controller.signal.aborted) setResult({ key, data })
    }).catch(error => {
      if (!controller.signal.aborted) setResult({ key, error: error.message })
    })
    return () => controller.abort()
  }, [path, key])
  const current = result?.key === key ? result : null
  return { data: current?.data ?? null, error: current?.error ?? '', loading: !!path && !current, retry: () => setAttempt(n => n + 1) }
}
