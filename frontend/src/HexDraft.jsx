import Select from './Select.jsx'
import matchCatalog from './match-art/catalog.json'
import { AdventurePanel } from './Adventure.jsx'
import { useState } from 'react'
import useSecondsRemaining from './useSecondsRemaining.js'
import { Castle, Check, Clock3, RefreshCw, X } from 'lucide-react'
import ThemeIcon from './ThemeIcons.jsx'
import './hex-draft.css'
import HexEmblem from './HexEmblem.jsx'
import HexCardAuthor from './HexCardAuthor.jsx'
import Avatar from './Avatar.jsx'
import { cityEvents, cityRuleDetail, isolatedCityComparison } from './city-events.js'
import { isUniqueCard, isRebelHunt, requiresConsent, requiresDamagePrediction, requiresTarget, targetLabel, targetSelectionClosed } from './card-constraints.js'

const damageNumber = new Intl.NumberFormat('zh-CN')

function CardFace({ card, previousHalfDamage, outgoing = false }) {
  return <div className={`hex-face${outgoing ? ' hex-face-outgoing' : ''}`}
    aria-hidden={outgoing || undefined} data-category={card.category}>
    <HexEmblem card={card} />
    <span className="hex-category">{card.category}{isUniqueCard(card) && ' · 全房唯一'}</span>
    <h3>{card.name}</h3>
    <p>{card.effect}</p>
    {!outgoing && card.rule?.variant === 'previousHalf' && <p className="hex-damage-preview">
      {previousHalfDamage == null ? '暂未同步到上一局伤害' : <><span>按上局原伤预估</span><strong>{damageNumber.format(previousHalfDamage)}</strong></>}
    </p>}
    {card.detail && <p className="hex-detail">{card.detail}</p>}
    <HexCardAuthor card={card} />
  </div>
}

