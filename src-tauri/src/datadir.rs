//! Where the installed FreeTheInput keeps its files.
//!
//! - Windows: `%LOCALAPPDATA%\FreeTheInput\Data`, inside the folder the
//!   installer puts the app in, so everything is in one place. The window's
//!   web cache is in `Data\webview`.
//! - Elsewhere: the usual settings folder for the app.
//!
//! Up to 0.1.2, Windows had the settings in `%APPDATA%\<identifier>` and the
//! web cache in `%LOCALAPPDATA%\<identifier>`. The first start after that
//! copies the settings over. The old folder is only read, and stays as a
//! backup.
//!
//! The folder can't be called `FreeTheInput-data`: next to the app, that
//! name means portable mode (portable.rs).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::store::{INSTALL_ID_NOTE, LAST_DATA_NOTE, STORE_FILE};

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
const APP_FOLDER: &str = "FreeTheInput";
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
const DATA_FOLDER: &str = "Data";
pub const WEBVIEW_FOLDER: &str = "webview";

/// The usual settings folder: in `local` (`%LOCALAPPDATA%`) on Windows, and
/// `old` (the one the system suggests) elsewhere.
pub fn usual(local: Option<PathBuf>, old: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(local) = local {
        return in_local(&local);
    }
    let _ = local;
    old.to_path_buf()
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn in_local(local: &Path) -> PathBuf {
    local.join(APP_FOLDER).join(DATA_FOLDER)
}

/// Copies one file so that `to` is either whole or not there: checked
/// against the original before it gets its name.
fn copy_checked(from: &Path, to: &Path) -> Result<(), String> {
    let told = |e: std::io::Error| format!("{}: {e}", from.display());
    let bytes = fs::read(from).map_err(told)?;
    let mut part = to.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    fs::write(&part, &bytes).map_err(told)?;
    if fs::read(&part).map_err(told)? != bytes {
        let _ = fs::remove_file(&part);
        return Err(format!("{}: the copy came out different", from.display()));
    }
    fs::rename(&part, to).map_err(told)
}

/// Copies what's in `from` to `to`, never over something already there. One
/// file that can't be copied (a log in use, say) doesn't stop the others.
fn copy_missing(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let target = to.join(&name);
        if name == STORE_FILE || name == WEBVIEW_FOLDER || name == "EBWebView" {
            continue;
        }
        if kind.is_dir() {
            if fs::create_dir_all(&target).is_ok() {
                copy_missing(&entry.path(), &target);
            }
        } else if kind.is_file() && !target.exists() {
            if let Err(e) = copy_checked(&entry.path(), &target) {
                eprintln!("FreeTheInput: couldn't bring over {e}");
            }
        }
    }
}

/// Brings the settings in `old` to `new`, if `new` has none yet. `old` is
/// left as it is. On an error `new` has no profiles, so nothing there looks
/// finished: keep using `old`, and it's tried again at the next start.
pub fn bring_over(old: &Path, new: &Path) -> Result<bool, String> {
    if old == new || new.join(STORE_FILE).exists() || !old.is_dir() {
        return Ok(false);
    }
    fs::create_dir_all(new).map_err(|e| format!("{}: {e}", new.display()))?;
    copy_missing(old, new);
    // The profiles last: once they're there, it's done.
    let profiles = old.join(STORE_FILE);
    if !profiles.exists() {
        return Ok(false);
    }
    copy_checked(&profiles, &new.join(STORE_FILE))?;
    Ok(true)
}

/// For a portable copy: only the notes shared by every copy on the PC. The
/// installed copy's settings are left for it to bring over itself, as an
/// older one may still be using them.
pub fn bring_notes(old: &Path, new: &Path) {
    if old == new {
        return;
    }
    for note in [INSTALL_ID_NOTE, LAST_DATA_NOTE] {
        let (from, to) = (old.join(note), new.join(note));
        if from.is_file() && !to.exists() && fs::create_dir_all(new).is_ok() {
            let _ = copy_checked(&from, &to);
        }
    }
}

/// Removes the web cache versions up to 0.1.2 left in `%LOCALAPPDATA%\
/// <identifier>` (it's made again when needed), and that folder if nothing
/// else is in it.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn drop_old_cache(folder: &Path) {
    let cache = folder.join("EBWebView");
    if cache.is_dir() {
        let _ = fs::remove_dir_all(&cache);
        let _ = fs::remove_dir(folder);
    }
}

