import { useEffect, useRef, useState } from 'react'
import { Camera, Check, ChevronRight, Gamepad2, PencilLine, Sparkles } from 'lucide-react'
import Avatar from './Avatar.jsx'
import CollectorDownload from './CollectorDownload.jsx'
import PickAnalytics from './PickAnalytics.jsx'
import LowestDamageSeal, { lowestDamageEffects, resolveLowestDamageEffect } from './LowestDamageSeal.jsx'
import './profile-settings.css'

async function prepareAvatar(file) {
  if (!['image/png', 'image/jpeg', 'image/webp'].includes(file.type) || file.size > 8 * 1024 * 1024) {
    throw new Error('请选择 8 MB 以内的 PNG、JPG 或 WebP 图片。')
  }
  const image = await createImageBitmap(file).catch(() => { throw new Error('无法读取这张图片。') })
  const crop = Math.min(image.width, image.height)
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = Math.min(192, crop)
  canvas.getContext('2d').drawImage(image, (image.width - crop) / 2, (image.height - crop) / 2, crop, crop, 0, 0, canvas.width, canvas.height)
  image.close()
  const blob = await new Promise(resolve => canvas.toBlob(resolve, 'image/png'))
  if (!blob) throw new Error('无法处理这张图片。')
  return blob
}

