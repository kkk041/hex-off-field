import { useId } from 'react'
import { Mail as GiftEnvelope } from 'lucide-react'
import {
  Activity, Anchor, ArrowDownUp, AudioLines, Award, Binary,
  BookOpen, Bomb, Boxes, CalendarDays, Castle, CircleDot, Clover, Coins, Crown, Dices, Disc3, Equal, Plane,
  Flame, Footprints, Gem, Handshake, Heart, HeartPulse, Hexagon, Hourglass,
  Infinity, Layers, Leaf, Megaphone, Orbit, PackageMinus, PartyPopper, Puzzle,
  Radio, Repeat2, Rocket, Scale, Shield, ShieldCheck, ShieldHalf, Sparkles,
  Star, Swords, Target, Trophy, Users, WandSparkles, Waves, Zap,
} from 'lucide-react'
import { Bandage, CookingPot, Crosshair, Eraser, Hand, LifeBuoy, Ticket, Tv } from 'lucide-react'
import './hex-emblem.css'

const symbols = {
  convert: [Swords, HeartPulse, WandSparkles, Shield, ShieldCheck, ShieldHalf, Gem, Target, Castle, Coins],
  tactic: [Anchor, Handshake, Radio, Users, Leaf, Waves, Boxes, Trophy, Castle, ShieldHalf, Layers, Heart, Orbit, Flame, Hourglass, Zap, Repeat2, BookOpen, Activity, Footprints],
  team: [Scale, Megaphone, Puzzle, Equal, Crown, AudioLines, Rocket, ArrowDownUp, HeartPulse, Infinity],
  fun: [Coins, Dices, Clover, Binary, PartyPopper, Award, Gem, CircleDot, Disc3, Star],
}
const palettes = { 增伤: ['#ebcc83', '#997637'], 趣味: ['#d8b4ff', '#8856b9'] }
const newSymbols = {
  consorts: Crown, loveHate: HeartPulse, prophecy: Crosshair, redPacket: GiftEnvelope,
  undercover: Radio, regent: Crown, reckoning: BookOpen, honest: ShieldCheck,
  extermination: Swords, oldEnemies: Repeat2, revenge: Flame, softTarget: Target,
  usurp: Crown, eradicate: Swords, amnesty: Leaf,
  femaleKills: HeartRadar,
  femaleKillsEnemy: HeartRadar,
  commanderBannerV3: Swords,
  bloodSwap: HeartPulse,
  claimCredit: Megaphone,
  damageLoan: Coins,
  damagePrediction: Crosshair,
  lossStreak: HeartPulse,
  winStreak: Trophy,
  killFocus: Target,
  enchanterEscort: LifeBuoy,
  enchanterEscort26: LifeBuoy,
  enchanterMortality: ShieldCheck,
  enchanterHealDamage: HeartPulse,
  enchanterHealBonus: HeartPulse,
  enchanterControl: Hand,
  enchanterSustain: HeartPulse,
  enchanterBackline: ShieldCheck,
  enchanterPush: Castle,
  changeDigit: Dices,
  roomAverage: LifeBuoy,
  roomAverageFlexible: LifeBuoy,
  slowCook: CookingPot,
  slowCookTiered: CookingPot,
  slowCookThreeStages: CookingPot,
  quickDraw: Crosshair,
  scars: Bandage,
  scars60: Bandage,
  television: Tv,
  hatred: Eraser,
  imperialBrand: DescendingSeal,
  rebelHunt: Crosshair,
  scratch: Ticket,
  slap: Hand,
  slapQuarter: Hand,
  slapThreeQuarters: Hand,
}

function DescendingSeal({ color, strokeWidth, ...size }) {
  return <svg {...size} viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth={strokeWidth}
    strokeLinecap="round" strokeLinejoin="round">
    <path d="M9 10V8l1-2 1-1V3h2v2l1 1 1 2v2M18.5 10l2 3L12 17l-8.5-4 2-3z" fill={color} fillOpacity=".2" />
    <path d="m3.5 13 .4 2.3L12 19l8.1-3.7.4-2.3M12 17v2M3 4v4M21 4v4M6 21l6 2 6-2" />
    <path d="m10 13 2 1 2-1" />
  </svg>
}

