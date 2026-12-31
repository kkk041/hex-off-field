use std::sync::Arc;
mod email;
mod room_rules;
pub(crate) async fn check_smtp() -> Result<(), Box<dyn std::error::Error>> {
    if !email::transport()?.test_connection().await? {
        return Err("SMTP connection failed".into());
    }
    println!("SMTP login OK");
    Ok(())
}

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, Request, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;

use crate::{
    collector::{
        CollectorStatus, Gameflow, Identity, IdentityResult, LcuStatus, PairScope, PendingRoom,
        valid_riot_id,
    },
    draft::{BindingResponse, CardAction, DraftError, StartDraft},
    history::{GameKey, HistoryMatch, MatchDetail, Summary, valid_key},
    match_review::ReviewRequest,
    matches::{
        MatchHistoryDetail, MatchHistoryPage, MatchReport, ReportReceipt, RoomGameDetail,
        RoomGameSummary, RoomGamesPage, SIMULATION_PLATFORM,
    },
    simulation::SimulateMatch,
    store::{
        self, FriendOverview, FriendUser, PublicUser, ROOM_CODE_CHARS, Room, Store, StoreError,
        User,
    },
};

const COOKIE: &str = "tongzhuo_session";
const TAB_HEADER: &str = "x-bridge-tab";
const SESSION_SECONDS: i64 = 7 * 24 * 60 * 60;
const INVITATION_MS: i64 = 5 * 60 * 1000;
const EMPTY_HASH: &str = concat!(
    "00000000000000000000000000000000:",
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000000"
);

#[derive(Clone)]
struct App {
    store: Store,
    secure_cookie: bool,
    simulation_enabled: bool,
    password_jobs: Arc<Semaphore>,
    security: crate::security::Config,
    limits: crate::security::Limits,
    mail: Arc<email::Mail>,
    desktop_release: Option<Arc<crate::desktop_updates::DesktopRelease>>,
}

#[derive(Serialize)]
struct Snapshot {
    user: Option<PublicUser>,
    room: Option<Room>,
    #[serde(rename = "hasIncomingFriendRequests")]
    has_incoming_friend_requests: bool,
    #[serde(rename = "roomInvitations")]
    room_invitations: Vec<crate::room_invites::RoomInvitation>,
    #[serde(rename = "collectorStatus")]
    collector_status: Option<CollectorStatus>,
    #[serde(rename = "simulationEnabled")]
    simulation_enabled: bool,
    #[serde(rename = "registrationRequiresInvite")]
    registration_requires_invite: bool,
}

#[derive(Serialize)]
struct ApiError {
    #[serde(rename = "retryAfter", skip_serializing_if = "Option::is_none")]
    retry_after: Option<u64>,
    #[serde(skip)]
    status: StatusCode,
    message: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<&'static str>,
}

type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    fn new(status: StatusCode, message: &'static str) -> Self {
        Self {
            status,
            message,
            code: None,
            retry_after: None,
        }
    }

    fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "请登录后再操作。")
    }

    fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "服务器暂时无法完成操作，请重试。",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self)).into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::EmailTaken => Self::new(StatusCode::CONFLICT, "此邮箱已绑定其他账号。"),
            StoreError::UsernameTaken => {
                Self::new(StatusCode::CONFLICT, "这个账号已被注册，请换一个账号。")
            }
            StoreError::InvalidRegistrationInvite => Self::new(
                StatusCode::FORBIDDEN,
                "邀请码无效、已用过或已过期。请换一个，或留空注册。",
            ),
            StoreError::RiotIdTaken => Self {
                status: StatusCode::CONFLICT,
                message: "房间里已有队友使用这个游戏账号，请到个人中心选择其他账号。",
                code: Some("ROOM_GAME_ACCOUNT_CONFLICT"),
                retry_after: None,
            },
            StoreError::RoomInviteForbidden => {
                Self::new(StatusCode::FORBIDDEN, "先加为好友，再邀请一起开黑。")
            }
            StoreError::RoomInviteExpired => {
                Self::new(StatusCode::CONFLICT, "邀请已失效，请让好友重新邀请。")
            }
            StoreError::RoomInviteAlreadyJoined => {
                Self::new(StatusCode::CONFLICT, "这位好友已经在房间里了。")
            }
            StoreError::InvalidFriendSettings => Self::new(
                StatusCode::BAD_REQUEST,
                "请检查状态、备注或分组名称，分组最多 20 个且名称不能重复。",
            ),
            StoreError::FriendNotFound => Self::new(StatusCode::NOT_FOUND, "没有找到这个用户。"),
            StoreError::FriendSelf => Self::new(StatusCode::BAD_REQUEST, "不能添加自己为好友。"),
            StoreError::FriendRelationshipExists => Self::new(
                StatusCode::CONFLICT,
                "你们已经是好友，或已有一条好友申请待处理。",
            ),
            StoreError::FriendRequestMissing => {
                Self::new(StatusCode::CONFLICT, "这条好友申请已经处理，请刷新后再看。")
            }
            StoreError::SessionExpired => Self::unauthorized(),
            StoreError::AlreadyInRoom => {
                Self::new(StatusCode::CONFLICT, "请先离开当前房间，再加入其他房间。")
            }
            StoreError::RoomMissing => {
                Self::new(StatusCode::NOT_FOUND, "找不到这个房间，请核对房间码。")
            }
            StoreError::RoomFull => Self::new(StatusCode::CONFLICT, "对战席已满，可以继续观战。"),
            StoreError::NotSpectating => Self::new(StatusCode::CONFLICT, "你已不在观战席。"),
            StoreError::OwnerCannotSpectate => {
                Self::new(StatusCode::CONFLICT, "请先转让房主，再进入观战席。")
            }
            StoreError::RoomOwnerOnly => {
                Self::new(StatusCode::FORBIDDEN, "只有房主可以管理房间成员。")
            }
            StoreError::InvalidTransferTarget => Self::new(
                StatusCode::CONFLICT,
                "只能将房主转让给本房间对战席的其他队员。",
            ),
            StoreError::InvalidKickTarget => {
                Self::new(StatusCode::CONFLICT, "该成员已离开房间，或你选择了自己。")
            }
            StoreError::CollectorUnauthorized => Self::new(
                StatusCode::UNAUTHORIZED,
                "配对码已失效，或采集器需要重新配对。",
            ),
            StoreError::CollectorForbidden => Self::new(
                StatusCode::FORBIDDEN,
                "请确认采集器已连接，且使用桌面版的队员和房间队友在同一场对局中。",
            ),
            StoreError::CollectorStandby => Self::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "房间已有队友同步战绩，当前采集器正在待命。",
            ),
            StoreError::IdentityChanged => Self::new(
                StatusCode::CONFLICT,
                "当前登录的游戏账号与个人中心选择的账号不同，请添加并选择正在使用的账号。",
            ),
            StoreError::InvalidMatch => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "对局详情里没有当前房主的 LCU PUUID。",
            ),
            StoreError::SimulationForbidden => {
                Self::new(StatusCode::FORBIDDEN, "由房主模拟本局赛果。")
            }
            StoreError::InvalidSimulationRoster => Self::new(
                StatusCode::CONFLICT,
                "房间人数变了，请按空位重新选择模拟队友人数。",
            ),
            StoreError::ReviewForbidden => {
                Self::new(StatusCode::FORBIDDEN, "只有房主可以确认挑战结果。")
            }
            StoreError::ReviewClosed => {
                Self::new(StatusCode::CONFLICT, "这张牌已经确认，或无需确认。")
            }
            StoreError::ClaimForbidden => Self::new(
                StatusCode::FORBIDDEN,
                "只有本局同队参赛的房间队友可以投票。",
            ),
            StoreError::ClaimClosed => {
                Self::new(StatusCode::CONFLICT, "你已经投票，或本局投票已经结束。")
            }
            StoreError::ReactionClosed => Self::new(
                StatusCode::CONFLICT,
                "只能与仍在房间且参加了最近一局的队友互动。",
            ),
            StoreError::ReactionCooldown => {
                Self::new(StatusCode::TOO_MANY_REQUESTS, "互动太快了，稍等两秒。")
            }
            StoreError::Draft(error) => {
                let code = match &error {
                    DraftError::GameStarted | DraftError::TargetPickRetry => {
                        Some("targetSelectionClosed")
                    }
                    _ => None,
                };
                let (status, message) = match error {
                    DraftError::OwnerOnly => (StatusCode::FORBIDDEN, "由房主发起选牌。"),
                    DraftError::NotDealt => (StatusCode::FORBIDDEN, "你将在下一轮收到牌。"),
                    DraftError::PartyUnavailable => (
                        StatusCode::CONFLICT,
                        "还没同步到 LOL 队伍名单，进队后稍等一下。",
                    ),
                    DraftError::Active => (StatusCode::CONFLICT, "本轮选牌还未结束。"),
                    DraftError::Stale => (StatusCode::CONFLICT, "牌面已更新，请查看当前牌。"),
                    DraftError::Closed => (StatusCode::CONFLICT, "本轮选择已经锁定。"),
                    DraftError::InviteTooLate => (
                        StatusCode::CONFLICT,
                        "剩余时间不足以再次发送邀请，请先选择其他海克斯。",
                    ),
                    DraftError::InvitePending => (StatusCode::CONFLICT, "已有绑定邀请在等回应。"),
                    DraftError::InviteUnavailable => (StatusCode::CONFLICT, "这条绑定邀请已失效。"),
                    DraftError::InviteRecipientOnly => {
                        (StatusCode::FORBIDDEN, "请由收到邀请的队友回应。")
                    }
                    DraftError::Refreshed => (StatusCode::CONFLICT, "这张牌已经刷新过了。"),
                    DraftError::FixedSlot => (StatusCode::CONFLICT, "趣味牌不能刷新。"),
                    DraftError::InvalidSlot => (StatusCode::BAD_REQUEST, "请选择有效的牌位。"),
                    DraftError::InvalidPrediction => {
                        (StatusCode::BAD_REQUEST, "请填写有效的非负整数伤害预估。")
                    }
                    DraftError::InvalidTarget => {
                        (StatusCode::BAD_REQUEST, "请选本轮一起抽牌的队友。")
                    }
                    DraftError::CatalogSmall => (
                        StatusCode::CONFLICT,
                        "可用牌不足。每轮需至少 6 张非唯一增伤牌，并为每位玩家提供 1 张可用趣味牌。",
                    ),
                    DraftError::UniqueTaken => (
                        StatusCode::CONFLICT,
                        "这张全房唯一海克斯已被选中，请查看当前牌面。",
                    ),
                    DraftError::GameStarted => (
                        StatusCode::CONFLICT,
                        "对局已经开始，请改选一张无需指定目标的海克斯。",
                    ),
                    DraftError::TargetPickRetry => (
                        StatusCode::CONFLICT,
                        "对局已经开始，已留出 30 秒改选，请选一张无需指定目标的海克斯。",
                    ),
                };
                Self {
                    status,
                    message,
                    code,
                    retry_after: None,
                }
            }
            StoreError::Database(error) => {
                eprintln!("SQLite 操作失败: {error}");
                Self::internal()
            }
        }
    }
}

