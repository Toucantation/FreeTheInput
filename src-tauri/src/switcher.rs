//! Switches to a game's profile automatically.
//!
//! - Windows: while the game's window is in front. Switching to another
//!   program goes back to the profile you had before.
//! - Linux: while the game is running (Wayland doesn't let programs see
//!   which window is in front). Proton games count by their folder.
//!
//! A profile matches when "Switch automatically" is on and the program is
//! inside the linked game's folder, is the linked program, or has the
//! linked program name. One light check every 1.5 s.
//!
//! When a Steam game starts that no profile is linked to, a profile is
//! added for it (a copy of the profile in use, named after the game, with
//! its picture), unless that's turned off. A deleted game profile comes
//! back the next time the game starts.

use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager};

use crate::devices;
use crate::games::{self, Game};
use crate::model::{Profile, Store};
use crate::store::AppState;

pub const STORE_EVENT: &str = "store-changed";

/// Lower case, forward slashes, no trailing slash, no Wine "Z:" drive.
pub fn normalize(path: &str) -> String {
    let mut p = path.trim().replace('\\', "/").to_lowercase();
    if cfg!(not(windows)) && p.starts_with("z:/") {
        p.drain(..2);
    }
    while p.len() > 1 && p.ends_with('/') {
        p.pop();
    }
    p
}

/// Whether one of the programs in `now` (normalized paths) is this
/// profile's game.
pub fn matches(profile: &Profile, now: &[String]) -> bool {
    if !profile.auto_switch {
        return false;
    }
    let folder = profile
        .game_path
        .as_deref()
        .map(normalize)
        .filter(|p| p.len() > 3);
    let name = profile
        .linked_game
        .as_deref()
        .map(|n| n.trim().to_lowercase())
        .filter(|n| !n.is_empty());
    now.iter().any(|p| {
        let in_folder = folder
            .as_ref()
            .is_some_and(|f| p == f || p.starts_with(&format!("{f}/")));
        let same_name = name
            .as_ref()
            .is_some_and(|n| p.rsplit('/').next() == Some(n.as_str()));
        in_folder || same_name
    })
}

/// The profile to use for the programs in `now`, if any.
pub fn pick<'a>(profiles: &'a [Profile], now: &[String]) -> Option<&'a Profile> {
    profiles.iter().find(|p| matches(p, now))
}

/// A profile that's switched to automatically: one linked to a game.
fn is_game(p: &Profile) -> bool {
    p.auto_switch && (p.linked_game.is_some() || p.game_path.is_some())
}

/// What the switcher remembers between checks, and how it decides.
///
/// A linked game in front gets its profile; otherwise the everyday profile
/// (the last non-game profile picked, or the first one). A profile picked
/// by hand holds while the program that was in front when it was picked
/// stays in front; switching to another program hands back to automatic
/// switching. So picking a profile never turns automatic switching off.
#[derive(Debug, Default)]
pub struct Switching {
    /// The profile active at the last check.
    last_active: Option<String>,
    /// The profile FreeTheInput switched to itself, last.
    ours: Option<String>,
    /// A profile picked by hand, and the programs in front then.
    held: Option<(String, Vec<String>)>,
    /// The profile for when no linked game is in front.
    everyday: Option<String>,
}

impl Switching {
    /// Makes a profile the one for when no linked game is in front, unless
    /// it's a game's (or gone).
    fn use_for_desktop(&mut self, profiles: &[Profile], id: &str) {
        if profiles.iter().any(|p| p.id == id && !is_game(p)) {
            self.everyday = Some(id.to_string());
        }
    }

    /// The profile to make active now, if it should change.
    pub fn decide(&mut self, profiles: &[Profile], active: &str, now: &[String]) -> Option<String> {
        let first_check = self.last_active.is_none();
        let by_hand = !first_check
            && self.last_active.as_deref() != Some(active)
            && self.ours.as_deref() != Some(active);
        if by_hand {
            self.held = Some((active.to_string(), now.to_vec()));
        }
        if (by_hand || (first_check && self.everyday.is_none()))
            && profiles.iter().any(|p| p.id == active && !is_game(p))
        {
            self.everyday = Some(active.to_string());
        }
        self.last_active = Some(active.to_string());
        if let Some((_, then)) = &self.held {
            if then == now {
                return None;
            }
            self.held = None;
        }
        let target = match pick(profiles, now) {
            Some(game) => Some(game.id.clone()),
            None => self
                .everyday
                .as_ref()
                .filter(|id| profiles.iter().any(|p| &p.id == *id && !is_game(p)))
                .cloned()
                .or_else(|| profiles.iter().find(|p| !is_game(p)).map(|p| p.id.clone())),
        }?;
        if target == active {
            return None;
        }
        self.ours = Some(target.clone());
        self.last_active = Some(target.clone());
        Some(target)
    }
}

