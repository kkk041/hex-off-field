use std::{
    fs, io,
    path::{Path, PathBuf},
    os::windows::{ffi::OsStringExt, fs::MetadataExt},
};
use tauri::{App, Manager, WebviewWindow};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};
use ::windows::{
    core::w,
    Win32::{
        Foundation::ERROR_CANCELLED,
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
        UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_PICKFOLDERS, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH},
    },
};

const REGISTRY: &str = r"Software\HexOffField\Desktop";
const PROFILE: &str = r"EBWebView\Default";
const OWNER: &str = ".hexofffield-profile";
const REPARSE_POINT: u32 = 0x400;

struct Location {
    active: PathBuf,
    default: PathBuf,
    warning: Option<String>,
}

#[derive(serde::Serialize)]
pub struct StorageInfo {
    active: PathBuf,
    pending: Option<PathBuf>,
    default: PathBuf,
    warning: Option<String>,
}

fn registry() -> io::Result<RegKey> {
    Ok(RegKey::predef(HKEY_CURRENT_USER).create_subkey(REGISTRY)?.0)
}

fn read_path(key: &RegKey, name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(key.get_value::<String, _>(name).ok()?);
    if path.is_absolute() && path.parent().is_some() { Some(path) } else { None }
}

fn ordinary(path: &Path) -> io::Result<fs::Metadata> {
    let meta = path.symlink_metadata()?;
    if meta.file_attributes() & REPARSE_POINT != 0 {
        return Err(io::Error::other("不支持快捷方式或目录联接"));
    }
    Ok(meta)
}

fn copy_store(src: &Path, dst: &Path) -> io::Result<()> {
    ordinary(src)?;
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let info = ordinary(&from)?;
        if info.is_dir() {
            copy_store(&from, &to)?;
        } else if info.is_file() && entry.file_name() != "LOCK" {
            let bytes = fs::copy(&from, &to)?;
            if bytes != info.len() { return Err(io::Error::other("复制不完整")); }
        }
    }
    Ok(())
}

// WebView2 must be closed. Copy only persistent preferences and wallpaper stores,
// never session cookies, the browser cache or any unrelated files.
fn migrate(old: &Path, target: &Path) -> io::Result<()> {
    if target == old { return Ok(()); }
    if target.starts_with(old) || old.starts_with(target) {
        return Err(io::Error::other("数据目录不能互相包含"));
    }
    if target.try_exists()? {
        ordinary(target)?;
        if fs::read_dir(target)?.next().is_some() {
            return Err(io::Error::other("目标目录已有其他文件"));
        }
    }
    let parent = target.parent().ok_or_else(|| io::Error::other("目录无效"))?;
    fs::create_dir_all(parent)?;
    let stage = parent.join(format!(".hof-move-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    fs::create_dir(&stage)?;
    let result = (|| {
        for part in ["EBWebView", PROFILE] {
            let path = old.join(part);
            if path.try_exists()? { ordinary(&path)?; }
        }
        for store in ["Local Storage", "IndexedDB"] {
            let from = old.join(PROFILE).join(store);
            if from.try_exists()? { copy_store(&from, &stage.join(PROFILE).join(store))?; }
        }
        fs::write(stage.join(OWNER), "HexOffField")?;
        if target.try_exists()? { fs::remove_dir(target)?; }
        fs::rename(&stage, target)
    })();
    if result.is_err() { let _ = fs::remove_dir_all(&stage); }
    result
}

fn destination(base: &Path, active: &Path) -> io::Result<PathBuf> {
    if !base.is_absolute() || !base.is_dir() || base.starts_with(active) {
        return Err(io::Error::other("请选择当前数据目录以外的文件夹"));
    }
    for i in 0..100 {
        let name = if i == 0 { "HexOffField Data".to_string() } else { format!("HexOffField Data ({i})") };
        let path = base.join(name);
        if !path.try_exists()? {
            fs::create_dir(&path)?;
            fs::remove_dir(&path)?;
            return Ok(path);
        }
    }
    Err(io::Error::other("请选择其他位置"))
}

pub fn prepare(app: &App, collector: bool) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let default = app.path().app_local_data_dir()?;
    if collector {
        // The portable collector has a separate profile, shared by neither the browser nor the app.
        return Ok(default.with_file_name("com.hexofffield.collector"));
    }
    let key = registry()?;
    let mut active = read_path(&key, "ActiveData").unwrap_or_else(|| default.clone());
    let mut warning = None;
    if let Some(next) = read_path(&key, "NextData") {
        let moved = migrate(&active, &next).and_then(|()| key.set_value("ActiveData", &next.to_string_lossy().as_ref()));
        match moved {
            Ok(()) => {
                active = next;
                let _ = key.delete_value("NextData");
            }
            Err(err) => warning = Some(format!("未能迁移，已继续使用原位置。{err}")),
        }
    }
    app.manage(Location { active: active.clone(), default, warning });
    Ok(active)
}

#[tauri::command]
pub fn storage_info(app: tauri::AppHandle) -> Result<StorageInfo, String> {
    let location = app.try_state::<Location>().ok_or("仅桌面版可用")?;
    let key = registry().map_err(|e| e.to_string())?;
    Ok(StorageInfo {
        active: location.active.clone(),
        pending: read_path(&key, "NextData").filter(|next| next != &location.active),
        default: location.default.clone(),
        warning: location.warning.clone(),
    })
}

fn pick_folder(window: &WebviewWindow) -> Result<Option<PathBuf>, String> {
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    // This synchronous command runs on Tauri's STA thread.
    let select = || unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)?;
        dialog.SetTitle(w!("选择存放 HexOffField 数据的文件夹"))?;
        if let Err(e) = dialog.Show(Some(hwnd)) {
            if e.code() == ERROR_CANCELLED.to_hresult() { return Ok(None); }
            return Err(e);
        }
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = std::ffi::OsString::from_wide(name.as_wide());
        CoTaskMemFree(Some(name.0.cast()));
        Ok(Some(PathBuf::from(path)))
    };
    select().map_err(|e| format!("无法选择文件夹。{e}"))
}

