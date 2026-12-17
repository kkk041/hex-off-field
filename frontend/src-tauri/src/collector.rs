use crate::api::Api;
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub struct Collector(Mutex<Option<Worker>>);

struct Worker {
    user_id: i64,
    child: Child,
    status: Arc<Mutex<String>>,
}

impl Worker {
    fn start(user_id: i64, origin: &str) -> std::io::Result<Self> {
        let parent = std::env::current_exe()?.with_file_name("hex-collector.exe");
        let path = if cfg!(debug_assertions) && !parent.is_file() {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("binaries")
                .join(concat!(
                    "hex-collector-",
                    env!("HEX_COLLECTOR_TARGET"),
                    ".exe"
                ))
        } else {
            parent
        };
        let mut command = Command::new(path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        let mut child = command
            .args(["desktop", "--server", origin])
            .env("PYTHONIOENCODING", "utf-8")
            .env("HEXOFFFIELD_DESKTOP_VERSION", env!("CARGO_PKG_VERSION"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take().expect("collector stdout is piped");
        let status = Arc::new(Mutex::new("checking".to_owned()));
        let reader_status = status.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).split(b'\n').map_while(Result::ok) {
                let Ok(line) = std::str::from_utf8(&line) else {
                    continue;
                };
                if let Some(value) = line.strip_prefix("HEX_STATUS ") {
                    *reader_status.lock().unwrap() = value.trim_end().to_owned();
                }
            }
            *reader_status.lock().unwrap() = "offline".into();
        });
        Ok(Self {
            user_id,
            child,
            status,
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Closing stdin lets the bundled worker and its packager exit cleanly.
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

#[tauri::command]
pub fn collector_status(
    collector: tauri::State<'_, Collector>,
    api: tauri::State<'_, Api>,
    updates: tauri::State<'_, crate::updates::Updates>,
    user_id: i64,
) -> String {
    if updates.required.load(std::sync::atomic::Ordering::Acquire) {
        collector.stop();
        return "updateRequired".into();
    }
    let mut worker = collector.0.lock().unwrap();
    let needs_start = match worker.as_mut() {
        Some(current) => {
            current.user_id != user_id || !matches!(current.child.try_wait(), Ok(None))
        }
        None => true,
    };
    if needs_start {
        *worker = None;
        *worker = Worker::start(user_id, api.origin()).ok();
    }
    worker
        .as_ref()
        .map(|worker| worker.status.lock().unwrap().clone())
        .unwrap_or_else(|| "offline".into())
}

#[tauri::command]
pub fn collector_pair(
    collector: tauri::State<'_, Collector>,
    user_id: i64,
    code: String,
) -> Result<(), String> {
    if code.len() != 32
        || !code
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err("Invalid pairing code".into());
    }
    let mut worker = collector.0.lock().unwrap();
    let worker = worker
        .as_mut()
        .filter(|worker| worker.user_id == user_id)
        .ok_or("Collector unavailable")?;
    let mut status = worker.status.lock().unwrap();
    if *status == "available" {
        let stdin = worker.child.stdin.as_mut().ok_or("Collector unavailable")?;
        writeln!(stdin, "{code}").map_err(|_| "Collector unavailable")?;
        stdin.flush().map_err(|_| "Collector unavailable")?;
        *status = "connecting".into();
    }
    Ok(())
}

#[tauri::command]
pub fn collector_stop(collector: tauri::State<'_, Collector>, user_id: i64) {
    let mut worker = collector.0.lock().unwrap();
    if worker
        .as_ref()
        .is_some_and(|worker| worker.user_id == user_id)
    {
        *worker = None;
    }
}

impl Collector {
    pub fn stop(&self) {
        *self.0.lock().unwrap() = None;
    }
}
