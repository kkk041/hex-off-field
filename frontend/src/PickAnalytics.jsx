import { useMemo, useState } from 'react'
import { BarChart3, RefreshCw } from 'lucide-react'
import useAdminResource from './useAdminResource.js'
import HexCardBadge from './HexCardBadge.jsx'
import './pick-analytics.css'

const number = value => Number(value ?? 0).toLocaleString('zh-CN')
const percent = value => `${(value * 100).toFixed(1)}%`
const categories = ['转化', '战术', '协作', '趣味', '其他']
const colors = ['#e6bd77', '#70cbd4', '#94aafa', '#c39bef', '#8a98aa']
const categoryOf = entry => categories.includes(entry.card?.category) ? entry.card.category : '其他'

function metric(card, type, total) {
  return type === 'offered' ? (card.offered ? card.knownPicks / card.offered : 0) : (total ? card.picks / total : 0)
}

function CategoryChart({ cards, total }) {
  let offset = 0
  const values = categories.map((name, index) => ({ name, color: colors[index], count: cards.filter(c => categoryOf(c) === name).reduce((sum, c) => sum + c.picks, 0) })).filter(c => c.count)
  return <section className="pick-panel"><header><span className="pick-kicker">你的打法，藏在选择里</span><h2>类别偏好</h2></header>
    <div className="pick-category"><svg viewBox="0 0 160 160" role="img" aria-label={`类别选择分布：${values.map(v => `${v.name}${v.count}次`).join('，')}`}>
      <circle className="pick-ring-track" cx="80" cy="80" r="62" fill="none" strokeWidth="17" />
      {values.map(v => { const length = v.count / total * 100; const start = offset; offset += length; return <circle key={v.name} cx="80" cy="80" r="62" fill="none" stroke={v.color} strokeWidth="17" pathLength="100" strokeDasharray={`${length} ${100 - length}`} strokeDashoffset={-start} transform="rotate(-90 80 80)"><title>{v.name}：{v.count} 次，{percent(v.count / total)}</title></circle> })}
      <text x="80" y="78" textAnchor="middle" className="pick-ring-total">{number(total)}</text><text x="80" y="100" textAnchor="middle" className="pick-ring-label">次选择</text>
    </svg><ul>{values.map(v => <li key={v.name}><i style={{ background: v.color }} /><span>{v.name}</span><strong>{percent(v.count / total)}</strong><small>{v.count} 次</small></li>)}</ul></div>
  </section>
}

function Trend({ trend, days }) {
  const count = days === 7 ? 7 : 14
  const byDay = new Map(trend.map(d => [d.day, d]))
  const now = new Date(Date.now() + 8 * 3600000)
  const data = Array.from({ length: count }, (_, i) => {
    const day = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() - count + i + 1)).toISOString().slice(0, 10)
    return { day, picks: 0, automatic: 0, ...byDay.get(day) }
  })
  const max = Math.max(1, ...data.map(d => d.picks))
  return <section className="pick-panel"><header><span className="pick-kicker">最近 {count} 天 · 北京时间</span><h2>每日选择</h2></header><div className="pick-trend" role="img" aria-label={data.map(d => `${d.day}：${d.picks}次，其中自动${d.automatic}次`).join('；')}>
    {data.map(d => <div className="pick-trend-column" key={d.day}><span>{d.picks || ''}</span><div className="pick-trend-track"><i style={{ height: `${d.picks / max * 100}%` }} title={`${d.day}：选择 ${d.picks} 次，自动 ${d.automatic} 次`} /></div><small>{d.day.slice(5).replace('-', '/')}</small></div>)}
  </div></section>
}

