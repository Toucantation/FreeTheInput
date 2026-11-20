//! Functions the UI can call with `invoke(...)`.

use serde::Serialize;
use tauri::State;

use crate::devices::{self, DeviceScan};
use crate::model::Store;
use crate::store::AppState;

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
pub fn save_store(state: State<'_, AppState>, store: Store) -> Result<Store, String> {
    let mut next = store;
    next.normalize();
    next.validate()?;
    state.persist(&next)?;
    let mut current = state.store.lock().map_err(lock_error)?;
    *current = next.clone();
    Ok(next)
}

/// Looks for devices. Talking to devices can take a moment, so this runs on
/// a background thread to keep the window responsive.
#[tauri::command]
pub async fn scan_devices(state: State<'_, AppState>) -> Result<DeviceScan, String> {
    let settings = state.store.lock().map_err(lock_error)?.settings.clone();
    // Devices may have been replugged or OpenRGB restarted: send everything again next time.
    devices::clear_sent(&state.sent);
    tauri::async_runtime::spawn_blocking(move || devices::scan(&settings))
        .await
        .map_err(|e| e.to_string())
}

/// Sends a saved profile to the connected devices.
#[tauri::command]
pub async fn apply_profile(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<Vec<String>, String> {
    let (settings, profile) = {
        let store = state.store.lock().map_err(lock_error)?;
        let profile = store
            .profile(&profile_id)
            .cloned()
            .ok_or_else(|| format!("There's no profile with id \"{profile_id}\"."))?;
        (store.settings.clone(), profile)
    };
    let sent = state.sent.clone();
    tauri::async_runtime::spawn_blocking(move || devices::apply(&settings, &profile, &sent))
        .await
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub config_path: String,
    pub portable: bool,
}

#[tauri::command]
pub fn app_info(app: tauri::AppHandle, state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        config_path: state.path.display().to_string(),
        portable: state.portable,
    }
}
