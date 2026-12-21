import { useLayoutEffect, useState } from 'react'
import { applySiteAppearance, readSiteAppearance, saveSiteAppearance, themeOptions, themeWallpaper } from './site-appearance.js'

class WallpaperInputError extends Error {}

async function prepareWallpaper(file) {
  if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) {
    throw new WallpaperInputError('请选择 JPG、PNG 或 WebP 图片。')
  }
  const bitmap = await createImageBitmap(file).catch(() => null)
  if (!bitmap) throw new WallpaperInputError('图片打不开，请换一张试试。')
  try {
    const scale = Math.min(1, 2560 / bitmap.width, 1600 / bitmap.height)
    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.round(bitmap.width * scale))
    canvas.height = Math.max(1, Math.round(bitmap.height * scale))
    canvas.getContext('2d').drawImage(bitmap, 0, 0, canvas.width, canvas.height)
    return canvas.toDataURL('image/webp', 0.9)
  } finally {
    bitmap.close()
  }
}

export default function useSiteAppearance(signedIn) {
  const [settings, setSettings] = useState(readSiteAppearance)
  const [wallpaper, setWallpaper] = useState(null)
  const [saving, setSaving] = useState(false)
  const theme = themeOptions.find(option => option.id === settings.theme)
  const id = theme.id
  const current = wallpaper?.theme === id ? wallpaper : null

  useLayoutEffect(() => {
    if (!signedIn) return
    let active = true
    themeWallpaper(id).then(image => {
      if (active) setWallpaper({ theme: id, image })
    }).catch(() => {
      if (active) setWallpaper({ theme: id, error: '暂时无法读取本机背景，请稍后重试。' })
    })
    return () => { active = false }
  }, [signedIn, id])

  useLayoutEffect(() => {
    if (!signedIn) {
      applySiteAppearance()
      return
    }
    applySiteAppearance(settings, current?.image)
    saveSiteAppearance(settings)
  }, [signedIn, settings, current?.image])

  function selectBackground(background) {
    setSettings(previous => ({
      ...previous, backgrounds: { ...previous.backgrounds, [id]: background },
    }))
  }

  async function changeWallpaper(file) {
    if (saving || !current) return
    setSaving(true)
    try {
      const image = file ? await prepareWallpaper(file) : null
      await themeWallpaper(id, image)
      setWallpaper({ theme: id, image })
      if (image) selectBackground('custom')
      else if (settings.backgrounds[id] === 'custom') selectBackground(theme.backgrounds[0].id)
    } catch (error) {
      setWallpaper({ ...current, error: error instanceof WallpaperInputError ? error.message : '背景保存失败，请检查本机存储空间。' })
    } finally {
      setSaving(false)
    }
  }

  const selected = settings.backgrounds[id]
  return {
    theme,
    selectTheme: next => setSettings(previous => ({ ...previous, theme: next })),
    background: selected === 'custom' && !current?.image ? theme.backgrounds[0].id : selected,
    image: current?.image,
    error: current?.error,
    loading: !current,
    saving,
    selectBackground,
    changeWallpaper,
  }
}
