import ValidatedForm from './ValidatedForm.jsx'
import { useEffect, useRef, useState } from 'react'
import { BarChart3, Camera, Check, ChevronRight, Copy, Gamepad2, Palette, PencilLine, Sparkles, Trash2, UserRound } from 'lucide-react'
import Avatar from './Avatar.jsx'
import CollectorDownload from './CollectorDownload.jsx'
import PickAnalytics from './PickAnalytics.jsx'
import LowestDamageSeal, { lowestDamageEffects, resolveLowestDamageEffect } from './LowestDamageSeal.jsx'
import AppearanceSettings from './AppearanceSettings.jsx'
import './profile-settings.css'
import AccountSecurity from './AccountSecurity.jsx'
import { ShieldCheck } from 'lucide-react'
import './profile-ios.css'

function ClientPreferences() {
  const [remember, setRemember] = useState(() => {
    try { return localStorage.getItem('hexofffield.remember-login') === 'yes' } catch { return false }
  })
  const [draftReminder, setDraftReminder] = useState(() => {
    try { return localStorage.getItem('hexofffield.desktop-draft-reminder') !== 'never' } catch { return true }
  })
  const [exitPrompt, setExitPrompt] = useState(() => {
    try { return localStorage.getItem('hexofffield.exit-prompt') !== 'never' } catch { return true }
  })
  function save(key, value) {
    try { localStorage.setItem(key, value ? 'yes' : 'no') } catch { /* Optional preference. */ }
  }
  return <section className="profile-settings-group client-preferences" aria-label="客户端偏好">
    <h2>客户端偏好</h2>
    <label><input type="checkbox" checked={remember} onChange={event => { const value = event.currentTarget.checked; setRemember(value); save('hexofffield.remember-login', value); if (!value) localStorage.removeItem('hexofffield.saved-login') }} /> 记住登录密码 30 天</label>
    <label><input type="checkbox" checked={draftReminder} onChange={event => { const value = event.currentTarget.checked; setDraftReminder(value); save('hexofffield.desktop-draft-reminder', value) }} /> 进入选人阶段时弹出选牌提醒</label>
    <label><input type="checkbox" checked={exitPrompt} onChange={event => { const value = event.currentTarget.checked; setExitPrompt(value); try { localStorage.setItem('hexofffield.exit-prompt', value ? 'ask' : 'never') } catch {} }} /> 退出客户端时先询问缩小到托盘</label>
  </section>
}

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

function DeleteAccountDialog({ account, pending, error, cancel, confirm }) {
  const dialog = useRef(null)
  useEffect(() => {
    const element = dialog.current
    element.showModal()
    return () => element.close()
  }, [])

  return <dialog ref={dialog} className="room-leave-dialog profile-delete-dialog" aria-labelledby="delete-account-title"
    onCancel={event => { event.preventDefault(); if (!pending) cancel() }}>
    <h2 id="delete-account-title">移除游戏账号？</h2>
    <p>将从你的账号列表移除 <strong>{account.riotId}</strong>，历史战绩会保留。</p>
    {account.active && <p>你正在使用这个账号。移除后需要重新选择或添加账号才能同步对局。</p>}
    {error?.action === 'delete-account' && <p className="error" role="alert">{error.message}</p>}
    <div className="room-leave-actions">
      <button type="button" className="button quiet" disabled={!!pending} onClick={cancel}>取消</button>
      <button type="button" className="button room-confirm-leave" disabled={!!pending} onClick={confirm}>
        {pending === 'delete-account' ? '移除中…' : '确认移除'}
      </button>
    </div>
  </dialog>
}

