from pathlib import Path
p=Path('backend/migrations/202612160001_room_invitations.sql');s=p.read_text().replace('id INTEGER PRIMARY KEY,','id INTEGER PRIMARY KEY AUTOINCREMENT,');p.write_text(s)
p=Path('backend/src/main.rs');s=p.read_text(encoding='utf-8').replace('mod round_effects;', 'mod round_effects;\nmod room_invites;');p.write_text(s,encoding='utf-8')
p=Path('backend/src/store.rs');s=p.read_text(encoding='utf-8').replace('    FriendRequestMissing,','    FriendRequestMissing,\n    RoomInviteForbidden,\n    RoomInviteExpired,\n    RoomInviteAlreadyJoined,').replace('async fn add_member(', 'pub(crate) async fn add_member(');p.write_text(s,encoding='utf-8')
p=Path('backend/src/api.rs');s=p.read_text(encoding='utf-8');s=s.replace('    room: Option<Room>,','    room: Option<Room>,\n    #[serde(rename = "roomInvitations")]\n    room_invitations: Vec<crate::room_invites::RoomInvitation>,')
s=s.replace('            StoreError::FriendNotFound =>', '''            StoreError::RoomInviteForbidden => Self::new(StatusCode::FORBIDDEN, "先加为好友，再邀请一起开黑。"),
            StoreError::RoomInviteExpired => Self::new(StatusCode::CONFLICT, "邀请已失效，请让好友重新邀请。"),
            StoreError::RoomInviteAlreadyJoined => Self::new(StatusCode::CONFLICT, "这位好友已经在房间里了。"),
            StoreError::FriendNotFound =>''')
s=s.replace('.route("/rooms/seat", post(take_room_seat))', '.route("/rooms/seat", post(take_room_seat))\n        .route("/rooms/invite", post(invite_to_room))\n        .route("/rooms/invitations/respond", post(respond_room_invitation))')
s=s.replace('    Ok(Json(Snapshot {\n        user:', '    let room_invitations = match &user {\n        Some(user) => app.store.room_invitations(user.id).await?,\n        None => vec![],\n    };\n    Ok(Json(Snapshot {\n        room_invitations,\n        user:')
s += '''
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoomInviteResponse {
    invitation_id: i64,
    accept: bool,
}

async fn invite_to_room(State(app): State<App>, headers: HeaderMap, body: Result<Json<FriendTarget>, JsonRejection>) -> ApiResult<Json<serde_json::Value>> {
    let user = require_user(&app, &headers).await?;
    app.store.invite_to_room(user.id, friend_id(&json_body(body)?.friend_id)?).await?;
    Ok(Json(serde_json::json!({"sent": true})))
}

async fn respond_room_invitation(State(app): State<App>, headers: HeaderMap, body: Result<Json<RoomInviteResponse>, JsonRejection>) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    let response = json_body(body)?;
    app.store.respond_room_invitation(user.id, response.invitation_id, response.accept).await?;
    snapshot(&app, Some(user)).await
}
'''
p.write_text(s,encoding='utf-8')
p=Path('frontend/src/Profile.jsx');s=p.read_text(encoding='utf-8').replace("const friendsEnabled = import.meta.env.VITE_FRIENDS_ENABLED === 'true'",'const friendsEnabled = true').replace('function FriendsPanel() {','export function FriendsPanel({ room, onClose }) {\n  const [sent, setSent] = useState(new Set())')
s=s.replace("    request('/friends', undefined, controller.signal).then(data => {", "    let timer\n    function load() {\n    request('/friends', undefined, controller.signal).then(data => {")
s=s.replace("      if (!controller.signal.aborted) setLoading(false)\n    })\n    return () => controller.abort()\n  }, [])", "      if (!controller.signal.aborted) { setLoading(false); timer = setTimeout(load, 2000) }\n    })\n    }\n    load()\n    return () => { controller.abort(); clearTimeout(timer) }\n  }, [busy])")
pos=s.index('  const friends = new Set')
s=s[:pos]+'''  async function invite(person) {
    setBusy(`invite:${person.friendId}`)
    setError('')
    try {
      await request('/rooms/invite', { friendId: person.friendId })
      setSent(previous => new Set([...previous, person.friendId]))
    } catch (failure) { setError(failure.message) }
    finally { setBusy('') }
  }

'''+s[pos:]
s=s.replace('<section className="profile-friends"', '<section id="friends" className="profile-friends"')
s=s.replace('<h2 id="profile-friends-title">好友</h2>', '<h2 id="profile-friends-title">{room ? \'邀请好友\' : \'好友\'}</h2>')
s=s.replace('<form className="profile-friend-search"', '{onClose && <button className="button quiet icon-button" aria-label="关闭好友" onClick={onClose}><X /></button>}\n      <form className="profile-friend-search"')
s=s.replace('<button type="button" className="button quiet" disabled={!!busy} onClick={() => change(\'remove\', \'/friends/remove\', person)}><UserMinus', '''{room && !room.spectating && <button className="button primary" disabled={!!busy || sent.has(person.friendId) || [...room.members, ...(room.spectators ?? [])].some(member => member.id === person.id)} onClick={() => invite(person)}>{[...room.members, ...(room.spectators ?? [])].some(member => member.id === person.id) ? '已在房间' : sent.has(person.friendId) ? '已邀请' : '邀请进房'}</button>}
          <button type="button" className="button quiet" disabled={!!busy} onClick={() => change('remove', '/friends/remove', person)}><UserMinus''')
