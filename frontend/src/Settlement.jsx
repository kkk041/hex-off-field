import { cityAdjustmentText } from './city-events.js'
import { useState } from 'react'
import { ChevronDown, ChevronUp } from 'lucide-react'
import ChangeDirection from './ChangeDirection.jsx'
import HexCardBadge from './HexCardBadge.jsx'
import { isCityTie } from './city-events.js'
import PostGameOutcome from './PostGameOutcome.jsx'
import LowestDamageSeal from './LowestDamageSeal.jsx'
import { appliesImperialBrand } from './card-constraints.js'
import { compareSettlementResults, lowestSettlementIds, settlementDisplayOrder } from './scoreboard.js'
import './settlement.css'

import { calculationFacts, scarsReplacementRate } from './settlement-math.js'
const numbers = new Intl.NumberFormat('zh-CN')
const fmt = value => Number.isFinite(value) ? numbers.format(value) : '未提供'

const reviewLabels = {
  pending: '待房主确认',
  approved: '挑战达标',
  rejected: '挑战未达标',
  ineligible: '挑战条件未满足',
}

function DamageDelta({ label, value }) {
  const direction = value > 0 ? 'up' : value < 0 ? 'down' : 'same'
  const sign = value > 0 ? '+' : value < 0 ? '−' : ''
  return <div className="settlement-delta" data-direction={direction}>
    <dt>{label}</dt>
    <dd><ChangeDirection direction={direction} /> {sign}{fmt(Math.abs(value))}</dd>
  </div>
}

function SettlementChanges({ result }) {
  if (result.cityAdjustment?.kind === 'perfectFarewell') {
    return <dl className="settlement-deltas" aria-label="伤害变动">
      <DamageDelta label="历史平均调整" value={result.adjustedDamage - result.originalDamage} />
    </dl>
  }
  const hexDelta = (result.preCityDamage ?? result.adjustedDamage) - result.originalDamage
  const cityDelta = result.preCityDamage == null ? 0 : result.adjustedDamage - result.preCityDamage
  // Interactions in stored settlements expose these totals in the calculation note.
  const interaction = result.reason?.match(/互动：赠出(\d+)，收到(\d+)，扣除(\d+)/)
  const [, donated = 0, received = 0, deducted = 0] = interaction ?? []
  return <dl className="settlement-deltas" aria-label="伤害变动">
    <DamageDelta label="海克斯净变化" value={hexDelta} />
    {cityDelta !== 0 && <DamageDelta label="城邦净变化" value={cityDelta} />}
    {Number(donated) > 0 && <DamageDelta label="互动赠出" value={-Number(donated)} />}
    {Number(received) > 0 && <DamageDelta label="互动收到" value={Number(received)} />}
    {Number(deducted) > 0 && <DamageDelta label="互动扣除" value={-Number(deducted)} />}
  </dl>
}

