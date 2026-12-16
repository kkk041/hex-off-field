import Select from './Select.jsx'
import { useEffect, useId, useRef, useState } from 'react'
import { Check, ChevronDown, Ellipsis, FolderPlus, Pencil, Search, UserPlus, UsersRound, X } from 'lucide-react'
import Avatar from './Avatar.jsx'
import { request } from './api.js'
import './friends.css'

const activities = { playing: '对局中', selecting: '选英雄中', queueing: '排队中', inRoom: '在开黑房间', spectating: '正在观战', online: '在线' }
const statuses = { online: '在线', away: '离开', busy: '忙碌' }

function FriendIdentity({ person }) {
  const status = !person.online ? '离线' : person.status !== 'online' ? statuses[person.status] : activities[person.activity]
  return <><span className="social-avatar"><Avatar person={person} />{person.online != null && <i data-status={person.online ? person.status : 'offline'} />}</span>
    <span className="social-person-name"><strong>{person.note || person.nickname}</strong>
      <small>{person.online == null ? `ID ${person.friendId}` : status || '在线'}{person.online && person.message ? ` · ${person.message}` : ''}</small>
    </span></>
}

export default function FriendsPanel({ user, room, onClose }) {
  const [overview, setOverview] = useState(null)
  const [panel, setPanel] = useState(null)
  const [filter, setFilter] = useState('')
  const [filterOpen, setFilterOpen] = useState(false)
  const [results, setResults] = useState(null)
  const [sent, setSent] = useState(new Map())
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [invalidField, setInvalidField] = useState(null)
  const errorId = useId()
  const lifetime = useRef(null)
  const mutation = useRef(false)

  function showValidation(event) {
    event.preventDefault()
    const field = event.target
    setInvalidField(field.name)
    setError(field.name === 'query' ? '先输入朋友的网站昵称或好友 ID。' : field.name === 'name' ? '给这个分组起个名字吧。' : '请填写这项内容。')
    field.focus()
  }

  useEffect(() => {
    const controller = new AbortController()
    lifetime.current = controller
    return () => controller.abort()
  }, [])

  useEffect(() => {
    if (busy) return
    const controller = new AbortController()
    let timer
    async function load() {
      try {
        const data = await request('/friends', undefined, controller.signal)
        if (!controller.signal.aborted) setOverview(data)
      } catch (failure) {
        if (!controller.signal.aborted) setError(failure.message)
      } finally {
        if (!controller.signal.aborted) timer = setTimeout(load, 3000)
      }
    }
    void load()
    return () => { controller.abort(); clearTimeout(timer) }
  }, [busy])

  async function change(path, body, close = true) {
    if (mutation.current) return false
    mutation.current = true
    setBusy(true)
    setError('')
    try {
      const data = await request(path, body, lifetime.current.signal)
      if (lifetime.current.signal.aborted) return false
      setOverview(data)
      if (close) setPanel(null)
      return true
    } catch (failure) {
      if (!lifetime.current.signal.aborted) setError(failure.message)
      return false
    } finally { mutation.current = false; setBusy(false) }
  }

  async function search(event) {
    event.preventDefault()
    const q = new FormData(event.currentTarget).get('query').trim()
    if (!q) { setInvalidField('query'); setError('先输入朋友的网站昵称或好友 ID。'); return }
    if (mutation.current) return
    mutation.current = true
    setBusy(true)
    setError('')
    try { setResults(await request(`/friends/search?q=${encodeURIComponent(q)}`, undefined, lifetime.current.signal)) }
    catch (failure) { if (!lifetime.current.signal.aborted) setError(failure.message) }
    finally { mutation.current = false; setBusy(false) }
  }

  async function invite(person) {
    if (mutation.current) return
    mutation.current = true
    setBusy(true)
    setError('')
    try {
      await request('/rooms/invite', { friendId: person.friendId }, lifetime.current.signal)
      if (!lifetime.current.signal.aborted) setSent(current => new Map(current).set(person.friendId, Date.now() + 300_000))
    } catch (failure) { if (!lifetime.current.signal.aborted) setError(failure.message) }
    finally { mutation.current = false; setBusy(false) }
  }

  const friends = overview?.friends ?? []
  const groups = overview?.groups ?? []
  const visible = friends.filter(person => `${person.nickname} ${person.note} ${person.friendId}`.toLowerCase().includes(filter.toLowerCase()))
  const grouped = [{ id: null, name: '综合' }, ...groups]
  const inRoom = person => room && [...room.members, ...(room.spectators ?? [])].some(member => member.id === person.id)
  const toggle = next => { setError(''); setPanel(current => current?.kind === next.kind && current?.id === next.id ? null : next) }

  function friendRow(person) {
    const invited = (sent.get(person.friendId) ?? 0) > Date.now()
    return <li className="social-person" key={person.friendId} title={person.note ? `${person.nickname} · ID ${person.friendId}` : `ID ${person.friendId}`}>
      <FriendIdentity person={person} />
      <div className="social-person-actions">
        {room && !room.spectating && <button type="button" className="social-invite" disabled={busy || invited || inRoom(person)} onClick={() => invite(person)}>
          {inRoom(person) ? '已入房' : invited ? '已邀请' : '邀请'}
        </button>}
        <button className="social-icon" aria-label={`编辑${person.note || person.nickname}的备注和分组`} onClick={() => toggle({ kind: 'friend', id: person.friendId, person })}><Ellipsis /></button>
      </div>
    </li>
  }

  return <section className="social-panel" aria-label="好友列表" onInvalidCapture={showValidation}
    onInputCapture={() => { if (invalidField) { setInvalidField(null); setError('') } }}>
    <header className="social-self">
      {user && <Avatar person={user} />}
      <div><strong>{user?.nickname || '好友列表'}</strong>
        {overview && <button className="social-own-status" data-status={overview.status} onClick={() => toggle({ kind: 'status' })}>{statuses[overview.status]}<ChevronDown /></button>}
        {overview?.message && <p>{overview.message}</p>}
      </div>
      {onClose && <button className="social-icon social-close" aria-label="关闭好友" onClick={onClose}><X /></button>}
    </header>
    <div className="social-toolbar"><h2>好友列表 <small>{friends.filter(person => person.online).length} / {friends.length}</small></h2>
      <button className="social-icon" aria-label="添加好友" title="添加好友" aria-pressed={panel?.kind === 'add'} onClick={() => toggle({ kind: 'add' })}><UserPlus /></button>
      <button className="social-icon" aria-label="添加分组" title="添加分组" aria-pressed={panel?.kind === 'group'} onClick={() => toggle({ kind: 'group' })}><FolderPlus /></button>
      <button className="social-icon" aria-label="搜索已有好友" title="搜索已有好友" aria-pressed={filterOpen} onClick={() => { setFilterOpen(value => !value); setFilter('') }}><Search /></button>
    </div>
    {filterOpen && <label className="social-filter"><Search /><input autoFocus aria-label="筛选已有好友" placeholder="搜索好友、备注或 ID" value={filter} onChange={event => setFilter(event.target.value)} /></label>}
    {error && <p id={errorId} className="error social-error" role="alert">{error}</p>}
    {!overview && !error && <p className="social-empty" role="status">正在打开好友列表…</p>}

    {panel?.kind === 'status' && <form className="social-editor" onSubmit={event => { event.preventDefault(); const values = new FormData(event.currentTarget); void change('/friends/status', Object.fromEntries(values)) }}>
      <h3>我的状态</h3><label>状态<Select name="status" defaultValue={overview.status}>{Object.entries(statuses).map(([value, label]) => <option key={value} value={value}>{label}</option>)}</Select></label>
      <label>状态文字<input name="message" maxLength={60} defaultValue={overview.message} placeholder="比如，吃饭去了，稍后回来" /></label>
      <div className="social-editor-actions"><button type="button" onClick={() => setPanel(null)}>取消</button><button type="submit" disabled={busy}>保存</button></div>
    </form>}
    {panel?.kind === 'add' && <div className="social-editor"><form className="social-add-form" onSubmit={search}><label>添加好友<input name="query" autoFocus maxLength={40} placeholder="网站昵称或好友 ID" required aria-invalid={invalidField === 'query' || undefined} aria-describedby={invalidField === 'query' ? errorId : undefined} /></label><button type="submit" disabled={busy}><Search aria-hidden="true" />查找</button></form>
      {results && <ul className="social-search-results">{results.map(person => <li className="social-person" key={person.friendId}><FriendIdentity person={person} />
        {friends.some(friend => friend.id === person.id) ? <small>已添加</small> : overview?.outgoing.some(friend => friend.id === person.id) ? <small>已申请</small> : overview?.incoming.some(friend => friend.id === person.id) ? <button disabled={busy} onClick={() => change('/friends/respond', { friendId: person.friendId, accept: true }, false)}>接受</button> : <button aria-label={`添加${person.nickname}`} disabled={busy} onClick={() => change('/friends/request', { friendId: person.friendId }, false)}>添加</button>}
      </li>)}</ul>}{results?.length === 0 && <p className="social-empty">没有找到，可以试试好友 ID。</p>}
    </div>}
    {panel?.kind === 'group' && <form key={panel.id ?? 'new'} className="social-editor" onSubmit={event => { event.preventDefault(); void change('/friends/groups', { id: panel.id ?? null, name: new FormData(event.currentTarget).get('name') }) }}>
      <label>{panel.id ? '修改分组' : '添加分组'}<input name="name" autoFocus maxLength={20} required defaultValue={panel.name ?? ''} placeholder="分组名称" aria-invalid={invalidField === 'name' || undefined} aria-describedby={invalidField === 'name' ? errorId : undefined} /></label>
      <div className="social-editor-actions">{panel.id && <button type="button" className="social-danger" disabled={busy} onClick={() => change('/friends/groups', { id: panel.id, name: null })}>删除分组</button>}<button type="button" onClick={() => setPanel(null)}>取消</button><button type="submit" disabled={busy}>保存</button></div>
      {panel.id && <small>删除后，好友会移回综合分组。</small>}
    </form>}
    {panel?.kind === 'friend' && <form key={panel.id} className="social-editor" onSubmit={event => { event.preventDefault(); const data = new FormData(event.currentTarget); void change('/friends/preferences', { friendId: panel.id, note: data.get('note'), groupId: data.get('group') ? Number(data.get('group')) : null }) }}>
      <h3>{panel.person.nickname}<small> ID {panel.id}</small></h3><label>备注<input name="note" autoFocus maxLength={40} defaultValue={panel.person.note} placeholder="仅自己可见" /></label>
      <label>分组<Select name="group" defaultValue={panel.person.groupId ?? ''}><option value="">综合</option>{groups.map(group => <option key={group.id} value={group.id}>{group.name}</option>)}</Select></label>
      <div className="social-editor-actions"><button className="social-danger" type="button" onClick={() => setPanel({ ...panel, kind: 'remove' })}>删除好友</button><button type="button" onClick={() => setPanel(null)}>取消</button><button type="submit" disabled={busy}>保存</button></div>
    </form>}
    {panel?.kind === 'remove' && <div className="social-editor"><p>确定删除好友 {panel.person.note || panel.person.nickname}？</p><div className="social-editor-actions"><button onClick={() => setPanel(null)}>取消</button><button className="social-danger" disabled={busy} onClick={() => change('/friends/remove', { friendId: panel.id })}>确认删除</button></div></div>}

    {!!overview?.incoming.length && <details className="social-group social-requests" open><summary>好友申请 <small>{overview.incoming.length}</small></summary><ul>{overview.incoming.map(person => <li className="social-person" key={person.friendId}><FriendIdentity person={person} /><div className="social-person-actions">
      <button className="social-icon" aria-label={`接受${person.nickname}的申请`} disabled={busy} onClick={() => change('/friends/respond', { friendId: person.friendId, accept: true }, false)}><Check /></button>
      <button className="social-icon" aria-label={`拒绝${person.nickname}的申请`} disabled={busy} onClick={() => change('/friends/respond', { friendId: person.friendId, accept: false }, false)}><X /></button>
    </div></li>)}</ul></details>}
    {!!overview?.outgoing.length && <details className="social-group"><summary>发出的申请 <small>{overview.outgoing.length}</small></summary><ul>{overview.outgoing.map(person => <li className="social-person" key={person.friendId}><FriendIdentity person={person} /><button disabled={busy} onClick={() => change('/friends/remove', { friendId: person.friendId }, false)}>撤回</button></li>)}</ul></details>}
    <div className="social-groups">{grouped.filter(group => group.id != null || friends.length > 0).map(group => {
      const total = visible.filter(person => person.groupId === group.id)
      const online = total.filter(person => person.online)
      return <div className="social-group-wrap" key={group.id ?? 'default'}><details className="social-group" open><summary>{group.name} <small>{online.length} / {total.length}</small></summary><ul>{online.map(friendRow)}</ul></details>
        {group.id && <button className="social-icon social-group-edit" aria-label={`编辑分组${group.name}`} onClick={() => toggle({ kind: 'group', id: group.id, name: group.name })}><Pencil /></button>}
      </div>
    })}
      {visible.some(person => !person.online) && <details className="social-group"><summary>离线 <small>{visible.filter(person => !person.online).length}</small></summary><ul>{visible.filter(person => !person.online).map(friendRow)}</ul></details>}
    </div>
    {overview && !friends.length && !panel && <div className="social-empty social-empty-friends"><UsersRound aria-hidden="true" /><strong>还没有好友</strong><p>搜索朋友的昵称或好友 ID，约好下一局。</p><button onClick={() => setPanel({ kind: 'add' })}><UserPlus aria-hidden="true" />添加好友</button></div>}
    {!!filter && !visible.length && <p className="social-empty">没有匹配的好友。</p>}
  </section>
}
