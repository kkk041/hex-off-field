import { useEffect, useId, useRef, useState } from 'react'
import { ArrowLeft, Castle, ChevronDown, ChevronUp, Clock3, Swords, TrendingDown } from 'lucide-react'
import { request } from './api.js'
import { compareSettlementResults, lowestDamageIds, lowestSettlementIds, orderedTeams, ourTeamId } from './scoreboard.js'
import ClientMatchChart from './ClientMatchChart.jsx'
import SettlementBoard from './Settlement.jsx'
import Pagination from './Pagination.jsx'
import PostGameOutcome from './PostGameOutcome.jsx'
import { cityAdjustmentText, cityEvents, isCityTie } from './city-events.js'
import './history.css'

const base = 'https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global'
const defaultAssets = base + '/default'
const localizedAssets = base + '/zh_cn'
const emptyAssets = { champion: {}, item: {}, augment: {} }
let assetRequest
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
  }).then((rows) => Object.fromEntries(rows.map((row) => [row.id, row]))).catch(() => ({}))
}

export function useAssets() {
  const [assets, setAssets] = useState(emptyAssets)
  useEffect(() => {
    assetRequest ??= Promise.all([
      catalog(localizedAssets + '/v1/champion-summary.json'),
      catalog(localizedAssets + '/v1/items.json'),
      catalog(localizedAssets + '/v1/cherry-augments.json'),
    ]).then(([champion, item, augment]) => ({ champion, item, augment }))
    let active = true
    assetRequest.then((value) => { if (active) setAssets(value) })
    return () => { active = false }
  }, [])
  return assets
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
  const entry = assets[kind][id]
  const names = { champion: '英雄', item: '装备', augment: '海克斯' }
  const title = entry?.nameTRA || entry?.name || (id ? `${names[kind]}名称暂不可用` : '空槽')
  const url = kind === 'champion' && id
    ? `${defaultAssets}/v1/champion-icons/${id}.png`
    : iconPath(entry?.augmentSmallIconPath || entry?.iconPath)
  const rarity = kind === 'augment' ? entry?.rarity?.replace(/^k/, '').toLowerCase() : undefined
  return <span className={`history-icon history-icon-${kind}${small ? ' is-small' : ''}`} title={title} data-rarity={rarity}>
    {url && url !== failed
      ? <img src={url} alt={title} loading="lazy" referrerPolicy="no-referrer" onError={() => setFailed(url)} />
      : <span aria-label={title}>{id ? names[kind] : '·'}</span>}
  </span>
}

function rowStats(stats) {
  return [stats.kills, stats.deaths, stats.assists].map((value) => display(value)).join(' / ')
}

