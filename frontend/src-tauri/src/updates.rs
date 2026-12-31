use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use semver::Version;
use serde::Serialize;
use tauri::{Manager, ipc::Channel};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{api::Api, collector::Collector};

#[derive(Default)]
pub struct Updates {
    available: Mutex<Option<Update>>,
    busy: AtomicBool,
    pub required: AtomicBool,
}

struct Operation<'a>(&'a AtomicBool);
impl Drop for Operation<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Updates {
    fn begin(&self) -> Result<Operation<'_>, String> {
        self.busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "正在处理更新，请稍候。".to_owned())?;
        Ok(Operation(&self.busy))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    current_version: String,
    version: Option<String>,
    notes: String,
    required: bool,
    can_install: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    stage: &'static str,
    downloaded: u64,
    total: Option<u64>,
}

fn required_by(update: &Update, current: &Version) -> Result<bool, String> {
    let minimum = update
        .raw_json
        .get("minimumVersion")
        .and_then(|value| value.as_str())
        .ok_or("暂时无法确认版本要求，请稍后重试。")?;
    let minimum = Version::parse(minimum).map_err(|_| "版本信息有误，请稍后重试。")?;
    let latest = Version::parse(&update.version).map_err(|_| "版本信息有误，请稍后重试。")?;
    if minimum > latest {
        return Err("新版暂未准备好，请稍后重试。".into());
    }
    Ok(current < &minimum)
}

#[tauri::command]
pub async fn desktop_check_update(
    app: tauri::AppHandle,
    api: tauri::State<'_, Api>,
    state: tauri::State<'_, Updates>,
) -> Result<UpdateInfo, String> {
    let _operation = state.begin()?;
    let endpoint = format!("{}/api/desktop/update", api.origin())
        .parse()
        .map_err(|_| "暂时无法连接更新服务。")?;
    let exit_app = app.clone();
    let updater = app
        .updater_builder()
        .endpoints(vec![endpoint])
        .map_err(|_| "更新服务地址不可用。")?
        .pubkey(option_env!("HEXOFFFIELD_UPDATER_PUBLIC_KEY").unwrap_or(""))
        .timeout(Duration::from_secs(20))
        .on_before_exit(move || {
            exit_app.state::<Collector>().stop();
            exit_app.cleanup_before_exit();
        })
        .build()
        .map_err(|_| "暂时无法准备更新，请重试。")?;
    let update = updater
        .check()
        .await
        .map_err(|_| "检查更新失败，请确认网络连接后重试。")?;
    let current = &app.package_info().version;
    let required = update
        .as_ref()
        .map(|update| required_by(update, current))
        .transpose()?
        .unwrap_or(false);
    let info = UpdateInfo {
        current_version: current.to_string(),
        version: update.as_ref().map(|update| update.version.clone()),
        notes: update
            .as_ref()
            .and_then(|update| update.body.clone())
            .unwrap_or_default(),
        required,
        can_install: option_env!("HEXOFFFIELD_UPDATER_PUBLIC_KEY")
            .is_some_and(|key| !key.is_empty()),
    };
    *state.available.lock().unwrap() = update;
    state.required.store(required, Ordering::Release);
    if required {
        app.state::<Collector>().stop();
    }
    Ok(info)
}

#[tauri::command]
pub async fn desktop_install_update(
    state: tauri::State<'_, Updates>,
    on_progress: Channel<Progress>,
) -> Result<(), String> {
    let _operation = state.begin()?;
    if option_env!("HEXOFFFIELD_UPDATER_PUBLIC_KEY").is_none_or(|key| key.is_empty()) {
        return Err("这个开发版本尚未配置更新，请使用正式发布的安装包。".into());
    }
    let mut update = state
        .available
        .lock()
        .unwrap()
        .clone()
        .ok_or("请先检查新版本。")?;
    update.timeout = Some(Duration::from_secs(600));
    let mut downloaded = 0;
    let mut last_sent = Instant::now();
    let bytes = update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                if last_sent.elapsed() >= Duration::from_millis(100) || Some(downloaded) == total {
                    let _ = on_progress.send(Progress {
                        stage: "downloading",
                        downloaded,
                        total,
                    });
                    last_sent = Instant::now();
                }
            },
            || {},
        )
        .await
        .map_err(|_| "下载或校验失败，请重试。当前版本仍然保留。")?;
    let _ = on_progress.send(Progress {
        stage: "installing",
        downloaded: bytes.len() as u64,
        total: Some(bytes.len() as u64),
    });
    // The plugin verifies the signature again before launching the installer.
    update
        .install(bytes)
        .map_err(|_| "安装未完成，请关闭其他 HexOffField 窗口后重试。".to_owned())
}

#[tauri::command]
pub fn desktop_exit(app: tauri::AppHandle) {
    app.state::<Collector>().stop();
    app.exit(0);
}

#[tauri::command]
pub fn desktop_hide_window(app: tauri::AppHandle) -> Result<(), String> {
    app.get_webview_window("main").ok_or("找不到主窗口。".to_owned())?.hide().map_err(|error| error.to_string())
}
