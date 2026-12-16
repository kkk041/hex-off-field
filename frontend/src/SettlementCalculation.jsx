import { Castle, ChevronDown, Sparkles } from 'lucide-react'
import HexEmblem from './HexEmblem.jsx'
import HexCardBadge from './HexCardBadge.jsx'
import { formatDamage, settlementBreakdown } from './settlement-breakdown.js'
import './settlement-details.css'

export default function SettlementCalculation({ result, game, pendingReview, onShowCityDetails }) {
  return <div className="settlement-steps">
    {settlementBreakdown(result, game).map(step => {
      const delta = step.after - step.before
      const direction = delta > 0 ? 'up' : delta < 0 ? 'down' : 'same'
      const amount = step.amountKind === 'replacement' ? `替换为 ${formatDamage(step.after)}`
        : step.amountKind === 'transformation' ? `变为 ${formatDamage(step.after)}`
          : !Number.isFinite(delta) ? `结算为 ${formatDamage(step.after)}`
            : delta === 0 ? '无变化' : `${delta > 0 ? '+' : '−'}${formatDamage(Math.abs(delta))}`
      return <details className="settlement-step" key={step.kind}>
        <summary>
          <span className="settlement-step-icon">{step.kind === 'city' ? <Castle aria-hidden="true" /> : step.card ? <HexEmblem card={step.card} /> : <Sparkles aria-hidden="true" />}</span>
          <strong>{step.title}</strong>
          <span className="settlement-step-description" title={step.summary}>{step.summary}</span>
          <b className="settlement-step-amount" data-direction={direction}>{amount}</b>
          <ChevronDown className="settlement-step-chevron" aria-hidden="true" />
        </summary>
        <div className="settlement-step-evidence">
          {!step.formula && !step.notes.length && <p className="settlement-step-context">{step.summary}</p>}
          <div className="settlement-step-result">
            <p>{step.formula ?? `${formatDamage(step.before)} → ${formatDamage(step.after)}`}{step.rounding && <small>{step.rounding}</small>}</p>
            <span>{pendingReview ? '暂算伤害' : step.resultLabel}<strong>{formatDamage(step.after)}</strong></span>
          </div>
          {!!step.notes.length && <ul className="settlement-step-notes">{step.notes.map(note => <li key={note}>{note}</li>)}</ul>}
          {!!step.facts.length && <dl className="settlement-step-facts">{step.facts.map(([label, value], index) => <div key={index}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>}
          {step.kind === 'hex' && result.appliedCard && <div className="settlement-applied-card"><span>本局抽中</span><HexCardBadge card={result.appliedCard} /></div>}
          {step.kind === 'city' && onShowCityDetails && <button type="button" className="button quiet settlement-city-link" onClick={onShowCityDetails}>查看城邦计算 ↑</button>}
        </div>
      </details>
    })}
  </div>
}
