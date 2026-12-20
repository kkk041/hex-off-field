import './change-direction.css'

const arrows = { up: '↑', down: '↓' }

export default function ChangeDirection({ direction, label }) {
  if (!Object.prototype.hasOwnProperty.call(arrows, direction)) return null
  return <span className="change-direction" data-direction={direction}>
    <span aria-hidden="true">{arrows[direction]}</span>
    {label && <span className="visually-hidden">{label}</span>}
  </span>
}
