from pathlib import Path
p=Path('backend/src/store.rs');s=p.read_text(encoding='utf-8');start=s.index('pub struct FriendUser');end=s.index('\n}',start);s=s[:end]+'''\n    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub online: Option<bool>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,'''+s[end:]
start=s.index('        let friends = sqlx::query_as(',s.index('pub async fn friend_overview'));end=s.index('        let incoming',start)
s=s[:start]+'''        let friends = sqlx::query_as(
            "SELECT u.id,CAST(u.friend_id AS TEXT) AS friend_id,u.nickname,u.avatar_updated_at,
             EXISTS(SELECT 1 FROM sessions s WHERE s.user_id=u.id AND s.expires_at>?2 AND s.last_seen_at>?3) AS online,
             CASE
               WHEN EXISTS(SELECT 1 FROM collectors c WHERE c.user_id=u.id AND c.heartbeat_at>?4 AND c.lcu_status='ready' AND json_extract(c.gameflow,'$.phase') IN ('InProgress','InGame','Reconnect')) THEN 'playing'
               WHEN EXISTS(SELECT 1 FROM collectors c WHERE c.user_id=u.id AND c.heartbeat_at>?4 AND c.lcu_status='ready' AND json_extract(c.gameflow,'$.phase')='ChampSelect') THEN 'selecting'
               WHEN EXISTS(SELECT 1 FROM collectors c WHERE c.user_id=u.id AND c.heartbeat_at>?4 AND c.lcu_status='ready' AND json_extract(c.gameflow,'$.phase') IN ('Matchmaking','ReadyCheck')) THEN 'queueing'
               WHEN EXISTS(SELECT 1 FROM members m WHERE m.user_id=u.id) THEN 'inRoom'
               WHEN EXISTS(SELECT 1 FROM room_spectators s WHERE s.user_id=u.id) THEN 'spectating'
               ELSE 'online' END AS activity
             FROM friendships f JOIN users u ON u.id=CASE WHEN f.user_low=?1 THEN f.user_high ELSE f.user_low END
             WHERE (f.user_low=?1 OR f.user_high=?1) AND f.accepted_at IS NOT NULL AND u.disabled=0
             ORDER BY online DESC,u.nickname COLLATE NOCASE,u.friend_id",
        ).bind(user_id).bind(now()).bind(now() - 90_000).bind(now() - 30_000).fetch_all(&self.0).await?;
'''+s[end:]
# Presence is attached to each session, so signing out one tab doesn't hide other sessions.
pos=s.index('    pub async fn friend_overview')
s=s[:pos]+'''    pub async fn touch_presence(&self, hash: &str) -> Result<(), StoreError> {
        sqlx::query("UPDATE sessions SET last_seen_at=? WHERE token_hash=? AND expires_at>? AND last_seen_at<?")
            .bind(now()).bind(hash).bind(now()).bind(now() - 15_000).execute(&self.0).await?;
        Ok(())
    }

'''+s[pos:];p.write_text(s,encoding='utf-8')
p=Path('backend/src/api.rs');s=p.read_text(encoding='utf-8').replace('.route("/friends", get(friends))', '.route("/friends", get(friends))\n        .route("/presence", post(presence))')
s += '''
async fn presence(State(app): State<App>, headers: HeaderMap, body: Result<Json<serde::de::IgnoredAny>, JsonRejection>) -> ApiResult<StatusCode> {
    json_body(body)?;
    require_user(&app, &headers).await?;
    let hash = session_hash(&headers).ok_or_else(ApiError::unauthorized)?;
    app.store.touch_presence(&hash).await?;
    Ok(StatusCode::NO_CONTENT)
}
'''
p.write_text(s,encoding='utf-8')
p=Path('frontend/src/App.jsx');s=p.read_text(encoding='utf-8');pos=s.index('  const drafting = ');s=s[:pos]+'''  useEffect(() => {
    if (!signedIn) return
    const controller = new AbortController()
    const heartbeat = () => request('/presence', {}, AbortSignal.any([controller.signal, AbortSignal.timeout(5000)])).catch(() => {})
    void heartbeat()
    const timer = setInterval(heartbeat, 20000)
    return () => { controller.abort(); clearInterval(timer) }
  }, [signedIn, user?.id])

'''+s[pos:];p.write_text(s,encoding='utf-8')
p=Path('frontend/src/Profile.jsx');s=p.read_text(encoding='utf-8').replace('<div><strong>{person.nickname}</strong><span>ID {person.friendId}</span></div>', '''<div><strong>{person.nickname}</strong><span>ID {person.friendId}</span>{person.online != null && <span className="friend-presence" data-online={person.online}>{person.online ? ({ playing: '对局中', selecting: '选英雄中', queueing: '排队中', inRoom: '在开黑房间', spectating: '正在观战', online: '在线' }[person.activity] ?? '在线') : '离线'}</span>}</div>''')
s=s.replace("    function load() {\n    request", "    function load() {\n      if (busy) return\n    request")
s=s.replace("{room ? '邀请好友' : '好友'}", "好友")
s=s.replace('<h3>我的好友 <span>{overview?.friends.length ?? 0}</span></h3>', '<h3>我的好友 <span>{overview?.friends.filter(person => person.online).length ?? 0} 在线 / {overview?.friends.length ?? 0}</span></h3>')
p.write_text(s,encoding='utf-8')