function Loadout({ stats, assets }) {
  const items = Array.from({ length: 7 }, (_, index) => stats[`item${index}`] ?? 0)
  const augments = Array.from({ length: 6 }, (_, index) => stats[`playerAugment${index + 1}`]).filter((id) => id > 0)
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

function MatchChart({ players, assets, adjusted = false, lowest = new Set(), ourTeam }) {
  return <ClientMatchChart players={players} assets={assets} adjusted={adjusted} lowest={lowest} ourTeam={ourTeam}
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
          <th scope="row"><div className="history-player"><AssetIcon kind="champion" id={player.championId} assets={assets} />
            <div><strong>{player.riotId || `玩家 ${player.participantId}`}{player.own && <small>我</small>}</strong>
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

function MatchDetail({ game, assets, heading, chart: sharedChart }) {
  const [localChart, setChart] = useState(false)
  const chart = sharedChart ?? localChart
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

const hasPendingReview = game => game?.settlement?.players.some(player => player.manualReview === 'pending')

function CityMatchNotice({ settlement, pendingReview }) {
  const [expanded, setExpanded] = useState(false)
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
    return <section className="history-city-result history-city-comparison" aria-label="城邦结算">
      <div className="history-city-heading">
        <strong><Castle aria-hidden="true" />城邦 · {cityEvents.dormVsSolo.name}</strong>
        <button type="button" className="button quiet settlement-detail-button" aria-label="孤立无援的计算详情"
          aria-expanded={expanded} aria-controls={detailsId} onClick={() => setExpanded(value => !value)}>
          {expanded ? '收起' : '详情'}{expanded ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}
        </button>
      </div>
      <div id={detailsId} className="history-city-detail" hidden={!expanded}>
        {comparison ? <>
          <p className="history-city-outcome">{pendingReview ? '暂算 · ' : ''}{winner}</p>
          <div className="history-city-sides">
            <section className="history-city-side" aria-label="团队伤害">
              <header><h3>团队平均伤害</h3><strong>{display(comparison.dormDamage)}</strong></header>
              <dl>{team.map(player => <div key={player.participantId}>
                <dt>{player.nickname}</dt><dd>{display(player.preCityDamage)}</dd>
              </div>)}</dl>
              {teamTotal != null && <p className="history-city-formula">
                合计 {display(teamTotal)} ÷ {team.length} 人
              </p>}
            </section>
            <section className="history-city-side history-city-side-solo" aria-label="孤立者伤害">
              <header><h3>孤立者加成后伤害</h3><strong>{display(comparison.soloDamage)}</strong></header>
              {solo && <dl><div><dt>{solo.nickname}</dt><dd>{display(solo.preCityDamage)}</dd></div></dl>}
              {Number.isFinite(solo?.preCityDamage) && Number.isFinite(comparison.soloBonusPercent) && <p className="history-city-formula">
                {display(solo.preCityDamage)} × (1 + {comparison.soloBonusPercent}%)
              </p>}
            </section>
          </div>
          <p className="history-city-footnote">上方名单里的伤害已算过海克斯，城邦结果四舍五入到整数。</p>
        </> : <p>本局城邦未生效，大家按各自的伤害结算。</p>}
      </div>
    </section>
  }
  if (settlement.city === 'heartsteel' || settlement.city === 'chaos') {
    const city = cityEvents[settlement.city]
    const adjusted = settlement.players.filter(player => player.cityAdjustment)
    return <section className="history-city-result history-city-comparison" aria-label="城邦结算">
      <div className="history-city-heading">
        <strong><Castle aria-hidden="true" />城邦 · {city.name}</strong>
        <button type="button" className="button quiet settlement-detail-button" aria-label={`${city.name}的计算详情`}
          aria-expanded={expanded} aria-controls={detailsId} onClick={() => setExpanded(value => !value)}>
          {expanded ? '收起' : '详情'}{expanded ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}
        </button>
      </div>
      <div id={detailsId} className="history-city-detail" hidden={!expanded}>
        {adjusted.length ? <section className="history-city-side" aria-label="队友伤害变化">
          <dl>{adjusted.map(player => <div key={player.participantId}>
            <dt>{player.nickname} <small>{cityAdjustmentText(player.cityAdjustment)}</small></dt>
            <dd>{display(player.preCityDamage)} → {display(player.adjustedDamage)}</dd>
          </div>)}</dl>
        </section> : <p>本局城邦未生效，大家按各自的伤害结算。</p>}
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
  return <p className="history-city-result"><Castle aria-hidden="true" />
    <strong>城邦 · 小K子</strong>
    <span>{award ? `${winner.nickname} · ${award.kills} 次击杀 · ${pendingReview ? '暂列' : '本局'}第 1 名${tieBreak}` : '本局无有效击杀排名，按结算伤害排名。'}</span>
  </p>
}

function AdjustedMatch({ game, assets, chart, onReview }) {
  const pendingReview = hasPendingReview(game)
  const players = game.settlement.players.toSorted(compareSettlementResults)
    .map(result => ({ ...game.players.find(player => player.participantId === result.participantId), result }))
  return <>
    <CityMatchNotice settlement={game.settlement} pendingReview={pendingReview} />
    {pendingReview && <p className="history-reading-note" role="status">还有挑战待房主确认，当前伤害为暂算结果。</p>}
    {chart ? <MatchChart players={pendingReview ? players : players.filter(p => !p.result.excludedFromRanking)} assets={assets} adjusted ourTeam={ourTeamId(game)}
      lowest={pendingReview || isCityTie(game.settlement) ? new Set() : lowestSettlementIds(game.settlement.players)} />
      : <SettlementBoard game={game} players={players} onReview={onReview} pendingReview={pendingReview}
        renderIcon={player => <AssetIcon kind="champion" id={player.championId} assets={assets} />} />}
    {chart && !pendingReview && players.some(p => p.result.postGame) && <section className="post-game-chart-summary" aria-label="本局赛后互动"><h3>赛后互动</h3>{players.filter(p => p.result.postGame).map(p => <article key={p.participantId}><strong>{p.result.nickname}</strong><PostGameOutcome outcome={p.result.postGame} excluded={p.result.excludedFromRanking} /></article>)}</section>}
  </>
}

function RoomMatchContent({ game, assets, reload }) {
  const [view, setView] = useState('adjusted')
  const [chart, setChart] = useState(false)
  async function review(participantId, approved) {
    try {
      await request(`/rooms/matches/${roomGameKey(game)}`, { participantId, approved })
    } finally {
      reload()
    }
  }
  return <>
    <div className="match-view-toolbar">
      <div className="match-mode-segment" role="group" aria-label="伤害结算方式">
        <button type="button" aria-pressed={view === 'adjusted' && !!game.settlement} disabled={!game.settlement} onClick={() => setView('adjusted')}>海克斯结算</button>
        <button type="button" aria-pressed={view === 'original' || !game.settlement} onClick={() => setView('original')}>原始战绩</button>
      </div>
      <div className="match-display-segment" role="group" aria-label="战绩展示方式">
        <button type="button" aria-pressed={!chart} onClick={() => setChart(false)}>数据表</button>
        <button type="button" aria-pressed={chart} onClick={() => setChart(true)}>图表</button>
      </div>
    </div>
    {!game.settlement && <p className="history-reading-note">这局没有可用的赛前选牌记录。</p>}
    <div className="match-view-panels">
      {game.settlement && <div className={`match-view-panel${view === 'adjusted' ? ' is-active' : ''}`} inert={view !== 'adjusted'} aria-hidden={view !== 'adjusted'}><AdjustedMatch game={game} assets={assets} chart={chart} onReview={review} /></div>}
      <div className={`match-view-panel${view === 'original' || !game.settlement ? ' is-active' : ''}`} inert={view !== 'original' && !!game.settlement} aria-hidden={view !== 'original' && !!game.settlement}><MatchDetail game={game} assets={assets} chart={chart} /></div>
    </div>
  </>
}

export function LatestRoomResult({ roomCode, latestGame, gameflow }) {
  const assets = useAssets()
  const gameKey = latestGame ? roomGameKey(latestGame) : null
  const key = `${roomCode}/${gameKey}`
  const { data: game, error, retry } = useRoomHistoryData(
    gameKey && `/rooms/matches/${gameKey}`, { retryErrors: true },
  )
  const preparing = ['ChampSelect', 'Matchmaking', 'ReadyCheck', 'GameStart'].includes(gameflow?.phase)
  const previous = !!latestGame && (preparing || (gameflow?.gameId && gameflow.gameId !== latestGame.gameId))

  return <section className="room-latest-result" aria-label={previous ? '上一局赛果' : '本局赛果'}>
    {!gameKey && <p className="history-empty" role="status">对局结束后，伤害数据和赛果会自动展现在这里。</p>}
    {error && <p className="error" role="status">{error} 正在自动重试。</p>}
    {gameKey && !game && !error && <p className="history-empty" role="status">正在同步本局赛果…</p>}
    {game && <div className="room-result-content">
      {game.platformId === 'SIMULATION' && <p className="simulation-label">模拟赛果</p>}
      <RoomMatchContent key={key} game={game} assets={assets} reload={retry} />
    </div>}
  </section>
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
  const assets = useAssets()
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
      <h1 tabIndex={-1} ref={heading}>对局战绩</h1>
      <a className="button quiet history-back" href="#"><ArrowLeft aria-hidden="true" />{hasRoom ? '返回房间' : '返回大厅'}</a>
    </header>
    <div className="room-history-layout">
      <div className="room-history-index">
        {!!filters.length && <select className="room-history-filter" aria-label="筛选对局模式" value={queue}
          onChange={event => { setQueue(event.target.value); changePage(1) }}>
          <option value="">全部模式</option>
          {filters.map(filter => <option key={filter.queueId} value={filter.queueId}>{mode(filter)}</option>)}
        </select>}
        {listError && <div className="room-history-feedback">
          <p className="error" role="alert">{listError}</p>
          <button type="button" className="button secondary" onClick={retryList}>重试</button>
        </div>}
        {!games && !listError && <p className="room-history-feedback" role="status">正在打开对局列表…</p>}
        {!!games?.length && <>
          <nav className="room-history-games" aria-label="我的对局">
            <ul>
              {games.map(item => {
                const key = roomGameKey(item)
                return <li key={key}>
                  <a className="room-history-game" href={`#history/${key}`}
                    aria-current={selectedKey === key ? 'true' : undefined}
                    data-outcome={item.win === true ? 'win' : item.win === false ? 'loss' : undefined}>
                    <AssetIcon kind="champion" id={item.championId} assets={assets} />
                    <span className="room-history-game-meta">
                      <strong>{roomGameMode(item)}</strong>
                      <span className="room-history-game-source">
                        <time dateTime={new Date(item.startedAt).toISOString()}>{shortMatchDate(item.startedAt)}</time>
                        <span>{item.roomCode ? `房间 ${item.roomCode}` : '个人战绩'}</span>
                      </span>
                    </span>
                    <span className="room-history-game-outcome">{outcome(item.win)}</span>
                  </a>
                </li>
              })}
            </ul>
          </nav>
          <div className="room-history-picker">
            <label htmlFor="room-match-picker">切换对局</label>
            <select id="room-match-picker" value={selectedKey ?? ''}
              onChange={event => { window.location.hash = `history/${event.target.value}` }}>
              {!entry && <option value={selectedKey}>当前对局</option>}
              {games.map(item => <option key={roomGameKey(item)} value={roomGameKey(item)}>
                {time.format(item.startedAt)} · {assets.champion[item.championId]?.name ?? roomGameMode(item)} · {outcome(item.win)} · {item.roomCode ? `房间 ${item.roomCode}` : '个人战绩'}
              </option>)}
            </select>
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
        {!!game?.roomMembers?.length && <section className="room-match-members" aria-labelledby="room-match-members-title">
          <h3 id="room-match-members-title">本局房间队友</h3>
          <ul>{game.roomMembers.map((member, index) => <li key={index}>
            <strong>{member.nickname}{member.own && <small>我</small>}</strong>
            {member.riotId && <span>{member.riotId}</span>}
          </li>)}</ul>
        </section>}
        {game && (game.roomCode
          ? <RoomMatchContent key={selectedKey} game={game} assets={assets} reload={retryGame} />
          : <MatchDetail key={selectedKey} game={game} assets={assets} />)}
      </section>
    </div>
  </main>
}

function useRoomHistoryData(path, { poll = false, retryErrors = false } = {}) {
  const [data, setData] = useState(null)
  const [failure, setFailure] = useState(null)
  const [revision, setRevision] = useState(0)

  useEffect(() => {
    if (!path) return
    const controller = new AbortController()
    let timer
    let waitingForReview = false
    async function load() {
      let failed = false
      try {
        const value = await request(path, undefined, controller.signal)
        if (controller.signal.aborted) return
        waitingForReview = hasPendingReview(value)
        setFailure(null)
        setData({ path, value })
      } catch (error) {
        failed = true
        if (!controller.signal.aborted) setFailure({ path, message: error.message })
      } finally {
        if ((poll || waitingForReview || retryErrors && failed) && !controller.signal.aborted) {
          timer = window.setTimeout(load, poll ? 3000 : 2000)
        }
      }
    }
    setFailure(null)
    void load()
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [path, poll, retryErrors, revision])

  return {
    data: data?.path === path ? data.value : null,
    error: failure?.path === path ? failure.message : null,
    retry: () => setRevision(value => value + 1),
  }
}

function EmptyHistory({ user, status, openSettings }) {
  const needsName = !user.riotId && !user.pendingRiotId
  const accountMismatch = status === 'identityConflict' || status === 'accountMismatch'
  const [title, message] = needsName
    ? ['还没填游戏昵称', '填上国服 LOL 的昵称和标签，就能找到你的战绩。']
    : ({
      ready: ['这里还没有战绩', '有战绩后会自动显示在这里。'],
      waitingForLol: ['还没检测到 LOL', '请在玩游戏的电脑上打开并登录国服 LOL，才能查到新战绩。'],
      accountMismatch: ['登录了另一个 LOL 账号', '请切回你绑定的账号，或修改这里的游戏昵称。'],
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
      {needsName ? '填写游戏昵称' : '修改游戏昵称'}
    </button>}
  </div>
}
