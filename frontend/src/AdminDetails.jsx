import { useEffect, useRef, useState } from 'react'
import { request } from './api.js'
import { AssetIcon, mode, useAssets } from './History.jsx'
import HexCardBadge from './HexCardBadge.jsx'
import PostGameOutcome from './PostGameOutcome.jsx'
import useAdminResource from './useAdminResource.js'
import { adminDate as date, adminNumber as num, adminStatGroups, auditFacts, auditLabel } from './admin-format.js'

export function AdminModal({ title, close, children, busy = false }) {
  const ref = useRef(null)
  useEffect(() => { const dialog = ref.current; dialog.showModal(); return () => dialog.close() }, [])
  return <dialog className="admin-dialog" ref={ref} aria-label={title} onCancel={e => { e.preventDefault(); if (!busy) close() }}>
    <header><h2>{title}</h2><button type="button" className="button quiet" disabled={busy} onClick={close}>关闭</button></header>
    {children}
  </dialog>
}

export function AdminError({ error, retry }) {
  return <div className="admin-feedback admin-feedback-error" role="alert"><strong>暂时无法读取数据</strong><p>{error}</p><button type="button" className="button secondary" onClick={retry}>重新加载</button></div>
}

export function AdminEmpty({ title, children }) {
  return <div className="admin-feedback" role="status"><strong>{title}</strong>{children && <p>{children}</p>}</div>
}

export function AdminStats({ players = [], assets }) {
  if (!players.length) return <AdminEmpty title="这局没有可展示的玩家数据" />
  return <div className="admin-players">{players.map(p => {
    const stats = p.stats ?? {}
    const groups = adminStatGroups(stats)
    const items = Array.from({ length: 7 }, (_, i) => stats[`item${i}`])
    const augments = Array.from({ length: 6 }, (_, i) => stats[`playerAugment${i + 1}`])
    return <details key={p.participantId}>
      <summary><AssetIcon kind="champion" id={p.championId} assets={assets} /><span className="admin-player-name"><strong>{p.gameName || p.riotId || `玩家 ${p.participantId}`}</strong><small>{p.teamId === 100 ? '蓝方' : '红方'} · {assets.champion[p.championId]?.name ?? '英雄名称暂不可用'}</small></span><span className="admin-player-score"><strong>{num(stats.totalDamageDealtToChampions)} 伤害</strong><small>击杀 {num(stats.kills)} · 死亡 {num(stats.deaths)} · 助攻 {num(stats.assists)}</small></span></summary>
      <div className="admin-stat-groups">{groups.map(group => <section className="admin-stat-group" key={group.title}><h4>{group.title}</h4><dl>{group.entries.map(entry => <div key={entry.label}><dt>{entry.label}{entry.hint && <span className="admin-stat-help" title={entry.hint} tabIndex={0} aria-label={`${entry.label}说明：${entry.hint}`}>?<span role="tooltip">{entry.hint}</span></span>}</dt><dd>{entry.value}</dd></div>)}</dl></section>)}</div>
      <section className="admin-stat-group"><h4>装备与局内海克斯</h4><div className="admin-loadout"><span>装备</span>{items.some(id => id > 0) ? items.filter(id => id > 0).map((id, i) => <AssetIcon kind="item" id={id} assets={assets} key={i} />) : <small>{items.some(Number.isFinite) ? '无装备' : '未提供'}</small>}<span>局内海克斯</span>{augments.some(id => id > 0) ? augments.filter(id => id > 0).map((id, i) => <AssetIcon kind="augment" id={id} assets={assets} key={i} />) : <small>{augments.some(Number.isFinite) ? '未选择' : '未提供'}</small>}</div></section>
      <p className="admin-hint">仅展示客户端已提供的数据；没有记录的统计不会当作 0。小问号可查看统计含义。</p>
    </details>
  })}</div>
}

