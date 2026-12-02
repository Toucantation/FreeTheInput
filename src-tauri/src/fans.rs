//! Fan speeds per profile on Corsair Commanders.
//!
//! A profile can give each Commander a fixed fan speed. It's written into
//! the Commander's own settings (hardware mode), so the Commander keeps
//! running it with no software in charge, and it's only written when it
//! changes (writing wakes the Commander, which makes its lights blink for a
//! moment). Before FreeTheInput first changes a Commander, its own speed
//! settings are saved to a file; a profile that leaves that Commander alone
//! puts them back. The file survives a restart, so the fans get their own
//! settings back even if FreeTheInput was closed with a profile's speed on.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::corsair::{self, SpeedConfig};
use crate::logitech;

const ORIGINALS_FILE: &str = "corsair-fan-settings.txt";

/// After a failed attempt, a Commander isn't tried again for this long
/// (each try wakes it, which makes its lights blink).
const RETRY_AFTER: Duration = Duration::from_secs(60);

fn data_dir() -> &'static Mutex<Option<PathBuf>> {
    static D: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    D.get_or_init(|| Mutex::new(None))
}

/// Where the Commanders' own settings are saved (the settings folder).
pub fn set_data_dir(dir: PathBuf) {
    if let Ok(mut d) = data_dir().lock() {
        *d = Some(dir);
    }
}

fn originals_path() -> Option<PathBuf> {
    data_dir()
        .lock()
        .ok()?
        .as_ref()
        .map(|d| d.join(ORIGINALS_FILE))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() & 1 == 1 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// One line per Commander: `key<TAB>modes<TAB>fixed<TAB>curves`, in hex.
pub fn parse_originals(text: &str) -> BTreeMap<String, SpeedConfig> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.trim_end().split('\t');
            let key = parts.next()?.to_string();
            let modes = unhex(parts.next()?)?;
            let fixed = unhex(parts.next()?)?;
            let curves = unhex(parts.next()?)?;
            (!key.is_empty() && !modes.is_empty()).then_some((
                key,
                SpeedConfig {
                    modes,
                    fixed,
                    curves,
                },
            ))
        })
        .collect()
}

pub fn format_originals(map: &BTreeMap<String, SpeedConfig>) -> String {
    map.iter()
        .map(|(k, c)| {
            format!(
                "{k}\t{}\t{}\t{}\n",
                hex(&c.modes),
                hex(&c.fixed),
                hex(&c.curves)
            )
        })
        .collect()
}

fn load_originals() -> BTreeMap<String, SpeedConfig> {
    originals_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| parse_originals(&t))
        .unwrap_or_default()
}

fn save_originals(map: &BTreeMap<String, SpeedConfig>) -> Result<(), String> {
    let path = originals_path().ok_or("no settings folder")?;
    if map.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, format_originals(map)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// What's in effect on each Commander FreeTheInput has touched: the speed
/// it set, or None once its own settings are back.
#[derive(Default)]
struct State {
    loaded: bool,
    /// Some(percent) = set by FreeTheInput (0 = set in an earlier run,
    /// speed unknown); None = its own settings.
    applied: BTreeMap<String, Option<u8>>,
    failed: BTreeMap<String, Instant>,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State::default()))
}

/// What has to happen to one Commander.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Set(u8),
    Restore,
}

/// The changes needed to go from what's applied to what the profile wants.
pub fn plan(
    wanted: &BTreeMap<String, u8>,
    applied: &BTreeMap<String, Option<u8>>,
) -> Vec<(String, Change)> {
    let mut out = Vec::new();
    for (key, percent) in wanted {
        if applied.get(key).copied().flatten() != Some(*percent) {
            out.push((key.clone(), Change::Set(*percent)));
        }
    }
    for (key, now) in applied {
        if now.is_some() && !wanted.contains_key(key) {
            out.push((key.clone(), Change::Restore));
        }
    }
    out
}

