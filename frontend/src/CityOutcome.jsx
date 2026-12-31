import ChangeDirection from './ChangeDirection.jsx'
import { BanquetReplay, Cups, Goblet } from './Banquet.jsx'
import { Coins, Crown, Target, Trophy, Swords, Check, X, Gem, Users } from 'lucide-react'
import { cityOutcomeHeadline } from './city-outcomes.js'
import { cityAdjustmentText } from './city-events.js'
import { cityNumber as number, signedPercent } from './city-outcomes.js'
import './city-outcome.css'

export { BanquetReplay }

export function CityMark({ result, adjustment }) {
  if (!result || result.complete === false) {
    return <span>{cityOutcomeHeadline(result) || (adjustment && cityAdjustmentText(adjustment, true))}</span>
  }
  if (result.kind === 'banquet' && result.cups?.length) return <Cups result={result}/>
  if (result.kind === 'onePiece') {
    const TreasureIcon = result.greedy ? Gem : Users
    return <span className="city-mark" title={result.summary}><TreasureIcon/>
      {result.greedy ? result.contested ? '争抢失败' : '独吞' : result.automatic ? '超时平分' : '平分'}
      <span data-sign={Math.sign(result.change)}>{result.change > 0 ? '+' : ''}{number(result.change)}</span>
    </span>
  }
  const Icon = {
    tournament: Trophy, deathBook: Target, treasury: Coins, emperor: result.role === 'emperor' ? Crown : Swords,
  }[result.kind]
  const headline = cityOutcomeHeadline(result)
  if (!Icon) return <span>{headline}</span>
  return <span className="city-mark" title={headline}>
    <Icon size={17}/>
    {result.kind === 'deathBook' ? <>{result.task} <progress aria-label={result.task} value={result.progress} max={result.goal}/>
      {result.success ? <Check size={16}/> : <X size={16}/>}</> : result.kind === 'tournament' ?
      result.contests.filter(c => c.prize > 0).map(c => <span key={c.metric}>{c.label}</span>) :
      result.kind === 'emperor' ? (result.role === 'emperor' ? '皇帝' : '挑战者') : '补助'}
    {result.percent != null ? signedPercent(result.percent) : '+' + number(result.change)}
  </span>
}

