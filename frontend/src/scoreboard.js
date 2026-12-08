export function ourTeamId(game) {
  const team = game.roomTeamId ?? game.players.find(player => player.own)?.teamId
  return team == null ? null : String(team)
}

export function orderedTeams(game) {
  const grouped = new Map()
  for (const player of game.players) {
    const id = String(player.teamId)
    if (!grouped.has(id)) grouped.set(id, [])
    grouped.get(id).push(player)
  }
  const own = ourTeamId(game)
  return [...grouped].sort(([a], [b]) => Number(b === own) - Number(a === own))
}

export function lowestDamageIds(players) {
  const values = players.map(player => player.stats.totalDamageDealtToChampions)
  if (!values.length || !values.every(value => Number.isFinite(value) && value >= 0)) return new Set()
  const lowest = Math.min(...values)
  return new Set(players.filter(player => player.stats.totalDamageDealtToChampions === lowest).map(player => player.participantId))
}

export function compareSettlementResults(a, b) {
  return Number(!!b.cityAward) - Number(!!a.cityAward) || b.adjustedDamage - a.adjustedDamage
}

export function lowestSettlementIds(results) {
  results = results.filter(row => !row.excludedFromRanking)
  if (results.length < 2 || !results.every(row => Number.isFinite(row.adjustedDamage) && row.adjustedDamage >= 0)) return new Set()
  const lowest = results.reduce((last, row) => compareSettlementResults(last, row) < 0 ? row : last)
  return new Set(results.filter(row => compareSettlementResults(row, lowest) === 0).map(row => row.participantId))
}

export function settlementDisplayOrder(players) {
  const ranked = players.filter(player => !player.result.excludedFromRanking)
    .sort((a, b) => compareSettlementResults(a.result, b.result) || a.participantId - b.participantId)
  const lowest = lowestSettlementIds(ranked.map(player => player.result))
  const first = ranked.find(player => lowest.has(player.participantId) && player.own) ?? ranked.find(player => lowest.has(player.participantId))
  const self = ranked.find(player => player.own && player !== first)
  const pinned = [first, self].filter(Boolean)
  return [...pinned, ...ranked.filter(player => !pinned.includes(player) && lowest.has(player.participantId)), ...ranked.filter(player => !pinned.includes(player) && !lowest.has(player.participantId)), ...players.filter(player => player.result.excludedFromRanking)]
}
