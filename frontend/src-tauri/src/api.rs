use reqwest::{Client, Url, header};
use serde::Serialize;
use std::time::Duration;

pub struct Api {
    client: Client,
    base: Url,
    origin: String,
}

#[derive(Serialize)]
pub struct Response {
    status: u16,
    body: String,
}

impl Api {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let base =
            Url::parse(option_env!("HEXOFFFIELD_SERVER_URL").unwrap_or("http://127.0.0.1:8787"))?;
        let loopback = matches!(base.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        if !(base.scheme() == "https" || (base.scheme() == "http" && loopback))
            || !base.username().is_empty()
            || base.password().is_some()
            || base.path() != "/"
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err(
                "HEXOFFFIELD_SERVER_URL must be an HTTPS origin or local HTTP origin".into(),
            );
        }
        Ok(Self {
            origin: base.origin().ascii_serialization(),
            base,
            client: Client::builder()
                .cookie_store(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(15))
                .build()?,
        })
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }
}

#[tauri::command]
pub async fn api_request(
    api: tauri::State<'_, Api>,
    updates: tauri::State<'_, crate::updates::Updates>,
    path: String,
    tab: String,
    body: Option<String>,
) -> Result<Response, String> {
    if updates.required.load(std::sync::atomic::Ordering::Acquire) {
        return Ok(Response { status: 426, body: r#"{"code":"DESKTOP_UPDATE_REQUIRED","message":"当前桌面版本已停止支持，请更新后继续使用。"}"#.into() });
    }
    let response = send_request(&api, &updates, &path, tab, body).await?;
    Ok(Response {
        status: response.status().as_u16(),
        body: response.text().await.map_err(|_| "Invalid API response")?,
    })
}

#[tauri::command]
pub async fn api_avatar(
    api: tauri::State<'_, Api>,
    updates: tauri::State<'_, crate::updates::Updates>,
    user_id: i64,
    version: i64,
    tab: String,
) -> Result<tauri::ipc::Response, String> {
    if updates.required.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Update required".into());
    }
    let path = format!("/profile/avatar/{user_id}/{version}");
    let response = send_request(&api, &updates, &path, tab, None).await?;
    if !response.status().is_success()
        || !response.headers().get(header::CONTENT_TYPE).is_some_and(|v| v == "image/png")
    {
        return Err("Avatar unavailable".into());
    }
    let bytes = response.bytes().await.map_err(|_| "Invalid avatar")?;
    Ok(tauri::ipc::Response::new(bytes.to_vec()))
}

async fn send_request(
    api: &Api,
    updates: &crate::updates::Updates,
    path: &str,
    tab: String,
    body: Option<String>,
) -> Result<reqwest::Response, String> {
    if !path.starts_with('/') || path.starts_with("//") || path.contains(['\\', '#']) {
        return Err("Invalid API path".into());
    }
    let url = api
        .base
        .join(&format!("/api{path}"))
        .map_err(|_| "Invalid API path")?;
    if !url.path().starts_with("/api/") {
        return Err("Invalid API path".into());
    }
    let request = match body {
        Some(body) => api
            .client
            .post(url)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body),
        None => api.client.get(url),
    };
    let response = request
        .header("X-HexOffField-Client", "desktop")
        .header("X-HexOffField-Version", env!("CARGO_PKG_VERSION"))
        .header("X-Bridge-Tab", tab)
        .header(header::ORIGIN, &api.origin)
        .send()
        .await
        .map_err(|_| "Service unavailable")?;
    if response.status().as_u16() == 426 {
        updates.required.store(true, std::sync::atomic::Ordering::Release);
    }
    Ok(response)
}
