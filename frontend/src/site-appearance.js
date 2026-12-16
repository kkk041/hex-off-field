import frozenBridge from './assets/frozen-bridge.webp'
import snowCitadelDawn from './assets/backgrounds/snow-citadel-reference.webp'
import snowCausewayBlue from './assets/backgrounds/snow-causeway-blue.webp'
import snowMistSilver from './assets/backgrounds/snow-mist-silver.webp'

const storageKey = 'hexofffield.site-appearance'

export const backgroundOptions = [
  { id: 'bridge', label: '冰桥夜城', image: frozenBridge },
  { id: 'citadel', label: '雪岭云岚', image: snowCitadelDawn },
  { id: 'causeway', label: '云海长桥', image: snowCausewayBlue },
  { id: 'mist', label: '银岭晴岚', image: snowMistSilver },
]

export const themeOptions = [
  { id: 'ink', label: '玄金', accent: '#e6c57a', hover: '#f2d58e', surface: '#3a382e' },
  { id: 'cyan', label: '青瓷', accent: '#66d2c9', hover: '#82e3dc', surface: '#173f43' },
  { id: 'jade', label: '松玉', accent: '#74c8a7', hover: '#91d9bb', surface: '#1c4037' },
  { id: 'frost', label: '霜白', accent: '#d5e1e6', hover: '#edf4f6', surface: '#34434b' },
]

export function readSiteAppearance() {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey))
    return {
      background: backgroundOptions.some(option => option.id === saved?.background) ? saved.background : 'bridge',
      theme: themeOptions.some(option => option.id === saved?.theme) ? saved.theme : 'ink',
    }
  } catch {
    return { background: 'bridge', theme: 'ink' }
  }
}

export function applySiteAppearance(appearance) {
  const root = document.documentElement
  const background = backgroundOptions.find(option => option.id === appearance.background) ?? backgroundOptions[0]
  const theme = themeOptions.find(option => option.id === appearance.theme) ?? themeOptions[0]
  root.style.setProperty('--bridge-scene', `url("${background.image}")`)
  root.style.setProperty('--accent', theme.accent)
  root.style.setProperty('--gold', theme.accent)
  root.style.setProperty('--accent-hover', theme.hover)
  root.style.setProperty('--accent-surface', theme.surface)
  root.dataset.siteTheme = theme.id
  root.dataset.siteBackground = background.id
}

export function saveSiteAppearance(appearance) {
  try { localStorage.setItem(storageKey, JSON.stringify(appearance)) } catch { /* Keep the current session appearance. */ }
  applySiteAppearance(appearance)
}