export default function Profile({ user, pending, error, heading, clearError, saveProfile, saveRiot, saveAppearance }) {
  const [editing, setEditing] = useState(false)
  const [editingRiot, setEditingRiot] = useState(false)
  const [nickname, setNickname] = useState(user.nickname)
  const [avatar, setAvatar] = useState(null)
  const [avatarError, setAvatarError] = useState('')
  const [preparing, setPreparing] = useState(false)
  const [saved, setSaved] = useState(false)
  const lowestEffect = resolveLowestDamageEffect(user.lowestDamageEffect).id
  function chooseEffect(effect) {
    if (effect !== lowestEffect) void saveAppearance(effect)
  }
  const nicknameInput = useRef(null)
  const riotInput = useRef(null)
  const status = user.bindingError ? '待确认' : user.pendingRiotId ? '待验证' : user.riotId ? '已绑定' : '未绑定'

  useEffect(() => {
    if (!avatar) return
    return () => URL.revokeObjectURL(avatar.url)
  }, [avatar])
  useEffect(() => { if (editing) nicknameInput.current?.focus() }, [editing])
  useEffect(() => { if (editingRiot) riotInput.current?.focus() }, [editingRiot])

  function openEditor() {
    setNickname(user.nickname)
    setAvatar(null)
    setAvatarError('')
    setSaved(false)
    clearError()
    setEditing(true)
  }

  async function chooseAvatar(event) {
    const input = event.currentTarget
    const file = input.files?.[0]
    if (!file) return
    input.value = ''
    setAvatarError('')
    setPreparing(true)
    try {
      const blob = await prepareAvatar(file)
      setAvatar({ blob, url: URL.createObjectURL(blob) })
    } catch (failure) {
      setAvatarError(failure.message)
    } finally {
      setPreparing(false)
    }
  }

  async function save(event) {
    event.preventDefault()
    setAvatarError('')
    let avatarPng
    if (avatar) {
      const bytes = new Uint8Array(await avatar.blob.arrayBuffer())
      avatarPng = Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('')
    }
    if (await saveProfile({ nickname, avatarPng })) {
      setEditing(false)
      setAvatar(null)
      setSaved(true)
    }
  }

  async function updateRiot(event) {
    event.preventDefault()
    const riotId = new FormData(event.currentTarget).get('riotId')
    if (await saveRiot(riotId)) setEditingRiot(false)
  }

  return <main id="main" className="frame profile-page">
    <section className="profile-hero" aria-label="个人资料">
      <div className="profile-hero-content">
        <Avatar person={user} large preview={avatar?.url} />
        <div className="profile-identity">
          <p className="profile-eyebrow">个人中心</p>
          <h1 ref={heading} tabIndex={-1}>{user.nickname}</h1>
          <p className="profile-riot-summary">{user.riotId ?? '尚未绑定 LOL 账号'}</p>
        </div>
        {!editing && <button type="button" className="button profile-edit-trigger" onClick={openEditor} aria-expanded={false}>
          <PencilLine aria-hidden="true" />编辑资料
        </button>}
      </div>
      {editing && <form className="profile-edit-form" aria-label="编辑个人资料" onSubmit={save}>
        <label className="profile-field">网站昵称
          <input ref={nicknameInput} value={nickname} onChange={event => { setNickname(event.target.value); clearError() }} required maxLength={20} disabled={!!pending || preparing} />
        </label>
        <label className="button profile-upload">
          <Camera aria-hidden="true" />{preparing ? '处理中…' : '更换头像'}
          <input className="visually-hidden" type="file" accept="image/png,image/jpeg,image/webp" onChange={chooseAvatar} disabled={!!pending || preparing} />
        </label>
        <div className="profile-edit-actions">
          <button type="button" className="button quiet" disabled={!!pending || preparing} onClick={() => { setEditing(false); setAvatar(null); clearError() }}>取消</button>
          <button className="button primary" disabled={!!pending || preparing}>{pending === 'profile' ? '保存中…' : '保存资料'}</button>
        </div>
        {(avatarError || error?.action === 'profile') && <p className="error profile-form-status" role="alert">{avatarError || error.message}</p>}
      </form>}
      {saved && <p className="profile-saved" role="status"><Check aria-hidden="true" />资料已保存</p>}
    </section>

    <section className="profile-tools" aria-label="游戏与工具">
      <div className="profile-tool">
        <div className="profile-tool-row">
          <span className="profile-tool-icon" aria-hidden="true"><Gamepad2 /></span>
          <div className="profile-tool-label">
            <h2>LOL 游戏账号 <span data-linked={status === '已绑定'}>{status}</span></h2>
            <p>{user.pendingRiotId ? `待验证 ${user.pendingRiotId}` : user.riotId ?? '绑定后可同步对局战绩'}</p>
          </div>
          <button type="button" className="button quiet profile-tool-action" aria-expanded={editingRiot} onClick={() => { clearError(); setEditingRiot(value => !value) }}>
            {editingRiot ? '收起' : user.riotId ? '修改' : '绑定'}<ChevronRight aria-hidden="true" />
          </button>
        </div>
        {editingRiot && <form className="profile-tool-form" onSubmit={updateRiot}>
          <label className="profile-field">游戏昵称和标签
            <input ref={riotInput} name="riotId" defaultValue={user.pendingRiotId ?? user.riotId ?? ''} placeholder="峡谷队友#12345" required maxLength={164} autoComplete="off" disabled={!!pending} onChange={clearError} />
          </label>
          <button className="button primary" disabled={!!pending}>{pending === 'bind' ? '保存中…' : '保存游戏账号'}</button>
          {error?.action === 'bind' && <p className="error profile-form-status" role="alert">{error.message}</p>}
        </form>}
        {user.bindingError && <p className="error profile-tool-message" role="alert">{user.bindingError === 'notFound' ? '没有找到账号，请检查游戏昵称和标签。' : '这个 LOL 账号已被其他人绑定。'}</p>}
      </div>
      <CollectorDownload />
    </section>
    <section className="profile-effect" aria-labelledby="profile-effect-title">
      <div className="profile-effect-controls">
        <div><span className="profile-effect-icon" aria-hidden="true"><Sparkles /></span><div>
          <h2 id="profile-effect-title">伤害最低特效</h2><p>用于房间和历史战绩的海克斯结算。</p>
        </div></div>
        <div className="profile-effect-options" role="group" aria-label="选择伤害最低特效">
          {lowestDamageEffects.map(({ id, label }) => <button key={id} type="button"
            aria-pressed={lowestEffect === id} disabled={!!pending} onClick={() => chooseEffect(id)}>{label}</button>)}
        </div>
        {error?.action === 'appearance' && <p className="error" role="alert">{error.message}</p>}
      </div>
      <div className="profile-effect-example" aria-label="特效预览">
        <p className="profile-effect-example-top">效果预览</p>
        <div className="settlement-seal-group">
          <LowestDamageSeal count={1} effect={lowestEffect} />
          <div className="profile-effect-score"><span>{user.nickname}</span><strong>24,726</strong></div>
        </div>
      </div>
    </section>
    <PickAnalytics />
  </main>
}
