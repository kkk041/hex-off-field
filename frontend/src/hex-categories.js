export const hexCategories = ['增伤', '趣味']

export function hexCategory(card) {
  return hexCategories.includes(card?.category) ? card.category : null
}
