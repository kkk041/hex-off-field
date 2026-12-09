export const isUniqueCard = card => (card?.rule?.kind === 'postGame' && card.rule.variant !== 'rebelHunt')
  || (card?.rule?.kind === 'fun' && ['underdog', 'previousHalf'].includes(card.rule.variant))
  || (card?.rule?.kind === 'milestone' && card.rule.variant === 'noItemsEight')
export const requiresConsent = card => card?.rule?.kind === 'postGame' && card.rule.variant === 'twin'
export const appliesImperialBrand = card => card?.rule?.kind === 'postGame' && card.rule.variant === 'imperialBrand'
export const isRebelHunt = card => card?.id === 'rebel_hunt'
export const requiresTarget = card => card?.rule?.kind === 'postGame' && ['duel', 'twin', 'hatred', 'imperialBrand'].includes(card.rule.variant)
export const targetLabel = card => ({ duel: '挑战对手', imperialBrand: '要打上烙印的队友' })[card?.rule?.variant] ?? '队友'
export const targetSelectionClosed = phase => [
  'GameStart', 'InProgress', 'InGame', 'Reconnect', 'WaitingForStats', 'PreEndOfGame', 'EndOfGame',
].includes(phase)
export function categoryForRule(rule) {
  if (rule.kind === 'postGame') return ['dateTail', 'scratch'].includes(rule.variant) ? '趣味' : '协作'
  return { conversion: '转化', fun: '趣味', interaction: '协作', milestone: '战术' }[rule.kind] ?? '战术'
}
