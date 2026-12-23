const numbers = new Intl.NumberFormat('zh-CN')
export const cityNumber = value => Number.isFinite(value) ? numbers.format(value) : '未提供'
export const signedPercent = value => (value > 0 ? '+' : '') + value + '%'
export function cityOutcomeHeadline(result) {
  if (!result) return ''
  if (result.complete === false) return '条件或数据不足 · 本局不加不扣'
  if (result.kind === 'tournament') return '比赛奖励 +' + cityNumber(result.change)
  if (result.kind === 'emperor') return (result.role === 'emperor' ? '皇帝' : '挑战者') + ' · ' + signedPercent(result.percent)
  if (result.kind === 'deathBook') return `${result.task} · ${result.success ? signedPercent(result.percent) : '未完成'}`
  if (result.kind === 'treasury' && result.goldGap != null) {
    if (!result.damageGap) return '伤害已达均值 · 无补助'
    if (!result.goldGap) return '金币已达均值 · 无补助'
    return `国库补助 +${cityNumber(result.prize)}`
  }
  if (result.kind === 'treasury' && result.rank) return `金币${result.tied > 1 ? '并列' : ''}第${result.rank}名 · +${cityNumber(result.prize)}`
  if (result.kind === 'treasury') return '国库 ' + signedPercent(result.percent) + (result.prize ? ' · 首富 +' + cityNumber(result.prize) : '')
  if (result.kind === 'banquet') return (result.cups ?? []).map(cup => cup.wine).join(' + ') + ' · ' + signedPercent(result.percent)
  return result.summary ?? ''
}