pub fn start(app: AppHandle) {
    let _ = thread::Builder::new()
        .name("profile-switcher".into())
        .spawn(move || run(app));
}

/// Folders of the Steam games running in `now`.
pub fn running_games(steam: &[Game], now: &[String]) -> Vec<String> {
    steam
        .iter()
        .map(|g| normalize(&g.path))
        .filter(|folder| {
            now.iter()
                .any(|p| p == folder || p.starts_with(&format!("{folder}/")))
        })
        .collect()
}

/// A Steam game that just started (it wasn't running at the last check,
/// `before`) and isn't linked to any profile. So a game profile deleted
/// while the game runs comes back the next time the game starts, not
/// straight away.
pub fn new_game<'a>(
    steam: &'a [Game],
    profiles: &[Profile],
    now: &[String],
    before: &[String],
) -> Option<&'a Game> {
    let running = running_games(steam, now);
    steam.iter().find(|g| {
        let folder = normalize(&g.path);
        let linked = profiles
            .iter()
            .any(|p| p.game_path.as_deref().map(normalize) == Some(folder.clone()));
        running.contains(&folder) && !before.contains(&folder) && !linked
    })
}

/// A new profile for `game`: a fresh one, like a profile you add yourself,
/// named after the game and switching automatically. It doesn't copy the
/// profile in use: that was whatever game ran before, so its keys would
/// carry over to an unrelated game. Your usual keys come from the
/// Routinist, applied on the profile's page.
pub fn profile_for_game(store: &Store, game: &Game, art: Option<String>) -> Profile {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let taken: Vec<&str> = store.profiles.iter().map(|x| x.name.as_str()).collect();
    let mut name = game.name.clone();
    let mut n = 2;
    while taken.contains(&name.as_str()) {
        name = format!("{} {n}", game.name);
        n += 1;
    }
    let mut p = Profile::new(&format!("p-game-{stamp:x}"), &name);
    p.linked_game = Some(game.name.clone());
    p.game_path = Some(game.path.clone());
    p.auto_switch = true;
    p.art_from_game = art.is_some().then_some(true);
    p.art = art;
    p
}

/// Adds a profile for a newly started Steam game. Returns whether one was
/// added.
fn add_game_profile(app: &AppHandle, game: &Game) -> bool {
    let art = games::art(game.app_id.as_deref(), None);
    let state = app.state::<AppState>();
    {
        let Ok(mut store) = state.store.lock() else {
            return false;
        };
        let mut profile = profile_for_game(&store, game, art);
        if profile
            .art
            .as_ref()
            .is_some_and(|a| a.len() > crate::model::MAX_ART_LEN)
        {
            profile.art = None;
        }
        store.profiles.push(profile);
        if state.persist(&store).is_err() {
            store.profiles.pop();
            return false;
        }
    }
    let _ = app.emit(STORE_EVENT, ());
    crate::tray::refresh(app);
    true
}

