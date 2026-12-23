import { useRef } from 'react'
import { Check, ImagePlus, Repeat2, Trash2 } from 'lucide-react'
import ThemeIcon from './ThemeIcons.jsx'
import { themeOptions } from './site-appearance.js'

export default function AppearanceSettings({ appearance }) {
  const { theme, background, image, error, loading, saving, selectTheme, selectBackground, changeWallpaper } = appearance
  const input = useRef(null)
  const choices = image ? [...theme.backgrounds, { id: 'custom', label: '我的图片', image }] : theme.backgrounds
  return <section className="profile-settings-section series-settings" aria-label="外观设置">
    <h2>主题</h2>
    <div className="series-picker" role="group" aria-label="选择主题">
      {themeOptions.map(option => <button key={option.id} type="button" data-series={option.id}
        aria-pressed={theme.id === option.id} disabled={saving} onClick={() => selectTheme(option.id)}
        style={{ '--sample': option.accent, '--swatch': option.panel }}>
        <ThemeIcon name="room" theme={option.id} />
        <span>{option.label}</span>
        {theme.id === option.id && <Check className="series-selected" aria-hidden="true" />}
      </button>)}
    </div>
    <div className="wallpaper-heading">
      <h2>房间与页面背景</h2>
      <input hidden ref={input} type="file" accept="image/jpeg,image/png,image/webp" onChange={event => {
        const file = event.target.files[0]
        event.target.value = ''
        if (file) void changeWallpaper(file)
      }} />
      <button type="button" className="button secondary" disabled={loading || saving} onClick={() => input.current.click()}>
        {image ? <Repeat2 /> : <ImagePlus />}{saving ? '保存中…' : image ? '替换图片' : '上传图片'}
      </button>
      {image && <button type="button" className="button quiet icon-button" aria-label="删除自定义背景"
        title="删除自定义背景" disabled={saving} onClick={() => changeWallpaper(null)}><Trash2 /></button>}
    </div>
    <div role="group" aria-label="选择背景" className="wallpaper-picker">
      {choices.map(item => <button key={item.id} type="button" aria-pressed={background === item.id}
        disabled={saving} onClick={() => selectBackground(item.id)}>
        <img alt="" src={item.image} decoding="async" />
        <span>{item.label}{background === item.id && <Check aria-hidden="true" />}</span>
      </button>)}
    </div>
    {error && <p className="error" role="alert">{error}</p>}
  </section>
}
