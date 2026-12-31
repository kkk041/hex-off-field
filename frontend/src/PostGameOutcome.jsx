import './post-game.css'
import { Repeat2, Gift, ChevronDown, MailOpen, Ban, Ticket, ShieldAlert, Trophy, ScrollText, ArrowDownLeft, ArrowUpRight, Bomb, Swords, Crown, Target, Shield, Coins, Flag, Gem, Link2 } from 'lucide-react'
import { CityMark } from './CityOutcome.jsx'
import { cityNumber } from './city-outcomes.js'
import { outcomeMarks } from './outcome-marks.js'

const symbols = {
  receive: MailOpen, send: Gift, take: ArrowDownLeft, give: ArrowUpRight, swap: Repeat2,
  bomb: Bomb, duel: Swords, crown: Crown, target: Target, shield: Shield, loan: Coins,
  flag: Flag, treasure: Gem, link: Link2, note: ScrollText,
}

function OutcomeMark({ mark: { kind, label, amount, unit, note } }) {
  const Icon = symbols[kind]
  return <span className="outcome-mark" data-kind={kind} title={note} aria-label={note}>
    <Icon aria-hidden="true"/><span>{label}</span>
    {Number.isFinite(amount) && <span data-sign={Math.sign(amount)}>{amount > 0 ? '+' : amount < 0 ? '−' : ''}{cityNumber(Math.abs(amount))}{unit}</span>}
  </span>
}

export default function PostGameOutcome({ result, outcome: supplied }) {
  const outcome = supplied ?? result?.postGame ?? {}
  const excluded = result?.excludedFromRanking
  const transfer = outcome.story?.shuffleTransfer
  const city = outcome.story?.cityResult
  const notes = [...(outcome.notes ?? []), ...(result?.teamEffects ?? [])]
  const marks = outcomeMarks(outcome, result?.teamEffects, result?.nickname)
  if (!city && !excluded && !transfer && !marks.length && !outcome.doublePenalty && !outcome.extraPenalty && !outcome.rewardAccess) return null
  return <section className="post-game-outcome" aria-label="赛后互动结果">
    <details><summary className="post-game-badges">
      {excluded && <strong className="post-game-restored"><Trophy/>退出伤害排名</strong>}
      {outcome.doublePenalty && <strong className="post-game-penalty"><ShieldAlert/>惩罚 ×2</strong>}
      {outcome.extraPenalty && <strong className="post-game-penalty"><ShieldAlert/>额外惩罚 ×1</strong>}
      {outcome.rewardAccess === 'restored' && <strong className="post-game-restored"><Ticket/>恢复奖励</strong>}
      {outcome.rewardAccess === 'blocked' && <strong className="post-game-blocked"><Ban/>无奖励资格</strong>}
      {city && <CityMark result={city}/>}
      {transfer && <span className="shuffle-receipt"><Repeat2 aria-hidden="true" />{transfer.originalCard.name} → {transfer.receivedCard.name}</span>}
      {marks.map((mark, i) => <OutcomeMark key={i} mark={mark}/>)}
      <span className="post-game-more">明细<ChevronDown size={15}/></span>
    </summary>
    {transfer && <p>来自 {transfer.fromNickname}</p>}
    {!!outcome.lateBonus && <p>天子再次夺冠 +{cityNumber(outcome.lateBonus)}</p>}
    {notes?.map((note, i) => <p key={i}>{note}</p>)}
    {city?.summary && !notes?.includes(city.summary) && <p>{city.summary}</p>}
    {(outcome.doublePenalty || outcome.extraPenalty || outcome.rewardAccess) && <small>惩罚与奖励按房间约定执行。</small>}
    </details>
  </section>
}