function DraftCard({ option, slot, refreshing, picking, disabled, teammates, targetLocked, bindingPending, rebel, rebelIssuerUserId, userId, onPick, onRefresh }) {
  const { card, refreshed, refreshable = true } = option
  const hunt = isRebelHunt(card)
  const cannotHunt = hunt && (!rebel || rebel.id === userId || rebelIssuerUserId === userId)
  const [reveal, setReveal] = useState({ current: card, previous: null })
  const [target, setTarget] = useState('')
  const [forecast, setForecast] = useState('')
  const [choice, setChoice] = useState('')
  const consorts = card.rule?.variant === 'consorts'
  const softTarget = card.rule?.variant === 'softTarget'
  const needsPrediction = requiresDamagePrediction(card)
  const predictedDamage = /^[0-9]+$/.test(forecast) ? Number(forecast) : undefined
  const validPrediction = Number.isSafeInteger(predictedDamage) && Number.isSafeInteger(predictedDamage + 5000)
  const pregameOnly = needsPrediction || requiresTarget(card) || softTarget
  const strictTarget = requiresTarget(card)
  const consent = requiresConsent(card)
  const needsTarget = strictTarget || ['fun_002', 'fun_003'].includes(card.id)
  const targetUserId = teammates.find(member => String(member.id) === target)?.id
  if (reveal.current.id !== card.id) {
    setReveal({ current: card, previous: reveal.current })
    setTarget('')
    setForecast('')
    setChoice('')
  }

  return (
    <li className={needsTarget || needsPrediction ? 'hex-slot hex-slot-target' : 'hex-slot'} style={{ '--deal-delay': `${slot * 85}ms` }}>
      <div className="hex-reveal">
        <div key={card.id} className={`hex-rotor${reveal.previous ? ' hex-reroll' : ''}`}>
          <div className="hex-card-back" aria-hidden="true"><ThemeIcon name="room" /></div>
          {reveal.previous && <CardFace card={reveal.previous} outgoing />}
          <CardFace card={card} previousHalfDamage={option.previousHalfDamage} />
        </div>
      </div>
      {needsTarget && !!teammates.length && <Select className="hex-target" aria-label={`${card.name}的${targetLabel(card)}`}
        value={targetUserId ? target : ''} disabled={disabled || strictTarget && targetLocked} onChange={event => setTarget(event.target.value)}>
        <option value="">选择{targetLabel(card)}</option>
        {teammates.map(member => <option value={member.id} key={member.id}>{member.nickname}</option>)}
      </Select>}
      {consorts && <Select className="hex-target" aria-label="第二位妃子" value={choice}
        disabled={disabled || targetLocked} onChange={event => setChoice(event.target.value)}>
        <option value="">选择第二位妃子</option>
        {teammates.filter(member => member.id !== targetUserId).map(member => <option value={member.id} key={member.id}>{member.nickname}</option>)}
      </Select>}
      {softTarget && <Select className="hex-target" aria-label="预判伤害最低的敌方英雄" value={choice}
        disabled={disabled || targetLocked} onChange={event => setChoice(event.target.value)}>
        <option value="">选择你预判的敌方英雄</option>
        {Object.entries(matchCatalog.champion).sort((a,b) => a[1].name.localeCompare(b[1].name, 'zh-CN')).map(([id, champion]) => <option key={id} value={id}>{champion.name}</option>)}
      </Select>}
      {strictTarget && <p className="hex-target-note">{targetLocked ? '对局已开始，请选择其他牌。'
        : !teammates.length ? '本轮没有可选的队友。'
        : consent ? '队友同意后才会锁定这张牌。' : '锁定后无法更换指定的人。'}</p>}
      {needsPrediction && <label className="hex-prediction">
        <span>预估对英雄伤害</span>
        <input type="text" inputMode="numeric" pattern="[0-9]+" maxLength={16}
          value={forecast} placeholder="例如 50000" disabled={disabled || targetLocked}
          onChange={event => setForecast(event.currentTarget.value)} />
        <span>{targetLocked ? '对局已开始，预估已截止。' : validPrediction
          ? '达标区间 ' + damageNumber.format(Math.max(0, predictedDamage - 5000)) + ' – ' + damageNumber.format(predictedDamage + 5000)
          : '误差不超过 5,000，锁定后不可修改。'}</span>
      </label>}
      {hunt && <p className="hex-target-note">{!rebel ? '反贼已离开房间。'
        : rebel.id === userId || rebelIssuerUserId === userId ? '你本局不能发起讨伐。' : `讨伐目标 · ${rebel.nickname}`}</p>}
      <div className="hex-actions">
        {refreshable ? <button type="button" className="button quiet hex-refresh" onClick={onRefresh} disabled={disabled || refreshed}
          aria-label={`${refreshed ? '已刷新' : '刷新'} ${card.name}`}>
          <RefreshCw aria-hidden="true" className={refreshing ? 'hex-spinning' : undefined} />
          {refreshing ? '刷新中…' : refreshed ? '已刷新' : '刷新'}
        </button> : <span className="hex-fixed">不可刷新</span>}
        <button type="button" className="button secondary hex-pick"
          onClick={() => onPick(needsTarget ? targetUserId : undefined, needsPrediction ? predictedDamage : undefined, choice ? Number(choice) : undefined)}
          disabled={disabled || (consorts || softTarget) && (!choice || consorts && Number(choice) === targetUserId) || cannotHunt || pregameOnly && targetLocked || needsPrediction && !validPrediction || consent && bindingPending || ((strictTarget || needsTarget && teammates.length > 0) && !targetUserId)}
          aria-label={consent ? '发送绑定邀请' : `选择 ${card.name}`}>
          {picking ? '确认中…' : pregameOnly && targetLocked ? '已截止' : consent ? bindingPending ? '等待回应' : '发送邀请' : '选择'}
        </button>
      </div>
    </li>
  )
}

