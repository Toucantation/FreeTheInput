//! Bug reports: a plain text file with what the person told us, the app's
//! state and its logs, saved in the settings folder (`reports/`) and shown
//! in its folder, so it can be dragged onto the GitHub issue the app opens.
//! Paths and the user name are taken out first.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;

/// What the report window sends.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportInput {
    pub category: String,
    pub issue: String,
    pub description: String,
    /// Connected devices and other state the window knows, one per line.
    #[serde(default)]
    pub details: Vec<String>,
}

/// The most of a log that goes in a report (its end).
const LOG_TAIL: usize = 40_000;

/// Takes the user's home folder and user name out of `text`.
pub fn scrub(text: &str, home: Option<&str>, user: Option<&str>) -> String {
    let mut out = text.to_string();
    if let Some(h) = home.filter(|h| h.len() > 3) {
        // Both slash styles, any letter case of the drive.
        for form in [h.to_string(), h.replace('\\', "/"), h.replace('/', "\\")] {
            out = replace_ignore_case(&out, &form, "<home>");
        }
    }
    if let Some(u) = user.filter(|u| u.len() > 2) {
        out = replace_ignore_case(&out, u, "<user>");
    }
    out
}

fn replace_ignore_case(text: &str, what: &str, with: &str) -> String {
    let lower = text.to_lowercase();
    let what_l = what.to_lowercase();
    // Lowercasing can change lengths outside ASCII; then match exactly.
    if lower.len() != text.len() || what_l.len() != what.len() {
        return text.replace(what, with);
    }
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while let Some(at) = lower[i..].find(&what_l) {
        out.push_str(&text[i..i + at]);
        out.push_str(with);
        i += at + what.len();
    }
    out.push_str(&text[i..]);
    out
}

/// The end of a log file, if there is one.
fn log_tail(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let start = text.len().saturating_sub(LOG_TAIL);
    let start = (start..text.len())
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(text.len());
    Some(text[start..].to_string())
}

/// "2026-12-21 23:15:07 UTC" from seconds since 1970 (no date library).
fn stamp(secs: u64) -> (String, String) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (h, mi, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
    (
        format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC"),
        format!("{y:04}-{m:02}-{d:02}-{h:02}{mi:02}{s:02}"),
    )
}

/// The report's text.
pub fn text(
    input: &ReportInput,
    version: &str,
    portable: bool,
    logs: &[(&str, Option<String>)],
    when: &str,
) -> String {
    let mut t = String::new();
    t.push_str("FreeTheInput bug report\n=======================\n\n");
    t.push_str(&format!(
        "Category: {}\nIssue: {}\n\n",
        input.category.trim(),
        input.issue.trim()
    ));
    t.push_str("What happened:\n");
    let d = input.description.trim();
    t.push_str(if d.is_empty() { "(nothing written)" } else { d });
    t.push_str("\n\n");
    t.push_str(&format!(
        "Version: {version} ({})\nSystem: {} {}\nMade: {when}\n\n",
        if portable { "portable" } else { "installed" },
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    if !input.details.is_empty() {
        t.push_str("Details:\n");
        for line in &input.details {
            t.push_str(&format!("- {line}\n"));
        }
        t.push('\n');
    }
    for (name, body) in logs {
        match body {
            Some(b) if !b.trim().is_empty() => {
                t.push_str(&format!("--- {name} (end) ---\n{}\n\n", b.trim_end()));
            }
            _ => t.push_str(&format!("--- {name}: none ---\n\n")),
        }
    }
    t
}

/// Saves a report in `<settings folder>/reports` and returns its path.
pub fn save(
    input: &ReportInput,
    settings_file: &Path,
    version: &str,
    portable: bool,
) -> Result<PathBuf, String> {
    let dir = settings_file.parent().ok_or("No settings folder.")?;
    let logs = [
        ("crash.log", log_tail(&dir.join("crash.log"))),
        ("hang.log", log_tail(&dir.join("hang.log"))),
    ];
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (when, file_stamp) = stamp(secs);
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok();
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok();
    let body = scrub(
        &text(input, version, portable, &logs, &when),
        home.as_deref(),
        user.as_deref(),
    );
    let out_dir = dir.join("reports");
    fs::create_dir_all(&out_dir).map_err(|e| format!("Couldn't make the reports folder: {e}"))?;
    let path = out_dir.join(format!("FTI-report-{file_stamp}.txt"));
    fs::write(&path, body).map_err(|e| format!("Couldn't save the report: {e}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_out_home_and_user_name() {
        let t =
            "C:\\Users\\Jwolf\\AppData\\Roaming\\x\\hang.log and c:/users/jwolf/Desktop, by jwolf";
        let s = scrub(t, Some("C:\\Users\\jwolf"), Some("jwolf"));
        assert!(!s.to_lowercase().contains("jwolf"), "{s}");
        assert!(
            s.contains("<home>\\AppData") && s.contains("<home>/Desktop"),
            "{s}"
        );
    }

    #[test]
    fn dates_are_right() {
        assert_eq!(stamp(0).0, "1970-01-01 00:00:00 UTC");
        // 2026-12-21 23:15:07 UTC
        assert_eq!(stamp(1_797_894_907).1, "2026-12-21-231507");
        assert_eq!(stamp(951_782_400).0, "2000-02-29 00:00:00 UTC");
    }

    #[test]
    fn saves_a_readable_report() {
        let dir = std::env::temp_dir().join(format!("fti-report-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("hang.log"), "stuck at foo").unwrap();
        let input = ReportInput {
            category: "Profiles & Configuration".into(),
            issue: "Profiles not saving".into(),
            description: "It forgets my profile.".into(),
            details: vec!["Mouse: Demo Mouse".into()],
        };
        let path = save(&input, &dir.join("profiles.json"), "0.1.2-240", false).unwrap();
        let body = fs::read_to_string(&path).unwrap();
        assert!(body.contains("Issue: Profiles not saving"));
        assert!(body.contains("It forgets my profile."));
        assert!(body.contains("stuck at foo"));
        assert!(body.contains("--- crash.log: none ---"));
        assert!(body.contains("0.1.2-240 (installed)"));
        let _ = fs::remove_dir_all(&dir);
    }
}