export function PickCharts({ data }) {
  const [type, setType] = useState('share')
  const [search, setSearch] = useState('')
  const [category, setCategory] = useState('全部')
  const [page, setPage] = useState(0)
  const [pageSize, setPageSize] = useState(10)
  const total = data.summary.picks
  const cards = useMemo(() => data.cards.filter(c => type !== 'offered' || c.offered > 0).sort((a, b) => metric(b, type, total) - metric(a, type, total) || b.picks - a.picks), [data.cards, type, total])
  const filtered = cards.filter(c => (category === '全部' || categoryOf(c) === category) && (c.card?.name ?? c.family).includes(search))
  const pages = Math.max(1, Math.ceil(filtered.length / pageSize))
  const current = Math.min(page, pages - 1)
  const favorite = data.cards.find(c => c.picks > 0)
  return <>
    <div className="pick-stats">{[['已确认选择', `${number(total)} 次`, `手动 ${number(total - data.summary.automatic)} · 自动 ${number(data.summary.automatic)}`], ['选过的海克斯', `${data.cards.filter(c => c.picks > 0).length} 张`, '同名的不同版本合并统计'], ['最常选择', favorite?.card?.name ?? '还没有选择', favorite ? `${favorite.picks} 次 · 占 ${percent(favorite.picks / total)}` : '确认选牌后点亮档案'], ['覆盖范围', `${data.summary.rooms} 个房间`, `${data.summary.people} 位玩家 · ${data.summary.rounds} 轮选牌`]].map(([label, value, hint]) => <div key={label}><span>{label}</span><strong>{value}</strong><small>{hint}</small></div>)}</div>
    {!total ? <div className="pick-empty"><BarChart3 size={36} /><h2>暂无确认选牌记录</h2><p>在房间中确认选择后，这里就会开始记录。</p></div> : <>
      <div className="pick-two"><CategoryChart cards={data.cards} total={total} /><Trend trend={data.trend} days={data.days} /></div>
      <section className="pick-panel pick-ranking"><header><div><span className="pick-kicker">看看什么牌最有节目效果</span><h2>海克斯选择排行</h2></div><div className="pick-segment" role="group" aria-label="统计口径"><button type="button" aria-pressed={type === 'share'} onClick={() => { setType('share'); setPage(0) }}>已选占比</button><button type="button" aria-pressed={type === 'offered'} onClick={() => { setType('offered'); setPage(0) }}>候选选取率</button></div></header>
        <p className="pick-note">{type === 'share' ? '已选占比 = 选中该牌次数 ÷ 全部确认选择次数。' : '候选选取率 = 在已知最终候选中选中该牌次数 ÷ 该牌进入最终候选次数。每人每轮同一牌只计一次。'} 包含自动选择。历史中 {data.summary.picks - data.summary.knownOptions} 次缺少候选记录，已从候选选取率中排除。</p>
        <div className="pick-bars">{cards.filter(c => type === 'offered' || c.picks > 0).slice(0, 8).map((c, i) => <div className="pick-bar-row" key={c.family}><span className="pick-rank">{String(i + 1).padStart(2, '0')}</span><div className="pick-bar-label">{c.card ? <HexCardBadge card={c.card} /> : c.family}<div className="pick-bar-track"><i style={{ width: percent(metric(c, type, total)) }} /></div></div><div className="pick-bar-value"><strong>{percent(metric(c, type, total))}</strong><small>{type === 'share' ? `${c.picks} 次` : `${c.knownPicks} / ${c.offered} 次`}</small></div></div>)}</div>
      </section>
      <section className="pick-panel"><header><h2>完整选牌档案</h2><span className="pick-note">{filtered.length} 张海克斯</span></header><div className="pick-table-tools"><label>搜索海克斯<input value={search} placeholder="输入海克斯名称" onChange={e => { setSearch(e.target.value); setPage(0) }} /></label><label>类别<select value={category} onChange={e => { setCategory(e.target.value); setPage(0) }}>{['全部', ...categories].map(c => <option key={c}>{c}</option>)}</select></label></div>
        <div className="pick-table-scroll"><table className="pick-table"><thead><tr><th>海克斯</th><th>已选次数</th><th>已选占比</th><th>最终候选次数</th><th>候选选取率</th><th>自动选择</th></tr></thead><tbody>{filtered.slice(current * pageSize, (current + 1) * pageSize).map(c => <tr key={c.family}><td>{c.card ? <HexCardBadge card={c.card} /> : c.family}</td><td>{c.picks}</td><td>{percent(c.picks / total)}</td><td>{c.offered}</td><td>{c.offered ? percent(c.knownPicks / c.offered) : '暂无候选记录'}</td><td>{c.automatic}</td></tr>)}</tbody></table></div>
        {!filtered.length && <p className="pick-note">没有匹配的海克斯。</p>}
        <div className="pick-pagination"><label>每页<select value={pageSize} onChange={e => { setPageSize(Number(e.target.value)); setPage(0) }}>{[10, 20, 50].map(n => <option key={n} value={n}>{n} 条</option>)}</select></label><span>第 {current + 1} / {pages} 页</span><button className="button secondary" disabled={!current} onClick={() => setPage(current - 1)}>上一页</button><button className="button secondary" disabled={current + 1 >= pages} onClick={() => setPage(current + 1)}>下一页</button></div>
      </section>
    </>}
    <p className="pick-note pick-footnote">统计确认选牌，包含选完后取消或未同步对局的轮次。同一海克斯的不同版本合并，效果说明展示当前版本；早期归档牌保留旧说明。历史结算保持原样。</p>
  </>
}

export default function PickAnalytics({ admin = false, initialUser = '', revision = 0 }) {
  const [days, setDays] = useState(0)
  const [userId, setUserId] = useState(String(initialUser))
  const [roomKey, setRoomKey] = useState('')
  const [refresh, setRefresh] = useState(0)
  const options = useAdminResource(admin ? '/admin/analytics/options' : null, revision + refresh)
  const params = new URLSearchParams({ days })
  if (admin && userId) params.set('userId', userId)
  if (admin && roomKey) params.set('roomKey', roomKey)
  const resource = useAdminResource(`${admin ? '/admin' : '/profile'}/analytics?${params}`, revision + refresh)
  return <div className="pick-analytics">
    <div className="pick-filters">{admin && <><label>房间<select value={roomKey} onChange={e => setRoomKey(e.target.value)} disabled={!options.data}><option value="">所有房间</option>{options.data?.rooms.map(r => <option key={r.key} value={r.key}>{r.code} · {new Date(r.lastAt).toLocaleDateString('zh-CN')} · {r.key.slice(-4)} · {r.picks} 次</option>)}</select></label><label>玩家<select value={userId} onChange={e => setUserId(e.target.value)} disabled={!options.data}><option value="">所有玩家</option>{options.data?.users.map(u => <option key={u.id} value={u.id}>{u.nickname} · #{u.id}</option>)}</select></label></>}
      <label>统计时间<select value={days} onChange={e => setDays(Number(e.target.value))}><option value="0">全部时间</option><option value="7">最近 7 天</option><option value="30">最近 30 天</option></select></label><button className="button secondary" onClick={() => setRefresh(n => n + 1)}><RefreshCw size={16} />刷新统计</button>
    </div>
    {(resource.error || options.error) && <div className="pick-error" role="alert"><p>{resource.error || options.error}</p><button className="button secondary" onClick={() => { resource.retry(); options.retry() }}>重试</button></div>}
    {resource.loading && <div className="pick-loading" role="status">正在整理选牌档案…</div>}
    {resource.data && <PickCharts key={`${userId}/${roomKey}/${days}`} data={resource.data} />}
  </div>
}
