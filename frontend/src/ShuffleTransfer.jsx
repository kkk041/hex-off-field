import { ArrowRight, ChevronDown, Repeat2 } from 'lucide-react'
import HexCardBadge from './HexCardBadge.jsx'
import './shuffle-transfer.css'

function ShuffleTransferRow({ transfer }) {
  if (!transfer?.originalCard || !transfer?.receivedCard) return null
  const same = transfer.originalCard.id === transfer.receivedCard.id
  return <div className="shuffle-transfer" aria-label="乾坤未定换牌结果">
    <div className="shuffle-card"><small>送给 {transfer.toNickname}</small><HexCardBadge card={transfer.originalCard} /></div>
    <Repeat2 className="shuffle-arrow" aria-label="换成" />
    <div className="shuffle-card is-received"><small>{same ? '同名牌' : '生效'} · 来自 {transfer.fromNickname}</small><HexCardBadge card={transfer.receivedCard} /></div>
  </div>
}

export default function ShuffleTransfers({ transfers = [], userId }) {
  const mine = transfers.find(transfer => transfer.userId === userId)
  if (!transfers.length) return <p className="shuffle-unavailable">旧记录缺少传递明细，以战绩中的生效牌为准。</p>
  const list = <ol className="shuffle-list" aria-label="全员传递明细">
    {transfers.map(t => <li key={t.userId} data-own={t.userId === userId || undefined}>
      <span>{t.nickname}</span><ArrowRight aria-label="传给" /><span>{t.toNickname}</span>
      <HexCardBadge card={t.originalCard} />
    </li>)}
  </ol>
  return <div className="shuffle-results">
    {mine ? <><ShuffleTransferRow transfer={mine} />
      <details className="shuffle-all"><summary>全员传递 · {transfers.length} 人<ChevronDown /></summary>{list}</details></> : list}
  </div>
}