fn json_body<T>(body: Result<Json<T>, JsonRejection>) -> ApiResult<T> {
    body.map(|Json(body)| body)
        .map_err(|error| match error.status() {
            StatusCode::UNSUPPORTED_MEDIA_TYPE => {
                ApiError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, "请求必须使用 JSON。")
            }
            StatusCode::PAYLOAD_TOO_LARGE => {
                ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "请求内容过长。")
            }
            _ => ApiError::new(StatusCode::BAD_REQUEST, "请求格式错误。"),
        })
}

#[cfg(test)]
pub fn router(store: Store, secure_cookie: bool, simulation_enabled: bool) -> Router {
    configured_router(store, secure_cookie, simulation_enabled, Default::default())
}
#[cfg(test)]
pub(crate) fn configured_router(
    store: Store,
    secure_cookie: bool,
    simulation_enabled: bool,
    security: crate::security::Config,
) -> Router {
    router_with_release(store, secure_cookie, simulation_enabled, security, None)
}

pub(crate) fn router_with_release(
    store: Store,
    secure_cookie: bool,
    simulation_enabled: bool,
    security: crate::security::Config,
    release: Option<crate::desktop_updates::DesktopRelease>,
) -> Router {
    let app = App {
        store,
        secure_cookie,
        simulation_enabled,
        password_jobs: Arc::new(Semaphore::new(4)),
        security,
        limits: Default::default(),
        mail: Default::default(),
        desktop_release: release.map(Arc::new),
    };
    let api = Router::new()
        .route("/state", get(state))
        .route("/desktop/update", get(desktop_release))
        .route("/updates", get(site_updates))
        .route("/cards", get(cards))
        .route("/profile/analytics", get(profile_analytics))
        .route("/profile/appearance", post(save_appearance))
        .route(
            "/profile/details",
            post(save_profile).layer(DefaultBodyLimit::max(325 * 1024)),
        )
        .route("/profile/avatar/{id}/{version}", get(profile_avatar))
        .route("/friends", get(friends))
        .route("/presence", post(presence))
        .route("/friends/search", get(search_friends))
        .route("/friends/request", post(request_friend))
        .route("/friends/respond", post(respond_friend))
        .route("/friends/remove", post(remove_friend))
        .route("/friends/status", post(save_friend_status))
        .route("/friends/groups", post(save_friend_group))
        .route("/friends/preferences", post(save_friend_preference))
        .route("/admin/analytics", get(admin_analytics))
        .route("/admin/analytics/options", get(analytics_options))
        .route("/admin", get(admin_overview))
        .route("/admin/users", get(admin_users))
        .route(
            "/admin/registration-invites",
            post(create_registration_invite),
        )
        .route("/admin/users/{id}/permission", post(admin_permission))
        .route("/admin/users/{id}/healing-card", post(admin_healing_card))
        .route(
            "/admin/users/{id}",
            get(admin_account_detail).post(admin_account),
        )
        .route("/admin/games", get(admin_games))
        .route("/admin/games/{room}/{platform}/{game}", get(admin_game))
        .route("/admin/cards", post(admin_card))
        .route(
            "/admin/cities/{city}",
            get(admin_city).post(save_admin_city),
        )
        .route("/admin/cards/{id}/enable", post(enable_admin_card))
        .route("/auth/register", post(register))
        .route("/auth/email-code", post(email::send_code))
        .route("/auth/password", post(email::password))
        .route("/profile/email", get(email::status).post(email::bind))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/profile/riot-id", post(bind_riot))
        .route("/profile/game-account", post(select_game_account))
        .route("/profile/game-account/delete", post(delete_game_account))
        .route("/collector/pair-code", post(create_pairing))
        .route("/collector/auto-pair-code", post(create_auto_pairing))
        .route("/collector/revoke", post(revoke_collector))
        .route("/collector/pair", post(pair_collector))
        .route("/collector/heartbeat", post(collector_heartbeat))
        .route("/collector/sync", post(collector_sync))
        .route("/collector/history", get(history_keys))
        .route("/history", get(history))
        .route("/history/page", get(history_page))
        .route("/history/{platform}/{game_id}", get(history_detail))
        .route("/matches/page", get(match_history_page))
        .route("/matches/{platform}/{game_id}", get(match_history_detail))
        .route("/collector/pending", get(pending_identities))
        .route("/collector/identity", post(resolve_identity))
        .route("/rooms", post(create_room))
        .route("/rooms/join", post(join_room))
        .route("/rooms/seat", post(take_room_seat))
        .route("/rooms/spectate", post(move_to_spectators))
        .route("/rooms/transfer-owner", post(transfer_owner))
        .route("/rooms/invite", post(invite_to_room))
        .route("/rooms/invitations/respond", post(respond_room_invitation))
        .route("/rooms/leave", post(leave_room))
        .route("/rooms/kick", post(kick_member))
        .route("/rooms/matches", get(room_games))
        .route("/rooms/matches/page", get(room_games_page))
        .route(
            "/rooms/matches/{platform}/{game_id}",
            get(room_game).post(review_room_game),
        )
        .route(
            "/rooms/matches/{platform}/{game_id}/claim-vote",
            post(claim_vote),
        )
        .route(
            "/rooms/matches/{platform}/{game_id}/reactions",
            post(send_reaction),
        )
        .route("/rooms/draft/start", post(start_draft))
        .route("/rooms/rules", get(room_rules::load).post(room_rules::save))
        .route("/rooms/cities/perfect-farewell", post(enable_farewell))
        .route("/rooms/draft/refresh", post(refresh_card))
        .route("/rooms/draft/pick", post(pick_card))
        .route("/rooms/draft/adventure", post(adventure_action))
        .route("/rooms/draft/binding", post(respond_to_binding));
    let api = if simulation_enabled {
        api.route("/rooms/matches/simulate", post(simulate_match))
    } else {
        api
    };
    let api = api
        .fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, "接口不存在。") })
        .layer(DefaultBodyLimit::max(4096))
        .route(
            "/collector/history",
            post(save_history).layer(DefaultBodyLimit::max(128 * 1024)),
        )
        .route(
            "/match/report",
            post(report_match).layer(DefaultBodyLimit::max(128 * 1024)),
        )
        .layer(middleware::from_fn_with_state(app.clone(), api_headers))
        .with_state(app);
    Router::new().nest("/api", api)
}

