//! The in-game macro overlay (Settings: `game_overlay`): a small list in the
//! top-right corner of the screen of the buttons that run a macro in the
//! active game profile, and the macros' names, shown while that game is
//! played.
//!
//! It's a second window ("overlay", ui/overlay.html): see-through, always on
//! top, without a frame or taskbar button, and clicks go through it to the
//! game. It can't take focus either, which matters twice: the game keeps the
//! keyboard and mouse, and the profile switcher (switcher.rs), which goes by
//! the window in front, keeps seeing the game.
//!
//! It shows over games in borderless or windowed fullscreen (most games
//! today). A game in exclusive fullscreen draws over every other window, so
//! the overlay can't show there; that would need drawing inside the game
//! (as Steam's and Discord's overlays do), which anti-cheat can take for
//! cheating.
//!
//! "Move overlay" shows it with a bar to drag it by: for that while, it
//! takes clicks (and can be focused, so it can be dragged), and Done saves
//! where it is, as a share of the screen (model::OverlayPosition), so it's in
//! the same place on the game's screen. On a game's profile page that's the
//! game's own spot (Profile::overlay_position); in Settings it's the spot
//! for games without one (AppSettings::overlay_position).
//!
//! A thread checks once a second: the setting on, the active profile linked
//! to a game, that game in front (Windows; on Linux: running), and at least
//! one button running a macro. The window is made the first time it's
//! needed and then only hidden and shown.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::model::{Binding, Macro, OverlayPosition, Profile};
use crate::picks;
use crate::store::AppState;
use crate::switcher;

pub const LABEL: &str = "overlay";
/// Sent to the overlay window when what it shows changes.
pub const EVENT: &str = "overlay-changed";

/// Rows shown at most; more are summed up as "+N more".
pub const MAX_ROWS: usize = 12;
const WIDTH: f64 = 300.0;
/// Room for the title and the padding, and each row, in logical pixels.
const HEAD_HEIGHT: f64 = 46.0;
const ROW_HEIGHT: f64 = 28.0;
/// Distance from the screen's top-right corner, in logical pixels.
const MARGIN: f64 = 16.0;

/// One button and the macro it runs. A button that switches between
/// macros also has their names in `list`, with the one it runs now at
/// `picked` (shown highlighted); `name` is that one's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub button: String,
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<String>,
    pub picked: usize,
}

impl Item {
    /// A button that runs one macro.
    pub fn single(button: impl Into<String>, name: impl Into<String>) -> Item {
        Item {
            button: button.into(),
            name: name.into(),
            list: Vec::new(),
            picked: 0,
        }
    }

    /// Rows it takes in the overlay: one per macro in its list.
    pub fn rows(&self) -> usize {
        self.list.len().max(1)
    }
}

/// What the overlay shows: the profile's name and its macro buttons.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub profile: String,
    pub items: Vec<Item>,
    /// Items left out past MAX_ROWS.
    pub more: usize,
    /// Being moved ("Move overlay"): shown with a bar to drag it by.
    pub editing: bool,
}

/// True while the overlay is being moved; the checks leave it alone.
static EDITING: AtomicBool = AtomicBool::new(false);

/// Set when a button switched to another macro: the overlay checks again
/// right away instead of within the second.
static POKED: AtomicBool = AtomicBool::new(false);

/// Asks the overlay to check again now (a macro was switched).
pub fn poke() {
    POKED.store(true, Ordering::SeqCst);
}

/// The profile whose spot is being moved; None: the one in Settings.
fn editing_for() -> &'static Mutex<Option<String>> {
    static E: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(None))
}

/// Where the overlay goes for `profile`: its own spot, or the one in
/// Settings (None: the top-right corner).
pub fn spot_for(
    profile: Option<&Profile>,
    default: Option<OverlayPosition>,
) -> Option<OverlayPosition> {
    profile.and_then(|p| p.overlay_position).or(default)
}

/// What the overlay shows now, for the window to ask for when it loads.
fn current() -> &'static Mutex<Shown> {
    static C: OnceLock<Mutex<Shown>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Shown::default()))
}

