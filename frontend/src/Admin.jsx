import { hexCategories } from './hex-categories.js'
import { Component, useEffect, useState } from 'react'
import CardEditor from './AdminCardEditor.jsx'
import AdminCities from './AdminCities.jsx'
import { request } from './api.js'
import { AdminAudit, AdminEmpty, AdminError, AdminGameDetail, AdminUserDetail } from './AdminDetails.jsx'
import { adminDate as date, adminNumber as num } from './admin-format.js'
import { mode } from './History.jsx'
import useAdminResource from './useAdminResource.js'
import './admin.css'
import { isUniqueCard } from './card-constraints.js'
import PickAnalytics from './PickAnalytics.jsx'
import CardStatusFilter, { cardStatusLabels } from './CardStatusFilter.jsx'

const categories = ['全部', ...hexCategories]

class AdminBoundary extends Component {
  state = { failed: false }
  static getDerivedStateFromError() { return { failed: true } }
  componentDidCatch(error) { console.error('Admin page failed', error) }
  render() {
    return this.state.failed ? <main className="frame workspace"><AdminError error="后台页面暂时无法显示，请重新加载。" retry={() => this.setState({ failed: false })} /></main> : this.props.children
  }
}

function RegistrationInvite() {
  const [invite, setInvite] = useState(null)
  const [seconds, setSeconds] = useState(0)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  useEffect(() => {
    if (!invite) return
    function tick() { setSeconds(Math.max(0, Math.ceil((invite.deadline - performance.now()) / 1000))) }
    tick()
    const timer = window.setInterval(tick, 250)
    return () => window.clearInterval(timer)
  }, [invite])

  async function generate() {
    setBusy(true)
    setError('')
    setNotice('')
    try {
      const result = await request('/admin/registration-invites', {})
      const remaining = result.expiresAt - result.serverNow
      setSeconds(Math.max(0, Math.ceil(remaining / 1000)))
      setInvite({ code: result.code, deadline: performance.now() + remaining })
    } catch (failure) {
      setError(failure.message)
    } finally {
      setBusy(false)
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(invite.code)
      setNotice('已复制邀请码')
    } catch {
      setNotice('复制失败，请手动选中邀请码复制。')
    }
  }

  const active = invite && seconds > 0
  return <div className="admin-invite">
    <div><h2>注册邀请码</h2><p>6 位数字，5 分钟内可注册一次。</p></div>
    <div className="admin-invite-actions">
      {active && <>
        <code>{invite.code}</code>
        <span aria-label="邀请码剩余时间">{Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, '0')}</span>
        <button type="button" className="button quiet" onClick={copy}>复制</button>
      </>}
      {invite && !active && <span role="status">已过期，请生成新码。</span>}
      <button type="button" className="button primary" disabled={busy} onClick={generate}>{busy ? '正在生成…' : '生成邀请码'}</button>
    </div>
    {notice && <p role="status">{notice}</p>}
    {error && <p className="error" role="alert">{error}</p>}
  </div>
}

