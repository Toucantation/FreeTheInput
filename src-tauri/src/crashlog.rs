//! Writes panics to `crash.log` in the settings folder, so a crash leaves a
//! trace the Logitech diagnostics report can show.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// The log is started over once it's bigger than this.
const MAX_BYTES: u64 = 64 * 1024;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Starts writing panics to `dir/crash.log` (and still prints them).
pub fn init(dir: &Path) {
    let _ = PATH.set(dir.join("crash.log"));
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(path) = PATH.get() {
            let thread = std::thread::current();
            let name = thread.name().unwrap_or("unnamed");
            let line = format!("{} thread '{name}': {info}\n", now()).replace('\n', " ");
            write(path, &format!("{}\n", line.trim_end()));
        }
        previous(info);
    }));
}

fn write(path: &Path, line: &str) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let too_big = fs::metadata(path)
        .map(|m| m.len() > MAX_BYTES)
        .unwrap_or(false);
    let file = if too_big {
        fs::File::create(path)
    } else {
        OpenOptions::new().create(true).append(true).open(path)
    };
    if let Ok(mut f) = file {
        let _ = f.write_all(line.as_bytes());
    }
}

/// The last few crashes, newest last, each with how long ago it was.
pub fn recent(count: usize) -> Vec<String> {
    let Some(path) = PATH.get() else {
        return Vec::new();
    };
    describe(&fs::read_to_string(path).unwrap_or_default(), now(), count)
}

fn describe(text: &str, now: u64, count: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(count)..]
        .iter()
        .map(|l| match l.split_once(' ') {
            Some((at, rest)) if at.parse::<u64>().is_ok() => {
                let mins = now.saturating_sub(at.parse().unwrap_or(0)) / 60;
                let ago = match mins {
                    0 => "just now".to_string(),
                    m if m < 120 => format!("{m} min ago"),
                    m => format!("{} h ago", m / 60),
                };
                format!("{ago}: {rest}")
            }
            _ => l.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crashes_are_listed_newest_last() {
        let text = "1000 thread 'a': first\n1600 thread 'b': second\n\n";
        assert_eq!(
            describe(text, 1630, 5),
            vec![
                "10 min ago: thread 'a': first".to_string(),
                "just now: thread 'b': second".to_string()
            ]
        );
        assert_eq!(describe(text, 1630, 1).len(), 1);
        assert!(describe("", 0, 3).is_empty());
    }
}
