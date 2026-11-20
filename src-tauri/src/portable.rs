//! Portable mode: keep every setting next to the app instead of in the
//! user's profile, so FreeTheInput can live on a USB stick.
//!
//! The app is portable when the folder it runs from contains either a
//! `portable.txt` file or a `FreeTheInput-data` folder. Everything is then
//! stored in `FreeTheInput-data/` beside it. For an AppImage, "the folder it
//! runs from" is the folder holding the `.AppImage` file.

use std::path::{Path, PathBuf};

pub const MARKER_FILE: &str = "portable.txt";
pub const DATA_DIR: &str = "FreeTheInput-data";

/// The folder the user sees the app in.
fn app_folder() -> Option<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        return PathBuf::from(appimage).parent().map(Path::to_path_buf);
    }
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

/// Where to keep data in portable mode, or `None` for a normal install.
pub fn data_dir() -> Option<PathBuf> {
    data_dir_in(&app_folder()?)
}

/// Portable data folder for an app living in `folder`, if portable mode is on.
pub fn data_dir_in(folder: &Path) -> Option<PathBuf> {
    let data = folder.join(DATA_DIR);
    if folder.join(MARKER_FILE).is_file() || data.is_dir() {
        Some(data)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fti-portable-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn off_without_marker() {
        let dir = temp_dir("off");
        assert_eq!(data_dir_in(&dir), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn on_with_marker_file() {
        let dir = temp_dir("marker");
        fs::write(dir.join(MARKER_FILE), "").unwrap();
        assert_eq!(data_dir_in(&dir), Some(dir.join(DATA_DIR)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn on_with_data_folder() {
        let dir = temp_dir("folder");
        fs::create_dir_all(dir.join(DATA_DIR)).unwrap();
        assert_eq!(data_dir_in(&dir), Some(dir.join(DATA_DIR)));
        let _ = fs::remove_dir_all(&dir);
    }
}
