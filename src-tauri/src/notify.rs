//! Desktop notifications (Windows notification center, Linux desktop
//! notifications), e.g. "Profile 2 profile now active".
//!
//! Windows only shows notifications from apps it knows: installed apps get
//! a Start menu shortcut with the app's id. The portable copy has none, so
//! at start FreeTheInput registers its id (with its name and icon) under
//! HKCU\Software\Classes\AppUserModelId, which is how apps without an
//! installer get notifications.

use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::store::AppState;

/// When a notification was sent, and its text or why it failed.
type Sent = (u64, Result<String, String>);

/// How the last notification went, for the diagnostics report.
fn last() -> &'static Mutex<Option<Sent>> {
    static L: OnceLock<Mutex<Option<Sent>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(None))
}

/// How Windows was told about FreeTheInput (or why it couldn't be).
fn registration() -> &'static Mutex<Option<Result<(), String>>> {
    static R: OnceLock<Mutex<Option<Result<(), String>>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(None))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Shows a notification, noting how it went.
pub fn show(app: &AppHandle, body: &str) -> Result<(), String> {
    let result = app
        .notification()
        .builder()
        .title("FreeTheInput")
        .body(body)
        .show()
        .map_err(|e| e.to_string());
    if let Ok(mut l) = last().lock() {
        *l = Some((now(), result.clone().map(|_| body.to_string())));
    }
    if let Err(e) = &result {
        eprintln!("FreeTheInput: couldn't show a notification: {e}");
    }
    result
}

/// Tells the user which profile is now active, if they want to know.
pub fn profile_active(app: &AppHandle, name: &str) {
    let wanted = app
        .state::<AppState>()
        .store
        .lock()
        .map(|s| s.settings.notify_profile_change)
        .unwrap_or(false);
    if wanted {
        let _ = show(app, &format!("{name} profile now active"));
    }
}

/// A test notification (Settings), whether or not profile notifications
/// are on.
pub fn test(app: &AppHandle) -> Result<(), String> {
    show(app, "Notifications are working.")
}

/// For the diagnostics report: how Windows was told about FreeTheInput,
/// and how the last notification went.
pub fn status() -> String {
    let reg = match registration().lock().ok().and_then(|r| r.clone()) {
        Some(Ok(())) => "registered with Windows".to_string(),
        Some(Err(e)) => format!("couldn't register with Windows: {e}"),
        None if cfg!(windows) => "not registered with Windows yet".to_string(),
        None => "no registration needed".to_string(),
    };
    let shown = match last().lock().ok().and_then(|l| l.clone()) {
        None => "none sent since start".to_string(),
        Some((at, result)) => {
            let ago = now().saturating_sub(at) / 60;
            match result {
                Ok(body) => format!("last one sent {ago} min ago (\"{body}\")"),
                Err(e) => format!("last one FAILED {ago} min ago: {e}"),
            }
        }
    };
    format!("Notifications: {reg}; {shown}")
}

/// Registers FreeTheInput's app id with Windows (name and icon), so its
/// notifications show without an installed shortcut (the portable copy).
/// Writes the icon to `icon_dir`. Does nothing on other systems.
pub fn register(app: &AppHandle, icon_dir: &std::path::Path) {
    #[cfg(windows)]
    {
        let id = app.config().identifier.clone();
        let result = register_windows(&id, icon_dir);
        if let Err(e) = &result {
            eprintln!("FreeTheInput: couldn't register for notifications: {e}");
        }
        if let Ok(mut r) = registration().lock() {
            *r = Some(result);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, icon_dir);
    }
}

#[cfg(windows)]
fn register_windows(id: &str, icon_dir: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let key = format!(r"HKCU\Software\Classes\AppUserModelId\{id}");
    let icon = icon_dir.join("notification-icon.png");
    let _ = std::fs::create_dir_all(icon_dir);
    let icon_ok = std::fs::write(&icon, include_bytes!("../icons/128x128.png")).is_ok();
    let mut values = vec![("DisplayName", "FreeTheInput".to_string())];
    if icon_ok {
        values.push(("IconUri", icon.display().to_string()));
    }
    for (name, data) in values {
        let out = std::process::Command::new("reg")
            .args(["add", &key, "/v", name, "/t", "REG_SZ", "/d", &data, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
    }
    Ok(())
}
