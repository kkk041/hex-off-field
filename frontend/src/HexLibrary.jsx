import { hexCategories } from './hex-categories.js'
import { useEffect, useState } from 'react'
import { request } from './api.js'
import HexEmblem from './HexEmblem.jsx'
import HexCardAuthor from './HexCardAuthor.jsx'
import { isRebelHunt, isUniqueCard } from './card-constraints.js'
import './hex-library.css'

const categories = ['全部', ...hexCategories]

export default function HexLibrary() {
  const [cards, setCards] = useState(null)
  const [status, setStatus] = useState('enabled')
  const [category, setCategory] = useState('全部')
  const [search, setSearch] = useState('')
  const [failure, setFailure] = useState('')
  const [retry, setRetry] = useState(0)
  useEffect(() => { const c = new AbortController(); setFailure(''); request('/cards?includeDisabled=true', undefined, c.signal).then(setCards).catch(e => { if (e.name !== 'AbortError') setFailure(e.message) }); return () => c.abort() }, [retry])
  const enabled = cards?.filter(card => card.enabled) ?? []
  const disabled = cards?.filter(card => card.status === 'disabled') ?? []
  const retired = cards?.filter(card => card.status === 'retired') ?? []
  const pool = status === 'all' ? [...enabled, ...disabled, ...retired] : { enabled, disabled, retired }[status]
  const visible = pool.filter(card => (category === '全部' || category === card.category) && `${card.name}${card.effect}`.includes(search))
  return <main id="main" className="frame workspace hex-library">
    <h1 className="visually-hidden">海克斯牌库</h1>
    <div className="library-status" role="group" aria-label="牌库状态">
      {[['enabled', '启用中', enabled.length], ['disabled', '已停用', disabled.length], ['retired', '已弃用', retired.length], ['all', '全部状态', cards?.length]].map(([value, label, count]) =>
        <button type="button" className="button quiet" key={value} aria-pressed={status === value} onClick={() => { setStatus(value); setCategory('全部') }}>
          {label}{cards && <small>{count}</small>}
        </button>)}
    </div>
    <div className="library-tools"><nav aria-label="海克斯分类">{categories.map(c => <button type="button" className="button quiet" key={c} aria-pressed={c === category} onClick={() => setCategory(c)}>{c}{cards && <small>{c === '全部' ? pool.length : pool.filter(v => v.category === c).length}</small>}</button>)}</nav>
      <label><span className="visually-hidden">搜索海克斯</span><input placeholder="搜索名称或效果" value={search} onChange={e => setSearch(e.target.value)} /></label></div>
    {failure && <div><p className="error" role="alert">{failure}</p><button className="button secondary" onClick={() => setRetry(n => n + 1)}>重试</button></div>}
    {!cards && !failure && <p className="history-empty" role="status">正在打开牌库…</p>}
    {cards && <><p className="library-count" role="status">共 {visible.length} 张{status === 'disabled' && ' · 暂停抽取'}{status === 'retired' && ' · 仅保留历史记录'}</p><div className="library-grid">{visible.map(c => <article className="library-card" key={c.id} data-category={c.category} data-disabled={!c.enabled || undefined}>
      {!c.enabled && <span className="library-card-status">{c.status === 'retired' ? '已弃用' : '已停用'}</span>}
      <HexEmblem card={c} /><span className="library-category">{c.category}{isRebelHunt(c) ? ' · 联动牌' : isUniqueCard(c) && ' · 全房唯一'}</span><h2>{c.name}</h2><p>{c.effect}</p><small>{c.detail}</small>
      <HexCardAuthor card={c} />
    </article>)}</div>{!visible.length && <p className="history-empty">没有找到匹配的海克斯。</p>}</>}
    <details className="library-footnote"><summary>怎么算分？</summary><p>常规个人牌效在单局满5分钟且原始伤害大于0时生效；「我是弱者」按卡面固定加8000，不受这两个条件限制。新版转化按来源数据×卡面系数全额加分，不设原伤比例或固定点数封顶，缺少所需数据时不生效；加分向下取整。实际抽签结果与计算说明会保存在赛果里。牌库调整只影响后续发牌。</p><p>“参团率”指（击杀＋助攻）÷本方总击杀。本方没有击杀时记为0。普通排名条件并列均可触发；互动牌按各自卡面处理并列。这里的效果不会修改 LOL 游戏内伤害。</p></details>
  </main>
}
