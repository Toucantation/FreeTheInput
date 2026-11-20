//! Finding games to link to a profile, and a picture for each.
//!
//! - Steam: installed games are read from Steam's own files (library
//!   folders and app manifests), and their cover art from Steam's local
//!   picture cache. Nothing is downloaded.
//! - Any program: the programs open right now (Windows: windows on screen;
//!   Linux: running programs). On Windows a program's icon can be used as
//!   its picture.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// A game or program that can be linked to a profile.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub name: String,
    /// Program file name, e.g. "cs2.exe", when known.
    pub exe: Option<String>,
    /// The game's folder (Steam) or the program's full path. A program
    /// running from here counts as the game.
    pub path: String,
    /// Steam app id, for Steam games.
    pub app_id: Option<String>,
    /// "steam" or "program".
    pub source: String,
}

// ---------------------------------------------------------------------------
// Steam's text files (VDF / ACF): "key" "value" pairs and { } blocks.

/// All "key" "value" pairs in a VDF/ACF file, in order, ignoring nesting.
pub fn vdf_pairs(text: &str) -> Vec<(String, String)> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => {
                            if let Some(n) = chars.next() {
                                s.push(n);
                            }
                        }
                        '"' => break,
                        c => s.push(c),
                    }
                }
                tokens.push(Some(s));
            }
            '{' | '}' => tokens.push(None),
            _ => {}
        }
    }
    let mut pairs = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if let (Some(k), Some(v)) = (&tokens[i], &tokens[i + 1]) {
            pairs.push((k.to_ascii_lowercase(), v.clone()));
            i += 2;
        } else {
            i += 1;
        }
    }
    pairs
}

fn value(pairs: &[(String, String)], key: &str) -> Option<String> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

/// Where Steam is installed, if it is.
pub fn steam_root() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        if let Some(p) = windows_steam_path() {
            candidates.push(p);
        }
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
        candidates.push(PathBuf::from(r"C:\Program Files\Steam"));
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            candidates.push(home.join(".steam/steam"));
            candidates.push(home.join(".local/share/Steam"));
            candidates.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
        }
    }
    candidates
        .into_iter()
        .find(|p| p.join("steamapps").is_dir())
}

/// Steam's folder from the registry ("SteamPath").
#[cfg(windows)]
fn windows_steam_path() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("SteamPath"))?;
    let path = line.split("REG_SZ").nth(1)?.trim();
    (!path.is_empty()).then(|| PathBuf::from(path.replace('/', "\\")))
}

/// Steam tools that aren't games.
fn is_tool(name: &str, app_id: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("proton")
        || lower.contains("steamworks common")
        || lower.contains("steam linux runtime")
        || lower.contains("redistributable")
        || app_id == "228980"
}

/// Installed Steam games under `root`, sorted by name.
pub fn steam_games_in(root: &Path) -> Vec<Game> {
    let mut libraries = vec![root.to_path_buf()];
    if let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
        for (k, v) in vdf_pairs(&text) {
            if k == "path" {
                let p = PathBuf::from(v);
                if !libraries.contains(&p) {
                    libraries.push(p);
                }
            }
        }
    }
    let mut games = Vec::new();
    for lib in libraries {
        let apps = lib.join("steamapps");
        let Ok(entries) = fs::read_dir(&apps) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            if !(file.starts_with("appmanifest_") && file.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let pairs = vdf_pairs(&text);
            let (Some(app_id), Some(name), Some(dir)) = (
                value(&pairs, "appid"),
                value(&pairs, "name"),
                value(&pairs, "installdir"),
            ) else {
                continue;
            };
            if is_tool(&name, &app_id) {
                continue;
            }
            games.push(Game {
                name,
                exe: None,
                path: apps.join("common").join(dir).to_string_lossy().into_owned(),
                app_id: Some(app_id),
                source: "steam".into(),
            });
        }
    }
    games.sort_by_key(|g| g.name.to_lowercase());
    games.dedup_by(|a, b| a.app_id == b.app_id);
    games
}

pub fn steam_games() -> Vec<Game> {
    steam_root()
        .map(|root| steam_games_in(&root))
        .unwrap_or_default()
}

