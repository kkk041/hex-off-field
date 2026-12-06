export const isUniqueCard = card => card?.rule?.kind === 'postGame' || (card?.rule?.kind === 'fun' && card.rule.variant === 'underdog')
export const requiresTarget = card => card?.rule?.kind === 'postGame' && card.rule.variant === 'duel'
export function categoryForRule(rule) {
  if (rule.kind === 'postGame') return rule.variant === 'dateTail' ? '趣味' : '协作'
  return { conversion: '转化', fun: '趣味', interaction: '协作', milestone: '战术' }[rule.kind] ?? '战术'
}
