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