async fn api_headers(State(app): State<App>, req: Request, next: Next) -> Response {
    let blocked_version = req.uri().path() != "/desktop/update"
        && req
            .headers()
            .get("x-hexofffield-client")
            .is_some_and(|value| value == "desktop")
        && app.desktop_release.as_ref().is_some_and(|release| {
            release.requires_update(
                req.headers()
                    .get("x-hexofffield-version")
                    .and_then(|value| value.to_str().ok()),
            )
        });
    let mut response = if blocked_version {
        (StatusCode::UPGRADE_REQUIRED, Json(serde_json::json!({
            "code": "DESKTOP_UPDATE_REQUIRED", "message": "当前桌面版本已停止支持，请更新后继续使用。"
        }))).into_response()
    } else if req.method() == Method::POST
        && !crate::security::allowed_origin(req.headers(), &app.security, req.uri().path())
    {
        ApiError::new(StatusCode::FORBIDDEN, "请从同桌页面发起操作。").into_response()
    } else if app.secure_cookie && !app.limits.request_allowed(&req, app.security.trust_proxy) {
        let mut error = ApiError::new(StatusCode::TOO_MANY_REQUESTS, "操作太频繁，请稍后再试。");
        if req.uri().path().ends_with("/auth/email-code") {
            error.message = "当前网络每 10 分钟最多请求 10 次验证码，请等倒计时结束。";
            error.retry_after = Some(app.limits.email_wait(&req, app.security.trust_proxy));
        }
        let retry = error.retry_after.unwrap_or(300);
        let mut response = error.into_response();
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from(retry));
        response
    } else {
        next.run(req).await
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn desktop_release(State(app): State<App>) -> Response {
    match app.desktop_release {
        Some(release) => Json(&*release).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

fn session_cookie_name(headers: &HeaderMap) -> ApiResult<String> {
    match headers.get(TAB_HEADER) {
        None => Ok(COOKIE.to_owned()),
        Some(header) => header
            .to_str()
            .ok()
            .filter(|tab| valid_secret(tab, 32))
            .map(|tab| format!("{COOKIE}_{tab}"))
            .ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "请刷新当前网页再试。")),
    }
}

fn session_hash(headers: &HeaderMap) -> Option<String> {
    let cookie_name = session_cookie_name(headers).ok()?;
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find(|(name, token)| {
            *name == cookie_name
                && token.len() == 64
                && token
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .map(|(_, token)| hash_token(token))
}

fn session_cookie(app: &App, name: &str, value: &str, max_age: i64) -> String {
    let secure = if app.secure_cookie { "; Secure" } else { "" };
    let path = if name == COOKIE { "/" } else { "/api" };
    format!("{name}={value}; Path={path}; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}")
}

async fn snapshot(app: &App, user: Option<User>) -> ApiResult<Json<Snapshot>> {
    let mut public_user = user.as_ref().map(User::public);
    if let Some(user) = &mut public_user {
        user.game_accounts = app.store.game_accounts(user.id).await?;
    }
    let (room, collector_status) = match &user {
        Some(user) => (
            app.store.room_for(user.id).await?,
            Some(app.store.collector_status(user.id).await?),
        ),
        _ => (None, None),
    };
    let room_invitations = match &user {
        Some(user) => app.store.room_invitations(user.id).await?,
        None => vec![],
    };
    let has_incoming_friend_requests = match &user {
        Some(user) => app.store.has_incoming_friend_requests(user.id).await?,
        None => false,
    };
    Ok(Json(Snapshot {
        has_incoming_friend_requests,
        room_invitations,
        user: public_user,
        room,
        collector_status,
        simulation_enabled: app.simulation_enabled,
        registration_requires_invite: false,
    }))
}

async fn sign_in(
    app: &App,
    cookie_name: &str,
    user_id: i64,
    verified_hash: &str,
    status: StatusCode,
) -> ApiResult<Response> {
    let token = hex::encode(rand::random::<[u8; 32]>());
    let token_hash = hash_token(&token);
    app.store
        .add_verified_session(
            &token_hash,
            user_id,
            store::now() + SESSION_SECONDS * 1000,
            Some(verified_hash),
        )
        .await?;
    let user = app.store.session_user(Some(&token_hash)).await?;
    Ok((
        status,
        [(
            header::SET_COOKIE,
            session_cookie(app, cookie_name, &token, SESSION_SECONDS),
        )],
        snapshot(app, user).await?,
    )
        .into_response())
}

async fn require_user(app: &App, headers: &HeaderMap) -> ApiResult<User> {
    let hash = session_hash(headers);
    app.store
        .session_user(hash.as_deref())
        .await?
        .ok_or_else(ApiError::unauthorized)
}

async fn site_updates(
    State(app): State<App>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    require_user(&app, &headers).await?;
    let entries: serde_json::Value = serde_json::from_str(include_str!("site_updates.json"))
        .expect("valid bundled site announcements");
    Ok(Json(entries))
}

async fn state(State(app): State<App>, headers: HeaderMap) -> ApiResult<Json<Snapshot>> {
    let hash = session_hash(&headers);
    let user = app.store.session_user(hash.as_deref()).await?;
    snapshot(&app, user).await
}

#[derive(Deserialize)]
struct Credentials {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    nickname: String,
    #[serde(default, rename = "inviteCode")]
    invite_code: String,
    #[serde(default)]
    email: String,
    #[serde(default, rename = "emailCode")]
    email_code: String,
    #[serde(default, rename = "riotId")]
    riot_id: String,
}

fn valid_username(username: &str) -> bool {
    (3..=24).contains(&username.len())
        && username
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn invalid_login() -> ApiError {
    ApiError::new(StatusCode::UNAUTHORIZED, "账号或密码错误。")
}

async fn derive_password(app: &App, password: String, salt: String) -> ApiResult<[u8; 64]> {
    let permit =
        app.password_jobs.clone().try_acquire_owned().map_err(|_| {
            ApiError::new(StatusCode::TOO_MANY_REQUESTS, "登录服务繁忙，请稍后重试。")
        })?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let mut derived = [0; 64];
        // Node.js crypto.scrypt defaults, including the ASCII hex salt used in existing rows.
        let params = scrypt::Params::new(14, 8, 1, 64).map_err(|_| ApiError::internal())?;
        scrypt::scrypt(password.as_bytes(), salt.as_bytes(), &params, &mut derived)
            .map_err(|_| ApiError::internal())?;
        Ok(derived)
    })
    .await
    .map_err(|_| ApiError::internal())?
}

async fn register(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<Credentials>, JsonRejection>,
) -> ApiResult<Response> {
    let cookie_name = session_cookie_name(&headers)?;
    let Credentials {
        username,
        password,
        nickname,
        invite_code,
        email,
        email_code,
        riot_id,
    } = json_body(body)?;
    let username = username.trim().to_ascii_lowercase();
    let nickname = nickname.trim();
    if !valid_username(&username) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "账号需为 3–24 位字母、数字或下划线。",
        ));
    }
    if !(1..=20).contains(&nickname.chars().count())
        || nickname
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "请输入 1–20 个字符的昵称。",
        ));
    }
    if !(8..=128).contains(&password.encode_utf16().count()) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "密码需为 8–128 个字符。",
        ));
    }

    let code = invite_code.trim();
    let invite_hash = if !code.is_empty() {
        if code.len() != 6 || !code.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(StoreError::InvalidRegistrationInvite.into());
        }
        let hash = hash_token(code);
        if !app.store.registration_invite_active(&hash).await? {
            return Err(StoreError::InvalidRegistrationInvite.into());
        }
        Some(hash)
    } else {
        None
    };
    let game = if riot_id.trim().is_empty() {
        None
    } else {
        Some(
            riot_id
                .trim()
                .split_once('#')
                .map(|(n, t)| (n.trim(), t.trim()))
                .filter(|(n, t)| valid_riot_id(n, t))
                .ok_or_else(|| {
                    ApiError::new(StatusCode::BAD_REQUEST, "游戏 ID 请填写 昵称#TAG，或留空。")
                })?,
        )
    };
    let address = email::address(&email)?;
    app.mail
        .verify(email::Purpose::Register, None, &address, &email_code)?;
    let password_hash = email::new_hash(&app, password).await?;
    let user = app
        .store
        .register_account(
            &username,
            nickname,
            &password_hash,
            invite_hash.as_deref(),
            Some(&address),
            game,
        )
        .await?;
    sign_in(
        &app,
        &cookie_name,
        user.id,
        &password_hash,
        StatusCode::CREATED,
    )
    .await
}

