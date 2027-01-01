import frozenBridge from './assets/frozen-bridge.webp'
import citadel from './assets/backgrounds/snow-citadel-reference.webp'
import causeway from './assets/backgrounds/snow-causeway-blue.webp'
import mist from './assets/backgrounds/snow-mist-silver.webp'
import { desktop } from './api.js'

const storageKey = 'hexofffield.site-appearance'
const bridge = { id: 'bridge', label: '冰桥夜城', image: frozenBridge }
const classic = [
  bridge,
  { id: 'citadel', label: '雪岭云岚', image: citadel },
  { id: 'causeway', label: '云海长桥', image: causeway },
  { id: 'mist', label: '银岭晴岚', image: mist },
]
const dark = { id: 'dark', label: '暗色', accent: '#e6c57a', hover: '#f2d58e', surface: '#3a382e', panel: '18 22 29', backgrounds: classic }
const light = { id: 'light', label: '明亮', accent: '#16747c', hover: '#1e8b91', surface: '#d9eef0', panel: '241 246 247', backgrounds: classic }
const guest = { id: 'ink', label: '玄金', accent: '#e6c57a', hover: '#f2d58e', surface: '#3a382e', panel: '22 24 32', backgrounds: classic }
const defaultAppearance = { theme: dark.id, background: bridge.id }

export const themeOptions = [
  dark,
  light,
  guest,
  { id: 'cyan', label: '青瓷', accent: '#80e2e3', hover: '#a2f2ef', surface: '#174553', panel: '7 44 57', backgrounds: classic },
  { id: 'jade', label: '松玉', accent: '#9de0ac', hover: '#b7ecc2', surface: '#244d38', panel: '11 42 31', backgrounds: classic },
  { id: 'frost', label: '霜白', accent: '#e2efff', hover: '#f7fbff', surface: '#425572', panel: '37 50 73', backgrounds: classic },
]

// Keep the series artwork and saved wallpaper choices for a later release.
const showSeriesThemes = false
if (showSeriesThemes && (import.meta.env.DEV || import.meta.env.MODE === 'desktop') && desktop) {
  const { desktopThemes } = await import('./desktop-themes.js')
  themeOptions.push(...desktopThemes)
}

export function readSiteAppearance() {
  let saved
  try { saved = JSON.parse(localStorage.getItem(storageKey)) } catch { /* Use defaults. */ }
  const theme = themeOptions.find(option => option.id === saved?.theme)
    ?? themeOptions.find(option => option.id === defaultAppearance.theme)
    ?? dark
  // Keep per-theme wallpaper preferences when an older selection is unavailable here.
  const backgrounds = { ...saved?.backgrounds }
  for (const option of themeOptions) {
    const id = saved?.backgrounds?.[option.id] ?? (option.backgrounds === classic ? saved?.background ?? defaultAppearance.background : undefined)
    backgrounds[option.id] = id === 'custom' || option.backgrounds.some(item => item.id === id)
      ? id : option.backgrounds[0].id
  }
  return { theme: theme.id, backgrounds }
}

export function saveSiteAppearance(appearance) {
  try { localStorage.setItem(storageKey, JSON.stringify(appearance)) } catch { /* Keep the session selection. */ }
}

export function applySiteAppearance(appearance, customImage) {
  const root = document.documentElement
  const theme = themeOptions.find(option => option.id === appearance?.theme) ?? guest
  const selected = appearance?.backgrounds[theme.id]
  const preset = theme.backgrounds?.find(item => item.id === selected) ?? theme.backgrounds?.[0] ?? bridge
  const custom = selected === 'custom' && customImage
  root.style.setProperty('--bridge-scene', `url("${custom || preset.image}")`)
  root.style.setProperty('--accent', theme.accent)
  root.style.setProperty('--gold', theme.accent)
  root.style.setProperty('--accent-hover', theme.hover)
  root.style.setProperty('--accent-surface', theme.surface)
  root.toggleAttribute('data-classic', !!theme.panel)
  if (theme.panel) root.style.setProperty('--classic-panel', theme.panel)
  else root.style.removeProperty('--classic-panel')
  root.dataset.siteTheme = theme.id
  root.dataset.siteBackground = custom ? 'custom' : preset.id
}

// Keep large images out of localStorage. Each theme owns one replaceable image.
export function themeWallpaper(theme, image) {
  return new Promise((resolve, reject) => {
    const open = indexedDB.open('hexofffield-wallpapers', 1)
    open.onupgradeneeded = () => open.result.createObjectStore('images')
    open.onerror = () => reject(open.error)
    open.onsuccess = () => {
      const db = open.result
      try {
        const transaction = db.transaction('images', image === undefined ? 'readonly' : 'readwrite')
        const store = transaction.objectStore('images')
        let request
        if (image === undefined) request = store.get(theme)
        else if (image === null) request = store.delete(theme)
        else request = store.put(image, theme)
        transaction.oncomplete = () => resolve(request.result)
        transaction.onabort = () => reject(transaction.error)
      } catch (error) {
        reject(error)
      } finally {
        db.close()
      }
    }
  })
}
