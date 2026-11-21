//! Desktop notifications (Windows notification center, Linux desktop
//! notifications), e.g. "Profile 2 profile now active".

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::store::AppState;

/// Tells the user which profile is now active, if they want to know.
pub fn profile_active(app: &AppHandle, name: &str) {
    let wanted = app
        .state::<AppState>()
        .store
        .lock()
        .map(|s| s.settings.notify_profile_change)
        .unwrap_or(false);
    if !wanted {
        return;
    }
    if let Err(e) = app
        .notification()
        .builder()
        .title("FreeTheInput")
        .body(format!("{name} profile now active"))
        .show()
    {
        eprintln!("FreeTheInput: couldn't show a notification: {e}");
    }
}