async fn login(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<Credentials>, JsonRejection>,
) -> ApiResult<Response> {
    let cookie_name = session_cookie_name(&headers)?;
    let Credentials {
        username, password, ..
    } = json_body(body)?;
    let username = username.trim().to_ascii_lowercase();
    if !valid_username(&username) || password.is_empty() || password.encode_utf16().count() > 128 {
        return Err(invalid_login());
    }

    let record = app.store.password_hash(&username).await?;
    let stored = record.as_ref().map_or(EMPTY_HASH, |(_, hash)| hash);
    let (salt, expected) = stored.split_once(':').ok_or_else(ApiError::internal)?;
    let mut expected_bytes = [0; 64];
    hex::decode_to_slice(expected, &mut expected_bytes).map_err(|_| ApiError::internal())?;
    let actual = derive_password(&app, password, salt.into()).await?;
    if !bool::from(actual.ct_eq(&expected_bytes)) {
        return Err(invalid_login());
    }
    let (user_id, hash) = record.ok_or_else(invalid_login)?;
    sign_in(&app, &cookie_name, user_id, &hash, StatusCode::OK).await
}

async fn logout(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<serde::de::IgnoredAny>, JsonRejection>,
) -> ApiResult<Response> {
    json_body(body)?;
    let cookie_name = session_cookie_name(&headers)?;
    let hash = session_hash(&headers);
    app.store.delete_session(hash.as_deref()).await?;
    Ok((
        [(
            header::SET_COOKIE,
            session_cookie(&app, &cookie_name, "", 0),
        )],
        snapshot(&app, None).await?,
    )
        .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BindRequest {
    riot_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileEdit {
    nickname: String,
    avatar_png: Option<String>,
}

async fn save_profile(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<ProfileEdit>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    let edit = json_body(body)?;
    let nickname = edit.nickname.trim();
    if !(1..=20).contains(&nickname.chars().count()) || nickname.chars().any(char::is_control) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "昵称需要 1～20 个字符。",
        ));
    }
    let invalid_avatar =
        || ApiError::new(StatusCode::BAD_REQUEST, "头像格式无效，请重新选择图片。");
    let avatar = if let Some(png) = edit.avatar_png {
        if png.len() > 320 * 1024 {
            return Err(invalid_avatar());
        }
        let bytes = hex::decode(png).map_err(|_| invalid_avatar())?;
        if bytes.len() < 45
            || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
            || !bytes.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")
            || !(1..=192).contains(&u32::from_be_bytes(bytes[16..20].try_into().unwrap()))
            || !(1..=192).contains(&u32::from_be_bytes(bytes[20..24].try_into().unwrap()))
        {
            return Err(invalid_avatar());
        }
        Some(bytes)
    } else {
        None
    };
    let user = sqlx::query_as(
        "UPDATE users SET nickname=?, avatar_blob=COALESCE(?,avatar_blob),
         avatar_updated_at=CASE WHEN ? THEN MAX(?, COALESCE(avatar_updated_at,0)+1) ELSE avatar_updated_at END
         WHERE id=? AND disabled=0 RETURNING *",
    ).bind(nickname).bind(&avatar).bind(avatar.is_some()).bind(crate::store::now()).bind(user.id)
        .fetch_one(&app.store.0).await.map_err(StoreError::from)?;
    snapshot(&app, Some(user)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
enum LowestDamageEffect {
    Simple,
    Chains,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AppearanceEdit {
    lowest_damage_effect: LowestDamageEffect,
}

async fn save_appearance(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<AppearanceEdit>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    let effect = match json_body(body)?.lowest_damage_effect {
        LowestDamageEffect::Simple => "simple",
        LowestDamageEffect::Chains => "chains",
    };
    let user = sqlx::query_as(
        "UPDATE users SET lowest_damage_effect=? WHERE id=? AND disabled=0 RETURNING *",
    )
    .bind(effect)
    .bind(user.id)
    .fetch_one(&app.store.0)
    .await
    .map_err(StoreError::from)?;
    snapshot(&app, Some(user)).await
}

async fn profile_avatar(
    State(app): State<App>,
    headers: HeaderMap,
    Path((id, version)): Path<(i64, i64)>,
) -> ApiResult<Response> {
    require_user(&app, &headers).await?;
    let bytes: Vec<u8> = sqlx::query_scalar(
        "SELECT avatar_blob FROM users WHERE id=? AND avatar_updated_at=? AND disabled=0",
    )
    .bind(id)
    .bind(version)
    .fetch_optional(&app.store.0)
    .await
    .map_err(StoreError::from)?
    .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "头像不存在。"))?;
    Ok((
        [
            ("Content-Type", "image/png"),
            ("Cache-Control", "private, max-age=86400, immutable"),
            ("X-Content-Type-Options", "nosniff"),
        ],
        bytes,
    )
        .into_response())
}

#[derive(Deserialize)]
struct FriendSearch {
    #[serde(default)]
    q: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FriendTarget {
    friend_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FriendResponse {
    friend_id: String,
    accept: bool,
}

fn friend_id(value: &str) -> ApiResult<i64> {
    value
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|id| *id >= 0)
        .ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "好友 ID 格式不正确。"))
}

