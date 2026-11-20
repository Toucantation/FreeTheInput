// Hide the extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod commands;
mod devices;
mod games;
mod hidpp;
mod inject;
mod kbhook;
mod keys;
mod logitech;
mod model;
mod openrgb;
mod portable;
mod store;
mod switcher;
mod watcher;

use tauri::{Manager, WebviewWindowBuilder};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let portable_dir = portable::data_dir();
            let config_dir = match &portable_dir {
                Some(dir) => dir.clone(),
                None => app.path().app_config_dir()?,
            };
            app.manage(store::AppState::load(config_dir, portable_dir.is_some()));

            // The window is created here (not from tauri.conf.json) so that in
            // portable mode the web view's cache also stays next to the app.
            let window_config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("tauri.conf.json has no window")?;
            let mut window = WebviewWindowBuilder::from_config(app.handle(), &window_config)?;
            if let Some(dir) = &portable_dir {
                window = window.data_directory(dir.join("webview"));
            }
            window.build()?;

            // Notice devices coming and going (see watcher.rs).
            watcher::start(app.handle().clone());
            // Switch to a game's profile while it's played (see switcher.rs).
            switcher::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_store,
            commands::save_store,
            commands::scan_devices,
            commands::apply_profile,
            commands::app_info,
            commands::logitech_diagnostics,
            commands::list_steam_games,
            commands::list_open_programs,
            commands::game_art,
        ])
        .build(tauri::generate_context!())
        .expect("FreeTheInput failed to start")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                // Give Logitech mice back their own buttons and settings.
                actions::release_all();
                logitech::hand_back_all();
            }
        });
}