export default function CityOutcome({ result }) {
  if (!result) return null
  if (result.complete === false) return <p className="city-outcome-unavailable">{result.summary}</p>
  return <div className="city-outcome" aria-label="城邦结算明细">
    {result.kind === 'onePiece' && <div className="city-outcome-facts">
      <div><span>独吞人数</span><strong>{result.claimants}</strong></div>
      <div><span>获得宝藏</span><strong>{result.recipients ? result.recipients + ' 人' : '宝藏沉海'}</strong></div>
      <div><span>你的选择</span><strong>{result.greedy ? result.contested ? '独吞 −5%' : '独吞' : result.automatic ? '超时平分' : '平分'}</strong></div>
    </div>}
    {result.kind === 'banquet' && <div className="city-wine-cups">{result.cups.map((cup, i) => <section key={i} data-wine={cup.wine === '美酒' ? 'good' : 'poison'}>
      <span>{cup.label}</span><strong><Goblet wine={cup.wine} size={40}/>{cup.wine}<span>{signedPercent(cup.percent)}</span></strong>
      <small>原敬{cup.offeredWine} · {cup.decisionBy}{cup.swapped ? '选择换杯' : '直接饮下'}{cup.toastAutomatic || cup.swapAutomatic ? ' · 含超时随机选择' : ''}</small>
    </section>)}</div>}
    {result.kind === 'tournament' && <>
      <div className="city-contests-scroll"><table className="city-contests"><thead><tr><th>项目</th><th>你的成绩</th><th>房间最高</th><th>获奖者</th><th>你的奖励</th></tr></thead>
        <tbody>{result.contests.map((contest, i) => <tr key={contest.metric + i}>
          <th>{contest.label}</th><td>{number(contest.value)}</td><td>{number(contest.highest)}</td>
          <td>{contest.status === 'missing' ? '数据不全，本项不发奖' : contest.winners.join('、')}</td><td>{contest.prize ? '+' + number(contest.prize) : '—'}</td>
        </tr>)}</tbody></table></div>
      <p>{result.sweepBonus ? '独占三冠，额外 +4,000 伤害' : '未独占三冠，没有额外奖励'}</p>
      <small>并列时平分该项 4,000；除不尽的余数按对局席位顺序补齐。</small>
    </>}
    {result.kind === 'deathBook' && <div className="deathbook-progress" data-completed={result.success}>
      <span>{result.success ? '已完成' : '未完成'} · {result.task}</span><strong>{number(result.progress)} / {result.goal}</strong>
      <progress value={Math.min(result.progress, result.goal)} max={result.goal} aria-label={result.task} />
      <small>达成奖励 +{result.bonus}%</small><b>本局 {signedPercent(result.percent)}</b>
    </div>}
    {result.kind === 'treasury' && result.goldGap != null && <>
      <div className="city-outcome-facts">
        <div><span>获得金币</span><strong>{number(result.gold)}</strong><small>队内平均 {number(result.averageGold)}</small></div>
        <div><span>补助前伤害</span><strong>{number(result.beforeDamage)}</strong><small>队内平均 {number(result.averageDamage)}</small></div>
      </div>
      {result.prize > 0 && <small>金币差 {number(result.goldGap)}，伤害差 {number(result.damageGap)}。取较小值，最多补 6,000 点。</small>}
    </>}
    {result.kind === 'treasury' && result.rank && <>
      <div className="city-outcome-facts"><div><span>获得金币</span><strong>{number(result.gold)}</strong></div><div><span>金币排名</span><strong>{result.tied > 1 && '并列'}第{result.rank}名</strong></div><div><span>国库赏赐</span><strong>+{number(result.prize)}</strong></div></div>
      {result.tied > 1 && <small>第{result.rank}至{result.rank + result.tied - 1}名共 {number(result.pool)} 伤害，{result.tied} 人平分。</small>}
    </>}
    {result.kind === 'treasury' && result.richest && <>
      <div className="city-outcome-facts"><div><span>房间人均金币</span><strong>{number(result.averageGold)}</strong></div><div><span>国库增伤</span><strong>{signedPercent(result.percent)}</strong></div><div><span>你的首富赏赐</span><strong>+{number(result.prize)}</strong></div></div>
      <p>首富：{result.richest.join('、')}{result.richest.length > 1 ? ' · 平分 6,000 伤害' : ' · 获得 6,000 伤害'}</p><small>你的金币 {number(result.gold)}；人均 12,000 / 15,000 / 18,000 对应 +5% / +10% / +15%。</small>
    </>}
    {result.kind === 'emperor' && <>
      <div className="city-outcome-facts"><div><span>皇帝 · {result.emperorNickname}</span><strong>{number(result.emperorRaw)}</strong><small>原始伤害</small></div><div><span>你的原始伤害</span><strong>{number(result.raw)}</strong></div><div><span>你的城邦增幅</span><strong>{signedPercent(result.percent)}</strong></div></div>
      <p>超过皇帝：{result.challengers.length ? result.challengers.join('、') : '无人'}</p>
      <small>{result.role === 'emperor' ? '15% − ' + result.challengers.length + ' × 5% = ' + signedPercent(result.percent) : '原伤必须高于皇帝才加8%，相同不算超过。'}</small>
    </>}
    <div className="city-outcome-total"><span>城邦加减伤</span><ChangeDirection direction={result.change > 0 ? 'up' : result.change < 0 ? 'down' : 'same'} /><span>{result.change > 0 ? '+' : ''}{number(result.change)}</span></div>
    {result.percent != null && <small>先算海克斯，再以 {number(result.beforeDamage)} 伤害计算城邦增幅。{result.kind === 'treasury' && '首富赏赐最后加上。'}</small>}
  </div>
}
