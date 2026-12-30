from pathlib import Path
p=Path('frontend/src/Room.jsx');s=p.read_text(encoding='utf-8');s=s.replace("const RoomRecap = lazy(() => import('./RoomRecap.jsx'))\n",'')
s=s.replace('  const [selectedGame, setSelectedGame] = useState(latestGame)\n  const { platformId, gameId } = selectedGame\n  const { data: listing, error: listError } = useRoomHistoryData(\'/rooms/matches/page?page=1\')', '  const { platformId, gameId } = latestGame')
s=s.replace('    <DeferredContent fallback={<p className="room-result-loading">正在同步战绩…</p>}>\n      <RoomRecap game={game} listing={listing} error={listError} selectedGame={selectedGame} onSelect={setSelectedGame} />\n    </DeferredContent>\n', '')
s=s.replace("{gameId === latestGame.gameId ? (previous ? '上一局战绩' : '最近一局战绩') : '所选对局战绩'}", "{previous ? '上一局战绩' : '最近一局战绩'}")
s=s.replace('function FriendsDialog({ close, children }) {', 'function FriendsDrawer({ close, children }) {')
s=s.replace('  useEffect(() => { dialog.current.showModal() }, [])\n  return <dialog ref={dialog} className="friends-dialog" aria-label="邀请好友" onCancel={event => { event.preventDefault(); close() }}>{children}</dialog>', '''  useEffect(() => {
    const element = dialog.current
    element.showModal()
    function hideForCards() { close() }
    window.addEventListener('room-select-hex', hideForCards)
    return () => window.removeEventListener('room-select-hex', hideForCards)
  }, [close])
  return <dialog ref={dialog} className="friends-dialog friends-drawer" aria-label="房间好友" onClick={event => { if (event.target === event.currentTarget) close() }} onCancel={event => { event.preventDefault(); close() }}>{children}</dialog>''')
s=s.replace('<FriendsDialog close=', '<FriendsDrawer close=').replace('</FriendsDialog>', '</FriendsDrawer>')
s=s.replace('<aside className="room-loadout-column" aria-label="我的本局信息">\n          {equipped}\n          {notice}\n        </aside>', '')
s=s.replace('      <div className="room-session-layout">', '      <div className="room-loadout-strip">{equipped}{notice}</div>\n      <div className="room-session-layout">')
s=s.replace('<header><h2><Sparkles aria-hidden="true" />我的局外海克斯</h2><span>{selected ? \'已锁定\' : canChoose ? \'待选择\' : \'待开启\'}</span></header>', '<header><h2>我的海克斯</h2><span>{selected ? \'已锁定\' : canChoose ? \'待选择\' : \'待开启\'}</span></header>')
s=s.replace('    {friendsOpen && <FriendsDrawer', '    <button className="room-friends-tab" aria-expanded={friendsOpen} aria-label="打开好友抽屉" onClick={() => setFriendsOpen(true)}><UsersRound aria-hidden="true" /><span>好友</span></button>\n    {friendsOpen && <FriendsDrawer')
s=s.replace("{canChoose || selected", "{canChoose || selected")
p.write_text(s,encoding='utf-8')
# The recent-match summary was removed following the revised layout request.
p=Path('frontend/src/RoomRecap.jsx');p.unlink()
p=Path('frontend/src/snow-ink.css');s=p.read_text(encoding='utf-8');start=s.index('  .room-recap {');end=s.index('  .room-latest-result {',start);s=s[:start]+s[end:];p.write_text(s,encoding='utf-8')
