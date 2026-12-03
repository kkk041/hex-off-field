import { useEffect, useRef, useState } from 'react'
import { ArrowLeft, ArrowRight, Clock3, RefreshCw, Swords } from 'lucide-react'
import { request } from './api.js'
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

function useAssets() {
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

function mode(game) {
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

function AssetIcon({ kind, id, assets, small = false }) {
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

function TeamPanel({ id, players, assets }) {
  const totals = teamStats(players)
  const name = id === '100' ? '蓝方' : id === '200' ? '红方' : `队伍 ${id}`
  return <section className={`history-team hist-team-${id}`} aria-label={name}>
    <div className="history-team-header">
      <h3>{name} <span>{outcome(players[0]?.win)}</span></h3>
      <div>{metricColumns.map(({ key, short }) => <span key={key}>{short} <strong>{display(totals[key], compact)}</strong></span>)}</div>
    </div>
    <div className="history-team-scroll" tabIndex={0} role="region" aria-label={`${name}统计表`}>
      <table className="history-team-table">
        <thead><tr><th scope="col">选手</th><th scope="col">局内海克斯 / 装备</th><th scope="col">KDA</th>
          <th scope="col">金币</th><th scope="col">补刀</th><th scope="col">推塔伤害</th><th scope="col">输出 / 承伤 / 治疗</th></tr></thead>
        <tbody>{players.map((player) => <tr className={player.own ? 'history-match-self' : undefined} key={player.participantId}>
          <th scope="row"><div className="history-player"><AssetIcon kind="champion" id={player.championId} assets={assets} />
            <div><strong>{player.riotId || `玩家 ${player.participantId}`}{player.own && <small>我</small>}</strong>
              <span>{assets.champion[player.championId]?.name || `英雄 ${player.championId}`}</span></div>
          </div></th>
          <td><Loadout stats={player.stats} assets={assets} /></td>
          <td className="history-kda">{rowStats(player.stats)}</td>
          <td>{display(player.stats.goldEarned)}</td>
          <td>{display(Number.isFinite(player.stats.totalMinionsKilled) ? player.stats.totalMinionsKilled + (player.stats.neutralMinionsKilled ?? 0) : null)}</td>
          <td>{display(player.stats.damageDealtToTurrets)}</td>
          <td><SeriesMetrics stats={player.stats} totals={totals} /></td>
        </tr>)}</tbody>
      </table>
    </div>
  </section>
}

function MatchDetail({ game, assets, heading }) {
  const grouped = game.players.reduce((teams, player) => {
    (teams[player.teamId] ??= []).push(player)
    return teams
  }, {})
  return <>
    <div className="history-overview">
      <div><p className={game.player.win === true ? 'history-text-win' : 'history-text-loss'}>{outcome(game.player.win)}</p>
        <h1 tabIndex={-1} ref={heading}>{mode(game)}</h1>
        <p><Clock3 aria-hidden="true" />{time.format(game.startedAt)} · {duration(game.duration)}</p>
      </div>
      <div className="history-own-stats">
        <h2>我的本局数据</h2>
        <SeriesMetrics stats={game.player.stats} />
      </div>
    </div>
    <p className="history-reading-note">百分比表示各项数据的队内占比。<span>左右滑动可查看完整数据。</span></p>
    {Object.entries(grouped).map(([id, players]) => <TeamPanel key={id} id={id} players={players} assets={assets} />)}
  </>
}

export default function History({ selection, user, collectorStatus, openSettings }) {
  const [records, setRecords] = useState(null)
  const [game, setGame] = useState(null)
  const [failure, setFailure] = useState('')
  const [queue, setQueue] = useState('')
  const [reload, setReload] = useState(0)
  const assets = useAssets()
  const heading = useRef(null)
  const path = selection ? `/history/${selection}` : '/history'

  useEffect(() => {
    const controller = new AbortController()
    let next
    async function load() {
      try {
        const result = await request(path, undefined, controller.signal)
        if (controller.signal.aborted) return
        setFailure('')
        if (selection) setGame({ key: selection, data: result })
        else setRecords(result)
      } catch (error) {
        if (!controller.signal.aborted) setFailure(error.message)
      } finally {
        if (!selection && !controller.signal.aborted) next = window.setTimeout(load, 4000)
      }
    }
    setFailure('')
    void load()
    return () => { controller.abort(); window.clearTimeout(next) }
  }, [path, selection, reload])

  const filters = Array.from(new Map((records ?? []).map((record) => [String(record.queueId), mode(record)])))
  const visible = (records ?? []).filter((record) => !queue || String(record.queueId) === queue)
  const selected = game && game.key === selection ? game.data : null
  const headingReady = !selection || !!selected
  useEffect(() => {
    if (headingReady) heading.current?.focus({ preventScroll: true })
    window.scrollTo(0, 0)
  }, [selection, headingReady])

  return <main id="main" className="frame workspace">
    {selection && <a className="button quiet history-back" href="#history"><ArrowLeft aria-hidden="true" />返回战绩</a>}
    {!selection && <>
      <header className="page-heading page-heading-with-action">
        <div><h1 tabIndex={-1} ref={heading}>真实战绩</h1><p>{user.riotId || user.pendingRiotId || '游戏账号待连接'}</p></div>
        <button className="button secondary" onClick={() => setReload((tick) => tick + 1)}><RefreshCw aria-hidden="true" />刷新</button>
      </header>
      {!!records?.length && <div className="history-tools"><h2>近期对局 <small>{visible.length} 局</small></h2>
        <select aria-label="筛选对局模式" value={queue} onChange={(event) => setQueue(event.target.value)}>
          <option value="">全部模式</option>{filters.map(([value, label]) => <option value={value} key={value}>{label}</option>)}
        </select>
      </div>}
    </>}
    {failure && <div className="history-empty">
      <p className="error" role="alert">{failure}</p>
      {selection && <button className="button secondary" onClick={() => setReload((tick) => tick + 1)}>重试</button>}
    </div>}
    {!failure && selection && (selected ? <MatchDetail game={selected} assets={assets} heading={heading} /> : <p className="history-empty" role="status">正在读取对局详情…</p>)}
    {!selection && !records && !failure && <p className="history-empty" role="status">正在读取战绩…</p>}
    {!selection && records?.length === 0 && <div className="history-empty" role="status">
      <Swords aria-hidden="true" /><strong>{collectorStatus === 'ready' ? '正在等待首次同步' : '还没有同步的战绩'}</strong>
      <p>{collectorStatus === 'ready' ? '采集器正在读取近期对局，战绩同步后会自动显示。' : collectorStatus === 'identityConflict' ? '当前客户端的游戏账号与填写的 Riot ID 不一致。' : '在玩 LOL 的电脑登录国服客户端，启动采集器并打开此页。'}</p>
      {(!user.riotId && !user.pendingRiotId || collectorStatus === 'identityConflict') && <button type="button" className="button secondary" onClick={openSettings}>设置 Riot ID</button>}
    </div>}
    {!selection && !!records?.length && <div className="history-list">
      {visible.length ? visible.map((record) => <MatchCard game={record} assets={assets} key={`${record.platformId}/${record.gameId}`} />) : <p className="history-empty">这个模式还没有战绩。</p>}
    </div>}
  </main>
}

