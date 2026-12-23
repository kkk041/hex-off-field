import { createContext, useContext } from 'react'
import {
  Anchor, Bell, Compass, Cpu, Crosshair, Feather, Flame, Gauge, Hexagon, Layers,
  Map, MoonStar, Navigation, Radar, Sailboat, ScanFace, ScrollText, Shield, ShipWheel,
  Snowflake, Swords, Telescope, TreePine, UserRound, Waves, Zap,
} from 'lucide-react'

export const ThemeContext = createContext('ink')

function Shuriken(props) {
  return <svg viewBox="0 0 24 24" fill="currentColor" {...props}>
    <path fillRule="evenodd" d="M12 0 15 8 24 12 16 15 12 24 9 16 0 12 8 9ZM12 9.6a2.4 2.4 0 1 0 0 4.8 2.4 2.4 0 1 0 0-4.8" />
  </svg>
}

function Mecha(props) {
  return <svg viewBox="0 0 24 24" fill="currentColor" {...props}>
    <path d="M0 2 10 8 12 4 14 8 24 2 16 12H8ZM3 10l3 4v5l-3-2zm18 0v7l-3 2v-5zM8 14l4 1 4-1v5l-4 3-4-3zm3 3v2h2v-2z" fillRule="evenodd" />
  </svg>
}

const icons = {
  ink: { room: MoonStar, history: ScrollText, cards: Layers, profile: UserRound, updates: Bell, admin: Shield, start: Zap, battle: Swords, join: Compass },
  cyan: { room: Waves },
  jade: { room: TreePine },
  frost: { room: Snowflake },
  naruto: { room: Shuriken, history: ScrollText, cards: Layers, profile: UserRound, updates: Feather, admin: Shield, start: Flame, battle: Swords, join: ScrollText },
  gundam: { room: Mecha, history: Gauge, cards: Cpu, profile: ScanFace, updates: Radar, admin: Hexagon, start: Zap, battle: Crosshair, join: Radar },
  onepiece: { room: ShipWheel, history: Map, cards: Compass, profile: Sailboat, updates: Bell, admin: Anchor, start: Navigation, battle: Swords, join: Telescope },
}

export default function ThemeIcon({ name, theme }) {
  const current = useContext(ThemeContext)
  const Icon = icons[theme ?? current]?.[name] ?? icons.ink[name] ?? Hexagon
  return <Icon aria-hidden="true" className="series-icon" />
}