async fn friends(State(app): State<App>, headers: HeaderMap) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    Ok(Json(app.store.friend_overview(user.id).await?))
}

async fn search_friends(
    State(app): State<App>,
    headers: HeaderMap,
    Query(search): Query<FriendSearch>,
) -> ApiResult<Json<Vec<FriendUser>>> {
    let user = require_user(&app, &headers).await?;
    let query = search.q.trim();
    if query.is_empty() || query.chars().count() > 40 || query.chars().any(char::is_control) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "请输入好友 ID 或网站昵称。",
        ));
    }
    Ok(Json(app.store.search_friends(user.id, query).await?))
}

async fn request_friend(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<FriendTarget>, JsonRejection>,
) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    let target = friend_id(&json_body(body)?.friend_id)?;
    Ok(Json(app.store.request_friend(user.id, target).await?))
}

async fn respond_friend(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<FriendResponse>, JsonRejection>,
) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    let response = json_body(body)?;
    let target = friend_id(&response.friend_id)?;
    Ok(Json(
        app.store
            .respond_friend(user.id, target, response.accept)
            .await?,
    ))
}

async fn remove_friend(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<FriendTarget>, JsonRejection>,
) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    let target = friend_id(&json_body(body)?.friend_id)?;
    Ok(Json(app.store.remove_friend(user.id, target).await?))
}

async fn bind_riot(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<BindRequest>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let token_hash = session_hash(&headers).ok_or_else(ApiError::unauthorized)?;

    let BindRequest { riot_id } = json_body(body)?;
    let invalid_id = || {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            "请输入完整的 Riot ID，格式为 昵称#TAG。",
        )
    };
    let (name, tag) = riot_id.trim().split_once('#').ok_or_else(invalid_id)?;
    let (name, tag) = (name.trim(), tag.trim());
    if !valid_riot_id(name, tag) {
        return Err(invalid_id());
    }

    let user = app.store.request_identity(&token_hash, name, tag).await?;
    snapshot(&app, Some(user)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SelectGameAccount {
    account_id: i64,
}

async fn select_game_account(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<SelectGameAccount>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    app.store
        .select_game_account(user.id, json_body(body)?.account_id)
        .await?;
    state(State(app), headers).await
}

async fn delete_game_account(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<SelectGameAccount>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    app.store
        .delete_game_account(user.id, json_body(body)?.account_id)
        .await?;
    state(State(app), headers).await
}

async fn create_room(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<serde::de::IgnoredAny>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    json_body(body)?;
    let user = require_user(&app, &headers).await?;
    app.store.create_room(user.id).await?;
    snapshot(&app, Some(user)).await
}

#[derive(Deserialize)]
struct JoinRequest {
    code: String,
}

async fn join_room(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<JoinRequest>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    let code = json_body(body)?.code.trim().to_ascii_uppercase();
    if code.len() != 6 || !code.bytes().all(|b| ROOM_CODE_CHARS.contains(&b)) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "请输入有效的 6 位房间码。",
        ));
    }
    app.store.join_room(user.id, &code).await?;
    snapshot(&app, Some(user)).await
}

async fn take_room_seat(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<JoinRequest>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    app.store
        .take_room_seat(user.id, &json_body(body)?.code)
        .await?;
    snapshot(&app, Some(user)).await
}

async fn move_to_spectators(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<JoinRequest>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    app.store
        .move_to_spectators(user.id, &json_body(body)?.code)
        .await?;
    snapshot(&app, Some(user)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoomMemberRequest {
    room_code: String,
    user_id: i64,
}

async fn transfer_owner(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<RoomMemberRequest>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    let request = json_body(body)?;
    app.store
        .transfer_owner(user.id, &request.room_code, request.user_id)
        .await?;
    snapshot(&app, Some(user)).await
}

async fn kick_member(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<RoomMemberRequest>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    let request = json_body(body)?;
    app.store
        .kick_member(user.id, &request.room_code, request.user_id)
        .await?;
    snapshot(&app, Some(user)).await
}

async fn leave_room(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<serde::de::IgnoredAny>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    json_body(body)?;
    let user = require_user(&app, &headers).await?;
    app.store.leave_room(user.id).await?;
    snapshot(&app, Some(user)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FarewellRequest {
    room_code: String,
    confirmed: bool,
}

async fn enable_farewell(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<FarewellRequest>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    let request = json_body(body)?;
    if !request.confirmed {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "请先确认开启完美谢幕。",
        ));
    }
    app.store
        .enable_farewell(user.id, &request.room_code)
        .await?;
    snapshot(&app, Some(user)).await
}

async fn start_draft(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<StartDraft>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let request = json_body(body)?;
    let user = require_user(&app, &headers).await?;
    if request.simulation && !app.simulation_enabled {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "当前网站未开放模拟选牌。",
        ));
    }
    match app.store.start_draft(user.id, request).await {
        Err(StoreError::Draft(DraftError::GameStarted)) => {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "对局已经开始，请在下一局开打前发牌。",
            ));
        }
        result => result?,
    }
    snapshot(&app, Some(user)).await
}

async fn refresh_card(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<CardAction>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let request = json_body(body)?;
    let user = require_user(&app, &headers).await?;
    app.store.update_draft(user.id, request, false).await?;
    snapshot(&app, Some(user)).await
}

async fn adventure_action(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<crate::adventure::Action>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    app.store
        .adventure_action(user.id, json_body(body)?)
        .await?;
    snapshot(&app, Some(user)).await
}

async fn pick_card(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<CardAction>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let request = json_body(body)?;
    let user = require_user(&app, &headers).await?;
    app.store.update_draft(user.id, request, true).await?;
    snapshot(&app, Some(user)).await
}

