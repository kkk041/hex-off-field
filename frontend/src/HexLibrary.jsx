import Select from './Select.jsx'
import { hexCategories } from './hex-categories.js'
import { useEffect, useRef, useState } from 'react'
import { Boxes, Search, Sparkles, Swords } from 'lucide-react'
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
  const [selectedId, setSelectedId] = useState(null)
  const [failure, setFailure] = useState('')
  const [retry, setRetry] = useState(0)
  const inspector = useRef(null)
  const selectedButton = useRef(null)
  useEffect(() => { const c = new AbortController(); setFailure(''); request('/cards?includeDisabled=true', undefined, c.signal).then(setCards).catch(e => { if (e.name !== 'AbortError') setFailure(e.message) }); return () => c.abort() }, [retry])
  const enabled = cards?.filter(card => card.enabled) ?? []
  const disabled = cards?.filter(card => card.status === 'disabled') ?? []
  const retired = cards?.filter(card => card.status === 'retired') ?? []
  const pool = status === 'all' ? [...enabled, ...disabled, ...retired] : { enabled, disabled, retired }[status]
  const visible = pool.filter(card => (category === '全部' || category === card.category) && `${card.name}${card.effect}`.includes(search))
  const selected = visible.find(card => card.id === selectedId) ?? visible[0]
  function selectCard(card, button) {
    setSelectedId(card.id)
    selectedButton.current = button
    if (window.matchMedia('(max-width: 960px)').matches) {
      requestAnimationFrame(() => {
        inspector.current?.focus({ preventScroll: true })
        inspector.current?.scrollIntoView({ block: 'start' })
      })
    }
  }
  return <main id="main" className="frame workspace hex-library">
    <header className="library-heading">
      <div><h1>海克斯牌库</h1><p>收集、查询与了解每张局外海克斯。</p></div>
      {cards && <strong>{cards.length}<small>张卡牌</small></strong>}
    </header>
    {failure && <div><p className="error" role="alert">{failure}</p><button className="button secondary" onClick={() => setRetry(n => n + 1)}>重试</button></div>}
    {!cards && !failure && <p className="history-empty" role="status">正在打开牌库…</p>}
    {cards && <div className="library-workbench">
      <aside className="library-sidebar" aria-label="牌库筛选">
        <nav className="library-categories" aria-label="海克斯分类">{categories.map(c => <button type="button" key={c} aria-pressed={c === category}
          onClick={() => { setCategory(c); setSelectedId(null) }}>
          {c === '全部' ? <Boxes aria-hidden="true" /> : c === '增伤' ? <Swords aria-hidden="true" /> : <Sparkles aria-hidden="true" />}
          <span>{c === '全部' ? '全部牌库' : c}</span><small>{c === '全部' ? pool.length : pool.filter(v => v.category === c).length}</small></button>)}</nav>
      </aside>
      <section className="library-catalog" aria-label="海克斯列表">
        <div className="library-tools"><label><Search aria-hidden="true" /><span className="visually-hidden">搜索海克斯</span><input placeholder="搜索海克斯名称或效果" value={search} onChange={e => { setSearch(e.target.value); setSelectedId(null) }} /></label>
          <Select aria-label="牌库状态" value={status} onChange={event => { setStatus(event.target.value); setSelectedId(null) }}>
            <option value="enabled">启用中 · {enabled.length}</option><option value="disabled">已停用 · {disabled.length}</option><option value="retired">已弃用 · {retired.length}</option><option value="all">全部状态 · {cards.length}</option>
          </Select><p className="library-count" role="status">{visible.length} 张</p></div>
        {visible.length ? <div className="library-grid">{visible.map(c => <article key={c.id}>
          <button type="button" className="library-card" data-category={c.category} data-disabled={!c.enabled || undefined}
            aria-pressed={selected?.id === c.id} onClick={event => selectCard(c, event.currentTarget)}>
            {!c.enabled && <span className="library-card-status">{c.status === 'retired' ? '已弃用' : '已停用'}</span>}
            <HexEmblem card={c} /><span className="library-category">{c.category === '增伤' ? <Swords aria-hidden="true" /> : <Sparkles aria-hidden="true" />}{c.category}{isRebelHunt(c) ? ' · 联动' : isUniqueCard(c) ? ' · 唯一' : ''}</span>
            <strong className="library-card-name">{c.name}</strong><span className="library-card-effect">{c.effect}</span>
          </button>
        </article>)}</div> : <p className="history-empty">没有找到匹配的海克斯。</p>}
      </section>
      <aside ref={inspector} tabIndex={-1} className="library-inspector" aria-label="海克斯详情">
        <button type="button" className="button quiet library-return" onClick={() => selectedButton.current?.focus()}>返回所选卡牌</button>
        {selected ? <>
          <h2>{selected.name}</h2>
          <span className="library-inspector-category">{selected.category}{isRebelHunt(selected) ? ' · 联动牌' : isUniqueCard(selected) ? ' · 全房唯一' : ''}</span><HexCardAuthor card={selected} />
          <div className="library-inspector-rule"><h3>效果详情</h3><p>{selected.effect}</p></div>
          <div className="library-inspector-note"><h3>适用说明</h3><p>{selected.detail}</p></div>
          <p className="library-inspector-state" data-enabled={selected.enabled}>{selected.enabled ? '已启用 · 会进入后续牌池' : selected.status === 'retired' ? '已弃用 · 仅保留历史记录' : '已停用 · 暂不进入牌池'}</p>
        </> : <p className="history-empty">选择一张海克斯查看详情。</p>}
      </aside>
    </div>}
    <details className="library-footnote"><summary>怎么算分？</summary><p>常规个人牌效在单局满5分钟且原始伤害大于0时生效；「我是弱者」按卡面固定加8000，不受这两个条件限制。新版转化按来源数据×卡面系数全额加分，不设原伤比例或固定点数封顶，缺少所需数据时不生效；加分向下取整。实际抽签结果与计算说明会保存在赛果里。牌库调整只影响后续发牌。</p><p>“参团率”指（击杀＋助攻）÷本方总击杀。本方没有击杀时记为0。普通排名条件并列均可触发；互动牌按各自卡面处理并列。这里的效果不会修改 LOL 游戏内伤害。</p></details>
  </main>
}
