//! Loading and saving `profiles.json`, plus the state shared by all commands.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::devices::SourceState;
use crate::model::Store;

pub const STORE_FILE: &str = "profiles.json";

pub struct AppState {
    pub store: Mutex<Store>,
    pub path: PathBuf,
    /// True when running in portable mode (see portable.rs).
    pub portable: bool,
    /// What the device sources remember between calls (see devices.rs).
    pub sources: Arc<SourceState>,
    /// Where a new portable copy's settings were brought over from.
    pub carried_from: Option<PathBuf>,
    /// The usual settings folder, where the install ID is kept.
    pub home: Option<PathBuf>,
}

/// In the usual settings folder: where the FreeTheInput that ran last keeps
/// its settings, so a new portable copy can start with them.
pub const LAST_DATA_NOTE: &str = "last-data-folder.txt";

/// In the usual settings folder: this PC's random install ID, for every copy
/// of FreeTheInput on it, so one person counts once however many copies or
/// fresh folders they use.
pub const INSTALL_ID_NOTE: &str = "install-id.txt";

/// Gives the store the install ID kept in `home_dir`; if there's none yet,
/// keeps the store's there.
pub fn keep_install_id(store: &mut Store, home_dir: &Path) {
    let file = home_dir.join(INSTALL_ID_NOTE);
    let kept = fs::read_to_string(&file).unwrap_or_default();
    let kept = kept.trim();
    let id = &mut store.settings.install_id;
    if crate::model::is_install_id(kept) {
        if id != kept {
            *id = kept.to_string();
        }
    } else if crate::model::is_install_id(id) && fs::create_dir_all(home_dir).is_ok() {
        let _ = fs::write(&file, id.as_bytes());
    }
}

/// Notes that `config_dir` holds the settings in use (in `home_dir`, the
/// usual settings folder).
pub fn note_data_folder(config_dir: &Path, home_dir: &Path) {
    if fs::create_dir_all(home_dir).is_ok() {
        let _ = fs::write(
            home_dir.join(LAST_DATA_NOTE),
            config_dir.to_string_lossy().as_bytes(),
        );
    }
}

/// A new portable copy (no settings in `config_dir` yet) starts with the
/// settings of the FreeTheInput used last, or of the installed one (in
/// `old_home` if it's from before 0.1.3, see datadir.rs). Returns where they
/// came from.
pub fn carry_over(config_dir: &Path, home_dir: &Path, old_home: &Path) -> Option<PathBuf> {
    if config_dir.join(STORE_FILE).exists() {
        return None;
    }
    let noted = fs::read_to_string(home_dir.join(LAST_DATA_NOTE))
        .ok()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| !p.as_os_str().is_empty());
    let from = [
        noted,
        Some(home_dir.to_path_buf()),
        Some(old_home.to_path_buf()),
    ]
    .into_iter()
    .flatten()
    .find(|dir| dir != config_dir && dir.join(STORE_FILE).is_file())?;
    fs::create_dir_all(config_dir).ok()?;
    fs::copy(from.join(STORE_FILE), config_dir.join(STORE_FILE)).ok()?;
    Some(from)
}

impl AppState {
    /// Loads the saved store from `config_dir`, or starts fresh.
    ///
    /// A file that can't be read is renamed to `profiles.json.bak` rather than
    /// overwritten, so nobody loses their profiles to a bad update.
    pub fn load(config_dir: PathBuf, portable: bool) -> Self {
        let path = config_dir.join(STORE_FILE);
        let mut store = if path.exists() {
            match read_store(&path) {
                Ok(store) => store,
                Err(err) => {
                    eprintln!("Couldn't read {}: {err}", path.display());
                    let backup = path.with_extension("json.bak");
                    if let Err(err) = fs::rename(&path, &backup) {
                        eprintln!("Couldn't back up {}: {err}", path.display());
                    }
                    Store::new_default()
                }
            }
        } else {
            Store::new_default()
        };
        // Control of Logitech mice can be turned off for a while, but it's
        // back on every time FreeTheInput starts.
        store.settings.logitech_dpi_takeover = true;
        AppState {
            store: Mutex::new(store),
            path,
            portable,
            sources: Arc::new(SourceState::default()),
            carried_from: None,
            home: None,
        }
    }