#[tauri::command]
pub fn choose_storage(window: WebviewWindow, app: tauri::AppHandle) -> Result<StorageInfo, String> {
    let current = storage_info(app.clone())?;
    if let Some(folder) = pick_folder(&window)? {
        let target = destination(&folder, &current.active).map_err(|e| format!("请选择可写入的位置。{e}"))?;
        registry().and_then(|key| key.set_value("NextData", &target.to_string_lossy().as_ref())).map_err(|e| e.to_string())?;
    }
    storage_info(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("hof-qa-{}-{:?}", std::process::id(), std::thread::current().id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn migrates_preferences_and_wallpaper_only() {
        let root = Fixture::new();
        let src = root.0.join("旧目录");
        let dst = root.0.join("新版 data");
        fs::create_dir(&dst).unwrap();
        for name in [r"Local Storage\leveldb\0003.log", r"IndexedDB\壁纸\0001.ldb", r"Cache\Data", r"Local Storage\LOCK", "Cookies"] {
            let file = src.join(PROFILE).join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "测试").unwrap();
        }
        migrate(&src, &dst).unwrap();
        for name in [r"Local Storage\leveldb\0003.log", r"IndexedDB\壁纸\0001.ldb"] {
            assert_eq!(fs::read_to_string(dst.join(PROFILE).join(name)).unwrap(), "测试");
            assert!(src.join(PROFILE).join(name).is_file());
        }
        for name in ["Cache", r"Local Storage\LOCK", "Cookies"] { assert!(!dst.join(PROFILE).join(name).exists()); }
    }

    #[test]
    fn existing_data_and_nested_locations_are_protected() {
        let root = Fixture::new();
        let src = root.0.join("old");
        let dst = root.0.join("other");
        fs::create_dir(&src).unwrap();
        fs::create_dir(&dst).unwrap();
        fs::write(dst.join("keep.txt"), "保留").unwrap();
        assert!(migrate(&src, &dst).is_err());
        assert_eq!(fs::read_to_string(dst.join("keep.txt")).unwrap(), "保留");
        assert!(migrate(&src, &src.join("nested")).is_err());
        assert!(destination(&src, &src).is_err());
        let next = destination(&root.0, &src).unwrap();
        fs::create_dir(&next).unwrap();
        assert_ne!(next, destination(&root.0, &src).unwrap());
    }
}

#[tauri::command]
pub fn reset_storage(app: tauri::AppHandle) -> Result<StorageInfo, String> {
    let current = storage_info(app.clone())?;
    if current.pending.is_some() {
        registry().and_then(|key| key.delete_value("NextData")).map_err(|e| e.to_string())?;
    }
    storage_info(app)
}