async fn respond_to_binding(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<BindingResponse>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let request = json_body(body)?;
    let user = require_user(&app, &headers).await?;
    app.store.respond_to_binding(user.id, request).await?;
    snapshot(&app, Some(user)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PairCode {
    code: String,
    expires_at: i64,
}

async fn create_pairing(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<serde::de::IgnoredAny>, JsonRejection>,
) -> ApiResult<Json<PairCode>> {
    json_body(body)?;
    let user = require_user(&app, &headers).await?;
    let code = hex::encode(rand::random::<[u8; 16]>());
    let expires_at = store::now() + 5 * 60 * 1000;
    app.store
        .create_pairing(user.id, &hash_token(&code), expires_at, PairScope::Manual)
        .await?;
    Ok(Json(PairCode { code, expires_at }))
}

#[derive(Deserialize)]
struct AutomaticPairing {
    #[serde(default)]
    history: bool,
    #[serde(default)]
    desktop: bool,
}

async fn create_auto_pairing(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<AutomaticPairing>, JsonRejection>,
) -> ApiResult<Json<PairCode>> {
    let requested = json_body(body)?;
    let scope = if requested.desktop {
        PairScope::Desktop
    } else if requested.history {
        PairScope::History
    } else {
        PairScope::Room
    };
    let user = require_user(&app, &headers).await?;
    let code = hex::encode(rand::random::<[u8; 16]>());
    let expires_at = store::now() + 30_000;
    app.store
        .create_pairing(user.id, &hash_token(&code), expires_at, scope)
        .await?;
    Ok(Json(PairCode { code, expires_at }))
}

async fn revoke_collector(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<serde::de::IgnoredAny>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    json_body(body)?;
    let user = require_user(&app, &headers).await?;
    app.store.revoke_collector(user.id).await?;
    snapshot(&app, Some(user)).await
}

#[derive(Deserialize)]
struct PairRequest {
    code: String,
    identity: Identity,
    #[serde(default)]
    coordinated: bool,
}

#[derive(Serialize)]
struct CollectorToken {
    token: String,
}

fn valid_secret(value: &str, chars: usize) -> bool {
    value.len() == chars
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn collector_hash(headers: &HeaderMap) -> ApiResult<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .filter(|token| valid_secret(token, 64))
        .map(hash_token)
        .ok_or_else(|| StoreError::CollectorUnauthorized.into())
}

#[derive(Deserialize)]
struct Heartbeat {
    status: LcuStatus,
    gameflow: Option<Gameflow>,
    identity: Option<Identity>,
}

async fn collector_heartbeat(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<Heartbeat>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let hash = collector_hash(&headers)?;
    let body = json_body(body)?;
    validate_heartbeat(&body)?;
    app.store
        .collector_heartbeat_with_identity(&hash, body.status, body.gameflow, body.identity)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn validate_heartbeat(body: &Heartbeat) -> ApiResult<()> {
    if body
        .identity
        .as_ref()
        .is_some_and(|identity| !identity.valid())
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "客户端游戏账号信息不完整。",
        ));
    }
    if body
        .gameflow
        .as_ref()
        .is_some_and(|gameflow| !gameflow.valid())
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "对局状态或队伍名单格式不正确。",
        ));
    }
    Ok(())
}

async fn collector_sync(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<Heartbeat>, JsonRejection>,
) -> ApiResult<Json<PendingRoom>> {
    let hash = collector_hash(&headers)?;
    let body = json_body(body)?;
    validate_heartbeat(&body)?;
    app.store
        .collector_sync(&hash, body.status, body.gameflow, body.identity, true)
        .await?;
    Ok(Json(app.store.pending_identities(&hash).await?))
}

async fn pair_collector(
    State(app): State<App>,
    body: Result<Json<PairRequest>, JsonRejection>,
) -> ApiResult<Json<CollectorToken>> {
    let PairRequest {
        code,
        identity,
        coordinated,
    } = json_body(body)?;
    if !valid_secret(&code, 32) || !identity.valid() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "配对码或客户端游戏身份格式不正确。",
        ));
    }
    let token = hex::encode(rand::random::<[u8; 32]>());
    app.store
        .pair_collector_connection(
            &hash_token(&code),
            &hash_token(&token),
            &identity,
            coordinated,
        )
        .await?;
    Ok(Json(CollectorToken { token }))
}

async fn pending_identities(
    State(app): State<App>,
    headers: HeaderMap,
) -> ApiResult<Json<PendingRoom>> {
    Ok(Json(
        app.store
            .pending_identities(&collector_hash(&headers)?)
            .await?,
    ))
}

async fn resolve_identity(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<IdentityResult>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let hash = collector_hash(&headers)?;
    let result = json_body(body)?;
    if !valid_secret(&result.request_id, 32)
        || result
            .identity
            .as_ref()
            .is_some_and(|identity| !identity.valid())
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "客户端游戏身份格式不正确。",
        ));
    }
    app.store.resolve_identity(&hash, result).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn report_match(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<MatchReport>, JsonRejection>,
) -> ApiResult<Json<ReportReceipt>> {
    let hash = collector_hash(&headers)?;
    let report = json_body(body)?;
    if report.platform_id == SIMULATION_PLATFORM || !report.valid() {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "请上报已结束对局的完整 10 人数据，并包含对英雄伤害。",
        ));
    }
    Ok(Json(app.store.report_match(&hash, report).await?))
}

async fn simulate_match(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<SimulateMatch>, JsonRejection>,
) -> ApiResult<Json<GameKey>> {
    let user = require_user(&app, &headers).await?;
    Ok(Json(
        app.store.simulate_match(user.id, json_body(body)?).await?,
    ))
}
async fn history_keys(State(app): State<App>, headers: HeaderMap) -> ApiResult<Json<Vec<GameKey>>> {
    Ok(Json(
        app.store.history_keys(&collector_hash(&headers)?).await?,
    ))
}

async fn save_history(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<HistoryMatch>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let hash = collector_hash(&headers)?;
    let game = json_body(body)?;
    if !game.valid() {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "战绩详情格式不正确。",
        ));
    }
    app.store.save_history(&hash, game).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn history(State(app): State<App>, headers: HeaderMap) -> ApiResult<Json<Vec<Summary>>> {
    let user = require_user(&app, &headers).await?;
    Ok(Json(app.store.history(user.id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryPageQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    queue: Option<i64>,
}
async fn history_page(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<HistoryPageQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let user = require_user(&app, &headers).await?;
    let size = query.page_size.unwrap_or(10);
    if ![10, 20, 50].contains(&size) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "每页条数请选择10、20或50。",
        ));
    }
    Ok(Json(
        app.store
            .history_page(user.id, query.page.unwrap_or(1), size, query.queue)
            .await?,
    ))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CardLibraryQuery {
    #[serde(default)]
    include_disabled: bool,
}

#[derive(Serialize)]
struct LibraryCard {
    #[serde(flatten)]
    card: crate::draft::Card,
    enabled: bool,
    status: &'static str,
}

async fn cards(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<CardLibraryQuery>,
) -> ApiResult<Json<Vec<LibraryCard>>> {
    require_user(&app, &headers).await?;
    let rows: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT family,body,enabled FROM hex_catalog WHERE current=1 AND (enabled=1 OR ?)
         AND COALESCE(json_extract(body,'$.rule.variant'),'')<>'lossStreak' ORDER BY family",
    )
    .bind(query.include_disabled)
    .fetch_all(&app.store.0)
    .await
    .map_err(StoreError::from)?;
    let mut cards = rows
        .into_iter()
        .map(|(family, body, enabled)| {
            serde_json::from_str(&body)
                .map(|card| LibraryCard {
                    card,
                    enabled,
                    status: crate::draft::catalog_status(&family, Some(enabled)),
                })
                .map_err(|e| StoreError::Database(sqlx::Error::Decode(Box::new(e))))
        })
        .collect::<Result<Vec<_>, _>>()?;
    cards.push(LibraryCard {
        card: crate::draft::REBEL_HUNT.clone(),
        enabled: true,
        status: "enabled",
    });
    Ok(Json(cards))
}

