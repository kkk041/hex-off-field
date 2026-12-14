fn main() {
    println!("cargo:rerun-if-env-changed=HEXOFFFIELD_SERVER_URL");
    println!(
        "cargo:rustc-env=HEX_COLLECTOR_TARGET={}",
        std::env::var("TARGET").unwrap()
    );
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "api_request",
            "collector_status",
            "collector_pair",
            "collector_stop",
        ]),
    ))
    .expect("could not generate desktop permissions");
}
