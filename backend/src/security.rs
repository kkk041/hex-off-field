use axum::{
    extract::{ConnectInfo, Request},
    http::HeaderMap,
};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub(crate) struct Config {
    pub origin: Option<String>,
    pub trust_proxy: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Limits(Arc<Mutex<HashMap<String, (Instant, u32)>>>);
impl Limits {
    pub(crate) fn wait_seconds(&self, key: &str, max: u32, seconds: u64) -> u64 {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .filter(|(_, count)| *count >= max)
            .map_or(0, |(start, _)| {
                seconds.saturating_sub(start.elapsed().as_secs())
            })
    }
    pub(crate) fn allow(&self, key: String, maximum: u32, window: Duration) -> bool {
        let now = Instant::now();
        let mut entries = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() >= 16000 {
            entries.retain(|_, (start, _)| now.duration_since(*start) < Duration::from_secs(3600));
            if !entries.contains_key(&key) && entries.len() >= 16000 {
                return false;
            }
        }
        let (start, count) = entries.entry(key).or_insert((now, 0));
        if now.duration_since(*start) >= window {
            *start = now;
            *count = 0;
        }
        if *count >= maximum {
            return false;
        }
        *count += 1;
        true
    }
    fn client_ip(request: &Request, trust_proxy: bool) -> String {
        let direct = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|x| x.0.ip());
        let proxy = if trust_proxy {
            request
                .headers()
                .get("x-forwarded-for")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| s.rsplit(',').next())
                .and_then(|s| s.trim().parse::<IpAddr>().ok())
        } else {
            None
        };
        proxy
            .or(direct)
            .map(|x| x.to_string())
            .unwrap_or_else(|| "local".into())
    }
    pub(crate) fn email_wait(&self, request: &Request, trust_proxy: bool) -> u64 {
        self.wait_seconds(
            &format!("{}:email-code", Self::client_ip(request, trust_proxy)),
            10,
            600,
        )
        .max(1)
    }
    pub(crate) fn request_allowed(&self, request: &Request, trust_proxy: bool) -> bool {
        let ip = Self::client_ip(request, trust_proxy);
        let path = request.uri().path();
        let (bucket, max, seconds) = if path.ends_with("/auth/register") {
            // Bound total guesses even when requests come from multiple addresses.
            return self.allow(format!("{ip}:register"), 5, Duration::from_secs(300))
                && self.allow("register:all".into(), 60, Duration::from_secs(300));
        } else if path.ends_with("/auth/email-code") {
            ("email-code", 10, 600)
        } else if path.ends_with("/auth/login")
            || path.ends_with("/auth/password")
            || path.ends_with("/profile/email")
        {
            ("login", 15, 300)
        } else if path.contains("/admin") {
            ("admin", 180, 60)
        } else if request.method() == axum::http::Method::POST {
            ("write", 120, 60)
        } else {
            ("read", 900, 60)
        };
        self.allow(format!("{ip}:{bucket}"), max, Duration::from_secs(seconds))
    }
}

pub(crate) fn valid_origin(origin: &str) -> bool {
    origin.strip_prefix("https://").is_some_and(|host| {
        !host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b':'))
    })
}
pub(crate) fn allowed_origin(headers: &HeaderMap, config: &Config, path: &str) -> bool {
    if headers
        .get("sec-fetch-site")
        .is_some_and(|s| s == "cross-site")
    {
        return false;
    }
    let Some(expected) = &config.origin else {
        return true;
    };
    match headers.get("origin") {
        Some(actual) => actual.as_bytes() == expected.as_bytes(),
        None => !headers.contains_key("cookie") && !path.contains("/auth/"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_are_bounded_and_windows_expire() {
        let l = Limits::default();
        assert!(l.allow("one".into(), 2, Duration::from_secs(60)));
        assert!(l.allow("one".into(), 2, Duration::from_secs(60)));
        assert!(!l.allow("one".into(), 2, Duration::from_secs(60)));
        assert!(l.allow("one".into(), 2, Duration::ZERO));
        assert!(l.allow("other".into(), 2, Duration::from_secs(60)));
    }
    #[test]
    fn public_posts_check_exact_origin_and_do_not_trust_fake_forwarding() {
        let cfg = Config {
            origin: Some("https://example.com".into()),
            ..Default::default()
        };
        let mut h = HeaderMap::new();
        assert!(!allowed_origin(&h, &cfg, "/auth/login"));
        assert!(allowed_origin(&h, &cfg, "/collector/pair"));
        h.insert(
            "origin",
            "https://example.com.attacker.test".parse().unwrap(),
        );
        assert!(!allowed_origin(&h, &cfg, "/rooms"));
        h.insert("origin", "https://example.com".parse().unwrap());
        assert!(allowed_origin(&h, &cfg, "/rooms"));
        assert!(!valid_origin("https://user@example.com"));
        assert!(!valid_origin("http://example.com"));
        assert!(valid_origin("https://play.example.com"));
        let l = Limits::default();
        for i in 0..15 {
            let req = Request::builder()
                .uri("/auth/login")
                .header("x-forwarded-for", format!("1.2.3.{i}"))
                .body(axum::body::Body::empty())
                .unwrap();
            assert!(l.request_allowed(&req, false));
        }
        let req = Request::builder()
            .uri("/auth/login")
            .header("x-forwarded-for", "8.8.8.8")
            .body(axum::body::Body::empty())
            .unwrap();
        assert!(!l.request_allowed(&req, false));
    }
}
