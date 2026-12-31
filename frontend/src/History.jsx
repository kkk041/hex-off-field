import Select from './Select.jsx'
import { useEffect, useId, useRef, useState } from 'react'
import { ArrowLeft, Castle, ChevronDown, ChevronUp, Clock3, Crown, Swords, TrendingDown } from 'lucide-react'
import { request } from './api.js'
import useRoomHistoryData, { hasPendingReview } from './useRoomHistoryData.js'
import ClaimVote from './ClaimVote.jsx'
import { compareSettlementResults, lowestDamageIds, lowestSettlementIds, orderedTeams, ourTeamId } from './scoreboard.js'
import ClientMatchChart from './ClientMatchChart.jsx'
import SettlementBoard from './Settlement.jsx'
import { ReactionField, ReactionMarks, ReactionContext } from './MatchReactions.jsx'
import Pagination from './Pagination.jsx'
import PostGameOutcome from './PostGameOutcome.jsx'
import ShuffleTransfers from './ShuffleTransfer.jsx'
import CityOutcome, { CityMark, BanquetReplay } from './CityOutcome.jsx'
import { cityAdjustmentText, cityEvents, isCityTie } from './city-events.js'
import matchAssets from './match-art/catalog.json'
import './history.css'

const base = 'https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global'
const defaultAssets = base + '/default'
const localizedAssets = base + '/zh_cn'
const sheets = import.meta.glob('./match-art/*.webp', { eager: true, import: 'default' })
const catalogPaths = { champion: 'champion-summary', item: 'items', augment: 'cherry-augments' }
const catalogRequests = new Map()
const numbers = new Intl.NumberFormat('zh-CN')
const compact = new Intl.NumberFormat('zh-CN', { notation: 'compact', maximumFractionDigits: 2 })
const time = new Intl.DateTimeFormat('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false })
const matchDate = new Intl.DateTimeFormat('en-US', { month: '2-digit', day: '2-digit' })
const shortMatchDate = startedAt => matchDate.format(startedAt).replace('/', '-')
const roomGameKey = game => `${game.platformId}/${game.gameId}`
const roomGameMode = game => game.platformId === 'SIMULATION' ? '模拟对局' : mode(game)
const queueNames = { 2400: '海克斯大乱斗', 450: '极地大乱斗', 420: '单双排', 440: '灵活排位', 400: '召唤师峡谷', 490: '快速模式', 1700: '斗魂竞技场' }
const modeNames = { KIWI: '海克斯大乱斗', ARAM: '极地大乱斗', CLASSIC: '召唤师峡谷', CHERRY: '斗魂竞技场', TFT: '云顶之弈' }

function catalog(url) {
  return fetch(url, { credentials: 'omit', referrerPolicy: 'no-referrer' }).then((response) => {
    if (!response.ok) throw new Error('Catalog unavailable')
    return response.json()
  }).then((rows) => Object.fromEntries(rows.map((row) => [row.id, row])))
}

function loadCatalog(kind) {
  if (!catalogRequests.has(kind)) {
    catalogRequests.set(kind, catalog(`${localizedAssets}/v1/${catalogPaths[kind]}.json`).catch(() => {
      catalogRequests.delete(kind)
      return null
    }))
  }
  return catalogRequests.get(kind)
}

export function mode(game) {
  return queueNames[game.queueId] ?? modeNames[game.gameMode] ?? (game.queueId ? '其他模式' : '对局')
}

function outcome(win) {
  return win === true ? '胜利' : win === false ? '失败' : '已结束'
}

function display(value, formatter = numbers) {
  return Number.isFinite(value) ? formatter.format(value) : '—'
}

function duration(seconds) {
  return `${Math.floor(seconds / 60)} 分 ${String(seconds % 60).padStart(2, '0')} 秒`
}

function iconPath(path) {
  if (typeof path !== 'string' || !path.startsWith('/lol-game-data/assets/')) return undefined
  const suffix = path.slice('/lol-game-data/assets/'.length).toLowerCase()
  return /^[a-z0-9_./ -]+$/.test(suffix) && !suffix.includes('..') ? `${defaultAssets}/${suffix}` : undefined
}

export function AssetIcon({ kind, id, assets, small = false }) {
  const [failed, setFailed] = useState('')
  const local = assets[kind][id]
  const [fallback, setFallback] = useState(null)
  const needsFallback = id > 0 && local?.tile == null
  useEffect(() => {
    if (!needsFallback) return
    let active = true
    loadCatalog(kind).then(rows => {
      if (active) setFallback({ kind, id, entry: rows?.[id] })
    })
    return () => { active = false }
  }, [needsFallback, kind, id])
  const entry = (fallback?.kind === kind && fallback.id === id ? fallback.entry : null) || local
  const tile = local?.tile
  const sheet = tile == null ? null : sheets[`./match-art/${kind}-${Math.floor(tile / 64)}.webp`]
  const spriteStyle = sheet ? {
    backgroundImage: `url("${sheet}")`, backgroundSize: '800% 800%',
    backgroundPosition: `${(tile % 8) * 100 / 7}% ${(Math.floor(tile / 8) % 8) * 100 / 7}%`,
  } : undefined
  const names = { champion: '英雄', item: '装备', augment: '海克斯' }
  const title = entry?.nameTRA || entry?.name || (id ? `${names[kind]}名称暂不可用` : '空槽')
  const url = kind === 'champion' && id
    ? `${defaultAssets}/v1/champion-icons/${id}.png`
    : iconPath(entry?.augmentSmallIconPath || entry?.iconPath)
  const rarity = kind === 'augment' ? entry?.rarity?.replace(/^k/, '').toLowerCase() : undefined
  return <span className={`history-icon history-icon-${kind}${small ? ' is-small' : ''}`} title={title} data-rarity={rarity}>
    {sheet ? <span role="img" aria-label={title} className="history-icon-sprite" style={spriteStyle} /> : url && url !== failed
      ? <img src={url} alt={title} loading="lazy" referrerPolicy="no-referrer" onError={() => setFailed(url)} />
      : <span aria-label={title}>{id ? names[kind] : '·'}</span>}
  </span>
}

function rowStats(stats) {
  return [stats.kills, stats.deaths, stats.assists].map((value) => display(value)).join(' / ')
}

const itemKeys = Array.from({ length: 7 }, (_, index) => `item${index}`)
const augmentKeys = Array.from({ length: 6 }, (_, index) => `playerAugment${index + 1}`)

function Loadout({ stats, assets }) {
  const items = itemKeys.map(key => stats[key] ?? 0)
  const augments = augmentKeys.map(key => stats[key]).filter((id) => id > 0)
  return <div className="history-loadout">
    {!!augments.length && <div className="history-icon-group" aria-label="局内海克斯">
      {augments.map((id, index) => <AssetIcon key={index} kind="augment" id={id} assets={assets} />)}
    </div>}
    {items.some(Boolean) && <div className="history-icon-group" aria-label="装备">
      {items.map((id, index) => <AssetIcon key={index} kind="item" id={id} assets={assets} />)}
    </div>}
  </div>
}

const metricColumns = [
  { key: 'totalDamageDealtToChampions', label: '对英雄伤害', short: '输出', css: 'damage' },
  { key: 'totalDamageTaken', label: '承受伤害', short: '承伤', css: 'taken' },
  { key: 'totalHeal', label: '总治疗量', short: '治疗', css: 'heal' },
]

function MatchChart({ players, assets, adjusted = false, lowest = new Set(), ourTeam, pendingReview = false }) {
  return <ClientMatchChart players={players} assets={assets} adjusted={adjusted} lowest={lowest} ourTeam={ourTeam} pendingReview={pendingReview}
    renderIcon={player => <AssetIcon kind="champion" id={player.championId} assets={assets} />} />
}

function SeriesMetrics({ stats, totals }) {
  return <div className="history-series">
    {metricColumns.map((metric) => {
      const value = stats[metric.key]
      const share = Number.isFinite(value) && totals?.[metric.key] > 0 ? (value / totals[metric.key]) * 100 : null
      return <span className={`history-series-value history-${metric.css}`} key={metric.key}>
        <span>{metric.short}</span>
        <strong>{display(value, compact)}</strong>
        {totals && <small>{share === null ? '—' : `${Math.round(share)}%`}</small>}
        {totals && <span className="history-series-track" aria-hidden="true"><i style={{ width: `${share ?? 0}%` }} /></span>}
      </span>
    })}
  </div>
}

function teamStats(players) {
  return Object.fromEntries(metricColumns.map(({ key }) => {
    const values = players.map((player) => player.stats[key])
    return [key, values.every(Number.isFinite) ? values.reduce((sum, value) => sum + value, 0) : null]
  }))
}

function TeamPanel({ id, players, assets, ours = false, knownSide = true }) {
  const totals = teamStats(players)
  const side = id === '100' ? '蓝方' : id === '200' ? '红方' : `队伍 ${id}`
  const name = knownSide ? `${ours ? '我方' : '敌方'} · ${side}` : side
  const lowest = ours ? lowestDamageIds(players) : new Set()
  return <section className={`history-team hist-team-${id}`} aria-label={name}>
    <div className="history-team-header">
      <h3>{name} <span>{outcome(players[0]?.win)}</span></h3>
      <div>{metricColumns.map(({ key, short }) => <span key={key}>{short} <strong>{display(totals[key], compact)}</strong></span>)}</div>
    </div>
    <div className="history-team-scroll" tabIndex={0} role="region" aria-label={`${name}统计表`}>
      <table className="history-team-table">
        <thead><tr><th scope="col">选手</th><th scope="col">KDA</th><th scope="col">输出 / 承伤 / 治疗</th>
          <th scope="col">局内海克斯 / 装备</th><th scope="col">金币</th><th scope="col">补刀</th><th scope="col">推塔伤害</th></tr></thead>
        <tbody>{players.map((player) => <tr className={`${player.own ? 'history-match-self' : ''}${lowest.has(player.participantId) ? ' is-lowest-damage' : ''}`} key={player.participantId}>
          <th scope="row"><div className="history-player"><ReactionField participantId={player.participantId} /><AssetIcon kind="champion" id={player.championId} assets={assets} />
            <div><strong>{player.riotId || `玩家 ${player.participantId}`}{player.own && <span className="match-self-tag">我</span>}<ReactionMarks participantId={player.participantId} /></strong>
              <span>{assets.champion[player.championId]?.name || `英雄 ${player.championId}`}</span>
              {lowest.has(player.participantId) && <span className="lowest-damage-badge"><TrendingDown aria-hidden="true" />
                我方最低伤害{lowest.size > 1 && ' · 并列'}<b>{display(player.stats.totalDamageDealtToChampions)}</b>
              </span>}
            </div>
          </div></th>
          <td className="history-kda">{rowStats(player.stats)}</td>
          <td><SeriesMetrics stats={player.stats} totals={totals} /></td>
          <td><Loadout stats={player.stats} assets={assets} /></td>
          <td>{display(player.stats.goldEarned)}</td>
          <td>{display(Number.isFinite(player.stats.totalMinionsKilled) ? player.stats.totalMinionsKilled + (player.stats.neutralMinionsKilled ?? 0) : null)}</td>
          <td>{display(player.stats.damageDealtToTurrets)}</td>
        </tr>)}</tbody>
      </table>
    </div>
  </section>
}

function MatchDetail({ game, heading, chart: sharedChart }) {
  const [localChart, setChart] = useState(false)
  const chart = sharedChart ?? localChart
  const assets = matchAssets
  const sides = orderedTeams(game)
  const ownTeam = ourTeamId(game)
  const ownPlayers = sides.find(([id]) => id === ownTeam)?.[1] ?? []
  const lowest = lowestDamageIds(ownPlayers)
  return <>
    {heading && <h1 ref={heading} tabIndex={-1} className="visually-hidden">{mode(game)}</h1>}
    {sharedChart == null && <div className="match-switch" role="group" aria-label="战绩查看方式">
      <button className="button secondary" aria-pressed={!chart} onClick={() => setChart(false)}>数据表</button>
      <button className="button secondary" aria-pressed={chart} onClick={() => setChart(true)}>数据图表</button>
    </div>}
    {chart ? <MatchChart players={sides.flatMap(([, players]) => players)} assets={assets} lowest={lowest} ourTeam={ownTeam} /> : <>
      <p className="history-reading-note">百分比表示各项数据的队内占比。<span>左右滑动可查看完整数据。</span></p>
      {sides.map(([id, players]) => <TeamPanel key={id} id={id} players={players} assets={assets} ours={id === ownTeam} knownSide={ownTeam != null} />)}
    </>}
  </>
}


function CityMatchNotice({ settlement, pendingReview, expanded, setExpanded, detailsRef }) {
  const detailsId = useId()
  if (settlement.city === 'dormVsSolo') {
    const comparison = settlement.cityComparison
    const solo = settlement.players.find(player => player.participantId === comparison?.soloParticipantId)
    const team = settlement.players.filter(player => player.participantId !== comparison?.soloParticipantId)
    const tied = isCityTie(settlement)
    const teamWon = comparison && comparison.dormDamage > comparison.soloDamage
    const winner = tied ? '平局' : teamWon ? '团队胜出' : '孤立者胜出'
    const teamAmounts = team.map(player => player.preCityDamage)
    const teamTotal = teamAmounts.length && teamAmounts.every(Number.isFinite)
      ? teamAmounts.reduce((total, damage) => total + damage, 0) : null
    return <section ref={detailsRef} className="history-city-result history-city-comparison" aria-label="城邦结算">
      <div className="history-city-heading">
        <strong><Castle aria-hidden="true" />城邦 · {cityEvents.dormVsSolo.name}</strong>
        <button type="button" className="button quiet settlement-detail-button" aria-label="孤立无援的计算详情"
          aria-expanded={expanded} aria-controls={detailsId} onClick={() => setExpanded(value => !value)}>
          {expanded ? '收起' : '详情'}{expanded ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}
        </button>
      </div>
      <div id={detailsId} className="history-city-detail city-calculation" hidden={!expanded}>
        {comparison ? <>
          <div className="city-calculation-heading"><strong>{pendingReview ? '暂算 · ' : ''}{winner}</strong><span>按海克斯结算后的伤害比较</span></div>
          <div className="city-comparison-summary">
            <section aria-label="团队伤害">
              <header><span>团队平均伤害</span><strong>{display(comparison.dormDamage)}</strong></header>
              {teamTotal != null && <p>{display(teamTotal)} ÷ {team.length} 人</p>}
            </section>
            <section aria-label="孤立者伤害">
              <header><span>孤立者{solo && ` · ${solo.nickname}`}</span><strong>{display(comparison.soloDamage)}</strong></header>
              {Number.isFinite(solo?.preCityDamage) && Number.isFinite(comparison.soloBonusPercent) && <p>
                {display(solo.preCityDamage)} × (1 + {comparison.soloBonusPercent}%)
              </p>}
            </section>
          </div>
          <details className="city-members-detail"><summary>查看成员伤害<ChevronDown aria-hidden="true" /></summary>
            <dl>{team.map(player => <div key={player.participantId}><dt>{player.nickname}</dt><dd>{display(player.preCityDamage)}</dd></div>)}</dl>
            <p className="history-city-footnote">名单中的伤害已计入海克斯，城邦结果四舍五入到整数。</p>
          </details>
        </> : <p>本局城邦未生效，大家按各自的伤害结算。</p>}
      </div>
    </section>
  }
  if (settlement.city === 'shuffle') {
    const transfers = settlement.players.map(player => player.postGame?.story?.shuffleTransfer).filter(Boolean)
    const applied = transfers.length > 0 || settlement.players.some(player => /已向|已完成换牌/.test(player.cityAdjustment?.text ?? ''))
    return <section ref={detailsRef} className="history-city-result history-city-comparison" aria-label="乾坤未定换牌结果">
      <div className="history-city-heading">
        <strong><Castle aria-hidden="true" />城邦 · 乾坤未定</strong>
        <span className="shuffle-status">{applied ? '换牌已生效' : '未完成换牌'}</span>
        <button type="button" className="button quiet settlement-detail-button" aria-expanded={expanded} aria-controls={detailsId} onClick={() => setExpanded(value => !value)}>
          {expanded ? '收起' : '传递明细'}{expanded ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}
        </button>
      </div>
      <div id={detailsId} hidden={!expanded}>
        {applied ? <ShuffleTransfers transfers={transfers} /> : <p>本局未完成换牌，按原选海克斯结算。</p>}
      </div>
    </section>
  }
  if (cityEvents[settlement.city] && settlement.city !== 'littleK') {
    const city = cityEvents[settlement.city]
    const adjusted = settlement.players.filter(player => player.cityAdjustment)
    return <section ref={detailsRef} className="history-city-result history-city-comparison" aria-label="城邦结算">
      <div className="history-city-heading">
        <strong><Castle aria-hidden="true" />城邦 · {city.name}</strong>
        {settlement.city === 'banquet' && !pendingReview && <BanquetReplay players={adjusted}/>}
        <button type="button" className="button quiet settlement-detail-button" aria-label={`${city.name}的计算详情`}
          aria-expanded={expanded} aria-controls={detailsId} onClick={() => setExpanded(value => !value)}>
          {expanded ? '收起' : '详情'}{expanded ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}
        </button>
      </div>
      <div id={detailsId} className="history-city-detail city-calculation" hidden={!expanded}>
        {adjusted.length ? <ul className="city-player-changes" aria-label="队友伤害变化">
          {adjusted.map(player => <li key={player.participantId}><details>
            <summary><strong>{player.nickname}</strong><CityMark result={player.postGame?.story?.cityResult} adjustment={player.cityAdjustment}/>
              <b>{display(player.preCityDamage)} → {display(player.adjustedDamage - (player.postGame?.lateBonus ?? 0))}</b><ChevronDown aria-hidden="true" /></summary>
            <CityOutcome result={player.postGame?.story?.cityResult} />{!player.postGame?.story?.cityResult && <p>{cityAdjustmentText(player.cityAdjustment)}</p>}
          </details></li>)}
        </ul> : <p>本局城邦未生效，大家按各自的伤害结算。</p>}
      </div>
    </section>
  }
  if (settlement.city !== 'littleK') return null
  const winner = settlement.players.find(player => player.cityAward)
  const award = winner?.cityAward
  let tieBreak = ''
  if (award?.reachedAtMs != null) {
    const minutes = Math.floor(award.reachedAtMs / 60_000)
    const seconds = (award.reachedAtMs % 60_000 / 1000).toFixed(3).padStart(6, '0')
    tieBreak = ` · ${minutes}:${seconds} 率先达到`
  } else if (award?.tiedKills) {
    tieBreak = ' · 并列时比较结算伤害，同伤害按对局席位顺序'
  }
  return <p ref={detailsRef} className="history-city-result"><Castle aria-hidden="true" />
    <strong>城邦 · 小K子</strong>
    <span>{award ? `${winner.nickname} · ${award.kills} 次击杀 · ${pendingReview ? '暂列第 1 名' : '城邦第 1 名 · 退出伤害排名'}${tieBreak}` : '本局无有效击杀排名，按结算伤害排名。'}</span>
  </p>
}

function AdjustedMatch({ game, assets, chart, onReview, onVote, lowestDamageEffect }) {
  const [cityExpanded, setCityExpanded] = useState(false)
  const cityDetails = useRef(null)
  function showCityDetails() {
    setCityExpanded(true)
    requestAnimationFrame(() => {
      cityDetails.current?.scrollIntoView({ block: 'nearest' })
      cityDetails.current?.querySelector('button')?.focus({ preventScroll: true })
    })
  }
  const pendingReview = hasPendingReview(game)
  const players = [...game.settlement.players].sort(compareSettlementResults)
    .map(result => ({ ...game.players.find(player => player.participantId === result.participantId), result }))
  return <>
    <CityMatchNotice settlement={game.settlement} pendingReview={pendingReview} expanded={cityExpanded} setExpanded={setCityExpanded} detailsRef={cityDetails} />
    {players.filter(player => player.result.claimVote).map(({ result }) =>
      <ClaimVote key={result.participantId} vote={result.claimVote} nickname={result.nickname} onVote={onVote} />)}
    {pendingReview && <p className="history-reading-note" role="status">赛后投票或挑战尚未完成，当前为暂算伤害。</p>}
    {chart ? <MatchChart players={pendingReview ? players : players.filter(p => !p.result.excludedFromRanking)} assets={assets} adjusted ourTeam={ourTeamId(game)} pendingReview={pendingReview}
      lowest={pendingReview || isCityTie(game.settlement) ? new Set() : lowestSettlementIds(game.settlement.players)} />
      : <SettlementBoard game={game} players={players} onReview={onReview} pendingReview={pendingReview} lowestDamageEffect={lowestDamageEffect} onShowCityDetails={showCityDetails}
        renderIcon={player => <AssetIcon kind="champion" id={player.championId} assets={assets} />} />}
    {chart && !pendingReview && players.some(p => p.result.postGame || p.result.teamEffects?.length) && <section className="post-game-chart-summary" aria-label="本局赛后互动"><h3>赛后互动</h3>{players.filter(p => p.result.postGame || p.result.teamEffects?.length).map(p => <article key={p.participantId}><strong>{p.result.nickname}</strong><PostGameOutcome result={p.result} /></article>)}</section>}
  </>
}

function MatchRanking({ game, assets, adjusted }) {
  const pending = hasPendingReview(game)
  const rows = adjusted
    ? [...game.settlement.players].sort(compareSettlementResults).map(result => ({ ...game.players.find(player => player.participantId === result.participantId), result, participantId: result.participantId }))
    : [...game.players].sort((a, b) => (b.stats.totalDamageDealtToChampions ?? -1) - (a.stats.totalDamageDealtToChampions ?? -1))
  const damage = player => adjusted ? player.result.adjustedDamage : player.stats.totalDamageDealtToChampions
  const eligible = rows.filter(player => !player.result?.excludedFromRanking)
  const total = rows.reduce((sum, player) => sum + Math.max(0, damage(player) ?? 0), 0)
  const max = Math.max(1, ...rows.map(player => Math.max(0, damage(player) ?? 0)))
  const ownTeam = ourTeamId(game)
  const lowest = adjusted
    ? pending || isCityTie(game.settlement) ? new Set() : lowestSettlementIds(game.settlement.players)
    : lowestDamageIds(game.players.filter(player => String(player.teamId) === ownTeam))
  return <section className="match-ranking" aria-label={adjusted ? '海克斯结算伤害排行' : '十人原始伤害排行'}>
    {adjusted && <CityMatchNotice settlement={game.settlement} pendingReview={pending} />}
    <header><h3>{adjusted ? pending ? '暂算伤害排行' : '海克斯伤害排行' : '10 人伤害排行'}</h3><span>伤害 / {adjusted ? '房间' : '全场'}占比</span></header>
    <ol>{rows.map(player => {
      const value = damage(player)
      const cityWinner = adjusted && !pending && game.settlement.city === 'littleK' && !!player.result?.cityAward
      const rank = player.result?.excludedFromRanking ? '—' : adjusted
        ? eligible.findIndex(entry => compareSettlementResults(entry.result, player.result) === 0) + 1
        : rows.findIndex(entry => damage(entry) === value) + 1
      return <li key={player.participantId} data-lowest={lowest.has(player.participantId) || undefined} data-self={player.own || undefined} data-city-winner={cityWinner || undefined}>
        <span className="match-ranking-place" title={cityWinner ? '城邦第1名' : undefined}>{cityWinner ? <Crown aria-label="城邦第1名" /> : rank}</span><AssetIcon kind="champion" id={player.championId} assets={assets} />
        <span className="match-ranking-name" title={player.result?.nickname ?? player.riotId}>{player.result?.nickname ?? player.riotId ?? assets.champion[player.championId]?.name ?? '玩家'}{player.own && <small>我</small>}{player.result?.excludedFromRanking && <small>免排名</small>}{cityWinner && <small className="match-ranking-city-award">小K子 · 免伤害排名</small>}</span>
        <span className="match-ranking-track"><i style={{ width: `${Math.max(0, value ?? 0) / max * 100}%` }} /><ReactionMarks participantId={player.participantId} compact /></span>
        <strong>{Number.isFinite(value) ? numbers.format(value) : '未提供'}</strong><span className="match-ranking-percent">{Number.isFinite(value) && total > 0 ? `${(Math.max(0, value) / total * 100).toFixed(1)}%` : '—'}</span>
      </li>
    })}</ol>
  </section>
}

function RoomMatchContent({ game, assets, reload, lowestDamageEffect, compact = false, latest, viewerId }) {
  const [view, setView] = useState('adjusted')
  const [display, setDisplay] = useState(compact && !hasPendingReview(game) ? 'ranking' : 'table')
  const chart = display === 'chart'
  async function review(participantId, approved) {
    try {
      await request(`/rooms/matches/${roomGameKey(game)}`, { participantId, approved })
    } finally {
      reload()
    }
  }
  async function vote(approved) {
    try {
      await request('/rooms/matches/' + roomGameKey(game) + '/claim-vote', { approved })
    } finally {
      reload()
    }
  }
  const marks = latest?.reactions ?? game.reactions ?? []
  return <ReactionContext.Provider value={{ marks, viewerId, matchKey: `${game.roomCode}/${roomGameKey(game)}` }}>
    <div className="match-view-toolbar">
      <div className="match-mode-segment" role="group" aria-label="伤害结算方式">
        <button type="button" aria-pressed={view === 'adjusted' && !!game.settlement} disabled={!game.settlement} onClick={() => setView('adjusted')}>海克斯结算</button>
        <button type="button" aria-pressed={view === 'original' || !game.settlement} onClick={() => setView('original')}>原始战绩</button>
      </div>
      <div className="match-display-segment" role="group" aria-label="战绩展示方式">
        {compact && <button type="button" aria-pressed={display === 'ranking'} onClick={() => setDisplay('ranking')}>伤害排行</button>}
        <button type="button" aria-pressed={display === 'table'} onClick={() => setDisplay('table')}>数据表</button>
        <button type="button" aria-pressed={chart} onClick={() => setDisplay('chart')}>图表</button>
      </div>
    </div>
    {!game.settlement && game.roomCode && <p className="history-reading-note">这局没有可用的赛前选牌记录。</p>}
    {display === 'ranking' ? <>
      {hasPendingReview(game) && <p className="history-reading-note">本局还有待确认的挑战或投票。<button type="button" className="button quiet" onClick={() => setDisplay('table')}>前往确认</button></p>}
      <MatchRanking game={game} assets={assets} adjusted={view === 'adjusted' && !!game.settlement} />
    </> : <div className="match-view-panels">
      {game.settlement && <div className={`match-view-panel${view === 'adjusted' ? ' is-active' : ''}`} inert={view !== 'adjusted'} aria-hidden={view !== 'adjusted'}><AdjustedMatch game={game} assets={assets} chart={chart} onReview={review} onVote={vote} lowestDamageEffect={lowestDamageEffect} /></div>}
      <div className={`match-view-panel${view === 'original' || !game.settlement ? ' is-active' : ''}`} inert={view !== 'original' && !!game.settlement} aria-hidden={view !== 'original' && !!game.settlement}><MatchDetail game={game} chart={chart} /></div>
    </div>}
  </ReactionContext.Provider>
}

export function LatestRoomResult({ game, latest, viewerId, reload, lowestDamageEffect }) {
  const assets = matchAssets
  if (!game) return null

  return <div className="room-result-content">
    {game.platformId === 'SIMULATION' && <p className="simulation-label">模拟赛果</p>}
    <RoomMatchContent game={game} latest={latest} viewerId={viewerId} assets={assets} reload={reload} lowestDamageEffect={lowestDamageEffect} />
  </div>
}

export default function History({ selection, user, collectorStatus, openSettings, hasRoom }) {
  const [page, setPage] = useState(1)
  const [queue, setQueue] = useState('')
  const [filters, setFilters] = useState([])
  const { data: listing, error: listError, retry: retryList } = useRoomHistoryData(
    `/matches/page?page=${page}${queue ? `&queue=${encodeURIComponent(queue)}` : ''}`, { poll: page === 1 },
  )
  const games = listing?.items
  const selectedKey = selection ?? (games?.length ? roomGameKey(games[0]) : null)
  const { data: game, error: gameError, retry: retryGame } = useRoomHistoryData(
    selectedKey && `/matches/${selectedKey}`,
  )
  const assets = matchAssets
  const heading = useRef(null)

  useEffect(() => { heading.current?.focus() }, [])
  useEffect(() => { if (listing) setFilters(listing.queues) }, [listing])

  function changePage(nextPage) {
    setPage(nextPage)
    if (selection) window.location.hash = 'history'
  }

  const entry = games?.find(item => roomGameKey(item) === selectedKey)
  const selected = game ?? entry
  const selectedWin = entry?.win ?? game?.player?.win ?? game?.players.find(player => String(player.teamId) === ourTeamId(game))?.win

  return <main id="main" className="frame workspace room-history">
    <header className="room-history-heading">
      <div><h1 tabIndex={-1} ref={heading}>对局战绩</h1><p>对局记录 · 伤害分析 · 队伍复盘</p></div>
      <a className="button quiet history-back" href="#"><ArrowLeft aria-hidden="true" />{hasRoom ? '返回房间' : '返回大厅'}</a>
    </header>
    <div className="room-history-layout">
      <div className="room-history-index">
        {!!filters.length && <Select className="room-history-filter" aria-label="筛选对局模式" value={queue}
          onChange={event => { setQueue(event.target.value); changePage(1) }}>
          <option value="">全部模式</option>
          {filters.map(filter => <option key={filter.queueId} value={filter.queueId}>{mode(filter)}</option>)}
        </Select>}
        {listError && <div className="room-history-feedback">
          <p className="error" role="alert">{listError}</p>
          <button type="button" className="button secondary" onClick={retryList}>重试</button>
        </div>}
        {!games && !listError && <p className="room-history-feedback" role="status">正在打开对局列表…</p>}
        {!!games?.length && <>
          <nav className="room-history-games" aria-label="我的对局">
            <div className="room-history-list-heading" aria-hidden="true"><span>结果 / 英雄</span><span>对局 / 房间</span><span>时长</span></div>
            <ul>
              {games.map(item => {
                const key = roomGameKey(item)
                return <li key={key}>
                  <a className="room-history-game" href={`#history/${key}`}
                    aria-current={selectedKey === key ? 'true' : undefined}
                    data-outcome={item.win === true ? 'win' : item.win === false ? 'loss' : undefined}>
                    <span className="room-history-result"><span className="room-history-game-outcome">{outcome(item.win)}</span><AssetIcon kind="champion" id={item.championId} assets={assets} /></span>
                    <span className="room-history-game-meta">
                      <strong>{roomGameMode(item)}</strong>
                      <span className="room-history-game-source">
                        <time dateTime={new Date(item.startedAt).toISOString()}>{shortMatchDate(item.startedAt)}</time>
                        <span>{item.roomCode ? `房间 ${item.roomCode}` : '个人战绩'}</span>
                      </span>
                    </span>
                    <span className="room-history-duration">{Math.floor(item.duration / 60)}:{String(item.duration % 60).padStart(2, '0')}</span>
                  </a>
                </li>
              })}
            </ul>
          </nav>
          <div className="room-history-picker">
            <label htmlFor="room-match-picker">切换对局</label>
            <Select id="room-match-picker" value={selectedKey ?? ''}
              onChange={event => { window.location.hash = `history/${event.target.value}` }}>
              {!entry && <option value={selectedKey}>当前对局</option>}
              {games.map(item => <option key={roomGameKey(item)} value={roomGameKey(item)}>
                {time.format(item.startedAt)} · {assets.champion[item.championId]?.name ?? roomGameMode(item)} · {outcome(item.win)} · {item.roomCode ? `房间 ${item.roomCode}` : '个人战绩'}
              </option>)}
            </Select>
          </div>
          <Pagination page={listing.page} total={listing.total} changePage={changePage} />
        </>}
      </div>
      <section className="room-history-detail" aria-label="对局详情">
        {selected && <header className="room-game-context">
          <h2>{mode(selected)}</h2>
          {(entry || game) && <strong className={selectedWin === true ? 'history-text-win' : selectedWin === false ? 'history-text-loss' : undefined}>
            {outcome(selectedWin)}
          </strong>}
          {selected.platformId === 'SIMULATION' && <span className="simulation-label">模拟赛果</span>}
          <span className="room-game-source">{selected.roomCode ? `房间 ${selected.roomCode}` : '个人战绩'}</span>
          <time dateTime={new Date(selected.startedAt).toISOString()}><Clock3 aria-hidden="true" />
            {time.format(selected.startedAt)} · {duration(selected.duration)}
          </time>
        </header>}
        {gameError && <div className="room-history-feedback"><p className="error" role="alert">{gameError}</p>
          <button type="button" className="button secondary" onClick={retryGame}>重试</button></div>}
        {selectedKey && !game && !gameError && <p className="room-history-feedback" role="status">正在打开赛果…</p>}
        {games?.length === 0 && !selectedKey && (queue
          ? <p className="history-empty">这个模式还没有战绩。</p>
          : <EmptyHistory user={user} status={collectorStatus} openSettings={openSettings} />)}
        {!!game?.roomMembers?.length && <details className="room-match-members">
          <summary>本局房间队友 <span>{game.roomMembers.length} 人<ChevronDown aria-hidden="true" /></span></summary>
          <ul>{game.roomMembers.map((member, index) => <li key={index}>
            <strong>{member.nickname}{member.own && <span className="match-self-tag">我</span>}</strong>
            {member.riotId && <span>{member.riotId}</span>}
          </li>)}</ul>
        </details>}
        {game && <RoomMatchContent key={selectedKey} game={game} assets={assets} reload={retryGame} lowestDamageEffect={user.lowestDamageEffect} compact />}
      </section>
    </div>
  </main>
}

function EmptyHistory({ user, status, openSettings }) {
  const needsName = !user.riotId && !user.pendingRiotId
  const accountMismatch = status === 'identityConflict' || status === 'accountMismatch'
  const [title, message] = needsName
    ? ['还没填游戏昵称', '填上国服 LOL 的昵称和标签，就能找到你的战绩。']
    : ({
      ready: ['这里还没有战绩', '有战绩后会自动显示在这里。'],
      waitingForLol: ['还没检测到 LOL', '请在玩游戏的电脑上打开并登录国服 LOL，才能查到新战绩。'],
      accountMismatch: ['登录了另一个 LOL 账号', '请到个人中心添加或选择当前正在玩的游戏账号。'],
      identityConflict: ['连不上这个 LOL 账号', '检查一下你填的游戏昵称和标签。'],
      checking: ['正在找你的战绩', '稍等一下。'],
      connecting: ['正在找你的战绩', '稍等一下。'],
    })[status] ?? ['暂时连不上 LOL', '请在玩游戏的电脑上打开并登录国服 LOL，然后回来查看。']

  return <div className="history-empty">
    <div role="status">
      <Swords aria-hidden="true" /><strong>{title}</strong>
      <p>{message}</p>
    </div>
    {(needsName || accountMismatch) && <button type="button" className="button secondary" onClick={openSettings}>
      {needsName ? '绑定游戏账号' : '选择游戏账号'}
    </button>}
  </div>
}
