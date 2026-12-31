import { invoke } from '@tauri-apps/api/core'
import { desktop } from './api.js'
import { useEffect, useState } from 'react'
import { ArrowLeft, KeyRound, MailCheck, Send } from 'lucide-react'
import { request } from './api.js'
import ValidatedForm from './ValidatedForm.jsx'
import './account-security.css'

export function EmailFields({ purpose, maskedEmail, pending }) {
  const [email, setEmail] = useState('')
  const [busy, setBusy] = useState(false)
  const [seconds, setSeconds] = useState(0)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  useEffect(() => {
    if (!seconds) return
    const timer = setTimeout(() => setSeconds(seconds - 1), 1000)
    return () => clearTimeout(timer)
  }, [seconds])
  async function send(event) {
    const input = event.currentTarget.form.elements.email
    if (input && !input.validity.valid) {
      input.focus()
      setError('请输入有效的邮箱地址。')
      return
    }
    setBusy(true)
    setError('')
    setNotice('')
    try {
      await request('/auth/email-code', { purpose, email })
      setNotice(purpose === 'reset' ? '若该邮箱已绑定账号，你将收到验证码，5 分钟内有效。' : '验证码已发送，5 分钟内有效。')
      setSeconds(60)
    } catch (err) { setError(err.message); setSeconds(err.retryAfter || 0) }
    finally { setBusy(false) }
  }
  return <>
    {maskedEmail ? <div className="email-recipient"><MailCheck size={18} />{maskedEmail}</div> : <>
      <label htmlFor="security-email">{purpose === 'reset' ? '已绑定的邮箱' : '邮箱'}</label>
      <input id="security-email" type="email" name="email" required autoComplete="email" maxLength={254}
        value={email} readOnly={busy} placeholder="name@example.com" onChange={e => {
          setEmail(e.target.value)
          setNotice('')
          setError('')
        }} />
    </>}
    <label htmlFor="security-code">邮箱验证码</label>
    <div className="email-code-row">
      <input id="security-code" name="emailCode" required autoComplete="one-time-code" inputMode="numeric"
        pattern="[0-9]{6}" maxLength={6} placeholder="6 位数字" data-pattern-message="请输入 6 位数字验证码。" />
      <button type="button" className="button secondary" onClick={send} disabled={busy || !!seconds || !!pending}>
        {!seconds && <Send size={15} />}{busy ? '发送中…' : seconds ? Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2,'0') + ' 后重发' : '发送验证码'}
      </button>
    </div>
    <small className="security-note">同一邮箱每 60 秒可发一次，每小时最多 6 次。</small>
    {error && <p role="alert" className="error">{error}</p>}
    {notice && <small role="status" className="security-note">{notice}</small>}
  </>
}

export function SecurityForm({ purpose, maskedEmail, done, back }) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const bind = purpose === 'bind'
  async function submit(event) {
    event.preventDefault()
    const values = Object.fromEntries(new FormData(event.currentTarget))
    if (!bind && values.confirm !== values.password) return setError('两次输入的密码不一致。')
    delete values.confirm
    setBusy(true)
    setError('')
    try {
      const result = await request(bind ? '/profile/email' : '/auth/password', { ...values, purpose })
      if (desktop && !bind) await invoke('credentials', { action: 'clear' }).catch(() => {})
      done(result)
    } catch (err) { setError(err.message) }
    finally { setBusy(false) }
  }
  return <ValidatedForm className="auth-form security-form" onSubmit={submit} onInput={() => setError('')}>
    {purpose !== 'reset' && <>
      <label htmlFor="security-current">当前密码</label>
      <input id="security-current" name="currentPassword" type="password" required autoComplete="current-password" maxLength={128} placeholder="输入当前登录密码" />
    </>}
    <EmailFields purpose={purpose} maskedEmail={maskedEmail} pending={busy} />
    {!bind && <>
      <label htmlFor="security-password">新密码</label>
      <input id="security-password" name="password" type="password" required autoComplete="new-password" minLength={8} maxLength={128} placeholder="至少 8 个字符" />
      <label htmlFor="security-confirm">确认新密码</label>
      <input id="security-confirm" name="confirm" type="password" required autoComplete="new-password" minLength={8} maxLength={128} placeholder="再次输入新密码" />
      <small className="security-note">保存后所有设备都需要重新登录。</small>
    </>}
    {error && <p role="alert" className="error">{error}</p>}
    <button type="submit" className="button primary submit" disabled={busy}>
      {bind ? <MailCheck /> : <KeyRound />}{busy ? '正在保存…' : bind ? '绑定邮箱' : '保存新密码'}
    </button>
    {back && <button type="button" className="button quiet" onClick={back} disabled={busy}><ArrowLeft />返回登录</button>}
  </ValidatedForm>
}

export default function AccountSecurity() {
  const [info, setInfo] = useState(null)
  const [failed, setFailed] = useState('')
  const [retry, setRetry] = useState(0)
  const [bound, setBound] = useState(false)
  useEffect(() => {
    const controller = new AbortController()
    request('/profile/email', undefined, controller.signal).then(setInfo).catch(err => {
      if (!controller.signal.aborted) setFailed(err.message)
    })
    return () => controller.abort()
  }, [retry])
  if (failed) return <div role="alert">{failed} <button className="button secondary" onClick={() => { setFailed(''); setRetry(retry + 1) }}>重试</button></div>
  if (!info) return <p role="status">正在读取绑定状态…</p>
  const purpose = info.maskedEmail ? 'change' : 'bind'
  return <section className="profile-settings-section account-security">
    <h2>{info.maskedEmail ? '修改密码' : '绑定邮箱'}</h2>
    {bound && <p role="status">邮箱已绑定，可以用它找回密码了。</p>}
    <SecurityForm key={purpose} purpose={purpose} maskedEmail={info.maskedEmail} done={result => {
      if (purpose === 'bind') { setInfo(result); setBound(true) }
      else { sessionStorage.setItem('password-changed', '1'); window.location.reload() }
    }} />
  </section>
}