export function AdminGameDetail({ record, close }) {
  const path = `/admin/games/${encodeURIComponent(record.roomKey)}/${encodeURIComponent(record.platformId)}/${encodeURIComponent(record.gameId)}`
  const resource = useAdminResource(path)
  const data = resource.data
  const assets = useAssets({ items: Boolean(data), augments: Boolean(data) })
  return <AdminModal title={`房间 ${record.roomCode} · 对局详情`} close={close}>
    {resource.loading && <p className="admin-feedback" role="status">正在读取本局详细记录…</p>}
    {resource.error && <AdminError error={resource.error} retry={resource.retry} />}
    {data && <>
      <div className="admin-game-summary"><strong>{mode(record)}</strong><span>{date(record.startedAt)}</span><span>对局时长 {Math.floor(record.duration / 60)}分{record.duration % 60}秒</span></div>
      <p className="admin-hint">参与好友：{(data.members ?? []).map(m => m.nickname).join('、') || '未记录'}</p>
      <h3>海克斯结算</h3>
      {data.settlement?.players?.length ? <div className="admin-settlements">{data.settlement.players.map(p => <article key={p.participantId}>
        <div><strong>{p.nickname}</strong><span>原伤 {num(p.originalDamage)} → 最终 {num(p.adjustedDamage)}</span></div>
        <HexCardBadge card={p.card} automatic={p.automatic} />
        <PostGameOutcome outcome={p.postGame} />
        <p>{p.reason ?? '本局没有额外的计算说明。'}</p>
        {p.teamEffects?.map((note, index) => <p key={index}>{note}</p>)}
        {p.displayDamage != null && <p>倒序彩蛋：{p.displayDamage}，真实结算分数为 {num(p.adjustedDamage)}。</p>}
      </article>)}</div> : <AdminEmpty title="本局未进行海克斯结算">没有符合条件的赛前选牌记录，仍可查看下方原始对局数据。</AdminEmpty>}
      <h3>完整对局数据</h3><p className="admin-hint">点击玩家展开；数据按战斗、输出、承伤、经济等分类展示。</p><AdminStats players={data.players ?? []} assets={assets} />
    </>}
  </AdminModal>
}

