fn main() {
    println!("cargo:rerun-if-env-changed=HEXOFFFIELD_SERVER_URL");
    println!("cargo:rerun-if-env-changed=HEXOFFFIELD_UPDATER_PUBLIC_KEY");
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        assert!(std::env::var("HEXOFFFIELD_UPDATER_PUBLIC_KEY").is_ok_and(|key| !key.trim().is_empty()),
            "正式桌面版需要更新公钥，请使用 build-desktop-release.ps1 构建");
        assert!(std::env::var("HEXOFFFIELD_SERVER_URL").is_ok_and(|origin| origin.starts_with("https://")),
            "正式桌面版需要 HTTPS 服务地址，请使用 build-desktop-release.ps1 构建");
    }
    println!(
        "cargo:rustc-env=HEX_COLLECTOR_TARGET={}",
        std::env::var("TARGET").unwrap()
    );
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "collector_mode", "credentials", "window_action", "api_avatar", "api_request",
            "collector_status",
            "collector_pair",
            "collector_stop",
            "desktop_check_update",
            "desktop_install_update",
            "desktop_exit",
        ]),
    ))
    .expect("could not generate desktop permissions");
}