/// Where the web view keeps its files; `None` for the system's own choice.
static WEBVIEW: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Set once at the start, so every window uses the same folder (Windows
/// needs that).
pub fn set_webview(dir: Option<PathBuf>) {
    let _ = WEBVIEW.set(dir);
}

pub fn webview() -> Option<PathBuf> {
    WEBVIEW.get().cloned().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An old and a new folder (not made yet) of a test's own.
    fn folders(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("fti-data-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        (root.clone(), root.join("old"), in_local(&root))
    }

    fn put(file: PathBuf, text: &str) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn text(file: PathBuf) -> String {
        fs::read_to_string(file).unwrap()
    }

    #[test]
    fn everything_is_under_the_apps_folder() {
        let dir = in_local(Path::new("local"));
        assert_eq!(dir, Path::new("local").join("FreeTheInput").join("Data"));
        // Next to the installed app, it must not turn portable mode on.
        assert_ne!(DATA_FOLDER, crate::portable::DATA_DIR);
    }

    #[test]
    fn settings_are_brought_over_once() {
        let (root, old, new) = folders("once");
        put(old.join(STORE_FILE), "profiles");
        put(old.join("macro-picks.json"), "picks");
        put(old.join("reports").join("a.txt"), "report");
        put(old.join("EBWebView").join("cache"), "cache");
        assert_eq!(bring_over(&old, &new), Ok(true));
        assert_eq!(text(new.join(STORE_FILE)), "profiles");
        assert_eq!(text(new.join("macro-picks.json")), "picks");
        assert_eq!(text(new.join("reports").join("a.txt")), "report");
        assert!(!new.join("EBWebView").exists(), "not the web cache");
        assert_eq!(text(old.join(STORE_FILE)), "profiles", "kept as a backup");
        let parts = fs::read_dir(&new).unwrap().flatten();
        assert!(!parts
            .map(|e| e.file_name())
            .any(|n| n.to_string_lossy().ends_with(".part")));

        // Later changes in the old folder never replace the new settings.
        put(new.join(STORE_FILE), "newer");
        put(old.join(STORE_FILE), "older");
        assert_eq!(bring_over(&old, &new), Ok(false));
        assert_eq!(text(new.join(STORE_FILE)), "newer");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_new_user_has_nothing_to_bring_over() {
        let (root, old, new) = folders("none");
        assert_eq!(bring_over(&old, &new), Ok(false));
        assert!(!new.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_failed_copy_is_told_and_tried_again() {
        let (root, old, new) = folders("fail");
        put(old.join(STORE_FILE), "profiles");
        // A file where the new folder should go.
        put(new.clone(), "in the way");
        assert!(bring_over(&old, &new).is_err());
        assert_eq!(text(old.join(STORE_FILE)), "profiles");
        fs::remove_file(&new).unwrap();
        // Stopped half way last time: a part file, but no profiles.
        put(new.join("profiles.json.part"), "prof");
        assert_eq!(bring_over(&old, &new), Ok(true));
        assert_eq!(text(new.join(STORE_FILE)), "profiles");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_portable_copy_only_brings_the_notes() {
        let (root, old, new) = folders("notes");
        put(old.join(STORE_FILE), "profiles");
        put(old.join(INSTALL_ID_NOTE), "id");
        bring_notes(&old, &new);
        assert_eq!(text(new.join(INSTALL_ID_NOTE)), "id");
        assert!(!new.join(STORE_FILE).exists());
        // So the installed copy still brings its own over later.
        assert_eq!(bring_over(&old, &new), Ok(true));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn only_the_old_web_cache_is_removed() {
        let (root, old, _) = folders("cache");
        put(old.join("EBWebView").join("x"), "cache");
        put(old.join("mine.txt"), "keep");
        drop_old_cache(&old);
        assert!(!old.join("EBWebView").exists());
        assert_eq!(text(old.join("mine.txt")), "keep");
        fs::remove_file(old.join("mine.txt")).unwrap();
        put(old.join("EBWebView").join("x"), "cache");
        drop_old_cache(&old);
        assert!(!old.exists(), "an empty folder goes too");
        let _ = fs::remove_dir_all(root);
    }
}
