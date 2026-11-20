// Hide the extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod devices;
mod model;
mod store;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            app.manage(store::AppState::load(config_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_store,
            commands::save_store,
            commands::list_devices,
            commands::apply_profile,
            commands::app_info,
        ])
        .run(tauri::generate_context!())
        .expect("FreeTheInput failed to start");
}