function SettlementRow({ player, rank, game, renderIcon, onReview, pendingReview }) {
  const [expanded, setExpanded] = useState(false)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')
  const result = player.result
  const delta = result.adjustedDamage - result.originalDamage
  const cityApplied = result.preCityDamage != null
  const perfectFarewell = result.cityAdjustment?.kind === 'perfectFarewell'
  const cityComparison = game.settlement.cityComparison
  const isSolo = cityComparison?.soloParticipantId === result.participantId
  const cityRole = isSolo ? '孤立者' : '团队'
  const cardBadge = <HexCardBadge card={result.card} automatic={result.automatic} />
  const deltaLabel = perfectFarewell ? '房间历史平均调整' : cityApplied ? '海克斯与城邦净变化' : delta < 0 ? '海克斯净扣分' : '海克斯加成'
  const facts = calculationFacts(result, game)
  const taken = game.players.find(player => player.participantId === result.participantId)?.stats?.totalDamageTaken
  const scarsRate = scarsReplacementRate(result, game)
  const healingReplacement = result.healingReplacement
  const replacement = healingReplacement ?? (scarsRate && Number.isFinite(taken) ? Math.floor(taken * scarsRate / 100) : null)
  const replacementLabel = healingReplacement != null ? '总治疗量 × 100%' : '承伤 × ' + scarsRate + '%'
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
  return <li className={`settlement-entry${player.own ? ' is-self' : ''}`}>
    <div className="settlement-entry-summary">
    <div className="settlement-entry-heading">
      {!pendingReview && !result.excludedFromRanking && <span className="settlement-position" aria-label={`本局第${rank}名`}>#{rank}</span>}
      {renderIcon(player)}
      <div className="settlement-person">
        <strong>{result.nickname}{player.own && <span className="match-self-tag">我</span>}</strong>
        {cityApplied && cityComparison ? <div className="hex-city-pair">
          {cardBadge}
          <span className="hex-city-role" data-solo={isSolo}>{cityRole}{isSolo && ` +${cityComparison.soloBonusPercent}%`}</span>
        </div> : cardBadge}
      </div>
    </div>
    {replacement != null ? <div className="settlement-equation" aria-label={`${replacementLabel} 得到替代原伤 ${replacement}，最终伤害 ${result.adjustedDamage}`}>
      <div className="settlement-original"><span>原始伤害</span><strong>{fmt(result.originalDamage)}</strong></div>
      <b aria-hidden="true">→</b>
      <div className="settlement-bonus"><span>{replacementLabel}</span><strong>{fmt(replacement)}</strong></div>
      <b aria-hidden="true">{replacement === result.adjustedDamage ? '=' : '→'}</b>
      <div className="settlement-final"><span>{pendingReview ? '暂算伤害' : '最终伤害'}</span><strong>{fmt(result.adjustedDamage)}</strong></div>
    </div> : <div className="settlement-equation" aria-label={`原始伤害 ${result.originalDamage} 加上${deltaLabel} ${delta} 等于最终伤害 ${result.adjustedDamage}`}>
      <div className="settlement-original"><span>原始伤害</span><strong>{fmt(result.originalDamage)}</strong></div><b aria-hidden="true">{delta < 0 ? '−' : '+'}</b>
      <div className={`settlement-bonus${delta < 0 ? ' is-negative' : ''}`}><span>{deltaLabel}</span><span className="settlement-equation-change"><ChangeDirection direction={delta > 0 ? 'up' : delta < 0 ? 'down' : 'same'} />{fmt(Math.abs(delta))}</span></div><b aria-hidden="true">=</b>
      <div className="settlement-final"><span>{pendingReview ? '暂算伤害' : '最终伤害'}</span><strong>{fmt(result.adjustedDamage)}</strong></div>
    </div>}
    <button type="button" className="button quiet settlement-detail-button" aria-label={`${result.nickname}的计算详情`} aria-expanded={expanded} aria-controls={`calculation-${player.participantId}`} onClick={() => setExpanded(v => !v)}>{expanded ? '收起' : '详情'}{expanded ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}</button>
    </div>
    {result.displayDamage != null && <p className="settlement-reverse">两极反转彩蛋 <strong>{result.displayDamage}</strong><span>仅倒序展示，排名按真实分数</span></p>}
    {result.cardDisabled && <p className="settlement-card-status">{result.reason}</p>}
    {!pendingReview && <PostGameOutcome outcome={result.postGame} excluded={result.excludedFromRanking} />}
    {result.manualReview && <div className="settlement-review">
      <div><strong>{result.damagePrediction && '土块 · '}{reviewLabels[result.manualReview]}</strong>
        {result.damagePrediction && <dl className="settlement-prediction" aria-label="土块达标核对">
          <div><dt>锁定预估</dt><dd>{fmt(result.damagePrediction.expected)}</dd></div>
          <div><dt>达标区间</dt><dd>{fmt(result.damagePrediction.lower)} – {fmt(result.damagePrediction.upper)}</dd></div>
          <div><dt>实际原伤</dt><dd>{fmt(result.originalDamage)}</dd></div>
        </dl>}
        {(result.manualReview === 'ineligible' || appliesImperialBrand(result.card)) && <p>{result.reason}</p>}
        {result.damagePrediction && result.manualReview === 'pending' && <p>请房主确认玩家正常输出，没有故意控分。</p>}
      </div>
      {game.canReview && result.manualReview === 'pending' && <div className="settlement-review-actions">
        <button type="button" className="button quiet" disabled={saving} onClick={() => submit(false)}>判定未达标</button>
        <button type="button" className="button secondary" disabled={saving} onClick={() => submit(true)}>确认达标</button>
      </div>}
      {error && <p className="error" role="alert">{error}</p>}
    </div>}
    {expanded && <section id={`calculation-${player.participantId}`} className="settlement-calculation" aria-label={`${result.nickname}的计算详情`}>
      <SettlementChanges result={result} />
      {result.cityAdjustment && <p>{cityAdjustmentText(result.cityAdjustment)}</p>}
      <p>{perfectFarewell ? `本局原始伤害 ${fmt(result.originalDamage)}，计入该玩家在本房间的历史原始伤害后，平均为 ${fmt(result.adjustedDamage)}。` : cityApplied ? `海克斯结算后 ${fmt(result.preCityDamage)}，计入${cityComparison ? `「${cityRole}」的` : ''}城邦规则后为 ${fmt(result.adjustedDamage)}。` : replacement != null ? `${replacementLabel} = ${fmt(replacement)}，替代原始伤害。` : delta === 0 ? '本局海克斯净变化为0，具体过程见下方。' : '海克斯净变化包含个人牌效与好友互动。'}</p>
      <p className="calculation-rule"><strong>{result.card?.name ?? '未选牌'}</strong>{result.card?.effect}</p>{result.card?.detail && <p>{result.card.detail}</p>}
      {!!facts.length && <dl>{facts.map(([label, value], i) => <div key={i}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>}
      {result.appliedCard && <p>本局实际抽中：{result.appliedCard.name} · {result.appliedCard.effect}</p>}
      <h4>个人牌效与最终结算</h4><p>{result.reason ?? '本局没有额外的个人计算说明。'}</p>
      {result.teamEffects?.length > 0 && <><h4>好友互动明细</h4><ul>{result.teamEffects.map((note, i) => <li key={i}>{note}</li>)}</ul></>}
    </section>}
  </li>
}

export default function SettlementBoard({ game, players, renderIcon, onReview, pendingReview, lowestDamageEffect }) {
  const ordered = settlementDisplayOrder(players)
  const lowest = pendingReview || isCityTie(game.settlement)
    ? new Set() : lowestSettlementIds(players.map(p => p.result))
  const sealed = ordered.filter(player => lowest.has(player.participantId))
  const remaining = ordered.filter(player => !lowest.has(player.participantId))
  const ranked = players.filter(player => !player.result.excludedFromRanking)
  function renderRow(player) {
    const ahead = ranked.filter(other => compareSettlementResults(other.result, player.result) < 0)
    const rank = game.settlement.cityComparison && ahead.length > 0 ? 2 : 1 + ahead.length
    return <SettlementRow key={player.participantId} player={player} rank={rank}
      game={game} renderIcon={renderIcon} onReview={onReview} pendingReview={pendingReview} />
  }

  return <ol className="settlement-ranking" aria-label={pendingReview ? '房间成员暂算伤害' : '房间成员结算伤害'}>
    {sealed.length > 0 && <li className="settlement-seal-group" role="presentation">
      <LowestDamageSeal count={sealed.length} effect={lowestDamageEffect} />
      <ol className="settlement-seal-members" aria-label={sealed.length > 1 ? '并列伤害最低的玩家' : '伤害最低的玩家'}>
        {sealed.map(renderRow)}
      </ol>
    </li>}
    {remaining.map(renderRow)}
  </ol>
}
