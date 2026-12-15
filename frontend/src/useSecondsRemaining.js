import { useEffect, useMemo, useState } from 'react'

export default function useSecondsRemaining(deadlineAt, serverNow) {
  const deadline = useMemo(() => {
    if (!deadlineAt) return null
    return performance.now() + deadlineAt - serverNow
  }, [deadlineAt, serverNow])
  const [sample, setSample] = useState(() => performance.now())

  useEffect(() => {
    if (deadline === null) return
    function update() { setSample(performance.now()) }
    update()
    const ticker = window.setInterval(update, 200)
    return () => window.clearInterval(ticker)
  }, [deadline])

  return deadline === null ? 0 : Math.max(0, Math.ceil((deadline - sample) / 1000))
}
