use std::{collections::BTreeMap, path::Path};

use semver::Version;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct DesktopRelease {
    pub version: Version,
    #[serde(rename = "minimumVersion")]
    pub minimum_version: Version,
    pub notes: String,
    pub pub_date: String,
    pub platforms: BTreeMap<String, Platform>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Platform {
    pub url: String,
    pub signature: String,
}

impl DesktopRelease {
    pub fn read(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let release: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        release.validate()?;
        Ok(release)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.minimum_version > self.version {
            return Err("最低桌面版本不能高于已发布版本");
        }
        if !self.platforms.contains_key("windows-x86_64") {
            return Err("缺少 Windows x64 更新包");
        }
        for platform in self.platforms.values() {
            if !platform.url.starts_with("https://") || platform.signature.trim().is_empty() {
                return Err("更新包必须使用 HTTPS 地址并提供签名");
            }
        }
        if self.notes.len() > 32_768 || self.pub_date.trim().is_empty() {
            return Err("更新说明或发布时间不正确");
        }
        Ok(())
    }

    pub fn requires_update(&self, version: Option<&str>) -> bool {
        version
            .and_then(|value| Version::parse(value).ok())
            .is_none_or(|version| version < self.minimum_version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn release() -> DesktopRelease {
        serde_json::from_value(serde_json::json!({
            "version":"0.12.0", "minimumVersion":"0.10.0", "notes":"调整优化了网站", "pub_date":"2026-12-17T00:00:00Z",
            "platforms":{"windows-x86_64":{"url":"https://example.com/update.exe","signature":"test-signature"}}
        })).unwrap()
    }

    #[test]
    fn version_policy_compares_numeric_versions_and_rejects_uninstallable_policy() {
        let mut release = release();
        assert!(release.requires_update(Some("0.9.0")));
        assert!(!release.requires_update(Some("0.10.0")));
        assert!(!release.requires_update(Some("0.13.0")));
        assert!(release.requires_update(Some("garbage")));
        assert!(release.validate().is_ok());
        release.minimum_version = Version::new(1, 0, 0);
        assert!(release.validate().is_err());
    }

    #[tokio::test]
    async fn mandatory_update_blocks_desktop_requests_and_keeps_web_and_update_endpoint_available()
    {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(&dir.path().join("updates.sqlite"))
            .await
            .unwrap();
        let app = crate::api::router_with_release(
            store,
            false,
            false,
            Default::default(),
            Some(release()),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = reqwest::Client::new();
        let blocked = client
            .get(format!("{origin}/api/state"))
            .header("X-HexOffField-Client", "desktop")
            .header("X-HexOffField-Version", "0.9.0")
            .send()
            .await
            .unwrap();
        assert_eq!(blocked.status(), 426);
        assert_eq!(
            blocked.json::<serde_json::Value>().await.unwrap()["code"],
            "DESKTOP_UPDATE_REQUIRED"
        );
        let update = client
            .get(format!("{origin}/api/desktop/update"))
            .header("X-HexOffField-Client", "desktop")
            .header("X-HexOffField-Version", "0.9.0")
            .send()
            .await
            .unwrap();
        assert_eq!(update.status(), 200);
        for version in [None, Some("0.10.0"), Some("0.12.0")] {
            let mut request = client.get(format!("{origin}/api/state"));
            if let Some(version) = version {
                request = request
                    .header("X-HexOffField-Client", "desktop")
                    .header("X-HexOffField-Version", version);
            }
            assert_eq!(request.send().await.unwrap().status(), 200);
        }
        server.abort();
    }
}
