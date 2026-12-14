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
    path: String,
    tab: String,
    body: Option<String>,
) -> Result<Response, String> {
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
        .header("X-Bridge-Tab", tab)
        .header(header::ORIGIN, &api.origin)
        .send()
        .await
        .map_err(|_| "Service unavailable")?;
    Ok(Response {
        status: response.status().as_u16(),
        body: response.text().await.map_err(|_| "Invalid API response")?,
    })
}