/// A short name for a mouse button id or a keyboard key code.
pub fn button_label(input: &str, keyboard: bool) -> String {
    if keyboard {
        if let Some(rest) = input
            .strip_prefix("Key")
            .or_else(|| input.strip_prefix("Digit"))
        {
            return rest.to_string();
        }
        if let Some(rest) = input.strip_prefix("Numpad") {
            return format!("Num {rest}");
        }
        return match input {
            "Space" => "Space".into(),
            "Backquote" => "`".into(),
            "Minus" => "-".into(),
            "Equal" => "=".into(),
            "BracketLeft" => "[".into(),
            "BracketRight" => "]".into(),
            "Backslash" | "IntlBackslash" => "\\".into(),
            "Semicolon" => ";".into(),
            "Quote" => "'".into(),
            "Comma" => ",".into(),
            "Period" => ".".into(),
            "Slash" => "/".into(),
            "ArrowUp" => "↑".into(),
            "ArrowDown" => "↓".into(),
            "ArrowLeft" => "←".into(),
            "ArrowRight" => "→".into(),
            other => other.to_string(),
        };
    }
    match input {
        "left" => "Left click".into(),
        "right" => "Right click".into(),
        "middle" => "Wheel click".into(),
        "side_front" => "Side front".into(),
        "side_back" => "Side back".into(),
        "dpi" => "DPI button".into(),
        other => match other.strip_prefix('g') {
            Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => format!("G{n}"),
            _ => other.to_string(),
        },
    }
}

/// The profile's buttons that run a macro, mouse first, then keys, then
/// controller buttons, with the macro's name (for a button that switches
/// between macros, all of them and the one picked now). A binding to a
/// macro that's gone is left out; a gone macro in a list is skipped.
pub fn items(profile: &Profile, shared: &[Macro]) -> Vec<Item> {
    let name_of = |id: &str| {
        profile
            .macros
            .iter()
            .chain(shared.iter().filter(|m| m.shared_with(&profile.id)))
            .find(|m| m.id == id)
            .map(|m| m.name.clone())
    };
    // `id`: the input id the action engine (and picks.rs) uses.
    let row = |b: &Binding, button: String, id: String| -> Option<Item> {
        let ids = b.action.switch_list();
        if ids.len() < 2 {
            return ids
                .first()
                .and_then(|m| name_of(m))
                .map(|name| Item::single(button, name));
        }
        let picked = picks::get(&profile.id, &id, ids.len());
        let mut list = Vec::new();
        let mut at = 0;
        for (i, m) in ids.iter().enumerate() {
            if let Some(name) = name_of(m) {
                if i == picked {
                    at = list.len();
                }
                list.push(name);
            }
        }
        match list.len() {
            0 => None,
            1 => Some(Item::single(button, list.remove(0))),
            _ => Some(Item {
                button,
                name: list[at].clone(),
                list,
                picked: at,
            }),
        }
    };
    profile
        .mouse
        .bindings
        .iter()
        .filter_map(|b| row(b, button_label(&b.input, false), b.input.clone()))
        .chain(profile.keyboard.remaps.iter().filter_map(|b| {
            row(
                b,
                button_label(&b.input, true),
                crate::kbhook::input_id(&b.input),
            )
        }))
        .chain(profile.controller.bindings.iter().filter_map(|b| {
            row(
                b,
                crate::gamepad::label(&b.input),
                crate::gamepad::input_id(&b.input),
            )
        }))
        .collect()
}

/// Keeps whole buttons only, up to MAX_ROWS rows (at least one button), and
/// returns how many were left out.
fn fit(items: &mut Vec<Item>) -> usize {
    let mut used = 0;
    let keep = items
        .iter()
        .take_while(|i| {
            used += i.rows();
            used <= MAX_ROWS
        })
        .count()
        .max(1)
        .min(items.len());
    let more = items.len() - keep;
    items.truncate(keep);
    more
}

/// What to show, or None to hide: `on` is the setting, `profile` the active
/// one, `now` the programs that count (None: FreeTheInput is in front).
pub fn decide(
    on: bool,
    profile: Option<&Profile>,
    shared: &[Macro],
    now: Option<&[String]>,
) -> Option<Shown> {
    let profile = profile.filter(|_| on)?;
    if !switcher::matches(profile, now?) {
        return None;
    }
    let mut all = items(profile, shared);
    if all.is_empty() {
        return None;
    }
    let more = fit(&mut all);
    Some(Shown {
        profile: profile.name.clone(),
        items: all,
        more,
        editing: false,
    })
}