p.write_text(s,encoding='utf-8')
p=Path('frontend/src/Room.jsx');s=p.read_text(encoding='utf-8').replace("const RoomRecap = lazy", "const FriendsPanel = lazy(() => import('./Profile.jsx').then(module => ({ default: module.FriendsPanel })))\nconst RoomRecap = lazy")
s=s.replace("const [teamExpanded, setTeamExpanded] = useState(false)", "const [teamExpanded, setTeamExpanded] = useState(false)\n  const [friendsOpen, setFriendsOpen] = useState(false)")
s=s.replace('<div className="room-team-command-actions">', '<div className="room-team-command-actions">{!spectating && <button className="button secondary" onClick={() => setFriendsOpen(true)}><UsersRound aria-hidden="true" />邀请好友</button>}')
s=s.replace('    <dialog ref={leaveDialog}', '    {friendsOpen && <DraftDialog open close={() => setFriendsOpen(false)}><DeferredContent fallback={<p>正在打开好友…</p>}><FriendsPanel room={room} onClose={() => setFriendsOpen(false)} /></DeferredContent></DraftDialog>}\n    <dialog ref={leaveDialog}')
# Use a dedicated dialog so the friend flow does not dispatch card-selection events.
s=s.replace('<DraftDialog open close={() => setFriendsOpen(false)}>', '<FriendsDialog close={() => setFriendsOpen(false)}>').replace('</FriendsPanel>', '</FriendsPanel>')
s=s.replace('onClose={() => setFriendsOpen(false)} /></DeferredContent></DraftDialog>', 'onClose={() => setFriendsOpen(false)} /></DeferredContent></FriendsDialog>')
pos=s.index('function DraftDialog(')
s=s[:pos]+'''function FriendsDialog({ close, children }) {
  const dialog = useRef(null)
  useEffect(() => { dialog.current.showModal() }, [])
  return <dialog ref={dialog} className="friends-dialog" aria-label="邀请好友" onCancel={event => { event.preventDefault(); close() }}>{children}</dialog>
}

'''+s[pos:]
p.write_text(s,encoding='utf-8')
p=Path('frontend/src/App.jsx');s=p.read_text(encoding='utf-8').replace('ArrowRight, Bell, Eye, EyeOff, LogOut, SlidersHorizontal,', 'ArrowRight, Bell, Eye, EyeOff, LogOut, SlidersHorizontal, UsersRound,')
s=s.replace('<Avatar person={user} /><span className="account-name">', '<a className="button quiet icon-button" href="#profile" aria-label="好友" title="好友"><UsersRound aria-hidden="true" /></a>\n            <Avatar person={user} /><span className="account-name">')
s=s.replace('      {incomingBinding && <BindingInviteDialog', '''      {user && state?.roomInvitations?.length > 0 && <aside className="room-invitations" aria-label="收到的房间邀请">
        <details><summary>收到 {state.roomInvitations.length} 条开黑邀请</summary>
        {state.roomInvitations.map(invite => <div key={invite.id} className="room-invitation">
          <p><strong>{invite.senderName}</strong> 邀请你加入房间 {invite.roomCode}</p><small>{invite.memberCount >= 5 ? '对战席已满，加入后先观战' : `${invite.memberCount} / 5 人`}</small>
          {room && room.code !== invite.roomCode && <p>先离开当前房间，再接受邀请。</p>}
          <div><button className="button quiet" disabled={!!pending} onClick={() => act('room-invite', '/rooms/invitations/respond', { invitationId: invite.id, accept: false })}>拒绝</button>
          <button className="button primary" disabled={!!pending || !!room && room.code !== invite.roomCode} onClick={async () => { if (await act('room-invite', '/rooms/invitations/respond', { invitationId: invite.id, accept: true })) window.location.hash = '' }}>接受邀请</button></div>
        </div>)}
        {error?.action === 'room-invite' && <p className="error" role="alert">{error.message}</p>}
        </details>
      </aside>}
      {incomingBinding && <BindingInviteDialog''')
p.write_text(s,encoding='utf-8')
