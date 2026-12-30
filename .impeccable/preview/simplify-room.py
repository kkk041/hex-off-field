from pathlib import Path
p=Path('frontend/src/Room.jsx');s=p.read_text(encoding='utf-8').replace('Copy, Crown, Eye,', 'Copy, Crown, Ellipsis, Eye,')
s=s.replace("import HexEmblem from './HexEmblem.jsx'\n",'').replace("import HexCardAuthor from './HexCardAuthor.jsx'\n",'').replace('requiresConsent, requiresTarget,','requiresConsent,')
s=s.replace("  const [managingMembers, setManagingMembers] = useState(false)\n",'').replace('  const selectedTarget = selections.get(user.id)?.targetUserId\n','').replace('  const showMemberActions = canManageMembers && managingMembers\n','').replace('const memberToKick = showMemberActions ?', 'const memberToKick = canManageMembers ?')
s=s.replace('  useEffect(() => { if (!canManageMembers) setManagingMembers(false) }, [canManageMembers])\n','')
start=s.index('  const memberActions = (');end=s.index('  const roster =',start);s=s[:start]+s[end:]
s=s.replace('return <li key={member.id}>','return <li key={member.id} data-self={member.id === user.id || undefined}>')
s=s.replace('<strong>{member.nickname}</strong>', '<strong>{member.nickname}{member.id === user.id && <small className="room-self-label">我</small>}</strong>')
s=s.replace('card={choice.card} automatic={choice.automatic}', 'card={choice.card} compact')
start=s.index('      {showMemberActions &&');end=s.index('\n    </li>',start)
s=s[:start]+'''      {canManageMembers && member.id !== user.id && <details className="room-member-menu">
        <summary aria-label={`管理${member.nickname}`}><Ellipsis aria-hidden="true" /></summary>
        <button type="button" disabled={!!pending} onClick={event => { event.currentTarget.closest('details').open = false; clearError(); setKickTarget(member.id) }}>移出房间</button>
      </details>}'''+s[end:]
start=s.index('  const equipped = ');end=s.index('  const progress =',start);s=s[:start]+s[end:]
s=s.replace('  const notice = <details className="room-sidebar-footer">', '  const notice = <details className="room-sidebar-footer">')
s=s.replace('data-compact={!!room.latestGame && !teamExpanded && !choosing && !managingMembers || undefined}', 'data-compact={!teamExpanded || undefined}')
s=s.replace('{invite}\n          <div', '{invite}<span className="room-member-count">{room.members.length} / {room.capacity}</span>\n          <RoomCityBanner draft={room.farewellActive ? { ...draft, city: \'perfectFarewell\', settled: false } : draft} />\n          <div')
start=s.index('{room.latestGame && <button className="button quiet" aria-expanded={teamExpanded}');end=s.index('\n            {canStart',start)
s=s[:start]+'''<details className="room-options"><summary aria-label="房间更多操作"><Ellipsis aria-hidden="true" /></summary><div>
            <button className="button quiet" aria-expanded={teamExpanded} onClick={() => setTeamExpanded(value => !value)}>{teamExpanded ? '收起队伍' : '展开队伍'}</button>
            {farewell}{canSimulateDraft && <button type="button" className="button quiet" onClick={() => startRound(true)} disabled={!!pending}>模拟选牌</button>}{notice}
            </div></details>'''+s[end:]
s=s.replace("        <RoomCityBanner draft={room.farewellActive ? { ...draft, city: 'perfectFarewell', settled: false } : draft} />\n        {roomActionError}", '        {roomActionError}\n        {error?.action === \'draft-start\' && <p className="error" role="alert">{error.message}</p>}')
s=s.replace('      <div className="room-loadout-strip">{equipped}{notice}</div>\n','')
s=s.replace('<span className="room-member-party" data-ready={status === \'playing\' || status === \'joined\'}>{label}</span>', '<span className="room-member-party" data-ready={status === \'playing\' || status === \'joined\'} title={label} aria-label={label}><span>{label}</span></span>')
p.write_text(s,encoding='utf-8')
p=Path('frontend/src/HexCardBadge.jsx');s=p.read_text(encoding='utf-8').replace('iconOnly = false })','iconOnly = false, compact = false })').replace("${iconOnly ? ' icon-only' : ''}", "${iconOnly ? ' icon-only' : ''}${compact ? ' is-compact' : ''}");p.write_text(s,encoding='utf-8')
p=Path('frontend/src/snow-ink.css');s=p.read_text(encoding='utf-8').replace("background: linear-gradient(180deg,#12223565,#111e2cf2),url('./assets/frozen-bridge.webp') center / cover;", "background: radial-gradient(ellipse at 50% 12%,color-mix(in srgb,var(--card-accent) 12%,transparent),transparent 58%),var(--site-glass);")
s=s.replace('    backdrop-filter: none;\n  }\n  .library-card[data-category=\'增伤\'] { --card-accent:', '    backdrop-filter: blur(8px);\n  }\n  .library-card[data-category=\'增伤\'] { --card-accent:')
p.write_text(s,encoding='utf-8')
