import frozenBridge from './assets/frozen-bridge.webp'
import citadel from './assets/backgrounds/snow-citadel-reference.webp'
import causeway from './assets/backgrounds/snow-causeway-blue.webp'
import mist from './assets/backgrounds/snow-mist-silver.webp'
import valley from './assets/backgrounds/series-01.jpg'
import crows from './assets/backgrounds/series-02.jpg'
import leaf from './assets/backgrounds/series-03.jpg'
import sazabi from './assets/backgrounds/series-04.jpg'
import unicorn from './assets/backgrounds/series-05.jpg'
import freedom from './assets/backgrounds/series-06.jpg'
import duel from './assets/backgrounds/series-07.jpg'
import nika from './assets/backgrounds/series-08.jpg'
import sunny from './assets/backgrounds/series-09.jpg'

const storageKey = 'hexofffield.site-appearance'
const guest = { id: 'ink', accent: '#e6c57a', hover: '#f2d58e', surface: '#3a382e' }
const bridge = { id: 'bridge', label: '冰桥夜城', image: frozenBridge }
const defaultAppearance = { theme: guest.id, background: bridge.id }
const classic = [
  bridge,
  { id: 'citadel', label: '雪岭云岚', image: citadel },
  { id: 'causeway', label: '云海长桥', image: causeway },
  { id: 'mist', label: '银岭晴岚', image: mist },
]

export const themeOptions = [
  { ...guest, label: '玄金', backgrounds: classic },
  { id: 'cyan', label: '青瓷', accent: '#66d2c9', hover: '#82e3dc', surface: '#173f43', backgrounds: classic },
  { id: 'jade', label: '松玉', accent: '#74c8a7', hover: '#91d9bb', surface: '#1c4037', backgrounds: classic },
  { id: 'frost', label: '霜白', accent: '#d5e1e6', hover: '#edf4f6', surface: '#34434b', backgrounds: classic },
  { id: 'naruto', label: '火影忍者', accent: '#ffab68', hover: '#ffca91', surface: '#513020', backgrounds: [
    { id: 'valley', label: '终结谷·鸣佐对决', image: valley },
    { id: 'crows', label: '宇智波鼬·鸦群', image: crows },
    { id: 'leaf', label: '木叶村·火影岩', image: leaf },
  ] },
  { id: 'gundam', label: '高达', accent: '#72e4ff', hover: '#adf3ff', surface: '#133b54', backgrounds: [
    { id: 'sazabi', label: 'ν高达对沙扎比', image: sazabi },
    { id: 'unicorn', label: '独角兽·毁灭模式', image: unicorn },
    { id: 'freedom', label: '强袭自由', image: freedom },
  ] },
  { id: 'onepiece', label: '海贼王', accent: '#ffda79', hover: '#ffeaab', surface: '#42402c', backgrounds: [
    { id: 'duel', label: '路飞对决', image: duel },
    { id: 'nika', label: '五档路飞·尼卡', image: nika },
    { id: 'sunny', label: '千阳号·破浪', image: sunny },
  ] },
]

export function readSiteAppearance() {
  let saved
  try { saved = JSON.parse(localStorage.getItem(storageKey)) } catch { /* Use defaults. */ }
  const theme = themeOptions.find(option => option.id === saved?.theme)
    ?? themeOptions.find(option => option.id === defaultAppearance.theme)
  const backgrounds = {}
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