function HeartRadar({ color, strokeWidth, ...size }) {
  return <svg {...size} viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth={strokeWidth}
    strokeLinecap="round" strokeLinejoin="round">
    <circle cx="12" cy="12" r="8" strokeDasharray="2 2" />
    <path d="M12 16.5 7.7 12a2.5 2.5 0 0 1 3.6-3.5l.7.7.7-.7a2.5 2.5 0 0 1 3.6 3.5Z" fill={color} fillOpacity=".25" />
    <path d="M12 2v3m0 14v3M2 12h3m14 0h3" />
  </svg>
}

function TwinFlower({ color, strokeWidth, ...size }) {
  return <svg {...size} viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth={strokeWidth}
    strokeLinecap="round" strokeLinejoin="round">
    <path d="M12 22c0-5-4-6.5-4-11m4 11c0-6 4.5-7.5 4.5-14" />
    <path d="M8 8.3C5.6 7.2 5.5 4.5 8 3c2.5 1.5 2.4 4.2 0 5.3Zm0 0c-1.4-2-4.1-2.4-5.5-.6C3 10.6 6 11 8 8.3Zm0 0c1.4-2 4.1-2.4 5.5-.6C13 10.6 10 11 8 8.3Z"
      fill={color} fillOpacity=".24" />
    <path d="M16.5 5.5c-1.9-.9-2-3 .1-4.3 2 1.4 1.8 3.5-.1 4.3Zm0 0c-1.2-1.7-3.3-2-4.5-.4.4 2.2 2.9 2.6 4.5.4Zm0 0c1.2-1.7 3.3-2 4.5-.4-.4 2.2-2.9 2.6-4.5.4Z"
      fill={color} fillOpacity=".38" />
    <path d="M11.5 19C8 19 6 17.4 5 14.6c3.3.2 5.4 1.7 6.5 4.4Zm1.2-1.4c1-2.8 3.4-4 6.4-4.1-1 2.9-3.4 4.3-6.4 4.1Z"
      fill={color} fillOpacity=".3" />
  </svg>
}

function CoinBurst({ color, strokeWidth, ...size }) {
  return <svg {...size} viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth={strokeWidth}
    strokeLinecap="round" strokeLinejoin="round">
    <ellipse cx="5.5" cy="7.5" rx="2.7" ry="3.8" transform="rotate(-34 5.5 7.5)"
      fill={color} fillOpacity=".4" />
    <ellipse cx="19" cy="5.7" rx="2.8" ry="3.5" transform="rotate(38 19 5.7)"
      fill={color} fillOpacity=".4" />
    <circle cx="13" cy="14.2" r="4.9" fill={color} fillOpacity=".28" />
    <path d="m13 11.9 1.6 2.3L13 16.5l-1.6-2.3 1.6-2.3Z" fill={color} />
    <path d="m2 15.8 3.8-.7m-.1 5.7 2.4-2m12 .2 2.2 2m-1.7-7.2 2.2-.8M11.4 3l.7 2.6" />
  </svg>
}

export default function HexEmblem({ card, className = '' }) {
  const id = useId().replace(/:/g, '')
  const match = card.id?.match(/^v2_(convert|tactic|team|fun)_(\d+)/)
  const special = { underdog: Heart, mercy: Heart, mercyUncapped: Heart, pressure: Crown, pressureRatio: Crown, reverseDisplay: Repeat2, reverseDamage: Repeat2, warGod: Swords, warGod07: Swords, warGod08: Swords, selfDestruct: Bomb, diveBomb: Plane, commanderBanner: Swords, commanderBannerV2: Swords, duel: Swords, twin: TwinFlower, dateTail: CalendarDays, fiveItems: PackageMinus, noItemsEight: Hourglass, noItemsSix: Hourglass }[card.rule?.variant]
  const Icon = card.rule?.metric === 'remainingGold' ? CoinBurst : newSymbols[card.rule?.variant ?? card.rule?.condition] ?? special ?? (match ? symbols[match[1]]?.[Number(match[2]) - 1] ?? Hexagon : card.rule?.kind === 'fun' ? PartyPopper : card.rule?.kind === 'conversion' ? ArrowDownUp : Sparkles)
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
