#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod collector;

use tauri::Manager;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tauri::Builder::default()
        .manage(api::Api::new()?)
        .manage(collector::Collector::default())
        .invoke_handler(tauri::generate_handler![
            api::api_request,
            collector::collector_status,
            collector::collector_pair,
            collector::collector_stop
        ])
        .build(tauri::generate_context!())?
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<collector::Collector>().stop();
            }
        });
    Ok(())
}
