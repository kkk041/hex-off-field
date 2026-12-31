import { Fragment, useState } from 'react'
import { ArrowLeftRight, ChevronDown, X } from 'lucide-react'
import guide from './archmage-guide.json'
import './archmage-guide.css'

function GuideIcon({ index }) {
  const position = `${(index % 10) * 100 / 9}% ${Math.floor(index / 10) * 100 / 9}%`
  return <span aria-hidden="true" className="archmage-icon" style={{ backgroundPosition: position }} />
}

function Build({ build, mage }) {
  return <div className="archmage-build" data-mage={mage}>
    <div className="archmage-condition">
      <strong>{mage ? '大法师 + 术师' : '仅大法师'}</strong>
      {mage && <small>纯粹主义者 - 术师</small>}
    </div>
    <div className="archmage-haste"><b>{build.haste}</b> 技能急速</div>
    <ol aria-label="推荐装备">
      {build.items.map((id, slot) => <li key={slot}>
        <GuideIcon index={id} />{guide.items[id]}
      </li>)}
    </ol>
  </div>
}

// Keep the same choice when moving between the room and the native draft dialog.
export function useArchmageGuide(room, userId, syncError) {
  const [choice, setChoice] = useState(null)
  const [previewId, setPreviewId] = useState(() => import.meta.env.DEV
    ? new URLSearchParams(window.location.search).get('archmagePreview') : null)
  const selecting = ['ChampSelect', 'GameStart', 'InProgress', 'InGame', 'Reconnect']
    .includes(room.gameflow?.phase)
  const preview = import.meta.env.DEV && !selecting && Object.hasOwn(guide.heroes, previewId)
  const pick = preview ? { championId: previewId, attemptId: 'preview' }
    : !syncError && !room.spectating && selecting && room.championSelection
  const hero = pick && guide.heroes[pick.championId]
  const key = hero ? `${room.code}/${userId}/${pick.attemptId ?? room.draft?.id}/${pick.championId}` : null
  if (choice && choice.key !== key) setChoice(null)
  if (!hero) return null

  const { collapsed = false, index = 0 } = choice?.key === key ? choice : {}
  const combo = hero.combos[index]
  return <section className="archmage" aria-label="大法师互刷">
    <div className="archmage-head">
      <GuideIcon index={hero.icon} />
      <strong aria-live="polite">{hero.name}<span>大法师互刷</span></strong>
      {hero.combos.length > 1 && <div className="archmage-switch" role="group" aria-label="技能组合">
        {hero.combos.map((option, i) => <button type="button" key={option.skills} aria-pressed={index === i}
          onClick={() => setChoice({ key, index: i, collapsed: false })}>{option.skills}</button>)}
      </div>}
      <div className="archmage-skills">
        {Array.from(combo.skills, (skill, i) => <Fragment key={skill}>
          {i > 0 && <ArrowLeftRight size={15} aria-label="交替施放" />}
          <b>{skill}</b>{combo.levels[i] === 'M' ? '点满' : `${combo.levels[i]} 级`}
        </Fragment>)}
      </div>
      {!combo.base && <span className="archmage-required">需额外拿到术师</span>}
      {import.meta.env.DEV && preview && <div className="archmage-preview">
        <label>选人预览<select aria-label="预览英雄" value={previewId} onChange={event => setPreviewId(event.target.value)}>
          {Object.entries(guide.heroes).map(([id, entry]) => <option key={id} value={id}>{entry.name}</option>)}
        </select></label>
        <button type="button" title="退出预览" aria-label="退出预览" onClick={() => {
          const url = new URL(window.location.href)
          url.searchParams.delete('archmagePreview')
          window.history.replaceState(window.history.state, '', url)
          setPreviewId(null)
        }}><X size={16} /></button>
      </div>}
      <button className="archmage-toggle" type="button" aria-expanded={!collapsed}
        title={collapsed ? '展开互刷出装' : '收起互刷出装'}
        aria-label={collapsed ? '展开互刷出装' : '收起互刷出装'}
        onClick={() => setChoice({ key, index, collapsed: !collapsed })}><ChevronDown size={18} /></button>
    </div>
    {!collapsed && <div className="archmage-builds">
      {combo.base && <Build build={combo.base} mage={false} />}
      <Build build={combo.mage} mage />
    </div>}
  </section>
}