async fn history_detail(
    State(app): State<App>,
    headers: HeaderMap,
    Path((platform, game_id)): Path<(String, String)>,
) -> ApiResult<Json<MatchDetail>> {
    let user = require_user(&app, &headers).await?;
    if !valid_key(&platform, &game_id) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "战绩编号格式不正确。",
        ));
    }
    app.store
        .history_detail(user.id, &platform, &game_id)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "找不到这条战绩。"))
}

async fn match_history_page(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<HistoryPageQuery>,
) -> ApiResult<Json<MatchHistoryPage>> {
    let user = require_user(&app, &headers).await?;
    Ok(Json(
        app.store
            .match_history_page(user.id, query.page.unwrap_or(1), query.queue)
            .await?,
    ))
}

async fn match_history_detail(
    State(app): State<App>,
    headers: HeaderMap,
    Path((platform, game_id)): Path<(String, String)>,
) -> ApiResult<Json<MatchHistoryDetail>> {
    let user = require_user(&app, &headers).await?;
    if !valid_key(&platform, &game_id) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "战绩编号格式不正确。",
        ));
    }
    app.store
        .match_history_detail(user.id, &platform, &game_id)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "找不到这条战绩。"))
}

async fn room_games(
    State(app): State<App>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<RoomGameSummary>>> {
    let user = require_user(&app, &headers).await?;
    Ok(Json(app.store.room_games(user.id).await?))
}

#[derive(Deserialize)]
struct RoomGamesPageQuery {
    page: Option<i64>,
}

async fn room_games_page(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<RoomGamesPageQuery>,
) -> ApiResult<Json<RoomGamesPage>> {
    let user = require_user(&app, &headers).await?;
    Ok(Json(
        app.store
            .room_games_page(user.id, query.page.unwrap_or(1))
            .await?,
    ))
}

async fn require_admin(app: &App, headers: &HeaderMap) -> ApiResult<User> {
    let user = require_user(app, headers).await?;
    if !user.is_admin {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "需要管理员权限。"));
    }
    Ok(user)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RegistrationInvite {
    code: String,
    expires_at: i64,
    server_now: i64,
}

async fn create_registration_invite(
    State(app): State<App>,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<RegistrationInvite>)> {
    let actor = require_admin(&app, &headers).await?;
    if !actor.is_super_admin {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "只有超级管理员能生成注册邀请码。",
        ));
    }
    if !app.limits.allow(
        format!("invite:{}", actor.id),
        10,
        std::time::Duration::from_secs(300),
    ) {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "生成太频繁，请稍后再试。",
        ));
    }
    for _ in 0..16 {
        let code = format!("{:06}", rand::random_range(0..1_000_000));
        let expires_at = store::now() + INVITATION_MS;
        if app
            .store
            .save_registration_invite(&hash_token(&code), expires_at)
            .await?
        {
            return Ok((
                StatusCode::CREATED,
                Json(RegistrationInvite {
                    code,
                    expires_at,
                    server_now: store::now(),
                }),
            ));
        }
    }
    Err(ApiError::internal())
}

async fn profile_analytics(
    State(app): State<App>,
    headers: HeaderMap,
    Query(mut filter): Query<crate::analytics::Filter>,
) -> ApiResult<Json<serde_json::Value>> {
    let user = require_user(&app, &headers).await?;
    filter.user_id = Some(user.id);
    filter.room_key = None;
    Ok(Json(
        app.store
            .pick_analytics(&filter)
            .await
            .map_err(StoreError::from)?,
    ))
}

async fn admin_analytics(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<crate::analytics::Filter>,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&app, &headers).await?;
    Ok(Json(
        app.store
            .pick_analytics(&filter)
            .await
            .map_err(StoreError::from)?,
    ))
}

async fn analytics_options(
    State(app): State<App>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&app, &headers).await?;
    Ok(Json(
        app.store
            .analytics_options()
            .await
            .map_err(StoreError::from)?,
    ))
}
async fn admin_permission(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<crate::admin::PermissionEdit>, JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let actor = require_admin(&app, &headers).await?;
    if !actor.is_super_admin {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "只有超级管理员能分配后台权限。",
        ));
    }
    if !app
        .store
        .admin_permission(actor.id, id, json_body(body)?.is_admin)
        .await
        .map_err(StoreError::from)?
    {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "目标账号不存在、已停用或是受保护的超级管理员。",
        ));
    }
    Ok(Json(serde_json::json!({"saved":true})))
}
async fn admin_overview(
    State(app): State<App>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&app, &headers).await?;
    Ok(Json(
        app.store.admin_overview().await.map_err(StoreError::from)?,
    ))
}
async fn admin_users(
    State(app): State<App>,
    headers: HeaderMap,
    Query(page): Query<crate::admin::Page>,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&app, &headers).await?;
    Ok(Json(
        app.store
            .admin_users(&page)
            .await
            .map_err(StoreError::from)?,
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HealingCardSetting {
    enabled: bool,
}

async fn admin_healing_card(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<HealingCardSetting>, JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let actor = require_admin(&app, &headers).await?;
    let enabled = json_body(body)?.enabled;
    if !app
        .store
        .set_healing_card(actor.id, id, enabled)
        .await
        .map_err(StoreError::from)?
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "这个设置仅适用于 kkk 账号。",
        ));
    }
    Ok(Json(serde_json::json!({"enabled":enabled})))
}

async fn admin_account_detail(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(page): Query<crate::admin::Page>,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&app, &headers).await?;
    Ok(Json(
        app.store
            .admin_account_detail(id, &page)
            .await
            .map_err(StoreError::from)?,
    ))
}
async fn admin_games(
    State(app): State<App>,
    headers: HeaderMap,
    Query(page): Query<crate::admin::Page>,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&app, &headers).await?;
    Ok(Json(
        app.store
            .admin_games(&page)
            .await
            .map_err(StoreError::from)?,
    ))
}
async fn admin_game(
    State(app): State<App>,
    headers: HeaderMap,
    Path((room, platform, game)): Path<(String, String, String)>,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&app, &headers).await?;
    app.store
        .admin_game(&room, &platform, &game)
        .await
        .map_err(StoreError::from)?
        .map(Json)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "找不到这条对局。"))
}
fn admin_city_id(path: &str) -> ApiResult<&'static str> {
    match path {
        "onePiece" => Ok("onePiece"),
        "banquet" => Ok("banquet"),
        "treasury" => Ok("treasury"),
        "tournament" => Ok("tournament"),
        "emperor" => Ok("emperor"),
        "deathBook" => Ok("deathBook"),
        "shuffle" => Ok("shuffle"),
        "rebellion" => Ok("rebellion"),
        "little-k" => Ok(crate::city::LITTLE_K_ID),
        "dorm-vs-solo" => Ok(crate::city::DORM_VS_SOLO_ID),
        "heartsteel" => Ok(crate::city::HEARTSTEEL_ID),
        "chaos" => Ok(crate::city::CHAOS_ID),
        "quick-refine" => Ok(crate::city::QUICK_REFINE_ID),
        "total-madness" => Ok(crate::city::TOTAL_MADNESS_ID),
        "brass-blast" => Ok(crate::city::BRASS_BLAST_ID),
        _ => Err(ApiError::new(StatusCode::NOT_FOUND, "找不到这个城邦。")),
    }
}

