from pathlib import Path
p=Path('backend/src/main.rs');s=p.read_text(encoding='utf-8').replace('mod history;', 'mod history;\nmod friends;');p.write_text(s,encoding='utf-8')
p=Path('backend/src/store.rs');s=p.read_text(encoding='utf-8').replace('    InvalidRegistrationInvite,', '    InvalidRegistrationInvite,\n    InvalidFriendSettings,')
if '    InvalidFriendSettings,' not in s:s=s.replace('    FriendNotFound,','    FriendNotFound,\n    InvalidFriendSettings,')
start=s.index('pub struct FriendUser');end=s.index('\n}',start)
s=s[:end]+'''\n    #[sqlx(default)]
    pub note: String,
    #[sqlx(default)]
    pub group_id: Option<i64>,
    #[sqlx(default)]
    pub status: Option<String>,
    #[sqlx(default)]
    pub message: Option<String>,'''+s[end:]
s=s.replace('    pub outgoing: Vec<FriendUser>,', '    pub outgoing: Vec<FriendUser>,\n    pub groups: Vec<crate::friends::FriendGroup>,\n    pub status: String,\n    pub message: String,')
s=s.replace('EXISTS(SELECT 1 FROM sessions s WHERE s.user_id=u.id', 'COALESCE(p.note,\'\') AS note,p.group_id,u.friend_status AS status,u.friend_message AS message,\n             EXISTS(SELECT 1 FROM sessions s WHERE s.user_id=u.id',1)
s=s.replace('FROM friendships f JOIN users u ON u.id=CASE WHEN f.user_low=?1 THEN f.user_high ELSE f.user_low END\n             WHERE', 'FROM friendships f JOIN users u ON u.id=CASE WHEN f.user_low=?1 THEN f.user_high ELSE f.user_low END\n             LEFT JOIN friend_preferences p ON p.owner_id=?1 AND p.friend_id=u.id\n             WHERE',1)
s=s.replace('        Ok(FriendOverview { friends, incoming, outgoing })', '''        let groups = sqlx::query_as("SELECT id,name FROM friend_groups WHERE owner_id=? ORDER BY id")
            .bind(user_id).fetch_all(&self.0).await?;
        let (status, message): (String, String) = sqlx::query_as("SELECT friend_status,friend_message FROM users WHERE id=?")
            .bind(user_id).fetch_one(&self.0).await?;
        Ok(FriendOverview { friends, incoming, outgoing, groups, status, message })''')
s=s.replace('        if deleted.rows_affected() != 1 { return Err(StoreError::FriendRequestMissing); }\n        tx.commit()', '''        if deleted.rows_affected() != 1 { return Err(StoreError::FriendRequestMissing); }
        sqlx::query("DELETE FROM friend_preferences WHERE (owner_id=?1 AND friend_id=?2) OR (owner_id=?2 AND friend_id=?1)")
            .bind(user_id).bind(target_id).execute(&mut *tx).await?;
        sqlx::query("UPDATE room_invitations SET status='declined' WHERE status='pending' AND ((sender_id=?1 AND recipient_id=?2) OR (sender_id=?2 AND recipient_id=?1))")
            .bind(user_id).bind(target_id).execute(&mut *tx).await?;
        tx.commit()''')
p.write_text(s,encoding='utf-8')
p=Path('backend/src/api.rs');s=p.read_text(encoding='utf-8').replace('            StoreError::FriendNotFound =>', '            StoreError::InvalidFriendSettings => Self::new(StatusCode::BAD_REQUEST, "请检查状态、备注或分组名称，分组最多 20 个且名称不能重复。"),\n            StoreError::FriendNotFound =>')
s=s.replace('.route("/friends/remove", post(remove_friend))', '.route("/friends/remove", post(remove_friend))\n        .route("/friends/status", post(save_friend_status))\n        .route("/friends/groups", post(save_friend_group))\n        .route("/friends/preferences", post(save_friend_preference))')
s+='''
#[derive(Deserialize)]
struct FriendStatusRequest { status: String, message: String }
#[derive(Deserialize)]
struct FriendGroupRequest { id: Option<i64>, name: Option<String> }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FriendPreferenceRequest { friend_id: String, note: String, group_id: Option<i64> }

async fn save_friend_status(State(app): State<App>, headers: HeaderMap, body: Result<Json<FriendStatusRequest>, JsonRejection>) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    let body = json_body(body)?;
    app.store.set_friend_status(user.id, &body.status, &body.message).await?;
    Ok(Json(app.store.friend_overview(user.id).await?))
}
async fn save_friend_group(State(app): State<App>, headers: HeaderMap, body: Result<Json<FriendGroupRequest>, JsonRejection>) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    let body = json_body(body)?;
    app.store.save_friend_group(user.id, body.id, body.name.as_deref()).await?;
    Ok(Json(app.store.friend_overview(user.id).await?))
}
async fn save_friend_preference(State(app): State<App>, headers: HeaderMap, body: Result<Json<FriendPreferenceRequest>, JsonRejection>) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    let body = json_body(body)?;
    app.store.save_friend_preference(user.id, friend_id(&body.friend_id)?, &body.note, body.group_id).await?;
    Ok(Json(app.store.friend_overview(user.id).await?))
}
'''
p.write_text(s,encoding='utf-8')
