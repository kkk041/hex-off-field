fn main() {
    println!("cargo:rerun-if-env-changed=HEXOFFFIELD_SERVER_URL");
    println!("cargo:rerun-if-env-changed=HEXOFFFIELD_UPDATER_PUBLIC_KEY");
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        assert!(std::env::var("HEXOFFFIELD_UPDATER_PUBLIC_KEY").is_ok_and(|key| !key.trim().is_empty()),
            "正式桌面版需要更新公钥，请使用 build-desktop-release.ps1 构建");
        assert!(std::env::var("HEXOFFFIELD_SERVER_URL").is_ok_and(|origin| origin.starts_with("https://")),
            "正式桌面版需要 HTTPS 服务地址，请使用 build-desktop-release.ps1 构建");
    }
    if std::env::var_os("CARGO_FEATURE_TAURI_CUSTOM_PROTOCOL").is_some() || std::env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rerun-if-changed=../dist-desktop/index.html");
        let html = std::fs::read_to_string("../dist-desktop/index.html").expect("缺少桌面构建资源");
        let portable = std::env::var_os("CARGO_FEATURE_COLLECTOR_ONLY").is_some();
        assert_eq!(html.contains("hexofffield-collector-entry"), portable, "前端入口与构建目标不一致");
    }
    println!(
        "cargo:rustc-env=HEX_COLLECTOR_TARGET={}",
        std::env::var("TARGET").unwrap()
    );
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "storage_info", "choose_storage", "reset_storage", "collector_mode", "credentials", "window_action", "api_avatar", "api_request",
            "collector_status",
            "collector_draft",
            "collector_pair",
            "collector_stop",
            "desktop_check_update",
            "desktop_install_update",
            "desktop_exit",
        ]),
    ))
    .expect("could not generate desktop permissions");
}