    /// Writes the store to disk atomically (write a temp file, then rename).
    pub fn persist(&self, store: &Store) -> Result<(), String> {
        write_store(&self.path, store)
    }
}

pub fn read_store(path: &Path) -> Result<Store, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut store: Store = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    store.normalize();
    Ok(store)
}

pub fn write_store(path: &Path, store: &Store) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fti-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn saves_and_loads() {
        let dir = temp_dir("roundtrip");
        let state = AppState::load(dir.clone(), false);
        let mut store = state.store.lock().unwrap().clone();
        store.profiles[0].name = "Renamed".into();
        state.persist(&store).unwrap();

        let again = AppState::load(dir.clone(), false);
        assert_eq!(again.store.lock().unwrap().profiles[0].name, "Renamed");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_copy_has_the_same_install_id() {
        let home = temp_dir("install-id");
        let mut first = Store::new_default();
        keep_install_id(&mut first, &home);
        assert!(first.settings.install_id.is_empty(), "none is made here");
        first.settings.install_id = "0f8e2c1a-77b4-4c1e-9a55-2d3f6b7c8e90".into();
        keep_install_id(&mut first, &home);
        // A fresh folder, and a copy that had made its own.
        let mut fresh = Store::new_default();
        let mut other = Store::new_default();
        other.settings.install_id = "11111111-2222-3333-4444-555555555555".into();
        for s in [&mut fresh, &mut other] {
            keep_install_id(s, &home);
            assert_eq!(s.settings.install_id, first.settings.install_id);
        }
        // A damaged note is replaced.
        fs::write(home.join(INSTALL_ID_NOTE), "???").unwrap();
        keep_install_id(&mut first, &home);
        assert!(fs::read_to_string(home.join(INSTALL_ID_NOTE))
            .unwrap()
            .starts_with("0f8e"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn mouse_control_is_on_at_every_start() {
        let dir = temp_dir("takeover");
        let state = AppState::load(dir.clone(), false);
        let mut store = state.store.lock().unwrap().clone();
        assert!(store.settings.logitech_dpi_takeover);
        store.settings.logitech_dpi_takeover = false;
        state.persist(&store).unwrap();

        let again = AppState::load(dir.clone(), false);
        assert!(again.store.lock().unwrap().settings.logitech_dpi_takeover);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_portable_copy_starts_with_the_last_settings() {
        let home = temp_dir("carry-home");
        let old = temp_dir("carry-old");
        let new = temp_dir("carry-new");
        let older = temp_dir("carry-older");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join(STORE_FILE), "saved").unwrap();
        // Nothing noted and no installed settings: nothing to bring over.
        assert_eq!(carry_over(&new, &home, &older), None);

        note_data_folder(&old, &home);
        assert_eq!(carry_over(&new, &home, &older), Some(old.clone()));
        assert_eq!(fs::read_to_string(new.join(STORE_FILE)).unwrap(), "saved");
        // Only once: the new copy now has its own.
        fs::write(old.join(STORE_FILE), "changed").unwrap();
        assert_eq!(carry_over(&new, &home, &older), None);
        assert_eq!(carry_over(&old, &home, &older), None);

        // The installed settings are used when nothing else is noted.
        let other = temp_dir("carry-other");
        fs::remove_file(home.join(LAST_DATA_NOTE)).unwrap();
        fs::write(home.join(STORE_FILE), "installed").unwrap();
        assert_eq!(carry_over(&other, &home, &older), Some(home.clone()));
        // An installed copy from before the settings folder moved.
        let last = temp_dir("carry-last");
        fs::remove_file(home.join(STORE_FILE)).unwrap();
        fs::create_dir_all(&older).unwrap();
        fs::write(older.join(STORE_FILE), "before").unwrap();
        assert_eq!(carry_over(&last, &home, &older), Some(older.clone()));
        for d in [home, old, new, other, older, last] {
            let _ = fs::remove_dir_all(d);
        }
    }

    #[test]
    fn bad_file_is_backed_up_not_lost() {
        let dir = temp_dir("corrupt");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(STORE_FILE), "{ not json").unwrap();

        let state = AppState::load(dir.clone(), false);
        assert_eq!(state.store.lock().unwrap().profiles.len(), 1);
        assert!(dir.join("profiles.json.bak").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