/// Where the window's top-left corner goes, in physical pixels, on a screen
/// at `mon_pos` of `mon_size`, for a window of `win_size`: at `pos`, or the
/// top-right corner MARGIN logical pixels in.
pub fn position_on(
    mon_pos: (i32, i32),
    mon_size: (u32, u32),
    win_size: (u32, u32),
    scale: f64,
    pos: Option<OverlayPosition>,
) -> (i32, i32) {
    let room_x = mon_size.0.saturating_sub(win_size.0) as f64;
    let room_y = mon_size.1.saturating_sub(win_size.1) as f64;
    match pos {
        Some(p) => (
            mon_pos.0 + (p.x * room_x).round() as i32,
            mon_pos.1 + (p.y * room_y).round() as i32,
        ),
        None => {
            let margin = (MARGIN * scale).round();
            (
                mon_pos.0 + (room_x - margin).max(0.0) as i32,
                mon_pos.1 + margin.min(room_y) as i32,
            )
        }
    }
}

/// The other way round: the share of the screen's room a window at `at`
/// is placed at.
pub fn position_of(
    at: (i32, i32),
    mon_pos: (i32, i32),
    mon_size: (u32, u32),
    win_size: (u32, u32),
) -> OverlayPosition {
    let share = |at: i32, start: i32, size: u32, win: u32| {
        let room = size.saturating_sub(win) as f64;
        if room <= 0.0 {
            0.0
        } else {
            ((at - start) as f64 / room).clamp(0.0, 1.0)
        }
    };
    OverlayPosition {
        x: share(at.0, mon_pos.0, mon_size.0, win_size.0),
        y: share(at.1, mon_pos.1, mon_size.1, win_size.1),
    }
}

/// For the overlay window when it loads: what to show now.
#[tauri::command]
pub fn overlay_state() -> Shown {
    current().lock().map(|c| c.clone()).unwrap_or_default()
}

/// "Move overlay" (`on`): on a game's profile page (`profile`), or in
/// Settings (the spot for games without their own); and Done on the overlay
/// (`!on`): shows it to be dragged, or saves where it was put and puts it
/// back to normal. Async, so it doesn't run on the main thread (making a
/// window there from a command can freeze Windows).
#[tauri::command]
pub async fn overlay_edit(app: AppHandle, on: bool, profile: Option<String>) -> Result<(), String> {
    if on {
        start_editing(&app, profile)
    } else {
        stop_editing(&app)
    }
}

/// Starts dragging the overlay while it's being moved (the mouse button is
/// down on it).
#[tauri::command]
pub async fn overlay_drag(app: AppHandle) -> Result<(), String> {
    if !EDITING.load(Ordering::SeqCst) {
        return Ok(());
    }
    let w = app.get_webview_window(LABEL).ok_or("no overlay window")?;
    w.start_dragging().map_err(|e| e.to_string())
}

fn start_editing(app: &AppHandle, for_profile: Option<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (profile, shared, pos) = {
        let s = state
            .store
            .lock()
            .map_err(|_| "the profile store is locked")?;
        // That game's profile, or (Settings) the active one, for its rows.
        let profile = match &for_profile {
            Some(id) => Some(s.profile(id).ok_or("that profile is gone")?.clone()),
            None => s.profile(&s.active_profile_id).cloned(),
        };
        let pos = match &for_profile {
            Some(_) => spot_for(profile.as_ref(), s.settings.overlay_position),
            None => s.settings.overlay_position,
        };
        (profile, s.shared_macros.clone(), pos)
    };
    // The profile's macro buttons, or examples, to see its size.
    let mut items = profile
        .as_ref()
        .map(|p| items(p, &shared))
        .unwrap_or_default();
    if items.is_empty() {
        items = vec![
            Item::single("G4", "Example macro"),
            Item::single("F", "Another macro"),
        ];
    }
    let more = fit(&mut items);
    let shown = Shown {
        profile: profile.map(|p| p.name).unwrap_or_default(),
        items,
        more,
        editing: true,
    };
    if let Ok(mut e) = editing_for().lock() {
        *e = for_profile;
    }
    EDITING.store(true, Ordering::SeqCst);
    let w = window(app).ok_or("couldn't make the overlay window")?;
    if let Ok(mut c) = current().lock() {
        *c = shown.clone();
    }
    // One more row for the bar to drag it by. A shown overlay stays on its
    // screen; a hidden one comes up on the screen in front (this window's).
    let on_screen = w.is_visible().unwrap_or(false);
    resize(&w, rows(&shown) + 1);
    if !on_screen {
        place(app, &w, pos);
    }
    let _ = w.set_ignore_cursor_events(false);
    let _ = w.set_focusable(true);
    let _ = app.emit_to(LABEL, EVENT, shown);
    let _ = w.show();
    let _ = w.set_always_on_top(true);
    Ok(())
}

