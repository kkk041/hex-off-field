import { useEffect, useRef } from 'react'
import { Anchor, ArrowLeftRight, BookOpen, Castle, ChevronRight, Coins, Crown, Flag, Gem, Shuffle, Trophy, Wine, X } from 'lucide-react'
import { AdventurePanel, DeathBookTasks } from './Adventure.jsx'
import { cityEvents, cityRuleDetail, isolatedCityComparison } from './city-events.js'

const symbols = { totalMadness: ArrowLeftRight, onePiece: Anchor, banquet: Wine, deathBook: BookOpen,
  treasury: Coins, tournament: Trophy, emperor: Crown, shuffle: Shuffle, rebellion: Flag, littleK: Gem }
const withAction = new Set(['onePiece', 'banquet', 'deathBook', 'rebellion', 'emperor', 'tournament'])

export function DraftDetails({ title, close, children }) {
  const ref = useRef(null)
  useEffect(() => {
    const dialog = ref.current
    dialog.showModal()
    return () => dialog.close()
  }, [])
  return <dialog ref={ref} className="draft-details" aria-label={title}
    onCancel={event => { event.preventDefault(); event.stopPropagation(); close() }}
    onClick={event => { if (event.target === ref.current) close() }}>
    <div>
      <header><h3>{title}</h3><button type="button" onClick={close} title="关闭详情" aria-label="关闭详情"><X size={18}/></button></header>
      {children}
    </div>
  </dialog>
}

export default function DraftCity({ room, userId, expanded, toggle, ...props }) {
  const draft = room.draft
  const city = cityEvents[draft?.city]
  if (!city || draft.settled) return null
  const Icon = symbols[draft.city] ?? Castle
  const solo = room.members.find(member => member.id === draft.citySoloUserId)
  const team = solo && room.members.filter(m => m.id !== solo.id && draft.dealtUserIds?.includes(m.id))
  const legacyTreasure = draft.city === 'onePiece' && draft.adventure && !draft.adventure.shareContestedTreasure
  const detail = legacyTreasure
    ? '无人独吞就平分，一人全拿，两人各拿一万。三人以上宝藏沉海，独吞者各扣5%。超时默认一起分。'
    : cityRuleDetail(city, draft.cityDamageCapPercent)
  const interactive = draft.adventure && withAction.has(draft.city)
  const soloName = solo?.id === userId ? '你' : solo?.nickname
  return <>
    <aside className="draft-city" aria-label={'本局城邦 ' + city.name} data-city={draft.city}>
      <div className="draft-city-name"><Icon aria-hidden="true"/><h3>{city.name}</h3></div>
      {solo ? <div className="draft-city-action"><span>团队均伤对决</span><strong title={solo.nickname}>{soloName}</strong>
        {draft.citySoloBonusPercent != null && <b>+{draft.citySoloBonusPercent}%</b>}</div> :
        interactive ? <AdventurePanel compact room={room} userId={userId} {...props}/> :
        <p>{city.effect}{draft.city === 'totalMadness' && <b className="draft-city-example">123,450 → 54,321</b>}</p>}
      <button type="button" className="draft-rules" onClick={toggle} aria-haspopup="dialog" title="查看城邦规则">
        {draft.city === 'deathBook' ? '全员任务' : '规则'}<ChevronRight size={15}/>
      </button>
    </aside>
    {expanded && <DraftDetails title={city.name} close={toggle}>
      <p>{city.effect}</p>
      <p>{detail}</p>
      {solo && <><p>团队　{team.map(m => m.nickname).join('、')}</p><p>孤立者　{solo.nickname} +{draft.citySoloBonusPercent}%</p>
        <p>{isolatedCityComparison}</p></>}
      {draft.city === 'deathBook' && <DeathBookTasks tasks={draft.adventure?.tasks} room={room} userId={userId}/>}
    </DraftDetails>}
  </>
}