async fn admin_city(
    State(app): State<App>,
    Path(city): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<crate::city::CitySettings>> {
    require_admin(&app, &headers).await?;
    let id = admin_city_id(&city)?;
    Ok(Json(
        crate::city::settings(&app.store.0, id)
            .await
            .map_err(StoreError::from)?,
    ))
}

async fn save_admin_city(
    State(app): State<App>,
    Path(city): Path<String>,
    headers: HeaderMap,
    body: Result<Json<crate::city::CitySettings>, JsonRejection>,
) -> ApiResult<Json<crate::city::CitySettings>> {
    let actor = require_admin(&app, &headers).await?;
    let mut settings = json_body(body)?;
    let id = admin_city_id(&city)?;
    if id == crate::adventure::Event::Rebellion.id() {
        settings.probability = None;
    } else if settings
        .probability
        .is_none_or(|probability| probability > 100)
    {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "触发概率需为 0–100 的整数。",
        ));
    }
    if settings.damage_cap_enabled && id != crate::city::CHAOS_ID {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "伤害幅度限制仅适用于混乱之地。",
        ));
    }
    app.store
        .save_city_settings(actor.id, id, settings)
        .await
        .map_err(StoreError::from)?
        .map(Json)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "启用的城邦触发概率合计不能超过 100%。",
            )
        })
}

async fn admin_card(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<crate::admin::CardEdit>, JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let user = require_admin(&app, &headers).await?;
    match app
        .store
        .admin_save_card(user.id, json_body(body)?)
        .await
        .map_err(StoreError::from)?
    {
        Ok(_) => Ok(Json(serde_json::json!({"saved":true}))),
        Err(message) => Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, message)),
    }
}
async fn enable_admin_card(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let user = require_admin(&app, &headers).await?;
    if !app
        .store
        .enable_admin_card(user.id, &id)
        .await
        .map_err(StoreError::from)?
    {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "牌库版本已更新，请刷新后重试。",
        ));
    }
    Ok(Json(serde_json::json!({"saved": true})))
}

async fn admin_account(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<crate::admin::AccountEdit>, JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let user = require_admin(&app, &headers).await?;
    if !app
        .store
        .admin_account(user.id, id, json_body(body)?.disabled)
        .await
        .map_err(StoreError::from)?
    {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "账号不存在或是受保护的管理员。",
        ));
    }
    Ok(Json(serde_json::json!({"saved":true})))
}

async fn room_game(
    State(app): State<App>,
    headers: HeaderMap,
    Path((platform, game_id)): Path<(String, String)>,
) -> ApiResult<Json<RoomGameDetail>> {
    let user = require_user(&app, &headers).await?;
    if !valid_key(&platform, &game_id) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "战绩编号格式不正确。",
        ));
    }
    app.store
        .room_game(user.id, &platform, &game_id)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "这个房间里没有这局战绩。"))
}

async fn send_reaction(
    State(app): State<App>,
    headers: HeaderMap,
    Path((platform, game_id)): Path<(String, String)>,
    body: Result<Json<crate::matches::ReactionRequest>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    let request = json_body(body)?;
    if !valid_key(&platform, &game_id) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "战绩编号格式不正确。",
        ));
    }
    if !request.valid_amount() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "每次可以送 1、10 或 20 个道具。",
        ));
    }
    app.store
        .send_reaction(user.id, &platform, &game_id, request)
        .await?;
    snapshot(&app, Some(user)).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimBallot {
    approved: bool,
}

async fn claim_vote(
    State(app): State<App>,
    headers: HeaderMap,
    Path((platform, game_id)): Path<(String, String)>,
    body: Result<Json<ClaimBallot>, JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let user = require_user(&app, &headers).await?;
    let ballot = json_body(body)?;
    app.store
        .claim_vote(user.id, &platform, &game_id, ballot.approved)
        .await?;
    Ok(Json(serde_json::json!({"ok":true})))
}

async fn review_room_game(
    State(app): State<App>,
    headers: HeaderMap,
    Path((platform, game_id)): Path<(String, String)>,
    body: Result<Json<ReviewRequest>, JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let user = require_user(&app, &headers).await?;
    if !valid_key(&platform, &game_id) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "战绩编号格式不正确。",
        ));
    }
    app.store
        .review_match(user.id, &platform, &game_id, json_body(body)?)
        .await?;
    Ok(Json(serde_json::json!({"saved": true})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoomInviteResponse {
    invitation_id: i64,
    accept: bool,
}

async fn invite_to_room(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<FriendTarget>, JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let user = require_user(&app, &headers).await?;
    app.store
        .invite_to_room(user.id, friend_id(&json_body(body)?.friend_id)?)
        .await?;
    Ok(Json(serde_json::json!({"sent": true})))
}

async fn respond_room_invitation(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<RoomInviteResponse>, JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let user = require_user(&app, &headers).await?;
    let response = json_body(body)?;
    app.store
        .respond_room_invitation(user.id, response.invitation_id, response.accept)
        .await?;
    snapshot(&app, Some(user)).await
}

async fn presence(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<serde::de::IgnoredAny>, JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    json_body(body)?;
    require_user(&app, &headers).await?;
    let hash = session_hash(&headers).ok_or_else(ApiError::unauthorized)?;
    app.store.touch_presence(&hash).await?;
    Ok(Json(serde_json::json!({"online": true})))
}

#[derive(Deserialize)]
struct FriendStatusRequest {
    status: String,
    message: String,
}
#[derive(Deserialize)]
struct FriendGroupRequest {
    id: Option<i64>,
    name: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FriendPreferenceRequest {
    friend_id: String,
    note: String,
    group_id: Option<i64>,
}

async fn save_friend_status(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<FriendStatusRequest>, JsonRejection>,
) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    let body = json_body(body)?;
    app.store
        .set_friend_status(user.id, &body.status, &body.message)
        .await?;
    Ok(Json(app.store.friend_overview(user.id).await?))
}
async fn save_friend_group(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<FriendGroupRequest>, JsonRejection>,
) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    let body = json_body(body)?;
    app.store
        .save_friend_group(user.id, body.id, body.name.as_deref())
        .await?;
    Ok(Json(app.store.friend_overview(user.id).await?))
}
async fn save_friend_preference(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<FriendPreferenceRequest>, JsonRejection>,
) -> ApiResult<Json<FriendOverview>> {
    let user = require_user(&app, &headers).await?;
    let body = json_body(body)?;
    app.store
        .save_friend_preference(
            user.id,
            friend_id(&body.friend_id)?,
            &body.note,
            body.group_id,
        )
        .await?;
    Ok(Json(app.store.friend_overview(user.id).await?))
}