fn run(app: AppHandle) {
    let mut switching = Switching::default();
    // The desktop profile as saved, at the last check.
    let mut saved_desktop = String::new();
    // Installed Steam games, re-read every few minutes.
    let mut steam: Vec<Game> = Vec::new();
    let mut steam_read: Option<Instant> = None;
    // Steam games running at the last check.
    let mut running_before: Vec<String> = Vec::new();
    loop {
        thread::sleep(Duration::from_millis(1500));
        let state = app.state::<AppState>();
        let (profiles, active, auto_add, desktop) = match state.store.lock() {
            Ok(s) => (
                s.profiles.clone(),
                s.active_profile_id.clone(),
                s.settings.auto_add_games,
                s.settings.desktop_profile.clone(),
            ),
            Err(_) => return,
        };
        if !auto_add && !profiles.iter().any(|p| p.auto_switch) {
            continue;
        }
        // None: FreeTheInput itself is in front; change nothing.
        let Some(now) = programs_now() else {
            continue;
        };
        if auto_add && pick(&profiles, &now).is_none() {
            let stale = match steam_read {
                None => true,
                Some(t) => t.elapsed() > Duration::from_secs(180),
            };
            if stale {
                steam = games::steam_games();
                steam_read = Some(Instant::now());
            }
            let found = new_game(&steam, &profiles, &now, &running_before).cloned();
            running_before = running_games(&steam, &now);
            if let Some(game) = found {
                // Switched to on the next check.
                add_game_profile(&app, &game);
                continue;
            }
        } else if auto_add {
            running_before = running_games(&steam, &now);
        }
        // Picked in the window, or saved before a restart.
        if desktop != saved_desktop {
            switching.use_for_desktop(&profiles, &desktop);
            saved_desktop = desktop;
        }
        let target = switching.decide(&profiles, &active, &now);
        // One picked in the tray menu is remembered too.
        if let Some(id) = switching.everyday.clone().filter(|id| *id != saved_desktop) {
            if let Ok(mut s) = state.store.lock() {
                s.settings.desktop_profile = id.clone();
                let _ = state.persist(&s);
                saved_desktop = id;
            }
            let _ = app.emit(STORE_EVENT, ());
        }
        if let Some(target) = target {
            set_active(&app, &target);
        }
    }
}

/// Makes a profile active, saves, sends it to the devices and tells the
/// window and the tray.
pub fn set_active(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    let (settings, profile, shared, changed) = {
        let Ok(mut store) = state.store.lock() else {
            return;
        };
        let changed = store.active_profile_id != id;
        if changed {
            let was = store.active_profile_id.clone();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .ok();
            if let Some(p) = store.profiles.iter_mut().find(|p| p.id == was) {
                p.last_active = now;
            }
        }
        store.active_profile_id = id.to_string();
        let _ = state.persist(&store);
        (
            store.settings.clone(),
            store.profile(id).cloned(),
            store.shared_macros.clone(),
            changed,
        )
    };
    if let Some(profile) = profile {
        let _ = devices::apply(&settings, &profile, &shared, &state.sources);
        if changed {
            crate::notify::profile_active(app, &profile.name);
        }
    }
    let _ = app.emit(STORE_EVENT, ());
    crate::tray::refresh(app);
}