export function AdminUserDetail({ user, close, viewGames, viewAnalytics, refresh, canGrant }) {
  const [actionError, setActionError] = useState('')
  const [busy, setBusy] = useState(false)
  const [historyPage, setHistoryPage] = useState(0)
  const resource = useAdminResource(`/admin/users/${user.id}?page=${historyPage}`)
  const data = resource.data
  const assets = useAssets()
  async function change(permission) {
    setBusy(true); setActionError('')
    try {
      await request(`/admin/users/${user.id}${permission ? '/permission' : ''}`, permission ? { isAdmin: !user.isAdmin } : { disabled: !user.disabled })
      refresh(); close()
    } catch (error) { setActionError(error.message); setBusy(false) }
  }
  async function toggleHealing() {
    setBusy(true); setActionError('')
    try {
      await request(`/admin/users/${user.id}/healing-card`, { enabled: !data.forceHealingCard })
      resource.retry()
    } catch (error) { setActionError(error.message) }
    finally { setBusy(false) }
  }
  return <AdminModal title={`账号 · ${user.nickname}`} close={close} busy={busy}>
    <dl className="admin-profile">{[['登录账号', user.username], ['当前游戏账号', user.riotId ?? '未选择'], ['待核对游戏账号', user.pendingRiotId ?? '无'], ['核对状态', user.bindingError === 'notFound' ? '账号未查到' : user.identityVerified ? '已核对游戏身份' : '尚未核对'], ['注册时间', date(user.createdAt)], ['最近登录', date(user.lastLoginAt)], ['当前房间', user.room ?? '未加入房间'], ['账号状态', user.disabled ? '已停用' : '正常']].map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>
    <div className="admin-tools"><button className="button primary" disabled={busy} onClick={() => viewGames(user)}>查看房间对局（{user.games ?? 0}）</button>
      <button className="button secondary" onClick={() => viewAnalytics(user)}>查看选牌分析</button>
      {!user.isAdmin && <button className="button secondary" disabled={busy} onClick={() => change(false)}>{user.disabled ? '恢复账号' : '停用账号'}</button>}
      {canGrant && !user.isSuperAdmin && !user.disabled && <button className="button secondary" disabled={busy} onClick={() => change(true)}>{user.isAdmin ? '撤销后台权限' : '授予后台权限'}</button>}</div>
    <p className="admin-hint">{user.isSuperAdmin ? '超级管理员：唯一可分配后台权限的账号。' : user.isAdmin ? '已授权管理员：可以使用后台，但不能分配权限。' : '普通账号：无后台权限。'}</p>
    <p className="admin-hint">停用会退出登录并解除采集器配对；对局与历史数据保留。</p>
    {actionError && <p className="error" role="alert">{actionError}</p>}
    {resource.loading && <p className="admin-feedback" role="status">正在读取该账号的选牌与战绩…</p>}
    {resource.error && <AdminError error={resource.error} retry={resource.retry} />}
    {data && <>
      {data.healingCardAvailable && <section className="admin-record">
        <div className="admin-tools"><strong>启动奶王</strong><button type="button" className="healing-card-switch" role="switch"
          aria-label="启动奶王" aria-checked={!!data.forceHealingCard} disabled={busy || resource.loading} onClick={toggleHealing}>
          <span aria-hidden="true" /></button><span>{data.forceHealingCard ? '已开启' : '已关闭'}</span></div>
        <p className="admin-hint">开启后，从下一轮发牌开始，kkk 的可选海克斯中必定出现奶王，仍需自行选择。仅软辅触发，原始伤害加上本局总治疗量。</p>
      </section>}
      <h3>最近 30 轮选牌</h3><p className="admin-hint">这里展示当前房间记录；已结束房间的选牌可在对应对局中查看。</p>
      {data.hands?.length ? data.hands.map(h => <details className="admin-record" key={h.roundId}><summary>房间 {h.roomCode} · 第 {h.roundId} 轮 · {h.selectedCard?.name ?? (h.selectedSlot == null ? '尚未选牌' : '已选牌')}</summary><p>选择方式：{h.selectedSlot == null ? '尚未选择' : h.automatic ? '超时自动选择' : '手动选择'}</p><p>锁定时间：{date(h.lockedAt)}</p>
        {h.selectedCard ? <><HexCardBadge card={h.selectedCard} automatic={h.automatic} /><p>{h.selectedCard.effect}</p><p>{h.selectedCard.detail}</p></> : h.selectedSlot != null && <p>该轮牌面暂不可用，可在对应对局结算中查看。</p>}
        {!!h.options?.length && <p>本轮可选：{h.options.map(c => c.name).join('、')}</p>}
      </details>) : <AdminEmpty title="当前房间暂无选牌记录" />}
      <h3>个人战绩 · 共 {num(user.history ?? 0)} 条</h3>
      {data.history?.length ? data.history.map(h => <details className="admin-record" key={`${h.platformId}/${h.gameId}`}><summary>{date(h.startedAt)} · {mode(h.details ?? {})}</summary><AdminStats players={h.details?.players ?? []} assets={assets} /></details>) : <AdminEmpty title={historyPage ? '这一页暂无个人战绩' : '这个账号还没有个人战绩'} />}
      {user.history > 0 && <div className="admin-pagination"><span>第 {historyPage + 1} / {Math.max(1, Math.ceil(user.history / 30))} 页 · 每页 30 条</span><button className="button secondary" disabled={!historyPage} onClick={() => setHistoryPage(n => n - 1)}>上一页</button><button className="button secondary" disabled={(historyPage + 1) * 30 >= user.history} onClick={() => setHistoryPage(n => n + 1)}>下一页</button></div>}
    </>}
  </AdminModal>
}

export function AdminAudit({ entries = [] }) {
  if (!entries.length) return <AdminEmpty title="还没有管理操作记录">发布海克斯、调整账号或分配权限后，会在这里留下记录。</AdminEmpty>
  return <div className="admin-audit"><div className="admin-audit-columns" aria-hidden="true"><span>时间</span><span>操作人</span><span>操作内容</span></div>{entries.map(a => <details key={a.id}><summary><time>{date(a.createdAt)}</time><span className="admin-audit-actor">{a.actor}</span><span>{auditLabel(a.action)}</span></summary>
    <p>操作对象：{a.action === 'card.publish' ? a.details?.after?.name ?? a.details?.before?.name ?? '海克斯' : `账号 #${a.subject}`}</p>
    <div className="admin-table-wrap"><table className="admin-table"><thead><tr><th>修改内容</th><th>修改前</th><th>修改后</th></tr></thead><tbody>{auditFacts(a).map(([label, before, after]) => <tr key={label}><th scope="row">{label}</th><td>{before}</td><td>{after}</td></tr>)}</tbody></table></div>
  </details>)}</div>
}
