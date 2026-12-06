import { useEffect, useRef, useState } from 'react'
import { ArrowLeft, ArrowRight, Clock3, RefreshCw, Swords, TrendingDown } from 'lucide-react'
import { request } from './api.js'
import { lowestDamageIds, lowestSettlementIds, orderedTeams, ourTeamId } from './scoreboard.js'
import ClientMatchChart from './ClientMatchChart.jsx'
import SettlementBoard, { LowestNotice } from './Settlement.jsx'
import Pagination, { savedPageSize } from './Pagination.jsx'
import PostGameOutcome from './PostGameOutcome.jsx'
import './history.css'

const base = 'https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global'
const defaultAssets = base + '/default'
const localizedAssets = base + '/zh_cn'
const emptyAssets = { champion: {}, item: {}, augment: {} }
let assetRequest
const numbers = new Intl.NumberFormat('zh-CN')
const compact = new Intl.NumberFormat('zh-CN', { notation: 'compact', maximumFractionDigits: 2 })
const time = new Intl.DateTimeFormat('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false })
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
  return queueNames[game.queueId] ?? modeNames[game.gameMode] ?? (game.queueId ? `队列 ${game.queueId}` : '对局')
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
  const title = entry?.nameTRA || entry?.name || (id ? `${names[kind]} ${id}` : '空槽')
  const url = kind === 'champion' && id
    ? `${defaultAssets}/v1/champion-icons/${id}.png`
    : iconPath(entry?.augmentSmallIconPath || entry?.iconPath)
  const rarity = kind === 'augment' ? entry?.rarity?.replace(/^k/, '').toLowerCase() : undefined
  return <span className={`history-icon history-icon-${kind}${small ? ' is-small' : ''}`} title={title} data-rarity={rarity}>
    {url && url !== failed
      ? <img src={url} alt={title} loading="lazy" referrerPolicy="no-referrer" onError={() => setFailed(url)} />
      : <span aria-label={title}>{id || '·'}</span>}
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

function MatchCard({ game, assets }) {
  const { player: own } = game
  return <a className={`history-match-card ${own.win === true ? 'is-win' : own.win === false ? 'is-loss' : ''}`}
    href={`#history/${game.platformId}/${game.gameId}`}>
    <div className="history-outcome">
      <strong>{outcome(own.win)}</strong>
      <span>{time.format(game.startedAt)}</span>
      <span>{duration(game.duration)}</span>
    </div>
    <AssetIcon kind="champion" id={own.championId} assets={assets} />
    <div className="history-match-content">
      <div className="history-match-name"><strong>{mode(game)}</strong><span>{rowStats(own.stats)}</span></div>
      <Loadout stats={own.stats} assets={assets} />
    </div>
    <SeriesMetrics stats={own.stats} />
    <div className="history-portraits" aria-label="双方阵容">
      {Object.entries(game.teams).slice(0, 2).map(([team, ids]) => <div key={team}>
        {ids.slice(0, 5).map((id, index) => <AssetIcon key={index} kind="champion" id={id} assets={assets} small />)}
      </div>)}
    </div>
    <ArrowRight aria-hidden="true" className="history-arrow" />
  </a>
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
    {ours && lowest.size > 0 && <LowestNotice names={players.filter(p => lowest.has(p.participantId)).map(p => p.riotId || `玩家 ${p.participantId}`)} players={players.filter(p => lowest.has(p.participantId))} renderIcon={player => <AssetIcon kind="champion" id={player.championId} assets={assets} />} damage={players.find(p => lowest.has(p.participantId)).stats.totalDamageDealtToChampions} tied={lowest.size > 1} />}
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

function MatchDetail({ game, assets, heading, embedded = false, chart: sharedChart }) {
  const [localChart, setChart] = useState(false)
  const chart = sharedChart ?? localChart
  const sides = orderedTeams(game)
  const ownTeam = ourTeamId(game)
  const ownPlayers = sides.find(([id]) => id === ownTeam)?.[1] ?? []
  const lowest = lowestDamageIds(ownPlayers)
  const Title = embedded ? 'h3' : 'h1'
  return <>
    <div className="history-overview">
      <div className="history-game-meta"><p className={game.player?.win === true ? 'history-text-win' : game.player?.win === false ? 'history-text-loss' : undefined}>{outcome(game.player?.win)}</p>
        <Title tabIndex={heading ? -1 : undefined} ref={heading}>{mode(game)}</Title>
        <p><Clock3 aria-hidden="true" />{time.format(game.startedAt)} · {duration(game.duration)}</p>
      </div>
      {sides.length === 2 && <div className="history-score" aria-label="双方击杀数">
        {sides.map(([id, players]) => {
          const kills = players.map(player => player.stats.kills)
          return <div key={id} className={`history-score-side hist-team-${id}`}>
            <span>{id === ownTeam ? '我方击杀' : ownTeam ? '敌方击杀' : `${id === '100' ? '蓝方' : '红方'}击杀`}</span>
            <strong>{display(kills.every(Number.isFinite) ? kills.reduce((sum, value) => sum + value, 0) : null)}</strong>
          </div>
        })}
      </div>}
      {game.player && <div className="history-own-stats">
        <h2>我的本局数据</h2>
        <SeriesMetrics stats={game.player.stats} />
      </div>}
    </div>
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

function AdjustedMatch({ game, assets, chart }) {
  const players = game.settlement.players.toSorted((a, b) => b.adjustedDamage - a.adjustedDamage)
    .map(result => ({ ...game.players.find(player => player.participantId === result.participantId), result }))
  return <>
    {chart ? <MatchChart players={players} assets={assets} adjusted ourTeam={ourTeamId(game)} lowest={lowestSettlementIds(game.settlement.players)} /> : <SettlementBoard game={game} players={players} renderIcon={player => <AssetIcon kind="champion" id={player.championId} assets={assets} />} />}
    {chart && players.some(p => p.result.postGame) && <section className="post-game-chart-summary" aria-label="本局赛后互动"><h3>赛后互动</h3>{players.filter(p => p.result.postGame).map(p => <article key={p.participantId}><strong>{p.result.nickname}</strong><PostGameOutcome outcome={p.result.postGame} /></article>)}</section>}
  </>
}

function RoomMatchContent({ game, assets, embedded = false }) {
  const [view, setView] = useState('adjusted')
  const [chart, setChart] = useState(false)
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
      {game.settlement && <div className={`match-view-panel${view === 'adjusted' ? ' is-active' : ''}`} inert={view !== 'adjusted'} aria-hidden={view !== 'adjusted'}><AdjustedMatch game={game} assets={assets} chart={chart} /></div>}
      <div className={`match-view-panel${view === 'original' || !game.settlement ? ' is-active' : ''}`} inert={view !== 'original' && !!game.settlement} aria-hidden={view !== 'original' && !!game.settlement}><MatchDetail game={game} assets={assets} embedded={embedded} chart={chart} /></div>
    </div>
  </>
}

export function LatestRoomResult({ roomCode, latestGame, gameflow }) {
  const [data, setData] = useState(null)
  const [failure, setFailure] = useState(null)
  const assets = useAssets()
  const gameKey = latestGame ? `${latestGame.platformId}/${latestGame.gameId}` : null
  const key = `${roomCode}/${gameKey}`
  const game = data?.key === key ? data.value : null
  const error = failure?.key === key ? failure.message : null
  const preparing = ['ChampSelect', 'Matchmaking', 'ReadyCheck', 'GameStart'].includes(gameflow?.phase)
  const previous = !!latestGame && (preparing || (gameflow?.gameId && gameflow.gameId !== latestGame.gameId))

  useEffect(() => {
    if (!gameKey) return
    const controller = new AbortController()
    let retry
    async function load() {
      try {
        const value = await request(`/rooms/matches/${gameKey}`, undefined, controller.signal)
        if (!controller.signal.aborted) {
          setData({ key, value })
          setFailure(null)
        }
      } catch (error) {
        if (!controller.signal.aborted) {
          setFailure({ key, message: error.message })
          retry = window.setTimeout(load, 3000)
        }
      }
    }
    void load()
    return () => { controller.abort(); window.clearTimeout(retry) }
  }, [gameKey, key])

  return <section className="room-latest-result" aria-labelledby="room-result-title">
    <header className="room-result-heading">
      <div><p className="room-result-eyebrow">赛后数据 · 自动更新</p>
        <h2 id="room-result-title">{previous ? '上一局赛果' : '本局赛果'}</h2></div>
    </header>
    {!gameKey && <p className="history-empty" role="status">对局结束后，伤害数据和赛果会自动展现在这里。</p>}
    {error && <p className="error" role="status">{error} 正在自动重试。</p>}
    {gameKey && !game && !error && <p className="history-empty" role="status">正在同步本局赛果…</p>}
    {game && <div className="room-result-content">
      {game.platformId === 'SIMULATION' && <p className="simulation-label">模拟赛果</p>}
      <RoomMatchContent key={key} game={game} assets={assets} embedded />
    </div>}
  </section>
}

export function RoomHistory({ selection }) {
  const [data, setData] = useState(null)
  const [failure, setFailure] = useState('')
  const [reload, setReload] = useState(0)
  const assets = useAssets()
  const heading = useRef(null)
  const path = selection ? `/rooms/matches/${selection}` : '/rooms/matches'
  const shown = data?.path === path ? data.value : null

  useEffect(() => {
    heading.current?.focus({ preventScroll: true })
    window.scrollTo(0, 0)
  }, [selection])

  useEffect(() => {
    const controller = new AbortController()
    let timer
    async function load() {
      try {
        const value = await request(path, undefined, controller.signal)
        if (controller.signal.aborted) return
        setFailure('')
        setData({ path, value })
      } catch (error) {
        if (!controller.signal.aborted) setFailure(error.message)
      } finally {
        if (!selection && !controller.signal.aborted) timer = window.setTimeout(load, 3000)
      }
    }
    setFailure('')
    void load()
    return () => { controller.abort(); window.clearTimeout(timer) }
  }, [path, selection, reload])

  return <main id="main" className="frame workspace room-history">
    <a className="button quiet history-back" href={selection ? '#room-matches' : '#'}><ArrowLeft aria-hidden="true" />
      {selection ? '房间历史战绩' : '返回房间'}
    </a>
    <header className="page-heading"><h1 tabIndex={-1} ref={heading}>{selection ? '对局详情' : '房间历史战绩'}</h1>
      {shown?.platformId === 'SIMULATION' && <span className="simulation-label">模拟赛果</span>}
    </header>
    {failure && <div className="history-empty"><p className="error" role="alert">{failure}</p>
      <button className="button secondary" onClick={() => setReload(value => value + 1)}>重试</button></div>}
    {!failure && !shown && <p className="history-empty" role="status">正在打开战绩…</p>}
    {!selection && shown && <div className="history-list room-game-list">
      {shown.length ? shown.map(game => <a className="room-game-link" key={`${game.platformId}/${game.gameId}`}
        href={`#room-matches/${game.platformId}/${game.gameId}`}>
        <strong>{mode(game)}</strong>
        {game.platformId === 'SIMULATION' && <span className="simulation-label">模拟</span>}
        <span>{time.format(game.startedAt)} · {duration(game.duration)}</span>
        <ArrowRight aria-hidden="true" />
      </a>) : <div className="history-empty">
        <strong>房间还没有赛果</strong>
        <p>房主连上 LOL 后，接下来打完的对局会出现在这里。以前打过的对局可以去「真实战绩」看。</p>
        <a className="button secondary history-link-button" href="#history">查看真实战绩</a>
      </div>}
    </div>}
    {selection && shown && <RoomMatchContent key={selection} game={shown} assets={assets} />}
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
      accountMismatch: ['登录了另一个 LOL 账号', '请切回你绑定的账号，或修改这里的游戏昵称。'],
      identityConflict: ['连不上这个 LOL 账号', '检查一下你填的游戏昵称和标签。'],
      checking: ['正在找你的战绩', '稍等一下。'],
      connecting: ['正在找你的战绩', '稍等一下。'],
    })[status] ?? ['暂时连不上 LOL', '请在玩游戏的电脑上登录国服 LOL，再打开这个网页。']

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

export default function History({ selection, user, collectorStatus, openSettings }) {
  const [records, setRecords] = useState(null)
  const [game, setGame] = useState(null)
  const [failure, setFailure] = useState('')
  const [queue, setQueue] = useState('')
  const [reload, setReload] = useState(0)
  const assets = useAssets()
  const heading = useRef(null)
  const [page, setPage] = useState(1)
  const [pageSize, setPageSize] = useState(savedPageSize)
  const path = selection ? `/history/${selection}` : `/history/page?page=${page}&pageSize=${pageSize}${queue ? `&queue=${encodeURIComponent(queue)}` : ''}`
  const listing = records?.path === path ? records.data : null

  useEffect(() => {
    const controller = new AbortController()
    let next
    async function load() {
      try {
        const result = await request(path, undefined, controller.signal)
        if (controller.signal.aborted) return
        setFailure('')
        if (selection) setGame({ key: selection, data: result })
        else { setRecords({ path, data: result }); if (result.page !== page) setPage(result.page) }
      } catch (error) {
        if (!controller.signal.aborted) setFailure(error.message)
      } finally {
        if (!selection && page === 1 && !controller.signal.aborted) next = window.setTimeout(load, 5000)
      }
    }
    setFailure('')
    void load()
    return () => { controller.abort(); window.clearTimeout(next) }
  }, [path, selection, reload, page])

  const filters = Array.from(new Map((listing?.queues ?? records?.data.queues ?? []).map(record => [String(record.queueId), mode(record)])))
  const visible = listing?.items ?? []
  function changePage(value) { setPage(value); window.scrollTo({ top: 0, behavior: 'instant' }) }
  function changeSize(value) { setPageSize(value); setPage(1); try { localStorage.setItem('history-page-size', String(value)) } catch { /* optional preference */ } }
  const pagination = listing && <Pagination page={listing.page} pageSize={pageSize} total={listing.total} changePage={changePage} changeSize={changeSize} />
  const selected = game && game.key === selection ? game.data : null
  const gameName = user.riotId || user.pendingRiotId
  const headingReady = !selection || !!selected
  useEffect(() => {
    if (headingReady) heading.current?.focus({ preventScroll: true })
    window.scrollTo(0, 0)
  }, [selection, headingReady])

  return <main id="main" className="frame workspace">
    {selection && <a className="button quiet history-back" href="#history"><ArrowLeft aria-hidden="true" />返回战绩</a>}
    {!selection && <>
      <header className="page-heading page-heading-with-action">
        <div><h1 tabIndex={-1} ref={heading}>真实战绩</h1>{gameName && <p>{gameName}</p>}</div>
        <button className="button secondary" onClick={() => setReload((tick) => tick + 1)}><RefreshCw aria-hidden="true" />刷新</button>
      </header>
      {(listing?.total > 0 || queue) && <div className="history-tools"><h2>历史对局 <small>{listing?.total ?? '…'} 局</small></h2>
        <select aria-label="筛选对局模式" value={queue} onChange={(event) => { setQueue(event.target.value); setPage(1) }}>
          <option value="">全部模式</option>{filters.map(([value, label]) => <option value={value} key={value}>{label}</option>)}
        </select>
      </div>}
    </>}
    {failure && <div className="history-empty">
      <p className="error" role="alert">{failure}</p>
      {selection && <button className="button secondary" onClick={() => setReload((tick) => tick + 1)}>重试</button>}
    </div>}
    {!failure && selection && (selected ? <MatchDetail key={selection} game={selected} assets={assets} heading={heading} /> : <p className="history-empty" role="status">正在读取对局详情…</p>)}
    {!selection && !listing && !failure && <p className="history-empty" role="status">正在找你的战绩…</p>}
    {!selection && listing?.total === 0 && (!queue ? <EmptyHistory user={user} status={collectorStatus} openSettings={openSettings} /> : <p className="history-empty">这个模式还没有战绩。</p>)}
    {!selection && listing?.total > 0 && <>{pagination}<div className="history-list">
      {visible.length ? visible.map((record) => <MatchCard game={record} assets={assets} key={`${record.platformId}/${record.gameId}`} />) : <p className="history-empty">这个模式还没有战绩。</p>}
    </div>{pagination}</>}
  </main>
}

