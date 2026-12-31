use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::{Security::Credentials::*, Foundation::{GetLastError, ERROR_NOT_FOUND}};

#[derive(Serialize, Deserialize)]
pub struct Saved {
    username: String,
    password: String,
    expires: u64,
}

fn erase(key: *const u16) -> Result<Option<Saved>, String> {
    if unsafe { CredDeleteW(key, CRED_TYPE_GENERIC, 0) } == 0 && unsafe { GetLastError() } != ERROR_NOT_FOUND {
        return Err("无法清除 Windows 凭据".into());
    }
    Ok(None)
}

#[tauri::command]
pub fn credentials(
    api: tauri::State<'_, crate::api::Api>, action: String, username: Option<String>, password: Option<String>,
) -> Result<Option<Saved>, String> {
    let mut target: Vec<u16> = format!("HexOffField/{}\0", api.origin()).encode_utf16().collect();
    let key = target.as_mut_ptr();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_| "系统时间异常")?.as_secs();
    match action.as_str() {
        "clear" => erase(key),
        "save" => {
            let data = Saved { username: username.ok_or("缺少账号")?, password: password.ok_or("缺少密码")?, expires: now + 30*86400 };
            let mut blob = serde_json::to_vec(&data).map_err(|_| "无法保存凭据")?;
            let mut name: Vec<u16> = data.username.encode_utf16().chain([0]).collect();
            let item = CREDENTIALW {
                Type: CRED_TYPE_GENERIC, TargetName: key, Persist: CRED_PERSIST_LOCAL_MACHINE,
                UserName: name.as_mut_ptr(), CredentialBlob: blob.as_mut_ptr(),
                CredentialBlobSize: blob.len() as u32, ..Default::default()
            };
            if unsafe { CredWriteW(&item, 0) } == 0 { return Err("无法保存 Windows 凭据".into()); }
            Ok(None)
        }
        "read" => {
            let mut ptr = std::ptr::null_mut();
            if unsafe { CredReadW(key, CRED_TYPE_GENERIC, 0, &mut ptr) } == 0 {
                return if unsafe { GetLastError() } == ERROR_NOT_FOUND { Ok(None) } else { Err("无法读取 Windows 凭据".into()) };
            }
            // CredReadW owns the buffer until CredFree. Deserialize an owned copy.
            let item = unsafe { &*ptr };
            let saved = if item.CredentialBlob.is_null() { None } else {
                let bytes = unsafe { std::slice::from_raw_parts(item.CredentialBlob, item.CredentialBlobSize as usize) };
                serde_json::from_slice::<Saved>(bytes).ok()
            };
            unsafe { CredFree(ptr.cast()) };
            if saved.as_ref().is_some_and(|s| s.expires > now && s.expires <= now + 30*86400) { Ok(saved) } else { erase(key) }
        }
        _ => Err("未知操作".into()),
    }
}
