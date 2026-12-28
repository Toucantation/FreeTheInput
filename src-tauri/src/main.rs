// Hide the extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod autostart;
mod bugreport;
mod commands;
mod crashlog;
mod datadir;
mod devices;
mod gamepad;
mod games;
mod hangwatch;
mod hidlist;
mod hidpp;
mod images;
mod inject;
mod inputs;
mod kbhook;
mod keys;
mod logitech;
mod lookup;
mod model;
mod mousehook;
mod notify;
mod overlay;
mod picks;
mod portable;
mod ratbag;
mod razer;
mod single;
mod steelseries;
mod store;
mod switcher;
mod tray;
mod updater;
mod usbids;
mod watcher;

use tauri::{Manager, WebviewWindowBuilder};

/// Gives the devices back their own settings, as when quitting: Logitech
/// mice their buttons and settings. Also run before an update's installer
/// closes FreeTheInput.
pub fn hand_back() {
    actions::release_all();
    logitech::hand_back_all();
    logitech::release_gkeys();
}

fn main() {
    // Already running: that copy shows its window, and this one stops.
    if !single::claim() {
        return;
    }
    let minimized = std::env::args().any(|a| a == autostart::MINIMIZED_ARG);
    let context = tauri::generate_context!();
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init());
    // Only release builds made with the signing key can update (updater.rs).
    if updater::configured(context.config()) {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    builder
        .setup(move |app| {
            let portable_dir = portable::data_dir();
            // The usual settings folder, and the one used up to 0.1.2.
            let old_home = app.path().app_config_dir()?;
            let mut home_dir = datadir::usual(app.path().local_data_dir().ok(), &old_home);
            if portable_dir.is_some() {
                datadir::bring_notes(&old_home, &home_dir);
            } else {
                match datadir::bring_over(&old_home, &home_dir) {
                    Ok(_) =>
                    {
                        #[cfg(windows)]
                        if let Ok(old_cache) = app.path().app_local_data_dir() {
                            std::thread::spawn(move || datadir::drop_old_cache(&old_cache));
                        }
                    }
                    Err(e) => {
                        eprintln!("FreeTheInput: couldn't move the settings folder: {e}");
                        home_dir = old_home.clone();
                    }
                }
            }
            let config_dir = match &portable_dir {
                Some(dir) => dir.clone(),
                None => home_dir.clone(),
            };
            // Lets Windows show FreeTheInput's notifications (the portable
            // copy has no Start menu shortcut to do it).
            {
                let handle = app.handle().clone();
                let dir = config_dir.clone();
                std::thread::spawn(move || notify::register(&handle, &dir));
            }
            crashlog::init(&config_dir);
            // Notice if the window stops answering (see hangwatch.rs).
            hangwatch::start(app.handle().clone(), &config_dir);
            // A new portable copy starts with the settings used last.
            let carried_from = portable_dir
                .as_ref()
                .and_then(|dir| store::carry_over(dir, &home_dir, &old_home));
            store::note_data_folder(&config_dir, &home_dir);
            picks::load(config_dir.join("macro-picks.json"));
            let mut state = store::AppState::load(config_dir, portable_dir.is_some());
            state.carried_from = carried_from;
            if let Ok(mut store) = state.store.lock() {
                store::keep_install_id(&mut store, &home_dir);
            }
            // Portable mode keeps the web view's cache next to the app too.
            datadir::set_webview(match &portable_dir {
                Some(dir) => Some(dir.join(datadir::WEBVIEW_FOLDER)),
                None if cfg!(windows) => Some(home_dir.join(datadir::WEBVIEW_FOLDER)),
                None => None,
            });
            state.home = Some(home_dir);
            app.manage(state);

            // The window is created here (not from tauri.conf.json) so that
            // the web view's cache goes in our own folder (datadir.rs).
            let mut window_config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("tauri.conf.json has no window")?;
            if minimized {
                // Started with the computer: stay in the tray.
                window_config.visible = false;
            }
            let mut window = WebviewWindowBuilder::from_config(app.handle(), &window_config)?;
            if let Some(dir) = datadir::webview() {
                window = window.data_directory(dir);
            }
            let window = window.build()?;

            // The tray, and closing the window into it.
            tray::create(app.handle());
            let handle = app.handle().clone();
            window.on_window_event(move |event| {
                // The main window closed for good: quit, even though the
                // (hidden) overlay window is still there.
                if let tauri::WindowEvent::Destroyed = event {
                    handle.exit(0);
                    return;
                }
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    let keep = handle
                        .state::<store::AppState>()
                        .store
                        .lock()
                        .map(|s| s.settings.close_to_tray)
                        .unwrap_or(false);
                    if keep && tray::available() {
                        api.prevent_close();
                        if let Some(w) = handle.get_webview_window("main") {
                            let _ = w.hide();
                        }
                    }
                }
            });
            let shower = app.handle().clone();
            single::on_show(move || tray::show_window(&shower));

            // Keep the start-up entry pointing at this copy of the app.
            let starts = app
                .state::<store::AppState>()
                .store
                .lock()
                .map(|s| s.settings.start_with_computer)
                .unwrap_or(false);
            if starts {
                let _ = autostart::set(true);
            }

            // Notice devices coming and going (see watcher.rs).
            watcher::start(app.handle().clone());
            // Switch to a game's profile while it's played (see switcher.rs).
            switcher::start(app.handle().clone());
            // Game controller buttons (Windows; see gamepad.rs).
            gamepad::start();
            // The in-game macro overlay (see overlay.rs).
            overlay::start(app.handle().clone());
            // Look for a newer version now and then (see updater.rs).
            updater::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_store,
            commands::save_store,
            commands::scan_devices,
            commands::apply_profile,
            commands::app_info,
            commands::save_bug_report,
            commands::save_mouse_drawing,
            commands::fetch_image,
            commands::cut_out,
            commands::lookup_available,
            commands::lookup_device,
            commands::lookup_answer,
            commands::lookup_layout,
            commands::lookup_photos,
            commands::lookup_note,
            commands::third_party_notices,
            commands::logitech_diagnostics,
            commands::logitech_listen,
            commands::logitech_recipe,
            commands::pick_buttons,
            commands::gkey_learn_start,
            commands::gkey_learn_heard,
            commands::gkey_learn_stop,
            commands::notify_test,
            commands::list_steam_games,
            commands::list_open_programs,
            commands::game_art,
            commands::update_status,
            commands::update_install,
            overlay::overlay_state,
            overlay::overlay_edit,
            overlay::overlay_drag,
        ])
        .build(context)
        .expect("FreeTheInput failed to start")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                hand_back();
            }
        });
}