/// The programs that count right now, as normalized paths: the program in
/// front (Windows), or every running program with its folders (Linux).
/// None while FreeTheInput itself is in front.
pub fn programs_now() -> Option<Vec<String>> {
    #[cfg(windows)]
    {
        let path = win::foreground_program()?;
        let own = std::env::current_exe().ok()?;
        if normalize(&path) == normalize(&own.to_string_lossy()) {
            return None;
        }
        Some(vec![normalize(&path)])
    }
    #[cfg(target_os = "linux")]
    {
        Some(
            linux::running()
                .into_iter()
                .map(|p| normalize(&p))
                .collect(),
        )
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// The middle of the window in front, in screen pixels (Windows), to know
/// which screen the game is on.
pub fn foreground_center() -> Option<(i32, i32)> {
    #[cfg(windows)]
    {
        win::foreground_center()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Programs to offer when linking a game: (full path, window title).
pub fn running_programs() -> Vec<(String, Option<String>)> {
    #[cfg(windows)]
    {
        win::windows_open()
    }
    #[cfg(target_os = "linux")]
    {
        linux::programs().into_iter().map(|p| (p, None)).collect()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
mod win {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn EnumWindows(callback: extern "system" fn(isize, isize) -> i32, data: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn GetWindowTextW(hwnd: isize, text: *mut u16, max: i32) -> i32;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    }

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(
            process: isize,
            flags: u32,
            name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    fn process_path(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        // SAFETY: plain Win32 calls with buffers of the size we pass.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h == 0 {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(h);
            ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    fn window_pid(hwnd: isize) -> u32 {
        let mut pid = 0u32;
        // SAFETY: writes one u32.
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        pid
    }

    /// Full path of the program whose window is in front.
    pub fn foreground_program() -> Option<String> {
        // SAFETY: no arguments.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd == 0 {
            return None;
        }
        process_path(window_pid(hwnd))
    }

    /// The middle of the window in front, in screen pixels.
    pub fn foreground_center() -> Option<(i32, i32)> {
        // SAFETY: no arguments.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd == 0 {
            return None;
        }
        let mut r = Rect::default();
        // SAFETY: writes one RECT.
        if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
            return None;
        }
        Some(((r.left + r.right) / 2, (r.top + r.bottom) / 2))
    }

    extern "system" fn collect(hwnd: isize, data: isize) -> i32 {
        // SAFETY: `data` is the Vec passed by windows_open, alive for the call.
        let list = unsafe { &mut *(data as *mut Vec<(isize, String)>) };
        // SAFETY: plain Win32 calls with a buffer of the size we pass.
        unsafe {
            if IsWindowVisible(hwnd) != 0 {
                let mut buf = [0u16; 256];
                let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
                if n > 0 {
                    list.push((hwnd, String::from_utf16_lossy(&buf[..n as usize])));
                }
            }
        }
        1
    }

    /// Programs with a visible, titled window: (path, title).
    pub fn windows_open() -> Vec<(String, Option<String>)> {
        let mut windows: Vec<(isize, String)> = Vec::new();
        // SAFETY: the callback only runs during this call.
        unsafe { EnumWindows(collect, &mut windows as *mut _ as isize) };
        windows
            .into_iter()
            .filter_map(|(hwnd, title)| {
                let path = process_path(window_pid(hwnd))?;
                let lower = path.to_ascii_lowercase();
                // Windows' own background windows aren't games.
                if lower.contains(r"\windows\") && !lower.contains("steamapps") {
                    return None;
                }
                Some((path, Some(title)))
            })
            .collect()
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::fs;
    use std::os::unix::fs::MetadataExt;

    /// Our own user's processes, as /proc/<pid> folders.
    fn own_processes() -> Vec<std::path::PathBuf> {
        let Ok(me) = fs::metadata("/proc/self") else {
            return Vec::new();
        };
        let Ok(entries) = fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .bytes()
                    .all(|b| b.is_ascii_digit())
            })
            .filter(|e| e.metadata().map(|m| m.uid() == me.uid()).unwrap_or(false))
            .map(|e| e.path())
            .collect()
    }

    /// Every running program's path, folder and arguments that look like
    /// paths (Proton games show up as "Z:\...\game.exe" or by folder).
    pub fn running() -> Vec<String> {
        let mut out = Vec::new();
        for p in own_processes() {
            if let Ok(exe) = fs::read_link(p.join("exe")) {
                out.push(exe.to_string_lossy().into_owned());
            }
            if let Ok(cwd) = fs::read_link(p.join("cwd")) {
                let cwd = cwd.to_string_lossy().into_owned();
                if cwd.contains("steamapps") {
                    out.push(cwd);
                }
            }
            if let Ok(cmd) = fs::read(p.join("cmdline")) {
                for arg in cmd.split(|b| *b == 0) {
                    let arg = String::from_utf8_lossy(arg);
                    if arg.contains('/') || arg.contains('\\') {
                        out.push(arg.into_owned());
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// Running programs worth offering as games (not system ones).
    pub fn programs() -> Vec<String> {
        let system = [
            "/usr/lib",
            "/usr/libexec",
            "/usr/sbin",
            "/sbin",
            "/lib",
            "/usr/bin/",
        ];
        let mut out: Vec<String> = own_processes()
            .into_iter()
            .filter_map(|p| fs::read_link(p.join("exe")).ok())
            .map(|e| e.to_string_lossy().into_owned())
            .filter(|e| !system.iter().any(|s| e.starts_with(s)))
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, name: Option<&str>, path: Option<&str>) -> Profile {
        let mut p = Profile::new(id, id);
        p.auto_switch = true;
        p.linked_game = name.map(str::to_string);
        p.game_path = path.map(str::to_string);
        p
    }

    fn switching_profiles() -> Vec<Profile> {
        let mut bf = game("bf6", Some("bf6.exe"), None);
        bf.name = "Battlefield 6".into();
        vec![
            Profile::new("default", "Default"),
            Profile::new("work", "Work"),
            bf,
        ]
    }

    #[test]
    fn games_switch_in_and_out() {
        let ps = switching_profiles();
        let mut s = Switching::default();
        let desk = vec![normalize(r"C:\Windows\explorer.exe")];
        let bf = vec![normalize(r"D:\Games\bf6.exe")];
        assert_eq!(s.decide(&ps, "default", &desk), None);
        assert_eq!(s.decide(&ps, "default", &bf).as_deref(), Some("bf6"));
        assert_eq!(s.decide(&ps, "bf6", &bf), None);
        assert_eq!(s.decide(&ps, "bf6", &desk).as_deref(), Some("default"));
    }

    #[test]
    fn a_profile_picked_by_hand_holds_until_another_program() {
        let ps = switching_profiles();
        let mut s = Switching::default();
        let desk = vec![normalize(r"C:\Windows\explorer.exe")];
        let browser = vec![normalize(r"C:\Browser\browser.exe")];
        let bf = vec![normalize(r"D:\Games\bf6.exe")];
        assert_eq!(s.decide(&ps, "default", &desk), None);
        // The game's profile picked by hand on the desktop: it holds there...
        assert_eq!(s.decide(&ps, "bf6", &desk), None);
        assert_eq!(s.decide(&ps, "bf6", &desk), None);
        // ...and another program hands back to automatic switching.
        assert_eq!(s.decide(&ps, "bf6", &browser).as_deref(), Some("default"));
        // Automatic switching still works after that.
        assert_eq!(s.decide(&ps, "default", &bf).as_deref(), Some("bf6"));
        assert_eq!(s.decide(&ps, "bf6", &desk).as_deref(), Some("default"));
    }

    #[test]
    fn the_everyday_profile_is_the_last_one_picked() {
        let ps = switching_profiles();
        let mut s = Switching::default();
        let desk = vec![normalize(r"C:\Windows\explorer.exe")];
        let bf = vec![normalize(r"D:\Games\bf6.exe")];
        assert_eq!(s.decide(&ps, "default", &desk), None);
        // Work picked by hand: the everyday profile from now on.
        assert_eq!(s.decide(&ps, "work", &desk), None);
        assert_eq!(s.decide(&ps, "work", &bf).as_deref(), Some("bf6"));
        assert_eq!(s.decide(&ps, "bf6", &desk).as_deref(), Some("work"));
        // In the game, Default picked by hand: held in the game, kept on the
        // desktop (now the everyday one), the game's again in the game.
        assert_eq!(s.decide(&ps, "work", &bf).as_deref(), Some("bf6"));
        assert_eq!(s.decide(&ps, "default", &bf), None);
        assert_eq!(s.decide(&ps, "default", &desk), None);
        assert_eq!(s.decide(&ps, "default", &bf).as_deref(), Some("bf6"));
    }

    #[test]
    fn starting_on_a_game_profile_goes_to_an_everyday_one() {
        let ps = switching_profiles();
        let mut s = Switching::default();
        let desk = vec![normalize(r"C:\Windows\explorer.exe")];
        assert_eq!(s.decide(&ps, "bf6", &desk).as_deref(), Some("default"));
    }

    #[test]
    fn the_desktop_profile_is_kept_after_a_restart() {
        let ps = switching_profiles();
        let desk = vec![normalize(r"C:\Windows\explorer.exe")];
        // Restarted while the game's profile was active.
        let mut s = Switching::default();
        s.use_for_desktop(&ps, "work");
        assert_eq!(s.decide(&ps, "bf6", &desk).as_deref(), Some("work"));
        // A game's profile, or one that's gone, can't be it.
        let mut s = Switching::default();
        s.use_for_desktop(&ps, "bf6");
        s.use_for_desktop(&ps, "gone");
        assert_eq!(s.decide(&ps, "bf6", &desk).as_deref(), Some("default"));
        // Unlinked from its game, a profile can be.
        let mut ps = ps;
        let bf = ps.iter_mut().find(|p| p.id == "bf6").unwrap();
        bf.linked_game = None;
        bf.game_path = None;
        bf.auto_switch = false;
        let mut s = Switching::default();
        s.use_for_desktop(&ps, "bf6");
        assert_eq!(s.decide(&ps, "default", &desk).as_deref(), Some("bf6"));
    }

    #[test]
    fn matches_by_folder_program_or_name() {
        let cs = game(
            "cs",
            Some("Counter-Strike 2"),
            Some(r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive"),
        );
        let in_cs = normalize(
            r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
        );
        assert!(matches(&cs, std::slice::from_ref(&in_cs)));
        // A folder whose name only starts the same isn't inside it.
        let other = normalize(
            r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive 2\x.exe",
        );
        assert!(!matches(&cs, &[other]));

        let by_name = game("osu", Some("osu!.exe"), None);
        assert!(matches(&by_name, &[normalize(r"D:\Games\osu!\osu!.exe")]));
        assert!(!matches(&by_name, &[normalize(r"D:\Games\osu!\other.exe")]));

        let mut off = cs.clone();
        off.auto_switch = false;
        assert!(!matches(&off, &[in_cs]));
        // Nothing linked never matches anything.
        assert!(!matches(&game("x", None, None), &[normalize("C:/a.exe")]));
    }

    #[test]
    fn picks_the_first_matching_profile() {
        let profiles = vec![
            game("a", Some("a.exe"), None),
            game("b", Some("b.exe"), None),
        ];
        let now = vec![normalize("/opt/b.exe")];
        assert_eq!(pick(&profiles, &now).map(|p| p.id.as_str()), Some("b"));
        assert!(pick(&profiles, &[normalize("/opt/c.exe")]).is_none());
    }

    fn steam_game(name: &str, path: &str) -> Game {
        Game {
            name: name.into(),
            exe: None,
            path: path.into(),
            app_id: Some("1".into()),
            source: "steam".into(),
        }
    }

    #[test]
    fn finds_a_new_steam_game_once() {
        let steam = vec![
            steam_game("Alpha", "C:/Steam/steamapps/common/Alpha"),
            steam_game("Beta", "C:/Steam/steamapps/common/Beta"),
        ];
        let now = vec![normalize(r"C:\Steam\steamapps\common\Beta\bin\beta.exe")];
        let mut profiles = vec![Profile::new("default", "Default")];
        assert_eq!(
            new_game(&steam, &profiles, &now, &[]).map(|g| g.name.as_str()),
            Some("Beta")
        );
        // Not again while it has a profile (even with switching off).
        let mut linked = Profile::new("b", "Beta");
        linked.game_path = Some(r"C:\Steam\steamapps\common\Beta".into());
        profiles.push(linked);
        assert!(new_game(&steam, &profiles, &now, &[]).is_none());
        // Its profile deleted while the game runs: not straight back...
        let before = running_games(&steam, &now);
        assert!(new_game(&steam, &profiles[..1], &now, &before).is_none());
        // ...but the next time the game starts.
        assert!(new_game(&steam, &profiles[..1], &now, &[]).is_some());
        // Nothing running from a Steam folder: nothing to add.
        let notepad = [normalize("C:/Windows/notepad.exe")];
        assert!(new_game(&steam, &profiles[..1], &notepad, &[]).is_none());
    }

    #[test]
    fn a_game_profile_starts_fresh() {
        use crate::model::{Action, Binding, Macro};
        let mut store = Store::new_default();
        // The profile in use (another game) has its own keys and macros...
        store.profiles[0].mouse.dpi_stages = vec![1200];
        store.profiles[0].macros = vec![Macro {
            id: "m1".into(),
            ..Macro::default()
        }];
        store.profiles[0].mouse.bindings = vec![Binding {
            input: "side_front".into(),
            action: Action::Keystroke {
                key: "F24".into(),
                ctrl: false,
                shift: false,
                alt: false,
            },
            label: None,
        }];
        store.profiles.push(Profile::new("x", "Beta"));
        let game = steam_game("Beta", "C:/Steam/steamapps/common/Beta");
        let p = profile_for_game(&store, &game, Some("data:image/jpeg;base64,AA".into()));
        // ...which the new game's profile doesn't get.
        assert_eq!(p.name, "Beta 2");
        assert_eq!(p.linked_game.as_deref(), Some("Beta"));
        assert!(p.auto_switch);
        assert!(p.mouse.bindings.is_empty());
        assert!(p.keyboard.remaps.is_empty());
        assert!(p.macros.is_empty());
        assert_eq!(p.mouse.dpi_stages, Profile::new("y", "Y").mouse.dpi_stages);
        assert_ne!(p.id, store.profiles[0].id);
    }

    #[cfg(not(windows))]
    #[test]
    fn proton_paths_match_linux_folders() {
        let p = game(
            "g",
            None,
            Some("/home/me/.local/share/Steam/steamapps/common/Game"),
        );
        let wine = normalize(r"Z:\home\me\.local\share\Steam\steamapps\common\Game\Game.exe");
        assert!(matches(&p, &[wine]));
    }
}
