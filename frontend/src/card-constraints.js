export const isUniqueCard = card => (card?.rule?.kind === 'postGame' && !['rebelHunt', 'damagePrediction', 'consorts', 'loveHate', 'prophecy', 'redPacket', 'undercover', 'regent', 'reckoning', 'honest', 'usurp', 'eradicate', 'amnesty'].includes(card.rule.variant))
  || (card?.rule?.kind === 'fun' && ['underdog', 'previousHalf'].includes(card.rule.variant))
  || (card?.rule?.kind === 'milestone' && ['noItemsEight', 'noItemsSix'].includes(card.rule.variant))
  || (card?.rule?.kind === 'interaction' && card.rule.variant === 'bloodSwap')
export const requiresDamagePrediction = card => card?.rule?.kind === 'postGame' && card.rule.variant === 'damagePrediction'
export const requiresConsent = card => card?.rule?.kind === 'postGame' && card.rule.variant === 'twin'
export const appliesImperialBrand = card => card?.rule?.kind === 'postGame' && card.rule.variant === 'imperialBrand'
export const isRebelHunt = card => card?.id === 'rebel_hunt'
export const requiresTarget = card => card?.rule?.kind === 'postGame' && ['duel', 'twin', 'hatred', 'imperialBrand', 'consorts', 'undercover', 'prophecy'].includes(card.rule.variant)
export const targetLabel = card => ({ duel: '挑战对手', imperialBrand: '要打上烙印的队友' })[card?.rule?.variant] ?? '队友'
export const targetSelectionClosed = phase => [
  'GameStart', 'InProgress', 'InGame', 'Reconnect', 'WaitingForStats', 'PreEndOfGame', 'EndOfGame',
].includes(phase)