fn stop_editing(app: &AppHandle) -> Result<(), String> {
    if !EDITING.load(Ordering::SeqCst) {
        return Ok(());
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        let pos = saved_position(&w);
        let _ = w.set_ignore_cursor_events(true);
        let _ = w.set_focusable(false);
        let _ = w.hide();
        if let Some(pos) = pos {
            let target = editing_for().lock().ok().and_then(|mut e| e.take());
            let state = app.state::<AppState>();
            if let Ok(mut s) = state.store.lock() {
                match target {
                    Some(id) => {
                        if let Some(p) = s.profiles.iter_mut().find(|p| p.id == id) {
                            p.overlay_position = Some(pos);
                        }
                    }
                    None => s.settings.overlay_position = Some(pos),
                }
                let _ = state.persist(&s);
            }
            let _ = app.emit(switcher::STORE_EVENT, ());
        }
    }
    if let Ok(mut c) = current().lock() {
        *c = Shown::default();
    }
    // The checks take over again and show it if a game is played.
    EDITING.store(false, Ordering::SeqCst);
    Ok(())
}

/// Where the overlay is now, as a share of the screen it's on.
fn saved_position(w: &WebviewWindow) -> Option<OverlayPosition> {
    let at = w.outer_position().ok()?;
    let size = w.outer_size().ok()?;
    let centre_x = at.x as f64 + size.width as f64 / 2.0;
    let centre_y = at.y as f64 + size.height as f64 / 2.0;
    let m = w
        .monitor_from_point(centre_x, centre_y)
        .ok()
        .flatten()
        .or_else(|| w.current_monitor().ok().flatten())?;
    Some(position_of(
        (at.x, at.y),
        (m.position().x, m.position().y),
        (m.size().width, m.size().height),
        (size.width, size.height),
    ))
}

pub fn start(app: AppHandle) {
    let _ = thread::Builder::new()
        .name("game-overlay".into())
        .spawn(move || run(app));
}

fn run(app: AppHandle) {
    let mut showing: Option<Shown> = None;
    loop {
        // Once a second, or sooner when poked.
        for _ in 0..20 {
            if POKED.swap(false, Ordering::SeqCst) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        if EDITING.load(Ordering::SeqCst) {
            // Shown again (if wanted) once it's been moved.
            showing = None;
            continue;
        }
        let state = app.state::<AppState>();
        let (on, profile, shared, pos) = match state.store.lock() {
            Ok(s) => (
                s.settings.game_overlay,
                s.profile(&s.active_profile_id).cloned(),
                s.shared_macros.clone(),
                s.settings.overlay_position,
            ),
            Err(_) => return,
        };
        let pos = spot_for(profile.as_ref(), pos);
        let wanted = if on {
            decide(
                on,
                profile.as_ref(),
                &shared,
                switcher::programs_now().as_deref(),
            )
        } else {
            None
        };
        if wanted == showing {
            // Keep it on the game's screen if the game moved, and where
            // it was moved to.
            if showing.is_some() {
                if let Some(w) = app.get_webview_window(LABEL) {
                    place(&app, &w, pos);
                }
            }
            continue;
        }
        match &wanted {
            Some(shown) => {
                if let Ok(mut c) = current().lock() {
                    *c = shown.clone();
                }
                let Some(w) = window(&app) else {
                    continue;
                };
                resize(&w, rows(shown));
                place(&app, &w, pos);
                let _ = app.emit_to(LABEL, EVENT, shown.clone());
                let _ = w.show();
                // Some systems forget it on hide; ask again each time.
                let _ = w.set_always_on_top(true);
                let _ = w.set_ignore_cursor_events(true);
            }
            None => {
                if let Some(w) = app.get_webview_window(LABEL) {
                    let _ = w.hide();
                }
            }
        }
        showing = wanted;
    }
}

/// Rows the window needs room for.
fn rows(shown: &Shown) -> usize {
    shown.items.iter().map(Item::rows).sum::<usize>() + usize::from(shown.more > 0)
}

/// The overlay window, made the first time.
fn window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()))
        .title("FreeTheInput overlay")
        .inner_size(WIDTH, HEAD_HEIGHT + ROW_HEIGHT)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false);
    // Portable mode keeps the web view's files next to the app, as for the
    // main window (main.rs).
    if let Some(dir) = crate::portable::data_dir() {
        builder = builder.data_directory(dir.join("webview"));
    }
    match builder.build() {
        Ok(w) => {
            let _ = w.set_ignore_cursor_events(true);
            Some(w)
        }
        Err(e) => {
            eprintln!("FreeTheInput: couldn't make the overlay window: {e}");
            None
        }
    }
}