/// Makes the Commanders run the profile's fan speeds (`wanted`: percent by
/// Commander key). Does nothing when nothing changed.
pub fn apply(wanted: &BTreeMap<String, u8>) -> Vec<String> {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(e) => e.into_inner(),
    };
    if !st.loaded {
        st.loaded = true;
        // Commanders changed in an earlier run and not put back yet.
        for key in load_originals().into_keys() {
            st.applied.insert(key, Some(0));
        }
    }
    let changes: Vec<(String, Change)> = plan(wanted, &st.applied)
        .into_iter()
        .filter(|(key, _)| may_try(st.failed.get(key)))
        .collect();
    if changes.is_empty() {
        return Vec::new();
    }
    if corsair::icue_running() {
        return vec!["Fans: iCUE is running, so fan speeds are left to it".into()];
    }
    let Ok(mut api) = logitech::api() else {
        return vec!["Fans: couldn't reach USB devices".into()];
    };
    let _ = api.refresh_devices();
    let _io = logitech::corsair_lock();
    let parts = logitech::corsair_parts(&api);
    let mut originals = load_originals();
    let mut log = Vec::new();
    for (key, change) in changes {
        // Not plugged in now: tried again at the next apply.
        let Some(part) = parts.iter().find(|p| p.key == key) else {
            continue;
        };
        let result = (|| -> Result<String, String> {
            let mut dev = api.open_path(&part.path).map_err(|e| e.to_string())?;
            let (size, _) = corsair::find_size(&mut dev, part.product_id)?;
            match change {
                Change::Set(percent) => {
                    if !originals.contains_key(&key) {
                        let own = corsair::read_speed_config(&mut dev, size)?;
                        originals.insert(key.clone(), own);
                        save_originals(&originals)
                            .map_err(|e| format!("couldn't save its own settings first ({e})"))?;
                    }
                    corsair::set_fixed_speed(&mut dev, size, part.has_pump, percent)?;
                    st.applied.insert(key.clone(), Some(percent));
                    Ok(format!("fans at {percent} %"))
                }
                Change::Restore => {
                    if let Some(own) = originals.get(&key).cloned() {
                        corsair::restore_speed_config(&mut dev, size, &own)?;
                        originals.remove(&key);
                        let _ = save_originals(&originals);
                    }
                    st.applied.insert(key.clone(), None);
                    Ok("fans back on its own settings".into())
                }
            }
        })();
        match result {
            Ok(what) => {
                st.failed.remove(&key);
                log.push(format!("Fans: {} ({key}): {what}", part.name));
            }
            Err(e) => {
                st.failed.insert(key.clone(), Instant::now());
                log.push(format!(
                    "Fans: {} ({key}): couldn't change them ({e})",
                    part.name
                ));
            }
        }
    }
    log
}

/// Whether a Commander may be tried (again): never failed, or long enough
/// ago.
fn may_try(failed_at: Option<&Instant>) -> bool {
    !failed_at.is_some_and(|at| at.elapsed() < RETRY_AFTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(items: &[(&str, u8)]) -> BTreeMap<String, u8> {
        items.iter().map(|(k, p)| (k.to_string(), *p)).collect()
    }

    #[test]
    fn only_changes_are_planned() {
        let applied: BTreeMap<String, Option<u8>> = [
            ("a".to_string(), Some(50)),
            ("b".to_string(), Some(0)),
            ("c".to_string(), None),
        ]
        .into();
        // a unchanged, b set in an earlier run (unknown) now 60, c newly 40,
        // nothing for d.
        let p = plan(&map(&[("a", 50), ("b", 60), ("c", 40)]), &applied);
        assert_eq!(
            p,
            vec![
                ("b".to_string(), Change::Set(60)),
                ("c".to_string(), Change::Set(40)),
            ]
        );
        // A profile without fan speeds puts back what was changed.
        let p = plan(&BTreeMap::new(), &applied);
        assert_eq!(
            p,
            vec![
                ("a".to_string(), Change::Restore),
                ("b".to_string(), Change::Restore),
            ]
        );
        assert!(plan(&BTreeMap::new(), &BTreeMap::new()).is_empty());
    }

    #[test]
    fn saved_settings_round_trip() {
        let mut m = BTreeMap::new();
        m.insert(
            "0c2a:ABC".to_string(),
            SpeedConfig {
                modes: vec![6, 2, 2, 2, 0, 0, 0],
                fixed: vec![6, 40, 0, 40, 0, 40, 0, 40, 0, 40, 0, 40, 0],
                curves: vec![1, 0, 2, 0x2c, 1, 30, 0, 0xf4, 1, 80, 0],
            },
        );
        let text = format_originals(&m);
        assert_eq!(parse_originals(&text), m);
        // Damaged lines are skipped.
        assert!(parse_originals("x\tzz\t00\t00\n\nonly-key\n").is_empty());
    }
}
