from pathlib import Path
p=Path('frontend/src/Room.jsx');s=p.read_text(encoding='utf-8');s=s.replace("const FriendsPanel = lazy(() => import('./FriendsPanel.jsx'))\n",'');start=s.index('function FriendsDrawer');end=s.index('function DraftDialog',start);s=s[:start]+s[end:]
s=s.replace('incomingBinding, simulationEnabled })', 'incomingBinding, simulationEnabled, openFriends })').replace('  const [friendsOpen, setFriendsOpen] = useState(false)\n','').replace('setFriendsOpen(true)', 'openFriends()')
start=s.index('    <button className="room-friends-tab"');end=s.index('    <dialog ref={leaveDialog}',start);s=s[:start]+s[end:]
s=s.replace('<div className="room-studio-title">\n        <h1 tabIndex={-1} ref={heading}>开黑房间</h1>\n        <p>相识 · 海克斯 · 对局 · 复盘</p>\n      </div>', '<h1 className="visually-hidden" tabIndex={-1} ref={heading}>开黑房间</h1>')
s=s.replace('<div className="room-team-title"><UsersRound aria-hidden="true" /><h2>开黑队伍</h2></div>\n          {invite}', '{flow}{invite}')
s=s.replace('<div className="room-team-flow">{flow}{progress}</div>', '{choosing && <div className="room-team-flow">{progress}</div>}')
p.write_text(s,encoding='utf-8')
p=Path('frontend/src/Profile.jsx');s=p.read_text(encoding='utf-8').replace("import FriendsPanel from './FriendsPanel.jsx'\n",'').replace('        {friendsEnabled && <FriendsPanel user={user} />}\n','');p.write_text(s,encoding='utf-8')
p=Path('frontend/src/App.jsx');s=p.read_text(encoding='utf-8').replace("const SiteUpdates = lazy", "const FriendsDrawer = lazy(() => import('./FriendsDrawer.jsx'))\nconst SiteUpdates = lazy")
s=s.replace('updatesActive })', 'updatesActive, openFriends })',1).replace('<a className="button quiet icon-button" href="#profile" aria-label="好友" title="好友"><UsersRound aria-hidden="true" /></a>', '<button className="button quiet icon-button" onClick={openFriends} aria-label="好友" title="好友"><UsersRound aria-hidden="true" /></button>')
s=s.replace('  const [state, setState] = useState(null)', '  const [state, setState] = useState(null)\n  const [friendsOpen, setFriendsOpen] = useState(false)')
pos=s.index('  const screen =');s=s[:pos]+'''  useEffect(() => { setFriendsOpen(false) }, [user?.id, incomingBinding, showBrand])
  useEffect(() => {
    const close = () => setFriendsOpen(false)
    window.addEventListener('room-select-hex', close)
    return () => window.removeEventListener('room-select-hex', close)
  }, [])
'''+s[pos:]
s=s.replace('<Header user={user}', '<Header openFriends={() => setFriendsOpen(true)} user={user}')
s=s.replace('act={act} heading={heading} simulationEnabled=', 'act={act} openFriends={() => setFriendsOpen(true)} heading={heading} simulationEnabled=')
s=s.replace('      {user && state?.roomInvitations', '''      {user && <button className="room-friends-tab" aria-expanded={friendsOpen} aria-label="打开好友抽屉" onClick={() => setFriendsOpen(true)}><UsersRound aria-hidden="true" /><span>好友</span></button>}
      {user && friendsOpen && !incomingBinding && !showBrand && <DeferredContent fallback={null}><FriendsDrawer key={user.id} user={user} room={room} close={() => setFriendsOpen(false)} /></DeferredContent>}
      {user && state?.roomInvitations''')
p.write_text(s,encoding='utf-8')
