import { useEffect, useMemo, useState } from 'react'

export default function useSecondsRemaining(deadlineAt, serverNow, active = true) {
  const deadline = useMemo(() => {
    if (!deadlineAt) return null
    return performance.now() + deadlineAt - serverNow
  }, [deadlineAt, serverNow])
  const [sample, setSample] = useState(() => performance.now())

  useEffect(() => {
    if (deadline === null || !active) return
    let timer
    function update() {
      const now = performance.now()
      setSample(now)
      const remaining = deadline - now
      if (remaining > 0) timer = window.setTimeout(update, Math.max(1, remaining % 1000 || 1000))
    }
    update()
    return () => window.clearTimeout(timer)
  }, [deadline, active])

  return deadline === null ? 0 : Math.max(0, Math.ceil((deadline - sample) / 1000))
}
