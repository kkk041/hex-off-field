import { useEffect, useId, useRef, useState } from 'react'
import { Crown, Maximize2, RotateCcw, X } from 'lucide-react'
import { adjustedGroup, chartAxis, chartPlayers, metricGroups, metricValue } from './chart-metrics.js'
import './client-chart.css'
import HexCardBadge from './HexCardBadge.jsx'
import { ReactionField, ReactionMarks } from './MatchReactions.jsx'

const numbers = new Intl.NumberFormat('zh-CN', { maximumFractionDigits: 2 })

function GroupCheckbox({ checked, mixed, disabled, onChange, children }) {
  return <label className="client-metric-group-label">
    <input type="checkbox" checked={checked} disabled={disabled} onChange={onChange}
      ref={node => { if (node) node.indeterminate = mixed }} />{children}
  </label>
}

export default function ClientMatchChart({ players, renderIcon, assets, ourTeam, adjusted = false, lowest = new Set(), pendingReview = false }) {
  const groups = adjusted ? [adjustedGroup, ...metricGroups] : metricGroups
  const metrics = groups.flatMap(group => group.metrics)
  const available = new Set(metrics.filter(([key]) => players.some(player => metricValue(player, key) != null)).map(([key]) => key))
  const defaults = adjusted ? ['adjustedDamage', 'originalDamage'] : ['totalDamageDealtToChampions']
  const initial = defaults.filter(key => available.has(key))
  const [selected, setSelected] = useState(() => initial.length ? initial : [...available].slice(0, 1))
  const [focus, setFocus] = useState(() => selected[0])
  const [expanded, setExpanded] = useState(false)
  const dialog = useRef(null)
  const expandButton = useRef(null)
  const titleId = useId()
  const chosen = metrics.filter(([key]) => selected.includes(key))
  const focused = chosen.find(([key]) => key === focus) ?? chosen[0]
  const values = players.flatMap(player => chosen.map(([key]) => metricValue(player, key)).filter(value => value != null))
  const axis = chartAxis(Math.max(0, ...values))
  const ownTeam = String(ourTeam ?? players.find(player => player.own)?.teamId ?? players[0]?.teamId)
  const orderedPlayers = chartPlayers(players, ownTeam)

  useEffect(() => {
    if (expanded && !dialog.current.open) dialog.current.showModal()
  }, [expanded])
  useEffect(() => {
    function closeForSelection() { if (dialog.current?.open) dialog.current.close() }
    window.addEventListener('room-select-hex', closeForSelection)
    return () => window.removeEventListener('room-select-hex', closeForSelection)
  }, [])

  function toggle(key) {
    setSelected(current => current.includes(key) ? current.filter(value => value !== key) : [...current, key])
    setFocus(key)
  }

  function close() {
    dialog.current.close()
  }

  function content(fullscreen) {
    return <>
      <header className="client-chart-heading">
        <div><h2 id={`${titleId}-${fullscreen ? 'large' : 'inline'}`}>对局图表</h2>
          <p><span className="chart-team-key ours" />我方 <span className="chart-team-key enemies" />敌方 <span className="client-chart-help">勾选多项对比 · 悬停查看数值</span></p></div>
        <div className="client-chart-tools">
          <button className="button quiet" onClick={() => { setSelected(initial); setFocus(initial[0]) }}><RotateCcw aria-hidden="true" />重置</button>
          <button className="button quiet" ref={fullscreen ? undefined : expandButton} onClick={fullscreen ? close : () => setExpanded(true)}>
            {fullscreen ? <X aria-hidden="true" /> : <Maximize2 aria-hidden="true" />}{fullscreen ? '关闭' : '放大'}
          </button>
        </div>
      </header>
      <div className="client-chart-layout">
        <aside className="client-chart-sidebar" aria-label="图表指标">
          {groups.map(group => {
            const keys = group.metrics.map(([key]) => key).filter(key => available.has(key))
            const checked = keys.length > 0 && keys.every(key => selected.includes(key))
            return <section className="client-metric-group" key={group.name}>
              <GroupCheckbox checked={checked} mixed={!checked && keys.some(key => selected.includes(key))} disabled={!keys.length}
                onChange={() => {
                  setSelected(current => checked ? current.filter(key => !keys.includes(key)) : [...new Set([...current, ...keys])])
                  if (keys.length) setFocus(keys[0])
                }}>{group.name}</GroupCheckbox>
              {group.metrics.map(([key, label]) => <label className={`client-metric${!available.has(key) ? ' unavailable' : ''}`} key={key}
                title={!available.has(key) ? '客户端未提供该项数据' : label}>
                <input type="checkbox" checked={selected.includes(key)} disabled={!available.has(key)} onChange={() => toggle(key)} />
                <span>{label}</span>{!available.has(key) && <small>未提供</small>}
              </label>)}
            </section>
          })}
        </aside>
        <div className="client-chart-main">
          {!chosen.length ? <div className="client-chart-empty">在左侧勾选指标，即可对比双方数据。</div> : <>
            <p className="client-chart-focus" aria-live="polite">{focused?.[1]}</p>
            <div className="client-chart-scroll">
              <div className="client-chart-plot">
                <div className="client-chart-grid" aria-hidden="true">{axis.ticks.map(tick => <i key={tick} style={{ left: `${tick / axis.maximum * 100}%` }} />)}</div>
                <ol className="client-chart-rows" aria-label={chosen.map(([, label]) => label).join('、')}>
                  {orderedPlayers.map((player, index) => {
                    const ours = String(player.teamId) === ownTeam
                    const teamBreak = index > 0 && player.teamId !== orderedPlayers[index - 1].teamId
                    const highlight = lowest.has(player.participantId) && (adjusted ? focused?.[0] === 'adjustedDamage' : focused?.[0] === 'totalDamageDealtToChampions')
                    const cityWinner = adjusted && !pendingReview && !!player.result?.cityAward
                    const name = player.result?.nickname || player.riotId || assets.champion[player.championId]?.name || `玩家 ${player.participantId}`
                    return <li key={player.participantId} className={`client-chart-row${ours ? ' ours' : ' enemies'}${teamBreak ? ' team-break' : ''}${highlight ? ' lowest' : ''}${cityWinner ? ' city-winner' : ''}`}
                      style={{ minHeight: `${Math.max(adjusted ? 90 : 72, chosen.length * 14 + 26)}px` }}>
                      <div className={`client-chart-champion${player.own ? ' self' : ''}`} title={`${name}${highlight ? adjusted ? ' · 结算最低' : ' · 我方最低伤害' : ''}${cityWinner ? ' · 小K子城邦第1名，免伤害排名' : ''}`}>
                        {renderIcon(player)}{cityWinner && <span className="client-chart-city-winner" aria-label="小K子 · 免伤害排名" title="小K子 · 免伤害排名"><Crown aria-hidden="true" />免排名</span>}{player.own && <span className="match-self-tag">我</span>}{highlight && <span className="client-chart-lowest-mark" aria-label={adjusted ? '结算最低' : '我方最低伤害'}>最低</span>}
                      </div>
                      {adjusted && player.result?.card && <div className="client-chart-hex"><HexCardBadge card={player.result.card} iconOnly /></div>}
                      <div className="client-chart-bars">
                        <ReactionField participantId={player.participantId} />
                        <ReactionMarks participantId={player.participantId} compact />
                        {chosen.map(([key, label], metricIndex) => {
                          const value = metricValue(player, key)
                          const width = value == null ? 0 : value / axis.maximum * 100
                          const active = key === focused?.[0]
                          return <button type="button" key={key} className={`client-chart-bar${active ? ' active' : ''}`}
                            title={`${name} · ${label}：${value == null ? '未提供' : numbers.format(value)}`}
                            aria-label={`${name}，${label}，${value == null ? '未提供' : numbers.format(value)}`}
                            onMouseEnter={() => setFocus(key)} onFocus={() => setFocus(key)}>
                            <span className="client-chart-bar-fill" style={{ width: `${width}%`, opacity: active ? 1 : Math.max(.3, .8 - metricIndex * .08) }} />
                            {active && <span className="client-chart-number" style={{ left: `${width}%` }}>{value == null ? '未提供' : numbers.format(value)}</span>}
                          </button>
                        })}
                      </div>
                    </li>
                  })}
                </ol>
                <div className="client-chart-axis" aria-label="数值刻度">{axis.ticks.map(tick => <span key={tick} style={{ left: `${tick / axis.maximum * 100}%` }}>{numbers.format(tick)}</span>)}</div>
              </div>
            </div>
            {adjusted && <p className="client-chart-note">海克斯结算只统计本局参与结算的房间成员。</p>}
          </>}
        </div>
      </div>
    </>
  }

  return <>
    <section className="client-match-chart" hidden={expanded} aria-labelledby={`${titleId}-inline`}>{content(false)}</section>
    <dialog className="client-chart-dialog client-match-chart" ref={dialog} aria-labelledby={`${titleId}-large`}
      onClose={() => { setExpanded(false); requestAnimationFrame(() => expandButton.current?.focus()) }}>
      {expanded && content(true)}
    </dialog>
  </>
}
