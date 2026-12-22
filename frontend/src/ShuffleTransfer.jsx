import { ArrowRight, Check, Repeat2 } from 'lucide-react'
import HexCardBadge from './HexCardBadge.jsx'
import './shuffle-transfer.css'

export function ShuffleTransferRow({ transfer, showName = false, own = false }) {
  if (!transfer?.originalCard || !transfer?.receivedCard) return null
  const same = transfer.originalCard.id === transfer.receivedCard.id
  return <div className="shuffle-transfer" data-own={own || undefined} aria-label={showName ? transfer.nickname + '的换牌结果' : '乾坤未定换牌结果'}>
    {showName && <div className="shuffle-person"><span>{transfer.nickname}</span>{own && <small>我</small>}</div>}
    <div className="shuffle-card"><small>原选 · 传给 {transfer.toNickname}</small><HexCardBadge card={transfer.originalCard} /></div>
    <ArrowRight className="shuffle-arrow" aria-label="换成" />
    <div className="shuffle-card is-received"><small>收到 · 来自 {transfer.fromNickname}</small><HexCardBadge card={transfer.receivedCard} /></div>
    <span className="shuffle-applied"><Check size={14} aria-hidden="true" />{same ? '同名牌，已完成传递' : '按这张牌结算'}</span>
  </div>
}

export default function ShuffleTransfers({ transfers = [], userId }) {
  const mine = transfers.find(transfer => transfer.userId === userId)
  return <div className="shuffle-results">
    <div className="shuffle-status" role="status"><Repeat2 size={17} aria-hidden="true" /><span>换牌已生效</span><small>先换牌，再按收到的海克斯计算伤害</small></div>
    {mine && <ShuffleTransferRow transfer={mine} own />}
    {transfers.length > 0 ? <details className="shuffle-all" open={!mine}>
      <summary>查看全员传递 · {transfers.length} 人</summary>
      <div className="shuffle-list">{transfers.map(transfer => <ShuffleTransferRow key={transfer.userId} transfer={transfer} showName own={transfer.userId === userId} />)}</div>
    </details> : <p className="shuffle-unavailable">旧记录未保留完整传递明细，以下方战绩中的生效牌为准。</p>}
  </div>
}
