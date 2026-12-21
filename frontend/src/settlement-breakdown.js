import { calculationFacts } from './settlement-math.js'
import { cityAdjustmentText, cityEvents } from './city-events.js'

const numbers = new Intl.NumberFormat('zh-CN')
export const formatDamage = value => Number.isFinite(value) ? numbers.format(value) : '未提供'
const replacementVariants = new Set(['scars', 'scars60', 'enchanterHealDamage', 'previousHalf', 'roomAverage', 'roomAverageFlexible', 'twin'])
const transformationVariants = new Set(['changeDigit', 'reverseDamage'])

function conciseEvidence(result, game, after, hasInteractions) {
  if (hasInteractions || result.cardDisabled || result.manualReview || result.claimVote?.pending) return null
  const card = result.appliedCard ?? result.card
  const rule = card?.rule
  const kills = game.players.find(player => player.participantId === result.participantId)?.stats?.kills
  const rate = rule?.kind === 'milestone' ? ({ warGod: 1, warGod07: .7, warGod08: .8 })[rule.variant] : null
  // Only condense a formula when it reproduces this saved stage exactly.
  if (rate && Number.isFinite(kills) && result.originalDamage + Math.floor(result.originalDamage * kills * rate / 100) === after) {
    return {
      summary: `${kills} 次击杀 · 累计加成 ${Number((kills * rate).toFixed(2))}%`,
      formula: `${formatDamage(result.originalDamage)} × ${kills} × ${rate}% ≈ ${formatDamage(after - result.originalDamage)}`,
      rounding: '加成向下取整',
    }
  }
  return null
}

function effectSummary(result, facts, hasInteractions) {
  if (result.cardDisabled) return '牌效已失效' + (hasInteractions ? ' · 含其他联动' : '')
  if (result.manualReview === 'pending') return '待房主确认 · 当前为暂算伤害'
  if (result.claimVote?.pending) return '等待投票结果 · 当前为暂算伤害'
  if (result.manualReview === 'rejected') return '挑战未达标' + (hasInteractions ? ' · 含其他联动' : '')
  if (result.manualReview === 'ineligible') return '挑战条件未满足'
  if (hasInteractions) return '个人牌效与联动合并结算'
  const shortFacts = facts.filter(([, value]) => String(value).length <= 20 && value !== '未提供').slice(0, 2)
  if (shortFacts.length) return shortFacts.map(([label, value]) => `${label} ${value}`).join(' · ')
  return result.reason?.split(/[。；]/)[0] || '本局没有额外的计算说明'
}

export function settlementBreakdown(result, game) {
  const card = result.appliedCard ?? result.card
  const city = game.settlement?.city
  const comparison = game.settlement?.cityComparison
  const adjustment = result.cityAdjustment
  const farewell = adjustment?.kind === 'perfectFarewell' || city === 'perfectFarewell'
  const lateBonus = result.postGame?.lateBonus ?? 0
  const afterCity = result.adjustedDamage - lateBonus
  const hasCityStage = Number.isFinite(result.preCityDamage)
  const beforeCity = hasCityStage ? result.preCityDamage : afterCity
  // Saved totals are authoritative. Legacy prose never supplies numerical steps.
  const notes = [...new Set([result.reason, ...(result.teamEffects ?? []), ...(result.postGame?.notes ?? [])].filter(Boolean))]
    .filter((note, index, all) => !all.some((other, otherIndex) => otherIndex !== index && other.includes(note)))
  const hasInteractions = (result.teamEffects ?? []).some(note => !result.reason?.includes(note))
  const facts = card ? calculationFacts(result, game) : []
  const stages = []
  if (!farewell) {
    const variant = card?.rule?.variant
    const concise = conciseEvidence(result, game, beforeCity, hasInteractions)
    const amountKind = result.cardDisabled || hasInteractions ? 'delta'
      : replacementVariants.has(variant) ? 'replacement'
        : transformationVariants.has(variant) ? 'transformation' : 'delta'
    stages.push({
      kind: 'hex', card,
      title: hasInteractions ? `${card?.name ?? '队友'}与联动` : card?.name ?? '海克斯结算',
      summary: concise?.summary ?? effectSummary(result, facts, hasInteractions),
      before: result.originalDamage, after: beforeCity, amountKind,
      resultLabel: hasCityStage ? '城邦结算前' : '本局结算后',
      notes: concise ? [] : notes, facts: concise ? [] : facts,
      formula: concise?.formula, rounding: concise?.rounding,
    })
  }
  if (hasCityStage || adjustment || farewell) {
    let summary = farewell ? '按本房间历次原始伤害取平均' : '按本局城邦规则结算'
    let formula
    let rounding
    if (comparison) {
      const solo = comparison.soloParticipantId === result.participantId
      const team = game.settlement.players.filter(player => player.participantId !== comparison.soloParticipantId)
      summary = solo ? `孤立者 · 伤害增加 ${comparison.soloBonusPercent}%` : `团队成员 · 取 ${team.length} 人平均伤害`
      if (solo && Number.isFinite(comparison.soloBonusPercent) && hasCityStage) {
        formula = `${formatDamage(beforeCity)} × (1 + ${comparison.soloBonusPercent}%) ≈ ${formatDamage(result.adjustedDamage)}`
      } else if (!solo && team.length && team.every(player => Number.isFinite(player.preCityDamage))) {
        const total = team.reduce((sum, player) => sum + player.preCityDamage, 0)
        formula = `${formatDamage(total)} ÷ ${team.length} ≈ ${formatDamage(result.adjustedDamage)}`
      }
      rounding = '城邦结果四舍五入到整数'
    } else if (adjustment) {
      summary = cityAdjustmentText(adjustment)
      if (farewell) rounding = '平均伤害四舍五入到整数'
    }
    stages.push({
      kind: 'city', title: cityEvents[city]?.name ?? '城邦结算', summary,
      before: farewell ? result.originalDamage : result.preCityDamage,
      after: afterCity,
      amountKind: farewell ? 'replacement' : adjustment?.kind === 'totalMadness' ? 'transformation' : 'delta',
      resultLabel: '城邦结算后', notes: [], facts: [], formula, rounding,
    })
  }
  if (lateBonus) stages.push({
    kind: 'hex', card, title: '天子再次夺冠', summary: '额外增加自身原始伤害的5%',
    before: afterCity, after: result.adjustedDamage, amountKind: 'delta',
    resultLabel: '本局结算后', notes: [], facts: [],
  })
  return stages
}
