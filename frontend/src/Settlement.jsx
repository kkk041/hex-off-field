import { useState } from 'react'
import { ChevronDown, ChevronUp, TrendingDown } from 'lucide-react'
import HexCardBadge from './HexCardBadge.jsx'
import PostGameOutcome from './PostGameOutcome.jsx'
import { lowestSettlementIds, settlementDisplayOrder } from './scoreboard.js'
import './settlement.css'

import { calculationFacts } from './settlement-math.js'
const numbers = new Intl.NumberFormat('zh-CN')
const fmt = value => Number.isFinite(value) ? numbers.format(value) : '未提供'

export function LowestNotice({ names, damage, tied = false, adjusted = false, players = [], renderIcon }) {
  return <div className="damage-spotlight" role="note">
    {players.length > 0 && renderIcon ? <div className="damage-spotlight-portraits">{players.map(player => <span key={player.participantId}>{renderIcon(player)}</span>)}</div> : <span className="damage-spotlight-icon"><TrendingDown aria-hidden="true" /></span>}
    <div><span className="damage-spotlight-label">{adjusted ? '本局结算最低' : '我方原始伤害最低'}{tied && ' · 并列'}</span><strong>{names.join('、')}</strong></div>
    <div className="damage-spotlight-number"><strong>{fmt(damage)}</strong><span>{adjusted ? '最终结算伤害' : '原始对英雄伤害'}</span></div>
  </div>
}

function SettlementRow({ player, rank, game, lowest, tied, renderIcon }) {
  const [expanded, setExpanded] = useState(false)
  const result = player.result
  const delta = result.adjustedDamage - result.originalDamage
  const facts = calculationFacts(result, game)
  return <li className={`settlement-entry${player.own ? ' is-self' : ''}${lowest ? ' is-lowest' : ''}`}>
    <div className="settlement-entry-summary">
    <div className="settlement-entry-heading">
      <span className="settlement-position" aria-label={`结算伤害第${rank}名`}>#{rank}</span>
      {renderIcon(player)}
      <div className="settlement-person"><strong>{result.nickname}{player.own && <small>我</small>}{lowest && <span className="settlement-lowest-label"><TrendingDown aria-hidden="true" />{tied ? '并列最低' : '最低'}</span>}</strong><HexCardBadge card={result.card} automatic={result.automatic} /></div>
    </div>
    <div className="settlement-equation" aria-label={`原始伤害 ${result.originalDamage} 加上海克斯净变化 ${delta} 等于最终伤害 ${result.adjustedDamage}`}>
      <div><span>原始伤害</span><strong>{fmt(result.originalDamage)}</strong></div><b aria-hidden="true">{delta < 0 ? '−' : '+'}</b>
      <div className={`settlement-bonus${delta < 0 ? ' is-negative' : ''}`}><span>{delta < 0 ? '海克斯净扣分' : '海克斯加成'}</span><strong>{fmt(Math.abs(delta))}</strong></div><b aria-hidden="true">=</b>
      <div className="settlement-final"><span>最终伤害</span><strong>{fmt(result.adjustedDamage)}</strong></div>
    </div>
    <button type="button" className="button quiet settlement-detail-button" aria-label={`${result.nickname}的计算详情`} aria-expanded={expanded} aria-controls={`calculation-${player.participantId}`} onClick={() => setExpanded(v => !v)}>{expanded ? '收起' : '详情'}{expanded ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}</button>
    </div>
    {result.displayDamage != null && <p className="settlement-reverse">两极反转彩蛋 <strong>{result.displayDamage}</strong><span>仅倒序展示，排名按真实分数</span></p>}
    <PostGameOutcome outcome={result.postGame} />
    {expanded && <section id={`calculation-${player.participantId}`} className="settlement-calculation" aria-label={`${result.nickname}的计算详情`}>
      <p>{delta === 0 ? '本局海克斯净变化为0，具体过程见下方。' : '海克斯净变化包含个人牌效与好友互动。'}</p>
      <p className="calculation-rule"><strong>{result.card?.name ?? '未选牌'}</strong>{result.card?.effect}</p>{result.card?.detail && <p>{result.card.detail}</p>}
      {!!facts.length && <dl>{facts.map(([label, value], i) => <div key={i}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>}
      {result.appliedCard && <p>本局实际抽中：{result.appliedCard.name} · {result.appliedCard.effect}</p>}
      <h4>个人牌效与最终结算</h4><p>{result.reason ?? '本局没有额外的个人计算说明。'}</p>
      {result.teamEffects?.length > 0 && <><h4>好友互动明细</h4><ul>{result.teamEffects.map((note, i) => <li key={i}>{note}</li>)}</ul></>}
      <small>卡牌版本：{result.card?.id ?? '无'} · 结算规则版本：{game.settlement.version} · 原始数据与历史牌效均保留</small>
    </section>}
  </li>
}

export default function SettlementBoard({ game, players, renderIcon }) {
  const ordered = settlementDisplayOrder(players)
  const lowest = lowestSettlementIds(players.map(p => p.result))
  const lowPlayers = players.filter(p => lowest.has(p.participantId))
  return <>
    {!!lowPlayers.length && <LowestNotice names={lowPlayers.map(p => p.result.nickname)} players={lowPlayers} renderIcon={renderIcon} damage={lowPlayers[0].result.adjustedDamage} tied={lowPlayers.length > 1} adjusted />}
    <ol className="settlement-ranking" aria-label="最低伤害优先、本人随后，其余按伤害排列的房间成员">{ordered.map(player => <SettlementRow key={player.participantId} player={player} rank={1 + players.filter(p => p.result.adjustedDamage > player.result.adjustedDamage).length} game={game} lowest={lowest.has(player.participantId)} tied={lowest.size > 1} renderIcon={renderIcon} />)}</ol>
  </>
}
