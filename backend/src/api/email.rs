use super::*;
#[test]
fn expired_and_exhausted_codes_fail() {
    let mail = Mail::default();
    let key = (Purpose::Bind, Some(1), "x@example.org".to_owned());
    let verify = |code| mail.verify(key.0, key.1, &key.2, code);
    assert!(mail.issue(key.clone(), "000001").is_ok());
    for _ in 0..5 {
        assert!(verify("000000").is_err());
    }
    assert!(verify("000001").is_err());
    assert!(mail.issue(key.clone(), "000001").is_ok());
    mail.codes.lock().unwrap().get_mut(&key).unwrap().expires = Instant::now();
    assert!(verify("000001").is_err());
}
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::MultiPart,
    transport::smtp::authentication::{Credentials as Login, Mechanism},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

const SENDER: &str = "noreply@mail.hexofffield.com";
type Reply = ApiResult<Json<Value>>;
fn invalid() -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        "验证码错误或已失效，请检查邮箱或重新获取。",
    )
}
fn unavailable() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "验证码暂时发不出去，请稍后重试。",
    )
}
pub(super) fn address(raw: &str) -> ApiResult<String> {
    let s = raw.trim().to_ascii_lowercase();
    if s.len() > 254
        || !s.is_ascii()
        || !s.split_once('@').is_some_and(|(name, host)| {
            name.len() <= 64
                && host.contains('.')
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        })
        || s.parse::<lettre::Address>().is_err()
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "请输入有效的邮箱地址。",
        ));
    }
    Ok(s)
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub(super) enum Purpose {
    Register,
    Bind,
    Reset,
    Change,
}
impl Purpose {
    fn title(self) -> &'static str {
        match self {
            Self::Register => "注册账号",
            Self::Bind => "绑定邮箱",
            Self::Reset => "找回密码",
            Self::Change => "修改密码",
        }
    }
}
type Key = (Purpose, Option<i64>, String);
struct Ticket {
    digest: String,
    expires: Instant,
    left: u8,
}
#[derive(Default)]
pub(super) struct Mail {
    codes: Mutex<HashMap<Key, Ticket>>,
}
impl Mail {
    pub(super) fn verify(
        &self,
        kind: Purpose,
        id: Option<i64>,
        email: &str,
        code: &str,
    ) -> ApiResult<()> {
        let mut codes = self.codes.lock().map_err(|_| ApiError::internal())?;
        let key = (kind, id, email.into());
        let entry = codes.get_mut(&key).ok_or_else(invalid)?;
        let ok = entry.expires > Instant::now()
            && bool::from(
                entry
                    .digest
                    .as_bytes()
                    .ct_eq(hash_token(code.trim()).as_bytes()),
            );
        entry.left -= 1;
        if ok || entry.left == 0 || entry.expires <= Instant::now() {
            codes.remove(&key);
        }
        if ok { Ok(()) } else { Err(invalid()) }
    }
    fn issue(&self, key: Key, code: &str) -> ApiResult<()> {
        let mut codes = self.codes.lock().map_err(|_| ApiError::internal())?;
        let now = Instant::now();
        codes.retain(|_, ticket| ticket.expires > now);
        codes.insert(
            key,
            Ticket {
                digest: hash_token(code),
                expires: now + Duration::from_secs(300),
                left: 5,
            },
        );
        Ok(())
    }
}
pub(crate) fn transport() -> Result<AsyncSmtpTransport<Tokio1Executor>, &'static str> {
    let secret = match std::env::var_os("ROOM_SMTP_PASSWORD_FILE") {
        Some(path) => {
            std::fs::read_to_string(path).map_err(|_| "SMTP password file unavailable")?
        }
        None => std::env::var("ROOM_SMTP_PASSWORD").map_err(|_| "SMTP password unavailable")?,
    };
    if secret.trim().is_empty() {
        return Err("SMTP password empty");
    }
    Ok(
        AsyncSmtpTransport::<Tokio1Executor>::relay("smtpdm.aliyun.com")
            .map_err(|_| "SMTP TLS unavailable")?
            .port(465)
            .authentication(vec![Mechanism::Login])
            .credentials(Login::new(SENDER.into(), secret.trim().into()))
            .timeout(Some(Duration::from_secs(8)))
            .build(),
    )
}
async fn deliver(email: &str, kind: Purpose, code: &str) -> ApiResult<()> {
    let title = kind.title();
    let html = format!(r#"<!doctype html><html lang="zh-CN"><body style="margin:0;background:#0b1724;color:#eaf4fb;font-family:Arial,'Microsoft YaHei',sans-serif"><div style="max-width:560px;margin:32px auto;padding:28px;background:#122337;border:1px solid #28445d;border-radius:16px"><div style="font-size:20px;font-weight:700;letter-spacing:.02em">HexOffField</div><p style="margin:28px 0 8px;color:#9fc0d8;font-size:13px">{title}</p><h1 style="margin:0 0 18px;font-size:24px">你的邮箱验证码</h1><div style="padding:18px;text-align:center;background:#0b1724;border:1px solid #38617c;border-radius:12px;color:#8ee7ce;font-size:34px;font-weight:700;letter-spacing:8px">{code}</div><p style="margin:18px 0 4px;color:#b9cada;font-size:14px">验证码 5 分钟内有效，仅可使用一次。</p><p style="margin:0;color:#8298aa;font-size:12px">请勿将验证码告诉任何人。如非本人操作，请忽略这封邮件。</p></div></body></html>"#);
    let message=Message::builder().from(format!("HexOffField <{SENDER}>").parse().map_err(|_|unavailable())?)
 .to(email.parse().map_err(|_|unavailable())?).subject(format!("【HexOffField】{title}验证码"))
 .multipart(MultiPart::alternative_plain_html(
     format!("你正在 HexOffField {title}。验证码 {code}，5 分钟内有效，仅可使用一次。请勿告诉他人。"),
     html,
 )).map_err(|_|unavailable())?;
    if cfg!(test) {
        return Ok(());
    }
    let smtp = transport().map_err(|_| unavailable())?;
    tokio::time::timeout(Duration::from_secs(10), smtp.send(message))
        .await
        .map_err(|_| unavailable())?
        .map_err(|e| {
            eprintln!("SMTP send failed, status {:?}", e.status());
            unavailable()
        })?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Form {
    purpose: Purpose,
    #[serde(default)]
    email: String,
    #[serde(default)]
    email_code: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    current_password: String,
}
type Account = (i64, Option<String>, String);
async fn account(app: &App, headers: &HeaderMap) -> ApiResult<Account> {
    let id = require_user(app, headers).await?.id;
    sqlx::query_as("SELECT id,verified_email,password_hash FROM users WHERE id=? AND disabled=0")
        .bind(id)
        .fetch_optional(&app.store.0)
        .await
        .map_err(StoreError::from)?
        .ok_or_else(ApiError::unauthorized)
}
pub(super) async fn status(State(app): State<App>, headers: HeaderMap) -> Reply {
    let (_, email, _) = account(&app, &headers).await?;
    let masked = email.and_then(|s| {
        s.split_once('@')
            .map(|(name, host)| format!("{}***@{}", &name[..1], host))
    });
    Ok(Json(json!({"maskedEmail":masked})))
}
pub(super) async fn send_code(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<Form>, JsonRejection>,
) -> Reply {
    let f = json_body(body)?;
    let kind = f.purpose;
    let (id, email) = match kind {
        Purpose::Bind | Purpose::Change => {
            let (id, old, _) = account(&app, &headers).await?;
            let email = match (kind, old) {
                (Purpose::Bind, None) => address(&f.email)?,
                (Purpose::Change, Some(s)) => s,
                _ => {
                    return Err(ApiError::new(
                        StatusCode::CONFLICT,
                        "邮箱绑定状态已变化，请刷新页面。",
                    ));
                }
            };
            (Some(id), email)
        }
        Purpose::Register | Purpose::Reset => (None, address(&f.email)?),
    };
    let minute = format!("mail:minute:{email}");
    let hour = format!("mail:hour:{email}");
    let global = "mail:all";
    if app.limits.wait_seconds(&hour, 6, 3600) > 0
        || !app.limits.allow(minute.clone(), 1, Duration::from_secs(60))
        || !app.limits.allow(hour.clone(), 6, Duration::from_secs(3600))
        || !app
            .limits
            .allow(global.into(), 120, Duration::from_secs(3600))
    {
        let wait = app
            .limits
            .wait_seconds(&minute, 1, 60)
            .max(app.limits.wait_seconds(&hour, 6, 3600))
            .max(app.limits.wait_seconds(global, 120, 3600));
        return Err(ApiError {
            retry_after: Some(wait.max(1)),
            ..ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "发送已达上限，请等倒计时结束后重试。",
            )
        });
    }
    let owner: Option<i64> =
        sqlx::query_scalar("SELECT id FROM users WHERE verified_email=? AND disabled=0")
            .bind(&email)
            .fetch_optional(&app.store.0)
            .await
            .map_err(StoreError::from)?;
    let code = if cfg!(test) {
        "012345".to_owned()
    } else {
        format!("{:06}", rand::random_range(0..1_000_000u32))
    };
    let response = Json(json!({"ok":true}));
    if kind == Purpose::Reset {
        // The same reply and response time for existing and unknown addresses.
        if let Some(uid) = owner {
            let mail = app.mail.clone();
            let send = async move {
                if deliver(&email, kind, &code).await.is_ok() {
                    let _ = mail.issue((kind, Some(uid), email), &code);
                }
            };
            if cfg!(test) {
                send.await
            } else {
                tokio::spawn(send);
            }
        }
        return Ok(response);
    }
    if owner.is_some() && kind != Purpose::Change {
        return Err(StoreError::EmailTaken.into());
    }
    deliver(&email, kind, &code).await?;
    app.mail.issue((kind, id, email), &code)?;
    Ok(response)
}

pub(super) async fn new_hash(app: &App, password: String) -> ApiResult<String> {
    if !(8..=128).contains(&password.encode_utf16().count()) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "密码需为 8–128 个字符。",
        ));
    }
    let salt = hex::encode(rand::random::<[u8; 16]>());
    let derived = derive_password(app, password, salt.clone()).await?;
    Ok(format!("{salt}:{}", hex::encode(derived)))
}
async fn check_current(app: &App, stored: &str, password: String) -> ApiResult<()> {
    let (salt, expected) = stored.split_once(':').ok_or_else(ApiError::internal)?;
    let actual = derive_password(app, password, salt.into()).await?;
    if !bool::from(expected.as_bytes().ct_eq(hex::encode(actual).as_bytes())) {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "当前密码不正确。"));
    }
    Ok(())
}
pub(super) async fn bind(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<Form>, JsonRejection>,
) -> Reply {
    let f = json_body(body)?;
    let (id, old, hash) = account(&app, &headers).await?;
    if f.purpose != Purpose::Bind || old.is_some() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "账号已绑定邮箱，不能重复绑定。",
        ));
    }
    let email = address(&f.email)?;
    check_current(&app, &hash, f.current_password).await?;
    app.mail
        .verify(Purpose::Bind, Some(id), &email, &f.email_code)?;
    let updated=sqlx::query("UPDATE OR IGNORE users SET verified_email=? WHERE id=? AND disabled=0 AND verified_email IS NULL AND password_hash=?")
 .bind(email).bind(id).bind(hash).execute(&app.store.0).await.map_err(StoreError::from)?;
    if updated.rows_affected() != 1 {
        return Err(StoreError::EmailTaken.into());
    }
    status(State(app), headers).await
}
pub(super) async fn password(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<Form>, JsonRejection>,
) -> Reply {
    let f = json_body(body)?;
    let (id,email,hash):Account=match f.purpose{
 Purpose::Change=>account(&app,&headers).await?,
 Purpose::Reset=>sqlx::query_as("SELECT id,verified_email,password_hash FROM users WHERE verified_email=? AND disabled=0")
 .bind(address(&f.email)?).fetch_optional(&app.store.0).await.map_err(StoreError::from)?.ok_or_else(invalid)?,
 _=>return Err(invalid())
 };
    let email = email.ok_or_else(invalid)?;
    if !(8..=128).contains(&f.password.encode_utf16().count()) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "密码需为 8–128 个字符。",
        ));
    }
    if f.purpose == Purpose::Change {
        check_current(&app, &hash, f.current_password).await?;
    }
    app.mail
        .verify(f.purpose, Some(id), &email, &f.email_code)?;
    let next = new_hash(&app, f.password).await?;
    let mut tx = app.store.room_write().await.map_err(StoreError::from)?;
    let updated=sqlx::query("UPDATE users SET password_hash=? WHERE id=? AND verified_email=? AND disabled=0 AND password_hash=?")
 .bind(next).bind(id).bind(email).bind(hash).execute(&mut *tx).await.map_err(StoreError::from)?;
    if updated.rows_affected() != 1 {
        return Err(invalid());
    }
    sqlx::query("DELETE FROM sessions WHERE user_id=?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(StoreError::from)?;
    tx.commit().await.map_err(StoreError::from)?;
    app.mail
        .codes
        .lock()
        .map_err(|_| ApiError::internal())?
        .retain(|(_, owner, _), _| *owner != Some(id));
    Ok(Json(json!({"ok":true})))
}
