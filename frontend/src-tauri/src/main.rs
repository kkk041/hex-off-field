#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod credentials;
mod windows;
mod storage;
mod collector;
mod updates;

use tauri::Manager;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tauri::Builder::default()
        .manage(api::Api::new()?)
        .manage(collector::Collector::default())
        .manage(updates::Updates::default())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(windows::setup)
        .invoke_handler(tauri::generate_handler![
            api::api_request,
            api::api_avatar,
            collector::collector_status,
            collector::collector_draft,
            collector::collector_pair,
            collector::collector_stop,
            updates::desktop_check_update,
            updates::desktop_install_update,
            updates::desktop_exit,
            credentials::credentials,
            storage::storage_info,
            storage::choose_storage,
            storage::reset_storage,
            windows::collector_mode,
            windows::window_action
        ])
        .build(tauri::generate_context!())?
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<collector::Collector>().stop();
            }
        });
    Ok(())
}