/// Steam's cached picture for a game (its wide header, or its cover).
pub fn steam_art_in(root: &Path, app_id: &str) -> Option<PathBuf> {
    if app_id.is_empty() || !app_id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let cache = root.join("appcache/librarycache");
    // Wide header art first: it fits the profile tiles. Then the tall cover.
    let wanted = [
        "header.jpg",
        "library_header.jpg",
        "library_600x900.jpg",
        "library_capsule.jpg",
    ];
    for name in wanted {
        // Older layout: "<appid>_library_600x900.jpg".
        let flat = cache.join(format!("{app_id}_{name}"));
        if flat.is_file() {
            return Some(flat);
        }
        // Newer layout: "<appid>/library_600x900.jpg", sometimes one folder deeper.
        let dir = cache.join(app_id);
        if dir.join(name).is_file() {
            return Some(dir.join(name));
        }
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.flatten() {
                let p = e.path().join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Pictures as data: URLs, which the window can show and the profile can keep.

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn data_url(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mime = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => return None,
    };
    Some(format!("data:{mime};base64,{}", base64(&bytes)))
}

/// A picture for a game: Steam cover art, or (Windows) the program's icon.
pub fn art(app_id: Option<&str>, path: Option<&str>) -> Option<String> {
    if let (Some(id), Some(root)) = (app_id, steam_root()) {
        if let Some(p) = steam_art_in(&root, id) {
            return data_url(&p);
        }
    }
    #[cfg(windows)]
    {
        if let Some(p) = path.filter(|p| p.to_ascii_lowercase().ends_with(".exe")) {
            return windows_icon(p);
        }
    }
    let _ = path;
    None
}

/// A program's icon as a PNG, through PowerShell (no extra libraries).
#[cfg(windows)]
fn windows_icon(path: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // The path goes in through an environment variable, never the script.
    let script = "Add-Type -AssemblyName System.Drawing; \
        $i = [System.Drawing.Icon]::ExtractAssociatedIcon($env:FTI_EXE); \
        $m = New-Object IO.MemoryStream; \
        $i.ToBitmap().Save($m, [System.Drawing.Imaging.ImageFormat]::Png); \
        [Convert]::ToBase64String($m.ToArray())";
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("FTI_EXE", path)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let b64 = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !b64.is_empty() && b64.len() < 2_000_000)
        .then(|| format!("data:image/png;base64,{b64}"))
}

// ---------------------------------------------------------------------------
// Programs open right now.

/// Programs with a window open (Windows) or running (Linux), one per
/// program, sorted by name. FreeTheInput itself is left out.
pub fn open_programs() -> Vec<Game> {
    let mut list = crate::switcher::running_programs();
    let own = std::env::current_exe().ok();
    list.retain(|(path, _)| Some(Path::new(path)) != own.as_deref());
    let mut games: Vec<Game> = list
        .into_iter()
        .map(|(path, title)| {
            let exe = Path::new(&path)
                .file_name()
                .map(|f| f.to_string_lossy().into_owned());
            Game {
                name: title
                    .filter(|t| !t.trim().is_empty())
                    .or_else(|| exe.clone())
                    .unwrap_or_else(|| path.clone()),
                exe,
                path,
                app_id: None,
                source: "program".into(),
            }
        })
        .collect();
    games.sort_by_key(|g| g.name.to_lowercase());
    games.dedup_by(|a, b| a.path == b.path);
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fti-games-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_vdf_pairs() {
        let text = r#""libraryfolders" { "0" { "path" "C:\\Program Files (x86)\\Steam" "apps" { "730" "123" } } "1" { "path" "D:\\Games" } }"#;
        let pairs = vdf_pairs(text);
        let paths: Vec<&str> = pairs
            .iter()
            .filter(|(k, _)| k == "path")
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(paths, vec![r"C:\Program Files (x86)\Steam", r"D:\Games"]);
    }

    #[test]
    fn finds_steam_games_and_art_across_libraries() {
        let root = temp("root");
        let other = temp("lib2");
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::create_dir_all(other.join("steamapps")).unwrap();
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
                other.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .unwrap();
        let manifest = |id: &str, name: &str, dir: &str| {
            format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{dir}\"\n}}\n")
        };
        fs::write(
            root.join("steamapps/appmanifest_730.acf"),
            manifest("730", "Counter-Strike 2", "Counter-Strike Global Offensive"),
        )
        .unwrap();
        fs::write(
            other.join("steamapps/appmanifest_1086940.acf"),
            manifest("1086940", "Baldur's Gate 3", "Baldurs Gate 3"),
        )
        .unwrap();
        fs::write(
            other.join("steamapps/appmanifest_1493710.acf"),
            manifest("1493710", "Proton Experimental", "Proton - Experimental"),
        )
        .unwrap();

        let games = steam_games_in(&root);
        let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, vec!["Baldur's Gate 3", "Counter-Strike 2"]);
        assert!(games[1].path.ends_with("Counter-Strike Global Offensive"));
        assert_eq!(games[0].app_id.as_deref(), Some("1086940"));

        // Art: newer layout in a subfolder, older flat layout, and none.
        let cache = root.join("appcache/librarycache");
        fs::create_dir_all(cache.join("730/abc123")).unwrap();
        fs::write(cache.join("730/abc123/library_600x900.jpg"), b"jpg").unwrap();
        fs::write(cache.join("730/header.jpg"), b"jpg").unwrap();
        fs::write(cache.join("1086940_library_600x900.jpg"), b"jpg").unwrap();
        assert!(steam_art_in(&root, "1086940")
            .unwrap()
            .ends_with("1086940_library_600x900.jpg"));
        // The wide header wins over the tall cover.
        assert!(steam_art_in(&root, "730").unwrap().ends_with("header.jpg"));
        assert!(steam_art_in(&root, "1086940").is_some());
        assert_eq!(steam_art_in(&root, "999"), None);
        assert_eq!(steam_art_in(&root, "../secret"), None);
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(other);
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xFF, 0xEE]), "/+4=");
    }
}
