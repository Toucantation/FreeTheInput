//! Which macro a button with a list of macros runs now (Action::Macro with
//! `more`), per profile and button. Switching with the button's combo
//! changes it; it's kept in its own small file next to profiles.json
//! (macro-picks.json), so it stays the same after a restart and never
//! clashes with the UI saving the profiles.
//!
//! The key is "<profile id>|<input id>", with the input id the action engine
//! uses (a mouse button id, "kbd:<code>" or "pad:<button>").

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::thread;

#[derive(Default)]
struct Picks {
    path: Option<PathBuf>,
    by_key: HashMap<String, usize>,
}

fn picks() -> &'static Mutex<Picks> {
    static P: OnceLock<Mutex<Picks>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(Picks::default()))
}

fn key(profile: &str, input: &str) -> String {
    format!("{profile}|{input}")
}

/// Reads the saved picks from `path` (missing or unreadable: none yet).
pub fn load(path: PathBuf) {
    let by_key: HashMap<String, usize> = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    if let Ok(mut p) = picks().lock() {
        // Added to what's there (nothing, at startup), so tests running
        // side by side don't wipe each other's picks.
        p.path = Some(path);
        p.by_key.extend(by_key);
    }
}

/// The macro picked on `input` in `profile`, as a position in a list of
/// `len` macros (0, the first, if none was picked or the list got shorter).
pub fn get(profile: &str, input: &str, len: usize) -> usize {
    let at = picks()
        .lock()
        .ok()
        .and_then(|p| p.by_key.get(&key(profile, input)).copied())
        .unwrap_or(0);
    if at < len {
        at
    } else {
        0
    }
}

/// Picks the macro at `at` on `input` in `profile`, and saves it (on another
/// thread, so a button press never waits for the disk).
pub fn set(profile: &str, input: &str, at: usize) {
    let Ok(mut p) = picks().lock() else {
        return;
    };
    if p.by_key.get(&key(profile, input)) == Some(&at) {
        return;
    }
    p.by_key.insert(key(profile, input), at);
    if let Some(path) = p.path.clone() {
        let json = serde_json::to_string(&p.by_key).unwrap_or_default();
        let _ = thread::Builder::new()
            .name("save-picks".into())
            .spawn(move || {
                let tmp = path.with_extension("json.tmp");
                if fs::write(&tmp, json).is_ok() {
                    let _ = fs::rename(&tmp, &path);
                }
            });
    }
}

/// Moves the pick on `input` one step forward (or back), going round, in a
/// list of `len` macros. Returns the new position.
pub fn step(profile: &str, input: &str, len: usize, back: bool) -> usize {
    if len == 0 {
        return 0;
    }
    let now = get(profile, input, len);
    let at = if back {
        (now + len - 1) % len
    } else {
        (now + 1) % len
    };
    set(profile, input, at);
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_round_and_are_saved() {
        let (prof, input) = ("picks-test", "g9");
        assert_eq!(get(prof, input, 3), 0);
        assert_eq!(step(prof, input, 3, false), 1);
        assert_eq!(step(prof, input, 3, false), 2);
        assert_eq!(step(prof, input, 3, false), 0);
        assert_eq!(step(prof, input, 3, true), 2);
        // The list lost a macro: back to the first.
        assert_eq!(get(prof, input, 2), 0);

        // Saved and read back (in the same test: the picks are global).
        let dir = std::env::temp_dir().join(format!("fti-picks-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("macro-picks.json");
        fs::write(&path, r#"{"p1|kbd:KeyF":2}"#).unwrap();
        load(path.clone());
        assert_eq!(get("p1", "kbd:KeyF", 3), 2);
        set("p1", "kbd:KeyF", 1);
        // Saved on another thread.
        for _ in 0..50 {
            if fs::read_to_string(&path).unwrap_or_default().contains(":1") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains(r#""p1|kbd:KeyF":1"#));
        let _ = fs::remove_dir_all(&dir);
    }
}
