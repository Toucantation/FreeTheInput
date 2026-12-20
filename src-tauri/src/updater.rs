//! Updates from GitHub Releases. Only builds made by the release workflow
//! with the signing key can update: that workflow adds the updater's
//! settings (tauri.updater.conf.json: where to look, the public key that
//! every update must be signed with). Other builds (pull request test
//! builds, "Latest build") have no updater and say so in Settings.
//!
//! An installed copy downloads the update, checks its signature, and runs
//! the installer, which restarts FreeTheInput. A portable copy can't be
//! updated in place (the installer would install a second copy), so it only
//! says there's a new version and where to get it.

use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;

use crate::store::AppState;

/// Sent to the window when a check finds a newer version.
pub const EVENT: &str = "update-available";
/// Where a portable copy's user downloads the new version.
pub const RELEASES_PAGE: &str = "https://github.com/Toucantation/FreeTheInput/releases/latest";
/// How often a copy left running checks again.
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// The first check waits until devices are set up.
const FIRST_AFTER: Duration = Duration::from_secs(30);

/// What Settings shows about updates.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    /// This build can update (it was made with the signing key).
    pub supported: bool,
    pub portable: bool,
    pub current: String,
    /// Checked since FreeTheInput started.
    pub checked: bool,
    /// A newer version, when the last check found one.
    pub latest: Option<String>,
    /// Its release notes.
    pub notes: Option<String>,
    /// Why the last check or install failed.
    pub error: Option<String>,
    pub page: String,
}

fn last() -> &'static Mutex<Option<UpdateStatus>> {
    static L: Mutex<Option<UpdateStatus>> = Mutex::new(None);
    &L
}

/// Whether this build has the updater's settings (see the top).
pub fn configured(config: &tauri::Config) -> bool {
    config.plugins.0.contains_key("updater")
}

fn base(app: &AppHandle) -> UpdateStatus {
    UpdateStatus {
        supported: configured(app.config()),
        portable: app
            .try_state::<AppState>()
            .map(|s| s.portable)
            .unwrap_or(false),
        current: app.package_info().version.to_string(),
        page: RELEASES_PAGE.into(),
        ..Default::default()
    }
}

/// The last check's result, or what's known without checking.
pub fn status(app: &AppHandle) -> UpdateStatus {
    last()
        .lock()
        .ok()
        .and_then(|l| l.clone())
        .unwrap_or_else(|| base(app))
}

/// Asks GitHub for a newer version.
/// What a failed check says in Settings. No release published yet (or the
/// newest has no update files) isn't something the user did wrong.
fn check_error(e: &tauri_plugin_updater::Error) -> String {
    match e {
        tauri_plugin_updater::Error::ReleaseNotFound => {
            "No release with updates has been published yet, so there's nothing to check against."
                .into()
        }
        e => format!("Couldn't check for updates: {e}"),
    }
}

pub async fn check(app: &AppHandle) -> UpdateStatus {
    let mut s = base(app);
    if s.supported {
        match app.updater() {
            Err(e) => s.error = Some(e.to_string()),
            Ok(u) => match u.check().await {
                Ok(Some(found)) => {
                    s.latest = Some(found.version.clone());
                    s.notes = found.body.clone();
                }
                Ok(None) => {}
                Err(e) => s.error = Some(check_error(&e)),
            },
        }
        s.checked = true;
    }
    if let Ok(mut l) = last().lock() {
        *l = Some(s.clone());
    }
    s
}

/// Downloads the newer version, checks its signature, gives the devices
/// back (as when quitting) and runs its installer, which restarts
/// FreeTheInput. Returns only if something went wrong.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let s = base(app);
    if !s.supported {
        return Err("This copy of FreeTheInput can't update itself.".into());
    }
    if s.portable {
        return Err(format!(
            "The portable version doesn't update itself: download the new one from {RELEASES_PAGE} and replace this folder's FreeTheInput.exe."
        ));
    }
    let found = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Couldn't check for updates: {e}"))?
        .ok_or("FreeTheInput is already up to date.")?;
    let bytes = found
        .download(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Couldn't download version {}: {e}", found.version))?;
    // The installer closes FreeTheInput without the usual quitting steps.
    crate::hand_back();
    found
        .install(bytes)
        .map_err(|e| format!("Couldn't install version {}: {e}", found.version))?;
    app.restart()
}

/// Checks soon after starting and then once a day, if Settings allow;
/// installs, or tells the user, when there's a newer version.
pub fn start(app: AppHandle) {
    if !configured(app.config()) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_AFTER);
        loop {
            let (check_on, install_on) = app
                .state::<AppState>()
                .store
                .lock()
                .map(|s| (s.settings.check_updates, s.settings.install_updates))
                .unwrap_or((false, false));
            if check_on {
                let s = tauri::async_runtime::block_on(check(&app));
                if let Some(v) = &s.latest {
                    if install_on && !s.portable {
                        let _ =
                            crate::notify::show(&app, &format!("Updating FreeTheInput to {v}…"));
                        if let Err(e) = tauri::async_runtime::block_on(install(&app)) {
                            if let Ok(mut l) = last().lock() {
                                if let Some(l) = l.as_mut() {
                                    l.error = Some(e);
                                }
                            }
                        }
                    } else {
                        let _ = crate::notify::show(
                            &app,
                            &format!("FreeTheInput {v} is available. Update from Settings."),
                        );
                    }
                    let _ = app.emit(EVENT, ());
                }
            }
            std::thread::sleep(EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_release_yet_is_said_plainly() {
        let msg = check_error(&tauri_plugin_updater::Error::ReleaseNotFound);
        assert!(msg.starts_with("No release"));
    }
}
