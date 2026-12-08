import { useState } from 'react'
import { ChevronDown, ChevronUp, TrendingDown } from 'lucide-react'
import HexCardBadge from './HexCardBadge.jsx'
import { isCityTie } from './city-events.js'
import PostGameOutcome from './PostGameOutcome.jsx'
import { compareSettlementResults, lowestSettlementIds, settlementDisplayOrder } from './scoreboard.js'
import './settlement.css'

import { calculationFacts } from './settlement-math.js'
const numbers = new Intl.NumberFormat('zh-CN')
const fmt = value => Number.isFinite(value) ? numbers.format(value) : '未提供'

const reviewLabels = {
  pending: '待房主确认',
  approved: '挑战达标',
  rejected: '挑战未达标',
  ineligible: '挑战条件未满足',
}

function SettlementRow({ player, rank, game, lowest, tied, renderIcon, onReview, pendingReview }) {
  const [expanded, setExpanded] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const result = player.result
  const delta = result.adjustedDamage - result.originalDamage
  const cityApplied = result.preCityDamage != null
  const cityComparison = game.settlement.cityComparison
  const isSolo = cityComparison?.soloParticipantId === result.participantId
  const cityRole = isSolo ? '公狗' : '女生宿舍'
  const cardBadge = <HexCardBadge card={result.card} automatic={result.automatic} />
  const deltaLabel = cityApplied ? '海克斯与城邦净变化' : delta < 0 ? '海克斯净扣分' : '海克斯加成'
  const facts = calculationFacts(result, game)
  async function submit(approved) {
    setSaving(true)
    setError('')
    try {
      await onReview(player.participantId, approved)
    } catch (error) {
      setError(error.message)
    } finally {
      setSaving(false)
    }
  }
  return <li className={`settlement-entry${player.own ? ' is-self' : ''}${lowest ? ' is-lowest' : ''}`}>
    <div className="settlement-entry-summary">
    <div className="settlement-entry-heading">
      {!pendingReview && !result.excludedFromRanking && <span className="settlement-position" aria-label={`本局第${rank}名`}>#{rank}</span>}
      {renderIcon(player)}
      <div className="settlement-person">
        <strong>{result.nickname}{player.own && <small>我</small>}{lowest && <span className="settlement-lowest-label"><TrendingDown aria-hidden="true" />{tied ? '并列最低' : '最低'}</span>}</strong>
        {cityApplied && cityComparison ? <div className="hex-city-pair">
          {cardBadge}
          <span className="hex-city-role" data-solo={isSolo}>{isSolo ? `公狗 +${cityComparison.soloBonusPercent}%` : cityRole}</span>
        </div> : cardBadge}
      </div>
    </div>
    <div className="settlement-equation" aria-label={`原始伤害 ${result.originalDamage} 加上${deltaLabel} ${delta} 等于最终伤害 ${result.adjustedDamage}`}>
      <div className="settlement-original"><span>原始伤害</span><strong>{fmt(result.originalDamage)}</strong></div><b aria-hidden="true">{delta < 0 ? '−' : '+'}</b>
      <div className={`settlement-bonus${delta < 0 ? ' is-negative' : ''}`}><span>{deltaLabel}</span><strong>{fmt(Math.abs(delta))}</strong></div><b aria-hidden="true">=</b>
      <div className="settlement-final"><span>{pendingReview ? '暂算伤害' : '最终伤害'}</span><strong>{fmt(result.adjustedDamage)}</strong></div>
    </div>
    <button type="button" className="button quiet settlement-detail-button" aria-label={`${result.nickname}的计算详情`} aria-expanded={expanded} aria-controls={`calculation-${player.participantId}`} onClick={() => setExpanded(v => !v)}>{expanded ? '收起' : '详情'}{expanded ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}</button>
    </div>
    {result.displayDamage != null && <p className="settlement-reverse">两极反转彩蛋 <strong>{result.displayDamage}</strong><span>仅倒序展示，排名按真实分数</span></p>}
    {result.cardDisabled && <p className="settlement-card-status">{result.reason}</p>}
    {!pendingReview && <PostGameOutcome outcome={result.postGame} excluded={result.excludedFromRanking} />}
    {result.manualReview && <div className="settlement-review">
      <div><strong>{reviewLabels[result.manualReview]}</strong>
        {result.manualReview === 'ineligible' && <p>{result.reason}</p>}
      </div>
      {game.canReview && result.manualReview === 'pending' && <div className="settlement-review-actions">
        <button type="button" className="button quiet" disabled={saving} onClick={() => submit(false)}>判定未达标</button>
        <button type="button" className="button secondary" disabled={saving} onClick={() => submit(true)}>确认达标</button>
      </div>}
      {error && <p className="error" role="alert">{error}</p>}
    </div>}
    {expanded && <section id={`calculation-${player.participantId}`} className="settlement-calculation" aria-label={`${result.nickname}的计算详情`}>
      <p>{cityApplied ? `海克斯结算后 ${fmt(result.preCityDamage)}，计入「${cityRole}」的城邦规则后为 ${fmt(result.adjustedDamage)}。` : delta === 0 ? '本局海克斯净变化为0，具体过程见下方。' : '海克斯净变化包含个人牌效与好友互动。'}</p>
      <p className="calculation-rule"><strong>{result.card?.name ?? '未选牌'}</strong>{result.card?.effect}</p>{result.card?.detail && <p>{result.card.detail}</p>}
      {!!facts.length && <dl>{facts.map(([label, value], i) => <div key={i}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>}
      {result.appliedCard && <p>本局实际抽中：{result.appliedCard.name} · {result.appliedCard.effect}</p>}
      <h4>个人牌效与最终结算</h4><p>{result.reason ?? '本局没有额外的个人计算说明。'}</p>
      {result.teamEffects?.length > 0 && <><h4>好友互动明细</h4><ul>{result.teamEffects.map((note, i) => <li key={i}>{note}</li>)}</ul></>}
      <small>卡牌版本：{result.card?.id ?? '无'} · 结算规则版本：{game.settlement.version} · 原始数据与历史牌效均保留</small>
    </section>}
  </li>
}

export default function SettlementBoard({ game, players, renderIcon, onReview, pendingReview }) {
  const ordered = settlementDisplayOrder(players)
  const lowest = isCityTie(game.settlement) ? new Set() : lowestSettlementIds(players.map(p => p.result))
  const ranked = players.filter(player => !player.result.excludedFromRanking)
  return <ol className="settlement-ranking" aria-label={pendingReview ? '房间成员暂算伤害' : '最低伤害优先、本人随后，其余按伤害排列的房间成员'}>{ordered.map(player => <SettlementRow key={player.participantId} player={player} rank={game.settlement.cityComparison ? (ranked.some(p => compareSettlementResults(p.result, player.result) < 0) ? 2 : 1) : 1 + ranked.filter(p => compareSettlementResults(p.result, player.result) < 0).length} game={game} lowest={!pendingReview && lowest.has(player.participantId)} tied={lowest.size > 1} renderIcon={renderIcon} onReview={onReview} pendingReview={pendingReview} />)}</ol>
}
