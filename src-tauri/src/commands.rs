//! Functions the UI can call with `invoke(...)`.

use serde::Serialize;
use tauri::State;

use crate::autostart;
use crate::devices::{self, DeviceScan};
use crate::games::{self, Game};
use crate::logitech;
use crate::model::Store;
use crate::store::AppState;
use crate::tray;

fn lock_error<T>(_: T) -> String {
    "Internal error: the profile store is locked.".to_string()
}

#[tauri::command]
pub fn load_store(state: State<'_, AppState>) -> Result<Store, String> {
    let store = state.store.lock().map_err(lock_error)?;
    Ok(store.clone())
}

/// Saves the whole store and returns it as saved (after repairs).
#[tauri::command]
pub fn save_store(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    store: Store,
) -> Result<Store, String> {
    let mut next = store;
    next.normalize();
    next.validate()?;
    let (was_starting, was_active) = {
        let current = state.store.lock().map_err(lock_error)?;
        (
            current.settings.start_with_computer,
            current.active_profile_id.clone(),
        )
    };
    if next.settings.start_with_computer != was_starting {
        if let Err(e) = autostart::set(next.settings.start_with_computer) {
            // Keep the switch showing what's really set up.
            eprintln!("FreeTheInput: couldn't change starting with the computer: {e}");
            next.settings.start_with_computer = was_starting;
        }
    }
    state.persist(&next)?;
    {
        let mut current = state.store.lock().map_err(lock_error)?;
        *current = next.clone();
    }
    tray::refresh(&app);
    if next.active_profile_id != was_active {
        if let Some(p) = next.profile(&next.active_profile_id) {
            crate::notify::profile_active(&app, &p.name);
        }
    }
    Ok(next)
}

/// Looks for devices. Talking to devices can take a moment, so this runs on
/// a background thread to keep the window responsive. `force` is the
/// Refresh button: ask every device again and resend everything.
#[tauri::command]
pub async fn scan_devices(state: State<'_, AppState>, force: bool) -> Result<DeviceScan, String> {
    let settings = state.store.lock().map_err(lock_error)?.settings.clone();
    if force {
        devices::clear_sent(&state.sources.sent);
    }
    let sources = state.sources.clone();
    tauri::async_runtime::spawn_blocking(move || devices::scan(&settings, &sources, force))
        .await
        .map_err(|e| e.to_string())
}

/// Sends a saved profile to the connected devices.
#[tauri::command]
pub async fn apply_profile(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<Vec<String>, String> {
    let (settings, profile, shared) = {
        let store = state.store.lock().map_err(lock_error)?;
        let profile = store
            .profile(&profile_id)
            .cloned()
            .ok_or_else(|| format!("There's no profile with id \"{profile_id}\"."))?;
        (store.settings.clone(), profile, store.shared_macros.clone())
    };
    let sources = state.sources.clone();
    tauri::async_runtime::spawn_blocking(move || {
        devices::apply(&settings, &profile, &shared, &sources)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Installed Steam games, to link to a profile.
#[tauri::command]
pub async fn list_steam_games() -> Result<Vec<Game>, String> {
    tauri::async_runtime::spawn_blocking(games::steam_games)
        .await
        .map_err(|e| e.to_string())
}

/// Programs open right now, to link to a profile.
#[tauri::command]
pub async fn list_open_programs() -> Result<Vec<Game>, String> {
    tauri::async_runtime::spawn_blocking(games::open_programs)
        .await
        .map_err(|e| e.to_string())
}

/// A picture for a game (Steam cover art, or the program's icon), as a
/// data: URL, or null if there is none.
#[tauri::command]
pub async fn game_art(
    app_id: Option<String>,
    path: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || games::art(app_id.as_deref(), path.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

/// A read-only report of every Logitech receiver and device, for support.
#[tauri::command]
pub async fn logitech_diagnostics() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(logitech::diagnostics)
        .await
        .map_err(|e| e.to_string())
}

/// Runs a Logitech test recipe (Settings → Test commands).
#[tauri::command]
pub async fn logitech_recipe(recipe: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || logitech::run_recipe(&recipe))
        .await
        .map_err(|e| e.to_string())
}

/// Shows a test notification (Settings).
#[tauri::command]
pub fn notify_test(app: tauri::AppHandle) -> Result<(), String> {
    crate::notify::test(&app)
}

/// Starts setting up G-keys (Map Keybinds): each G-key pressed from now on
/// is recorded, and does nothing else.
#[tauri::command]
pub fn gkey_learn_start() {
    logitech::learn_gkeys_start();
}

/// The G-key numbers recorded so far, in the order pressed (None when not
/// setting up G-keys).
#[tauri::command]
pub fn gkey_learn_heard() -> Option<Vec<u8>> {
    logitech::learn_gkeys_heard()
}

/// Stops setting up G-keys, returning what was recorded.
#[tauri::command]
pub fn gkey_learn_stop() -> Vec<u8> {
    logitech::learn_gkeys_stop()
}

/// Records what Logitech devices send for a few seconds, for working out
/// what an unknown key sends. Only listens.
#[tauri::command]
pub async fn logitech_listen(seconds: u64) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || logitech::listen(seconds))
        .await
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub config_path: String,
    pub portable: bool,
    /// "windows", "linux", ...
    pub os: String,
    /// Whether the tray icon is showing (some Linux desktops have none).
    pub tray: bool,
    /// Where a new portable copy's settings were brought over from.
    pub carried_from: Option<String>,
}

/// The licenses of the libraries and data FreeTheInput is built with
/// (THIRD-PARTY-NOTICES.md, made by cargo-about), for the About page.
#[tauri::command]
pub fn third_party_notices() -> &'static str {
    include_str!("../../THIRD-PARTY-NOTICES.md")
}

#[tauri::command]
pub fn app_info(app: tauri::AppHandle, state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        config_path: state.path.display().to_string(),
        portable: state.portable,
        os: std::env::consts::OS.to_string(),
        tray: tray::available(),
        carried_from: state.carried_from.as_ref().map(|p| p.display().to_string()),
    }
}

/// Whether a Corsair Commander is plugged in (the Fans & Lighting page is
/// only listed then).
#[tauri::command]
pub async fn cooling_present() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(logitech::corsair_present)
        .await
        .map_err(|e| e.to_string())
}

/// What Settings shows about updates; `check` asks GitHub for a newer version
/// first.
#[tauri::command]
pub async fn update_status(app: tauri::AppHandle, check: bool) -> crate::updater::UpdateStatus {
    if check {
        crate::updater::check(&app).await
    } else {
        crate::updater::status(&app)
    }
}

/// Installs the newer version and restarts (returns only on failure).
#[tauri::command]
pub async fn update_install(app: tauri::AppHandle) -> Result<(), String> {
    crate::updater::install(&app).await
}

/// The hottest graphics card's temperature (NVIDIA), for fans that follow it.
#[tauri::command]
pub async fn gpu_status() -> Result<crate::gpu::GpuTemp, String> {
    tauri::async_runtime::spawn_blocking(crate::gpu::read)
        .await
        .map_err(|e| e.to_string())?
}

/// Every Corsair Commander and what it reports: fans, temperatures, LEDs.
#[tauri::command]
pub async fn cooling_status(force: Option<bool>) -> Result<Vec<crate::corsair::Commander>, String> {
    let force = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || logitech::corsair_commanders(force))
        .await
        .map_err(|e| e.to_string())
}
