//! The tray icon: switch profiles, open the window, or quit. Closing the
//! window can leave FreeTheInput running here, so buttons, keys, lighting
//! and automatic switching keep working.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::store::AppState;
use crate::switcher;

const TRAY_ID: &str = "main";

/// Whether the tray icon was made (some Linux desktops have no tray).
static TRAY_OK: AtomicBool = AtomicBool::new(false);

pub fn available() -> bool {
    TRAY_OK.load(Ordering::SeqCst)
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let (profiles, active) = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        (store.profiles.clone(), store.active_profile_id.clone())
    };
    let mut items: Vec<Box<dyn IsMenuItem<Wry>>> = vec![
        Box::new(MenuItem::with_id(
            app,
            "open",
            "Open FreeTheInput",
            true,
            None::<&str>,
        )?),
        Box::new(PredefinedMenuItem::separator(app)?),
    ];
    for p in &profiles {
        items.push(Box::new(CheckMenuItem::with_id(
            app,
            format!("profile:{}", p.id),
            &p.name,
            true,
            p.id == active,
            None::<&str>,
        )?));
    }
    items.push(Box::new(PredefinedMenuItem::separator(app)?));
    items.push(Box::new(MenuItem::with_id(
        app,
        "quit",
        "Quit FreeTheInput",
        true,
        None::<&str>,
    )?));
    let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(|b| b.as_ref()).collect();
    Menu::with_items(app, &refs)
}

/// Shows the main window and brings it to the front.
pub fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn create(app: &AppHandle) {
    let Some(icon) = app.default_window_icon().cloned() else {
        return;
    };
    let Ok(menu) = menu(app) else {
        return;
    };
    let built = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("FreeTheInput")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "quit" => app.exit(0),
            id => {
                if let Some(profile) = id.strip_prefix("profile:") {
                    // Not on the window's thread: sending a profile talks to
                    // the devices, which can take a moment.
                    let app = app.clone();
                    let profile = profile.to_string();
                    std::thread::spawn(move || switcher::set_active(&app, &profile));
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        })
        .build(app);
    TRAY_OK.store(built.is_ok(), Ordering::SeqCst);
}

/// Updates the profile list and check mark (after a save or a switch).
pub fn refresh(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ID), menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}