/// Makes the window tall enough for `rows` rows.
fn resize(w: &WebviewWindow, rows: usize) {
    let height = HEAD_HEIGHT + ROW_HEIGHT * rows as f64;
    let _ = w.set_size(LogicalSize::new(WIDTH, height));
}

/// Puts the window at `pos` (or the top-right corner) of the screen in front:
/// the game's (Windows), or the main screen.
fn place(app: &AppHandle, w: &WebviewWindow, pos: Option<OverlayPosition>) {
    let monitor = switcher::foreground_center()
        .and_then(|(x, y)| app.monitor_from_point(x as f64, y as f64).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let (Some(m), Ok(size)) = (monitor, w.outer_size()) else {
        return;
    };
    let (x, y) = position_on(
        (m.position().x, m.position().y),
        (m.size().width, m.size().height),
        (size.width, size.height),
        m.scale_factor(),
        pos,
    );
    let at = PhysicalPosition::new(x, y);
    if w.outer_position().ok() != Some(at) {
        let _ = w.set_position(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, Modifier};

    fn game_profile() -> Profile {
        let mut p = Profile::new("game", "Elden Ring");
        p.auto_switch = true;
        p.linked_game = Some("eldenring.exe".into());
        p.macros.push(Macro {
            id: "m1".into(),
            name: "Roll spam".into(),
            ..Macro::default()
        });
        p.mouse.bindings.push(Binding {
            input: "side_back".into(),
            action: Action::run_macro("m1"),
            label: None,
        });
        p
    }

    fn shared(name: &str, profiles: Option<Vec<String>>) -> Macro {
        Macro {
            id: format!("s-{name}"),
            name: name.into(),
            profiles,
            ..Macro::default()
        }
    }

    const NOW: &[&str] = &["c:/games/elden ring/eldenring.exe"];

    fn now() -> Vec<String> {
        NOW.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn labels_buttons_and_keys() {
        assert_eq!(button_label("side_back", false), "Side back");
        assert_eq!(button_label("g7", false), "G7");
        assert_eq!(button_label("gizmo", false), "gizmo");
        assert_eq!(button_label("KeyQ", true), "Q");
        assert_eq!(button_label("Digit4", true), "4");
        assert_eq!(button_label("Numpad7", true), "Num 7");
        assert_eq!(button_label("G3", true), "G3");
        assert_eq!(button_label("F13", true), "F13");
        assert_eq!(button_label("BracketLeft", true), "[");
    }

    #[test]
    fn lists_macro_buttons_mouse_first() {
        let mut p = game_profile();
        p.keyboard.remaps.push(Binding {
            input: "KeyG".into(),
            action: Action::run_macro("s-Heal"),
            label: None,
        });
        // Not macros, or a macro that's gone: left out.
        p.keyboard.remaps.push(Binding {
            input: "KeyH".into(),
            action: Action::Disabled,
            label: None,
        });
        p.mouse.bindings.push(Binding {
            input: "g6".into(),
            action: Action::run_macro("gone"),
            label: None,
        });
        let list = items(&p, &[shared("Heal", None)]);
        assert_eq!(
            list,
            vec![
                Item::single("Side back", "Roll spam"),
                Item::single("G", "Heal"),
            ]
        );
    }

    #[test]
    fn controller_macros_are_listed_too() {
        let mut p = game_profile();
        p.controller.bindings.push(Binding {
            input: "lb".into(),
            action: Action::run_macro("m1"),
            label: None,
        });
        let list = items(&p, &[]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1], Item::single("LB", "Roll spam"));
    }

    #[test]
    fn a_switching_button_lists_its_macros_with_the_picked_one() {
        let mut p = game_profile();
        p.id = "overlay-switch-test".into();
        p.macros.push(Macro {
            id: "m2".into(),
            name: "500kg Bomb".into(),
            ..Macro::default()
        });
        let list = |switching| Action::Macro {
            id: "m1".into(),
            switching,
            more: vec!["gone".into(), "m2".into()],
            next: Some(Modifier::Ctrl),
            back: None,
        };
        p.keyboard.remaps.push(Binding {
            input: "KeyF".into(),
            action: list(true),
            label: None,
        });
        // The gone macro is skipped; "m2" is third in the list, second shown.
        crate::picks::set(&p.id, "kbd:KeyF", 2);
        let shown = items(&p, &[]);
        assert_eq!(
            shown[1],
            Item {
                button: "F".into(),
                name: "500kg Bomb".into(),
                list: vec!["Roll spam".into(), "500kg Bomb".into()],
                picked: 1,
            }
        );
        assert_eq!(shown[1].rows(), 2);
        // Switching off: just the first macro.
        p.keyboard.remaps[0].action = list(false);
        assert_eq!(items(&p, &[])[1], Item::single("F", "Roll spam"));
    }

    #[test]
    fn long_lists_fit_whole_buttons_only() {
        let big = Item {
            button: "G".into(),
            name: "a".into(),
            list: vec!["a".into(); 5],
            picked: 0,
        };
        let mut all = vec![big.clone(), big.clone(), big.clone()];
        // 5 + 5 rows fit in 12; the third button doesn't.
        assert_eq!(fit(&mut all), 1);
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn shared_macros_only_where_shared() {
        let mut p = game_profile();
        p.keyboard.remaps.push(Binding {
            input: "KeyG".into(),
            action: Action::run_macro("s-Heal"),
            label: None,
        });
        let elsewhere = shared("Heal", Some(vec!["other".into()]));
        assert_eq!(items(&p, &[elsewhere]).len(), 1);
    }

    #[test]
    fn shows_only_while_the_game_is_played() {
        let p = game_profile();
        let n = now();
        assert!(decide(true, Some(&p), &[], Some(&n)).is_some());
        // Setting off, FreeTheInput in front, or another program in front.
        assert!(decide(false, Some(&p), &[], Some(&n)).is_none());
        assert!(decide(true, Some(&p), &[], None).is_none());
        assert!(decide(
            true,
            Some(&p),
            &[],
            Some(&["c:/windows/explorer.exe".into()])
        )
        .is_none());
        // An everyday profile isn't a game's.
        let everyday = Profile::new("default", "Default");
        assert!(decide(true, Some(&everyday), &[], Some(&n)).is_none());
        // A game profile without macro buttons has nothing to show.
        let mut bare = game_profile();
        bare.mouse.bindings.clear();
        assert!(decide(true, Some(&bare), &[], Some(&n)).is_none());
    }

    #[test]
    fn goes_where_it_was_moved_to() {
        let mon = ((1920, 0), (2560, 1440));
        let win = (600, 200);
        // Top-right corner, 16 px in at 200 %.
        assert_eq!(position_on(mon.0, mon.1, win, 2.0, None), (1920 + 1928, 32));
        // Saved in the middle of one screen: the middle of another.
        let p = position_of((1920 + 980, 620), mon.0, mon.1, win);
        assert!((p.x - 0.5).abs() < 1e-9 && (p.y - 0.5).abs() < 1e-9);
        assert_eq!(
            position_on((0, 0), (1920, 1080), (300, 100), 1.0, Some(p)),
            (810, 490)
        );
        // Dragged past the edge: kept on the screen.
        let p = position_of((-50, 5000), mon.0, mon.1, win);
        assert_eq!((p.x, p.y), (0.0, 1.0));
        // At the bottom it grows upwards: its bottom edge stays put.
        let low = Some(OverlayPosition { x: 1.0, y: 1.0 });
        assert_eq!(
            position_on((0, 0), (1920, 1080), (300, 100), 1.0, low),
            (1620, 980)
        );
        assert_eq!(
            position_on((0, 0), (1920, 1080), (300, 300), 1.0, low),
            (1620, 780)
        );
    }

    #[test]
    fn each_game_has_its_own_spot() {
        let corner = Some(OverlayPosition { x: 0.0, y: 1.0 });
        let mut p = game_profile();
        assert_eq!(spot_for(Some(&p), corner), corner);
        assert_eq!(spot_for(Some(&p), None), None);
        let own = Some(OverlayPosition { x: 0.5, y: 0.0 });
        p.overlay_position = own;
        assert_eq!(spot_for(Some(&p), corner), own);
        assert_eq!(spot_for(None, corner), corner);
    }

    #[test]
    fn long_lists_are_cut_short() {
        let mut p = game_profile();
        for i in 0..15 {
            p.keyboard.remaps.push(Binding {
                input: format!("F{}", i + 13),
                action: Action::run_macro("m1"),
                label: None,
            });
        }
        let shown = decide(true, Some(&p), &[], Some(&now())).unwrap();
        assert_eq!(shown.profile, "Elden Ring");
        assert_eq!(shown.items.len(), MAX_ROWS);
        assert_eq!(shown.more, 16 - MAX_ROWS);
    }
}
