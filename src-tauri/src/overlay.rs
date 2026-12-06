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
//! A thread checks once a second: the setting on, the active profile linked
//! to a game, that game in front (Windows; on Linux: running), and at least
//! one button running a macro. The window is made the first time it's
//! needed and then only hidden and shown.

use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::model::{Action, Binding, Macro, Profile};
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

/// One button and the macro it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub button: String,
    pub name: String,
}

/// What the overlay shows: the profile's name and its macro buttons.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub profile: String,
    pub items: Vec<Item>,
    /// Items left out past MAX_ROWS.
    pub more: usize,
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

/// The profile's buttons that run a macro, mouse first, with the macro's
/// name. A binding to a macro that's gone is left out.
pub fn items(profile: &Profile, shared: &[Macro]) -> Vec<Item> {
    let name_of = |id: &str| {
        profile
            .macros
            .iter()
            .chain(shared.iter().filter(|m| m.shared_with(&profile.id)))
            .find(|m| m.id == id)
            .map(|m| m.name.clone())
    };
    let row = |b: &Binding, keyboard: bool| match &b.action {
        Action::Macro { id } => name_of(id).map(|name| Item {
            button: button_label(&b.input, keyboard),
            name,
        }),
        _ => None,
    };
    profile
        .mouse
        .bindings
        .iter()
        .filter_map(|b| row(b, false))
        .chain(profile.keyboard.remaps.iter().filter_map(|b| row(b, true)))
        .collect()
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
    let more = all.len().saturating_sub(MAX_ROWS);
    all.truncate(MAX_ROWS);
    Some(Shown {
        profile: profile.name.clone(),
        items: all,
        more,
    })
}

/// For the overlay window when it loads: what to show now.
#[tauri::command]
pub fn overlay_state() -> Shown {
    current().lock().map(|c| c.clone()).unwrap_or_default()
}

pub fn start(app: AppHandle) {
    let _ = thread::Builder::new()
        .name("game-overlay".into())
        .spawn(move || run(app));
}

fn run(app: AppHandle) {
    let mut showing: Option<Shown> = None;
    loop {
        thread::sleep(Duration::from_millis(1000));
        let state = app.state::<AppState>();
        let (on, profile, shared) = match state.store.lock() {
            Ok(s) => (
                s.settings.game_overlay,
                s.profile(&s.active_profile_id).cloned(),
                s.shared_macros.clone(),
            ),
            Err(_) => return,
        };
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
            // Keep it on the game's screen if the game moved.
            if showing.is_some() {
                if let Some(w) = app.get_webview_window(LABEL) {
                    place(&app, &w, showing.as_ref().map_or(0, rows));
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
                place(&app, &w, rows(shown));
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
    shown.items.len() + usize::from(shown.more > 0)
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

/// Sizes the window for `rows` rows and puts it in the top-right corner of
/// the screen the game is on (Windows), or the main screen.
fn place(app: &AppHandle, w: &WebviewWindow, rows: usize) {
    let monitor = switcher::foreground_center()
        .and_then(|(x, y)| app.monitor_from_point(x as f64, y as f64).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let height = HEAD_HEIGHT + ROW_HEIGHT * rows as f64;
    let _ = w.set_size(LogicalSize::new(WIDTH, height));
    let Some(m) = monitor else {
        return;
    };
    let scale = m.scale_factor();
    let x = m.position().x + m.size().width as i32 - ((WIDTH + MARGIN) * scale) as i32;
    let y = m.position().y + (MARGIN * scale) as i32;
    let at = PhysicalPosition::new(x, y);
    if w.outer_position().ok() != Some(at) {
        let _ = w.set_position(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            action: Action::Macro { id: "m1".into() },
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
            action: Action::Macro {
                id: "s-Heal".into(),
            },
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
            action: Action::Macro { id: "gone".into() },
            label: None,
        });
        let list = items(&p, &[shared("Heal", None)]);
        assert_eq!(
            list,
            vec![
                Item {
                    button: "Side back".into(),
                    name: "Roll spam".into()
                },
                Item {
                    button: "G".into(),
                    name: "Heal".into()
                },
            ]
        );
    }

    #[test]
    fn shared_macros_only_where_shared() {
        let mut p = game_profile();
        p.keyboard.remaps.push(Binding {
            input: "KeyG".into(),
            action: Action::Macro {
                id: "s-Heal".into(),
            },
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
    fn long_lists_are_cut_short() {
        let mut p = game_profile();
        for i in 0..15 {
            p.keyboard.remaps.push(Binding {
                input: format!("F{}", i + 13),
                action: Action::Macro { id: "m1".into() },
                label: None,
            });
        }
        let shown = decide(true, Some(&p), &[], Some(&now())).unwrap();
        assert_eq!(shown.profile, "Elden Ring");
        assert_eq!(shown.items.len(), MAX_ROWS);
        assert_eq!(shown.more, 16 - MAX_ROWS);
    }
}
