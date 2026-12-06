import { useId } from 'react'
import {
  Activity, Anchor, ArrowDownUp, AudioLines, Award, Binary,
  BookOpen, Bomb, Boxes, CalendarDays, Castle, CircleDot, Clover, Coins, Crown, Dices, Disc3, Equal, Plane,
  Flame, Footprints, Gem, Handshake, Heart, HeartPulse, Hexagon, Hourglass,
  Infinity, Layers, Leaf, Megaphone, Orbit, PartyPopper, Puzzle,
  Radio, Repeat2, Rocket, Scale, Shield, ShieldCheck, ShieldHalf, Sparkles,
  Star, Swords, Target, Trophy, Users, WandSparkles, Waves, Zap,
} from 'lucide-react'
import './hex-emblem.css'

const symbols = {
  convert: [Swords, HeartPulse, WandSparkles, Shield, ShieldCheck, ShieldHalf, Gem, Target, Castle, Coins],
  tactic: [Anchor, Handshake, Radio, Users, Leaf, Waves, Boxes, Trophy, Castle, ShieldHalf, Layers, Heart, Orbit, Flame, Hourglass, Zap, Repeat2, BookOpen, Activity, Footprints],
  team: [Scale, Megaphone, Puzzle, Equal, Crown, AudioLines, Rocket, ArrowDownUp, HeartPulse, Infinity],
  fun: [Coins, Dices, Clover, Binary, PartyPopper, Award, Gem, CircleDot, Disc3, Star],
}
const palettes = { 转化: ['#f7d98c', '#b37837'], 战术: ['#8ee2e4', '#387786'], 协作: ['#a9bfff', '#5366b3'], 趣味: ['#d8b4ff', '#8856b9'] }

export default function HexEmblem({ card, className = '' }) {
  const id = useId().replace(/:/g, '')
  const match = card.id?.match(/^v2_(convert|tactic|team|fun)_(\d+)/)
  const special = { underdog: Heart, mercy: Heart, mercyUncapped: Heart, pressure: Crown, pressureRatio: Crown, reverseDisplay: Repeat2, reverseDamage: Repeat2, warGod: Swords, selfDestruct: Bomb, diveBomb: Plane, commanderBanner: Swords, duel: Swords, dateTail: CalendarDays }[card.rule?.variant]
  const Icon = special ?? (match ? symbols[match[1]]?.[Number(match[2]) - 1] ?? Hexagon : card.rule?.kind === 'fun' ? PartyPopper : card.rule?.kind === 'conversion' ? ArrowDownUp : Sparkles)
  const [light, deep] = palettes[card.category] ?? ['#ebc889', '#947247']
  return <span className={`hex-emblem hex-sigil ${className}`} aria-hidden="true" style={{ '--sigil-light': light, '--sigil-deep': deep }}>
    <svg viewBox="0 0 120 120" fill="none">
      <defs><linearGradient id={`${id}-metal`} x1="25" y1="10" x2="95" y2="110" gradientUnits="userSpaceOnUse"><stop stopColor={light} /><stop offset=".5" stopColor={deep} /><stop offset="1" stopColor={light} /></linearGradient>
        <radialGradient id={`${id}-glow`}><stop stopColor={deep} stopOpacity=".65" /><stop offset="1" stopColor="#0c1725" stopOpacity=".1" /></radialGradient></defs>
      <path d="M60 7 106 33.5v53L60 113 14 86.5v-53Z" fill={`url(#${id}-glow)`} stroke={`url(#${id}-metal)`} strokeWidth="1.5" />
      <path d="m60 15 39 22.5v45L60 105 21 82.5v-45Z" stroke={light} strokeOpacity=".22" />
      <circle cx="60" cy="60" r="31" stroke={light} strokeOpacity=".12" />
      <path d="m60 3 4 7-4 7-4-7Zm0 100 4 7-4 7-4-7ZM8 30l7-1 5 5-7 1Zm92 56 7-1 5 5-7 1Z" fill={`url(#${id}-metal)`} />
      <path d="M11 65V43m98 12v22M43 108l-16-9m50-87 16 9" stroke={light} strokeOpacity=".6" strokeLinecap="round" />
      <Icon x="37" y="37" width="46" height="46" color={light} strokeWidth="1.4" />
      <circle cx="60" cy="95" r="1.5" fill={light} />
    </svg>
  </span>
}