function AdminPage({ currentUser, registrationRequiresInvite }) {
  const [tab, setTab] = useState('cards')
  const [category, setCategory] = useState('全部')
  const [cardStatus, setCardStatus] = useState('all')
  const [search, setSearch] = useState('')
  const [query, setQuery] = useState('')
  const [page, setPage] = useState(0)
  const [filterUser, setFilterUser] = useState(null)
  const [notice, setNotice] = useState('')
  const [revision, setRevision] = useState(0)
  const [editor, setEditor] = useState(null)
  const [enabling, setEnabling] = useState(false)
  const [enableError, setEnableError] = useState('')
  const [account, setAccount] = useState(null)
  const [game, setGame] = useState(null)
  const [analyticsUser, setAnalyticsUser] = useState('')
  const refresh = () => setRevision(n => n + 1)
  const overviewResource = useAdminResource('/admin', revision)
  const overview = overviewResource.data
  const params = new URLSearchParams({ page, search: query })
  if (filterUser && tab === 'games') params.set('userId', filterUser.id)
  const listResource = useAdminResource(['users', 'games'].includes(tab) ? `/admin/${tab}?${params}` : null, revision)
  const listing = listResource.data
  const cards = (overview?.cards ?? []).filter(entry =>
    (category === '全部' || entry.card.category === category) &&
    (cardStatus === 'all' || entry.status === cardStatus) &&
    (entry.card.name + entry.card.effect).includes(search.trim())
  )
  const counts = overview?.counts
  async function enableCard(entry) {
    setEnabling(true)
    setEnableError('')
    try {
      await request(`/admin/cards/${encodeURIComponent(entry.id)}/enable`, {})
      setNotice(`「${entry.card.name}」已重新启用`)
      refresh()
    } catch (error) {
      setEnableError(error.message)
    } finally {
      setEnabling(false)
    }
  }
  function navigate(value) {
    setTab(value); setPage(0); setQuery(''); setSearch(''); setCategory('全部'); setCardStatus('all'); setFilterUser(null); setNotice(''); setEnableError(''); setGame(null); setAccount(null); setEditor(null); setAnalyticsUser('')
  }
  return <main id="main" className="frame admin-page">
    <header className="admin-heading"><div><span className="admin-eyebrow">HexOffField / 管理中心 · {currentUser?.isSuperAdmin ? '超级管理员' : '授权管理员'}</span><h1>后台管理</h1><p>管理海克斯、好友账号与对局结算。{currentUser?.isSuperAdmin && '账号详情中可授予或撤销后台权限。'}</p></div><button className="button secondary" onClick={refresh}>刷新数据</button></header>
    {counts && <div className="admin-metrics">{[['注册账号', counts.users], ['房间对局', counts.games], ['个人战绩', counts.history], ['启用海克斯', counts.cards], ['趣味占比', `${counts.cards ? Math.round(counts.fun / counts.cards * 100) : 0}%`]].map(([label, value]) => <div key={label}><span>{label}</span><strong>{typeof value === 'number' ? num(value) : value}</strong></div>)}</div>}
    <nav className="admin-tabs" aria-label="后台模块">{[['cards', '海克斯库'], ['cities', '城邦管理'], ['analytics', '选牌分析'], ['users', '账号管理'], ['games', '对局记录'], ['audit', '操作日志']].map(([value, label]) => <button type="button" className="button quiet" key={value} aria-pressed={tab === value} onClick={() => navigate(value)}>{label}</button>)}</nav>
    {notice && <p className="admin-notice" role="status">{notice}</p>}
    {overviewResource.error && <AdminError error={overviewResource.error} retry={overviewResource.retry} />}
    {overviewResource.loading && <p className="admin-feedback" role="status">正在读取管理概览与牌库…</p>}
    <section className="admin-module" aria-label={{ cards: '海克斯库内容', cities: '城邦管理内容', analytics: '海克斯选牌分析', users: '账号管理内容', games: '对局记录内容', audit: '操作日志内容' }[tab]} aria-busy={tab === 'cities' ? undefined : ['users', 'games'].includes(tab) ? listResource.loading : overviewResource.loading}>
      {tab === 'cities' && <AdminCities revision={revision} onSaved={() => { refresh(); setNotice('城邦设置已保存，下次抽取时生效。') }} />}
      {tab === 'analytics' && <PickAnalytics key={analyticsUser} admin initialUser={analyticsUser} revision={revision} />}
      {tab === 'cards' && overview && <>
        {enableError && <p className="error" role="alert">{enableError}</p>}
        <div className="admin-tools admin-card-tools"><div className="admin-categories">{categories.map(c => <button type="button" className="button quiet" key={c} aria-pressed={category === c} onClick={() => setCategory(c)}>{c}</button>)}</div>
          <label className="admin-search"><span className="visually-hidden">搜索海克斯</span><input placeholder="搜索名称或效果" value={search} onChange={e => setSearch(e.target.value)} /></label>
          <CardStatusFilter value={cardStatus} onChange={setCardStatus} />
          <button className="button primary" onClick={() => setEditor({ card: { name: '', category: '增伤', effect: '', rule: { kind: 'boost', condition: 'always', rate: .06 } }, enabled: true })}>新增海克斯</button></div>
        <p className="admin-hint">按各牌规则计算，不设额外伤害封顶；旧版本结算保留原规则。当前展示 {cards.length} 张。</p>
        {counts?.cards > 0 && Math.abs(counts.fun / counts.cards - .2) > .03 && <p className="admin-notice">趣味牌比例偏离目标较多，可调整启用状态。</p>}
        {cards.length ? <div className="admin-card-grid">{cards.map(entry => <article key={entry.id} className={`admin-card ${entry.enabled ? '' : 'admin-card-off'}`} data-category={entry.card.category}>
          <div className="admin-card-meta"><span>{entry.card.category}{isUniqueCard(entry.card) && ' · 全房唯一'}</span><span>{entry.version != null && `第 ${entry.version} 版 · `}{cardStatusLabels[entry.status]}</span></div>
          <h2>{entry.card.name}</h2><p>{entry.card.effect}</p><small>{entry.card.detail}</small>
          {entry.version != null && entry.status !== 'retired' && <>
            <button className="button quiet" aria-label={`编辑 ${entry.card.name}`} onClick={() => setEditor(entry)}>编辑规则 ↗</button>
            {!entry.enabled && <button type="button" className="button secondary" disabled={enabling}
              aria-label={`重新启用 ${entry.card.name}`} onClick={() => enableCard(entry)}>重新启用</button>}
          </>}
        </article>)}</div> : <AdminEmpty title="没有找到匹配的海克斯">换个关键词、分类或状态试试。</AdminEmpty>}
      </>}
      {tab === 'users' && <>
        {currentUser?.isSuperAdmin && registrationRequiresInvite && <RegistrationInvite />}
        <form className="admin-tools" onSubmit={e => { e.preventDefault(); setPage(0); setQuery(search) }}><label className="admin-search"><span className="visually-hidden">搜索账号</span><input placeholder="账号、昵称或游戏名" value={search} onChange={e => setSearch(e.target.value)} /></label><button className="button secondary">搜索</button>{query && <button type="button" className="button quiet" onClick={() => { setSearch(''); setQuery(''); setPage(0) }}>清除筛选</button>}</form>
        {listing?.items?.length > 0 && <div className="admin-table-wrap"><table className="admin-table"><thead><tr><th>账号 / 昵称</th><th>游戏昵称与标签</th><th>状态</th><th>房间对局</th><th>最近登录</th><th>操作</th></tr></thead><tbody>{listing.items.map(u => <tr key={u.id}><td><strong>{u.nickname}</strong><small>{u.username}</small></td><td>{u.riotId ?? u.pendingRiotId ?? '未绑定'}</td><td>{u.isSuperAdmin ? '超级管理员' : u.isAdmin ? '授权管理员' : u.disabled ? '已停用' : '正常'}</td><td>{num(u.games)}</td><td>{date(u.lastLoginAt)}</td><td><button className="button quiet" onClick={() => setAccount(u)}>查看详情</button></td></tr>)}</tbody></table></div>}
        {listing && !listing.items?.length && <AdminEmpty title={query ? '没有找到匹配的账号' : page ? '这一页暂无账号' : '还没有注册账号'}>{query ? '换个关键词，或清除筛选后查看全部账号。' : '账号注册后会显示在这里。'}</AdminEmpty>}
      </>}
      {tab === 'games' && <>
        {filterUser && <div className="admin-tools"><p>正在查看 {filterUser.nickname} 的房间对局</p><button className="button quiet" onClick={() => { setFilterUser(null); setPage(0) }}>查看全部对局</button></div>}
        {listing?.items?.length > 0 && <div className="admin-table-wrap"><table className="admin-table"><thead><tr><th>对局 / 时间</th><th>房间</th><th>参与好友</th><th>海克斯结算</th><th>操作</th></tr></thead><tbody>{listing.items.map(g => <tr key={`${g.roomKey}/${g.platformId}/${g.gameId}`}><td><strong>{g.platformId === 'SIMULATION' ? '模拟对局' : mode(g)}</strong><small>{date(g.startedAt)} · {Math.floor(g.duration / 60)}分钟</small></td><td>{g.roomCode}</td><td>{(g.members ?? []).map(m => m.nickname).join('、') || '未记录'}</td><td>{g.settlement ? '已结算' : '无赛前选牌'}</td><td><button className="button quiet" onClick={() => setGame(g)}>查看详情</button></td></tr>)}</tbody></table></div>}
        {listing && !listing.items?.length && <AdminEmpty title={filterUser ? '该账号还没有房间对局' : page ? '这一页暂无对局' : '还没有房间对局'}>在房间中打完并同步的对局会显示在这里；个人历史战绩可从账号详情查看。</AdminEmpty>}
      </>}
      {['users', 'games'].includes(tab) && <>
        {listResource.loading && <p className="admin-feedback" role="status">正在读取{tab === 'users' ? '账号列表' : '对局列表'}…</p>}
        {listResource.error && <AdminError error={listResource.error} retry={listResource.retry} />}
        {listing && (listing.total > 0 || page > 0) && <div className="admin-pagination"><span>共 {num(listing.total)} 条 · 第 {page + 1} / {Math.max(1, Math.ceil(listing.total / 30))} 页</span><button className="button secondary" disabled={!page} onClick={() => setPage(n => n - 1)}>上一页</button><button className="button secondary" disabled={(page + 1) * 30 >= listing.total} onClick={() => setPage(n => n + 1)}>下一页</button></div>}
      </>}
      {tab === 'audit' && overview && <><p className="admin-hint">最近 50 次管理操作，展开可查看修改前后的内容。</p><AdminAudit entries={overview.audit ?? []} /></>}
    </section>
    {editor && overview && <CardEditor entry={editor} options={overview.ruleOptions ?? []} close={() => setEditor(null)} saved={() => { setEditor(null); refresh(); setNotice('已发布新版本，后续发牌生效。') }} />}
    {account && <AdminUserDetail key={account.id} user={account} canGrant={currentUser?.isSuperAdmin} close={() => setAccount(null)} refresh={refresh} viewGames={u => { navigate('games'); setFilterUser(u) }} viewAnalytics={u => { navigate('analytics'); setAnalyticsUser(u.id) }} />}
    {game && <AdminGameDetail key={`${game.roomKey}/${game.platformId}/${game.gameId}`} record={game} close={() => setGame(null)} />}
  </main>
}

export default function Admin({ currentUser, registrationRequiresInvite }) {
  return <AdminBoundary><AdminPage currentUser={currentUser} registrationRequiresInvite={registrationRequiresInvite} /></AdminBoundary>
}
