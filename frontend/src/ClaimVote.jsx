import { useState } from 'react'
import { ThumbsDown, ThumbsUp } from 'lucide-react'
import useSecondsRemaining from './useSecondsRemaining.js'
import './claim-vote.css'

export default function ClaimVote({ vote, nickname, onVote }) {
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const remaining = useSecondsRemaining(vote.pending ? vote.deadline : null, vote.serverNow)
  const votes = [
    ['同意', vote.voters.filter(voter => voter.approved === true)],
    ['反对', vote.voters.filter(voter => voter.approved === false)],
    ['未投票', vote.voters.filter(voter => voter.approved == null)],
  ]

  async function submit(approved) {
    setPending(true)
    setError('')
    try {
      await onVote(approved)
    } catch (failure) {
      setError(failure.message)
    } finally {
      setPending(false)
    }
  }

  return <section className="claim-vote" aria-label="邀功小子投票">
    <div className="claim-vote-heading"><div><h3>邀功小子 · {nickname}</h3><p>我的表现很不错！</p></div>
      <strong>{vote.pending ? remaining > 0 ? '剩余 ' + remaining + ' 秒' : '正在结算' : '伤害 ' + (vote.rate > 0 ? '+' : '') + vote.rate + '%'}</strong></div>
    <dl>{votes.map(([label, voters]) => <div key={label}><dt>{label} · {voters.length}</dt><dd>{voters.length ? voters.map(voter => voter.nickname).join('、') : '—'}</dd></div>)}</dl>
    {vote.pending && vote.canVote && remaining > 0 && <div className="claim-vote-actions">
      <button className="button primary" type="button" disabled={pending} onClick={() => submit(true)}><ThumbsUp aria-hidden="true" />同意</button>
      <button className="button secondary" type="button" disabled={pending} onClick={() => submit(false)}><ThumbsDown aria-hidden="true" />反对</button>
    </div>}
    {error && <p className="error" role="alert">{error}</p>}
  </section>
}
