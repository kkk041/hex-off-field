import './post-game.css'

export default function PostGameOutcome({ outcome, excluded }) {
  if (!outcome) return null
  return <section className="post-game-outcome" aria-label="赛后互动结果">
    <div className="post-game-badges">
      {excluded && <strong className="post-game-restored">退出伤害排名</strong>}
      {outcome.doublePenalty && <strong className="post-game-penalty">双倍惩罚 ×2</strong>}
      {outcome.extraPenalty && <strong className="post-game-penalty">额外惩罚 ×1</strong>}
      {outcome.rewardAccess === 'restored' && <strong className="post-game-restored">可参与赛后奖励</strong>}
      {outcome.rewardAccess === 'blocked' && <strong className="post-game-blocked">本局无奖励资格</strong>}
    </div>
    {outcome.notes?.map((note, i) => <p key={i}>{note}</p>)}
    {(outcome.doublePenalty || outcome.extraPenalty || outcome.rewardAccess) && <small>惩罚与奖励按房间约定执行。</small>}
  </section>
}