export default function HexDraft({ room, userId, isOwner, pending, error, act, visible, onClose, onPacket }) {
  const draft = room.draft
  const city = cityEvents[draft?.city]
  const solo = room.members.find(member => member.id === draft?.citySoloUserId)
  const team = solo ? room.members.filter(member => member.id !== solo.id && draft.dealtUserIds?.includes(member.id)) : []
  const soloBonus = draft?.citySoloBonusPercent
  const cityLabel = draft?.settled ? '上一局城邦' : '本局城邦'
  const roundComplete = draft && draft.locked === draft.participants
  const seconds = useSecondsRemaining(roundComplete ? null : draft?.deadlineAt, draft?.serverNow, visible)
  const selection = draft?.selections?.find(s => s.userId === userId)
  const selected = selection?.card
  const selectedTarget = selection?.targetUserId
  const mayStart = isOwner && (!draft || roundComplete) && room.members.some(member => member.id === userId && member.inLolParty === true)
  const introSeconds = useSecondsRemaining(draft?.city === 'onePiece' ? draft?.adventure?.startedAt + 12_000 : null, draft?.serverNow, visible)
  const locked = selected || roundComplete || seconds === 0 || introSeconds > 0
  const teammates = room.members.filter(member => member.id !== userId && draft?.dealtUserIds?.includes(member.id))
  const targetLocked = targetSelectionClosed(room.gameflow?.phase) || error?.code === 'targetSelectionClosed'
  const hasPregameOptions = draft?.options.some(({ card }) => requiresTarget(card) || requiresDamagePrediction(card))
  const invite = draft?.bindingInvite
  const bindingPending = !!invite && !invite.declined && !invite.expired
  const sentInvite = invite?.senderId === userId
  const receivedInvite = invite?.targetId === userId

  function start() {
    void act('draft-start', '/rooms/draft/start', { roomCode: room.code, previousRoundId: draft?.id ?? null })
  }

  function update(action, slot, cardId, targetUserId, predictedDamage, choice) {
    void act(`draft-${action}-${slot}`, `/rooms/draft/${action}`, { roundId: draft.id, slot, cardId, targetUserId, predictedDamage, choice })
  }

  return (
    <section className="hex-draft" aria-labelledby="hex-title" data-state={selected ? 'locked' : draft ? 'dealt' : 'waiting'}>
      <AdventurePanel room={room} userId={userId} act={act} pending={pending} error={error} onPacket={onPacket} />
      <header className="hex-header">
        <div>
          <h2 id="hex-title">{draft && !selected && !roundComplete && draft.options.length ? '选一张局外海克斯' : '局外海克斯'}</h2>
          {draft && <p role="status">{roundComplete ? '本轮选牌已结束' : `已锁定 ${draft.locked} / ${draft.participants} 人`}</p>}
        </div>
        {mayStart && !!draft && <button type="button" className="button primary" onClick={start} disabled={!!pending}>
          {pending === 'draft-start' ? '发牌中…' : '开始下一轮'}
        </button>}
        {draft && !roundComplete && <span className="hex-time" data-urgent={seconds <= 10 || undefined}>
          <Clock3 aria-hidden="true" /><span role="timer" aria-label="选牌剩余时间">{`${String(Math.floor(Math.min(seconds,60) / 60)).padStart(2, '0')}:${String(Math.min(seconds,60) % 60).padStart(2, '0')}`}</span>
        </span>}
        <button type="button" className="button quiet icon-button" onClick={onClose} aria-label="暂时收起选牌" title="暂时收起选牌"><X aria-hidden="true" /></button>
      </header>
      {city && !['onePiece', 'deathBook', 'shuffle'].includes(draft.city) && (solo ? <aside className="hex-city-versus-banner" aria-label={`${cityLabel}：${city.name}`}>
        <h2>{city.name}</h2>
        <div className="hex-city-teams">
          <section className="hex-city-faction hex-city-faction-team" aria-label="团队阵营">
            <h3>团队</h3>
            <ul style={{ '--city-team-size': Math.max(team.length, 1) }}>
              {team.map(member => <li key={member.id}><Avatar person={member} /><span>{member.nickname}</span></li>)}
            </ul>
          </section>
          <span className="hex-city-versus" aria-hidden="true">VS</span>
          <section className="hex-city-faction hex-city-faction-solo" aria-label="孤立者阵营">
            <h3>孤立者</h3>
            <div className="hex-city-solo-player">
              <div className="hex-city-solo-identity"><Avatar person={solo} /><strong>{solo.nickname}</strong></div>
              {soloBonus != null && <div className="hex-city-solo-bonus"><strong>+{soloBonus}%</strong><span>{draft.settled ? '上一局伤害加成' : '结算伤害加成'}</span></div>}
            </div>
          </section>
        </div>
        <p className="hex-city-versus-rule">{draft.settled ? '上一局按当时的城邦规则结算。' : isolatedCityComparison}</p>
      </aside> : <aside className="hex-city-banner" aria-label={`${cityLabel}：${city.name}`}>
        <Castle aria-hidden="true" />
        <h2>{city.name}</h2>
        <p>{city.effect}</p>
        <small>{cityRuleDetail(city, draft.cityDamageCapPercent)}</small>
      </aside>)}
      {!draft && <div className="hex-waiting">
        {isOwner && <button type="button" className="button primary" onClick={start} disabled={!!pending}>
          {pending === 'draft-start' ? '发牌中…' : '开始选牌'}
        </button>}
        <p>{isOwner ? '三张增伤牌各可刷新一次，另有一张固定趣味牌。' : '等待房主发起选牌。'}</p>
      </div>}
      {selected && <div className="hex-result" role="status">
        <span className="hex-result-mark"><Check aria-hidden="true" /></span>
        <div>
          <p>{selection.automatic ? '超时随机锁定' : '已锁定'}</p>
          <h3>{selected.name}</h3>
          <p>{selected.effect}</p>
          {requiresTarget(selected) && <p>{requiresConsent(selected) ? '已绑定' : '已指定'} {room.members.find(m => m.id === selectedTarget)?.nickname ?? '队友已离开房间'}</p>}
          {selection.predictedDamage != null && <p>已锁定预估伤害 {damageNumber.format(selection.predictedDamage)}</p>}
          {selected.detail && <p>{selected.detail}</p>}
        </div>
        <HexCardAuthor card={selected} />
      </div>}
      {!selected && !!draft?.options.length && <>
        {error ? <p className="hex-choice-message" role="alert">{error.message}</p>
          : targetLocked && !locked && hasPregameOptions && <p className="hex-choice-message" role="status">对局已开始。请在倒计时结束前选择一张不需要赛前输入的牌，或先刷新牌面。</p>}
        {sentInvite && bindingPending && !targetLocked && <p className="hex-hint" role="status">已发出双生花邀请，选择其他牌可以撤回。</p>}
        {(sentInvite || receivedInvite) && (invite.declined || invite.expired || targetLocked) && <p className="hex-hint" role="status">
          {invite.declined ? sentInvite ? '队友已拒绝双生花邀请。' : '你已拒绝双生花邀请。' : invite.expired ? '双生花邀请已超时。' : '对局已开始，双生花邀请已结束。'}请继续选择你的海克斯。
        </p>}
        {!roundComplete && <div className="hex-time-track" aria-hidden="true"><span style={{ transform: `scaleX(${Math.min(1, seconds / 60)})` }} /></div>}
        <ul className="hex-options" data-four={draft.options.length === 4 || undefined} key={draft.id} aria-label="当前海克斯">
          {draft.options.map((option, slot) => (
            <DraftCard key={slot} option={option} slot={slot} teammates={teammates} userId={userId}
              rebel={room.members.find(member => member.id === draft.rebelUserId)} rebelIssuerUserId={draft.rebelIssuerUserId} targetLocked={targetLocked} bindingPending={bindingPending}
              refreshing={pending === `draft-refresh-${slot}`} picking={pending === `draft-pick-${slot}`}
              disabled={!!pending || !!locked}
              onPick={(target, prediction, choice) => update('pick', slot, option.card.id, target, prediction, choice)}
              onRefresh={() => update('refresh', slot, option.card.id)} />
          ))}
        </ul>
        <p className="hex-hint" role="status">
          {seconds === 0 ? '时间到，正在从可自动锁定的牌面里补选。'
            : draft.options.length === 4 ? '增伤牌各可刷新一次。超时会自动补选可直接锁定的牌。'
              : '每张牌可刷新一次。超时从无需指定目标的牌中自动选择。'}
        </p>
      </>}
      {draft && draft.options.length === 0 && <p className="hex-hint">你将在下一轮收到牌。</p>}
      {error && (selected || !draft?.options.length) && <p className="error hex-hint" role="alert">{error.message}</p>}
    </section>
  )
}