export default function Profile({ user, pending, error, heading, clearError, saveProfile, saveRiot, selectGameAccount, deleteGameAccount, saveAppearance, appearance }) {
  const [removingId, setRemovingId] = useState(null)
  const [section, setSection] = useState('account')
  const [editing, setEditing] = useState(false)
  const [editingRiot, setEditingRiot] = useState(false)
  const [nickname, setNickname] = useState(user.nickname)
  const [avatar, setAvatar] = useState(null)
  const [avatarError, setAvatarError] = useState('')
  const [preparing, setPreparing] = useState(false)
  const [saved, setSaved] = useState(false)
  const [friendIdCopied, setFriendIdCopied] = useState(false)
  const lowestEffect = resolveLowestDamageEffect(user.lowestDamageEffect).id
  function chooseEffect(effect) {
    if (effect !== lowestEffect) void saveAppearance(effect)
  }
  const nicknameInput = useRef(null)
  const riotInput = useRef(null)
  const accounts = user.gameAccounts ?? []
  const removing = accounts.find(account => account.id === removingId)
  const status = user.riotId ? '已选用' : accounts.length ? '请选择账号' : '未添加'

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

  async function copyFriendId() {
    try {
      await navigator.clipboard.writeText(user.friendId)
    } catch {
      const input = document.createElement('textarea')
      input.value = user.friendId
      input.style.position = 'fixed'
      input.style.opacity = '0'
      document.body.append(input)
      input.select()
      document.execCommand('copy')
      input.remove()
    }
    setFriendIdCopied(true)
    window.setTimeout(() => setFriendIdCopied(false), 1500)
  }

  const sections = [
    ['account', UserRound, '账号与游戏'],
    ['security', ShieldCheck, '账号安全'],
    ['appearance', Palette, '外观设置'],
    ['effects', Sparkles, '结算特效'],
    ['analytics', BarChart3, '选牌统计'],
  ]
  const currentSection = sections.find(([id]) => id === section)

  return <main id="main" className="frame profile-page profile-ios">
    <div className="profile-settings-app">
      <aside className="profile-settings-sidebar">
        <div className="profile-settings-person"><Avatar person={user} large preview={avatar?.url} /><div><strong>{user.nickname}</strong><span>个人中心</span></div></div>
        <nav className="profile-settings-navigation" aria-label="个人设置">
          {sections.map(([id, Icon, label]) => <button key={id} type="button" aria-current={section === id ? 'page' : undefined} onClick={() => setSection(id)}>
            <Icon aria-hidden="true" /><span>{label}</span><ChevronRight aria-hidden="true" />
          </button>)}
        </nav>
      </aside>
      <div className="profile-settings-content">
        <header className="profile-settings-title"><h1 ref={heading} tabIndex={-1}>{currentSection[2]}</h1></header>
        {section === 'security' && <AccountSecurity />}
        {section === 'account' && <div className="profile-settings-section">
          <section className="profile-settings-group" aria-label="个人资料">
            <div className="profile-setting-row"><span className="profile-setting-icon"><UserRound aria-hidden="true" /></span><span className="profile-setting-label">网站昵称</span><strong>{user.nickname}</strong>
              <button type="button" className="button quiet profile-edit-trigger" onClick={openEditor} aria-expanded={editing}><PencilLine aria-hidden="true" />编辑资料</button>
            </div>
      {editing && <ValidatedForm className="profile-edit-form" aria-label="编辑个人资料" onSubmit={save}>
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
      </ValidatedForm>}
      {saved && <p className="profile-saved" role="status"><Check aria-hidden="true" />资料已保存</p>}
            <div className="profile-setting-row"><span className="profile-setting-icon"><Copy aria-hidden="true" /></span><span className="profile-setting-label">好友 ID</span><strong>{user.friendId}</strong>
              <button type="button" className="button quiet" onClick={copyFriendId} aria-label="复制好友 ID">{friendIdCopied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}{friendIdCopied ? '已复制' : '复制'}</button>
              <span className="visually-hidden" role="status">{friendIdCopied ? '好友 ID 已复制' : ''}</span>
            </div>
          </section>
          <section id="profile-account" className="profile-settings-group profile-tools" aria-label="游戏与工具">
          <div className="profile-tool">
            <div className="profile-tool-row">
              <span className="profile-tool-icon" aria-hidden="true"><Gamepad2 /></span>
              <div className="profile-tool-label">
                <h2>LOL 游戏账号 <span data-linked={status === '已选用'}>{status}</span></h2>
                <p>{user.riotId ?? (accounts.length ? '请选择这次要用的游戏账号' : '添加你正在玩的游戏账号')}</p>
              </div>
              <button type="button" className="button quiet profile-tool-action" aria-expanded={editingRiot} onClick={() => { clearError(); setEditingRiot(value => !value) }}>
                {editingRiot ? '收起' : accounts.length ? '添加账号' : '绑定'}<ChevronRight aria-hidden="true" />
              </button>
            </div>
            {!!accounts.length && <div className="profile-game-accounts" role="group" aria-label="选择当前使用的游戏账号">
              {accounts.map(account => <div key={account.id} className="profile-account-row" data-active={account.active}>
                <button type="button" className="profile-game-account"
                  aria-pressed={account.active} disabled={!!pending} onClick={() => { if (!account.active || account.lookupError || user.accountStatus) void selectGameAccount(account.id) }}>
                  <span className="profile-account-radio" aria-hidden="true">{account.active && <Check />}</span>
                  <strong>{account.riotId}</strong><span>{account.active ? account.lookupError ? '重新核对' : '当前使用' : '使用此账号'}</span>
                </button>
                <button type="button" className="profile-account-remove" title="移除游戏账号" aria-label={`移除 ${account.riotId}`}
                  disabled={!!pending} onClick={() => { clearError(); setRemovingId(account.id) }}><Trash2 aria-hidden="true" /></button>
              </div>)}
            </div>}
            {removing && <DeleteAccountDialog account={removing} pending={pending} error={error}
              cancel={() => { setRemovingId(null); clearError() }}
              confirm={async () => { if (await deleteGameAccount(removing.id)) setRemovingId(null) }} />}
            {user.accountStatus && user.accountStatus !== 'unselected' && <p className="error profile-tool-message" role="alert">{user.accountStatus === 'roomConflict'
              ? '房间里已有队友使用这个账号，请选择其他账号。'
              : user.accountStatus === 'awaitingClient' ? '你选的账号和这台电脑登录的 LOL 账号不同，请确认这次要用哪个。'
              : '当前登录的 LOL 账号与所选账号不同，请在下面选择正在玩的账号。'}</p>}
            {error?.action === 'select-account' && <p className="error profile-tool-message" role="alert">{error.message}</p>}
            {editingRiot && <ValidatedForm className="profile-tool-form" onSubmit={updateRiot}>
              <label className="profile-field">游戏昵称和标签
                <input ref={riotInput} name="riotId" placeholder="峡谷队友#12345" required maxLength={164} autoComplete="off" disabled={!!pending} onChange={clearError} />
              </label>
              <div className="profile-binding-actions"><button type="button" className="button quiet" disabled={!!pending} onClick={() => { setEditingRiot(false); clearError() }}>取消</button><button className="button primary" disabled={!!pending}><Check aria-hidden="true" />{pending === 'bind' ? '保存中…' : '添加账号'}</button></div>
              {error?.action === 'bind' && <p className="error profile-form-status" role="alert">{error.message}</p>}
            </ValidatedForm>}
            {accounts.filter(account => account.lookupError).map(account => <p key={account.id} className="error profile-tool-message" role="alert">没有找到 {account.riotId}，请检查昵称和标签。修改后可重新添加，或选择其他账号。</p>)}
          </div>
            <CollectorDownload />
            <ClientPreferences />
          </section>
        </div>}
        {section === 'appearance' && <AppearanceSettings appearance={appearance} />}
        {section === 'effects' && <div className="profile-settings-section">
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
        </div>}
        {section === 'analytics' && <section className="profile-settings-section" aria-label="选牌统计"><PickAnalytics /></section>}
      </div>
    </div>
  </main>
}
