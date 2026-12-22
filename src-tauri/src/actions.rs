//! What happens when a captured mouse button is pressed: keystrokes, clicks,
//! media keys, programs, DPI changes, sniper mode and macros.
//!
//! The device side (logitech.rs) reports "button X went down/up"; this
//! module decides what to do and sends it through an `Output`.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::gamepad;
use crate::inject::Output;
use crate::kbhook;
use crate::keys::{self, Key, MouseButton};
use crate::model::{Action, DelayMode, Macro, MacroStep, Modifier, PlayMode, Profile};
use crate::picks;

/// The parts of a profile that decide what buttons do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Setup {
    /// The profile it's from: each profile's last DPI stage is remembered.
    pub profile_id: String,
    /// Button id → action, for buttons that don't do their normal thing.
    pub bindings: HashMap<String, Action>,
    pub macros: HashMap<String, Macro>,
    /// Button held for sniper mode, and the DPI while it's held.
    pub sniper: Option<(String, u32)>,
    pub dpi_stages: Vec<u32>,
    pub active_stage: usize,
}

impl Setup {
    /// `shared` are the macros shared across profiles.
    pub fn from_profile(profile: &Profile, shared: &[Macro]) -> Setup {
        let m = &profile.mouse;
        let keyboard = profile
            .keyboard
            .remaps
            .iter()
            .filter(|b| b.action != Action::Default)
            .map(|b| (kbhook::input_id(&b.input), b.action.clone()));
        // A controller button can't be stopped, so Disabled does nothing.
        let controller = profile
            .controller
            .bindings
            .iter()
            .filter(|b| !matches!(b.action, Action::Default | Action::Disabled))
            .map(|b| (gamepad::input_id(&b.input), b.action.clone()));
        Setup {
            profile_id: profile.id.clone(),
            bindings: m
                .bindings
                .iter()
                .filter(|b| b.action != Action::Default)
                .map(|b| (b.input.clone(), b.action.clone()))
                .chain(keyboard)
                .chain(controller)
                .collect(),
            macros: shared
                .iter()
                .filter(|m| m.shared_with(&profile.id))
                .chain(&profile.macros)
                .map(|m| (m.id.clone(), m.clone()))
                .collect(),
            sniper: m
                .sniper
                .enabled
                .then(|| (m.sniper.button.clone(), m.sniper.dpi)),
            dpi_stages: m.dpi_stages.clone(),
            active_stage: m.active_dpi_stage,
        }
    }

    /// Keyboard keys (KeyboardEvent.code) the profile changes.
    pub fn keyboard_codes(&self) -> HashSet<String> {
        self.bindings
            .keys()
            .filter_map(|id| id.strip_prefix("kbd:"))
            .map(str::to_string)
            .collect()
    }

    /// Buttons FreeTheInput handles itself, so the mouse should stop
    /// sending their normal click.
    pub fn captured(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .bindings
            .keys()
            .filter(|id| !id.starts_with("kbd:") && !id.starts_with("pad:"))
            .cloned()
            .collect();
        if let Some((button, _)) = &self.sniper {
            ids.push(button.clone());
        }
        ids.sort();
        ids.dedup();
        ids
    }
}

pub type SharedOutput = Arc<Mutex<Box<dyn Output>>>;
/// Sets a mouse's DPI right now: (device key, DPI).
pub type DpiSetter = Arc<dyn Fn(&str, u32) + Send + Sync>;
/// Whether a modifier key (Ctrl, Shift, Alt) is held down right now.
pub type ModifierCheck = Arc<dyn Fn(Modifier) -> bool + Send + Sync>;

/// What to undo when a button is released.
enum Held {
    Keys(Vec<Key>),
    Button(MouseButton),
    Sniper,
    Macro(Arc<AtomicBool>),
}

pub struct Engine {
    setup: Setup,
    out: SharedOutput,
    set_dpi: DpiSetter,
    stage: usize,
    /// The DPI stage last used in each profile left (by profile id), with
    /// the stages and starting stage it was for: coming back to a profile
    /// (clicking back into its game) picks up where its DPI was.
    left_at: HashMap<String, (Vec<u32>, usize, usize)>,
    held: HashMap<String, Held>,
    /// Stop switches of macros that are playing, by macro id.
    playing: HashMap<String, Arc<AtomicBool>>,
    /// Keys and mouse buttons held down by "Hold on/off" macros, by macro
    /// id, until pressed again.
    latched: HashMap<String, (Vec<Key>, Vec<MouseButton>)>,
    /// For a button with a list of macros: its switch combos.
    pub modifier_held: ModifierCheck,
    pub last_error: Option<String>,
}

impl Engine {
    pub fn new(out: SharedOutput, set_dpi: DpiSetter) -> Engine {
        Engine {
            setup: Setup::default(),
            out,
            set_dpi,
            stage: 0,
            left_at: HashMap::new(),
            held: HashMap::new(),
            playing: HashMap::new(),
            latched: HashMap::new(),
            modifier_held: Arc::new(kbhook::modifier_held),
            last_error: None,
        }
    }

    /// The DPI stage a profile starts at, for the DPI buttons: the same
    /// profile keeps the current stage, one left earlier picks up its last
    /// stage, unless its stages (or the stage it starts at) were changed
    /// since. (The mouse itself is put back at its DPI by logitech.rs.)
    fn stage_for(&self, setup: &Setup) -> usize {
        let unchanged = |stages: &Vec<u32>, active: usize| {
            *stages == setup.dpi_stages && active == setup.active_stage
        };
        if setup.profile_id == self.setup.profile_id {
            if unchanged(&self.setup.dpi_stages, self.setup.active_stage) {
                return self.stage;
            }
        } else if let Some((stages, active, stage)) = self.left_at.get(&setup.profile_id) {
            if unchanged(stages, *active) && *stage < setup.dpi_stages.len() {
                return *stage;
            }
        }
        setup.active_stage
    }

    /// Uses a new profile. Anything held or playing is let go first. The
    /// DPI stage is the one `stage_for` picks.
    pub fn configure(&mut self, setup: Setup) {
        if setup == self.setup {
            return;
        }
        self.stop_everything();
        let stage = self.stage_for(&setup);
        if setup.profile_id != self.setup.profile_id && !self.setup.profile_id.is_empty() {
            self.left_at.insert(
                self.setup.profile_id.clone(),
                (
                    self.setup.dpi_stages.clone(),
                    self.setup.active_stage,
                    self.stage,
                ),
            );
        }
        self.stage = stage;
        if !setup.captured().is_empty() {
            let result = self.out.lock().map(|mut o| o.prepare());
            self.note(result.unwrap_or(Ok(())));
        }
        self.setup = setup;
    }

    /// Lets go of every key and stops every macro.
    pub fn stop_everything(&mut self) {
        let held: Vec<String> = self.held.keys().cloned().collect();
        for button in held {
            self.release(&button, "");
        }
        for (_, stop) in self.playing.drain() {
            stop.store(true, Ordering::SeqCst);
        }
        // Nothing stays held down in another profile (another program).
        let ids: Vec<String> = self.latched.keys().cloned().collect();
        for id in ids {
            self.let_go(&id);
        }
    }

    /// Lets go of what a "Hold on/off" macro holds down.
    fn let_go(&mut self, id: &str) {
        if let Some((keys, buttons)) = self.latched.remove(id) {
            self.with_out(|o| {
                buttons.iter().rev().try_for_each(|b| o.button(*b, false))?;
                keys.iter().rev().try_for_each(|k| o.key(*k, false))
            });
        }
    }

    /// "Hold on/off": the first press presses the macro's keys and mouse
    /// buttons and keeps them down (its key-up steps and waits are
    /// skipped; clicks still click); the next press lets go of them.
    fn hold_macro(&mut self, id: &str, m: &Macro) {
        if self.latched.contains_key(id) {
            self.let_go(id);
            return;
        }
        let mut keys: Vec<Key> = Vec::new();
        let mut buttons: Vec<MouseButton> = Vec::new();
        self.with_out(|o| {
            for step in &m.steps {
                match step {
                    MacroStep::KeyDown { key } => {
                        if let Some(t) = keys::lookup(key) {
                            if !keys.contains(&t.key) {
                                o.key(t.key, true)?;
                                keys.push(t.key);
                            }
                        }
                    }
                    MacroStep::MouseDown { button } => {
                        if let Some(b) = MouseButton::from_name(button) {
                            if !buttons.contains(&b) {
                                o.button(b, true)?;
                                buttons.push(b);
                            }
                        }
                    }
                    MacroStep::Mouse { button } => {
                        if let Some(b) = MouseButton::from_name(button) {
                            o.button(b, true)?;
                            o.button(b, false)?;
                        }
                    }
                    MacroStep::KeyUp { .. }
                    | MacroStep::MouseUp { .. }
                    | MacroStep::Wait { .. } => {}
                }
            }
            Ok(())
        });
        if !keys.is_empty() || !buttons.is_empty() {
            self.latched.insert(id.to_string(), (keys, buttons));
        }
    }

    fn note(&mut self, result: Result<(), String>) {
        if let Err(e) = result {
            eprintln!("FreeTheInput: {e}");
            self.last_error = Some(e);
        }
    }

    fn with_out(&mut self, f: impl FnOnce(&mut dyn Output) -> Result<(), String>) {
        let result = match self.out.lock() {
            Ok(mut o) => f(o.as_mut()),
            Err(_) => Err("input output is locked".into()),
        };
        self.note(result);
    }

    fn stage_dpi(&self) -> Option<u32> {
        self.setup.dpi_stages.get(self.stage).copied()
    }

    /// A captured button on `device` went down or up.
    pub fn button(&mut self, device: &str, button: &str, down: bool) {
        if down {
            self.press(device, button);
        } else {
            self.release(button, device);
        }
    }

    fn press(&mut self, device: &str, button: &str) {
        if self.held.contains_key(button) {
            return;
        }
        if let Some((sniper_button, dpi)) = &self.setup.sniper {
            if sniper_button == button {
                (self.set_dpi)(device, *dpi);
                self.held.insert(button.to_string(), Held::Sniper);
                return;
            }
        }
        let Some(action) = self.setup.bindings.get(button).cloned() else {
            return;
        };
        match action {
            Action::Default | Action::Disabled => {}
            Action::Keystroke {
                key,
                ctrl,
                shift,
                alt,
            } => {
                let Some(typed) = keys::lookup(&key) else {
                    self.note(Err(format!("unknown key \"{key}\"")));
                    return;
                };
                let mut chord = Vec::new();
                if ctrl {
                    chord.push(keys::CTRL);
                }
                if shift || typed.shift {
                    chord.push(keys::SHIFT);
                }
                if alt {
                    chord.push(keys::ALT);
                }
                chord.push(typed.key);
                let pressed = chord.clone();
                self.with_out(|o| chord.iter().try_for_each(|k| o.key(*k, true)));
                self.held.insert(button.to_string(), Held::Keys(pressed));
            }
            Action::Media { function } => match keys::lookup(&function) {
                Some(typed) => {
                    self.with_out(|o| o.key(typed.key, true));
                    self.held
                        .insert(button.to_string(), Held::Keys(vec![typed.key]));
                }
                None => self.note(Err(format!("unknown media key \"{function}\""))),
            },
            Action::MouseFunction { function } => self.mouse_function(device, button, &function),
            Action::Launch { path } => self.with_out(|o| o.launch(&path)),
            Action::Macro {
                ref id, next, back, ..
            } => {
                let ids = action.switch_list();
                if ids.len() < 2 {
                    self.start_macro(button, id);
                    return;
                }
                let profile = self.setup.profile_id.clone();
                let held = |m: Option<Modifier>| m.is_some_and(|m| (self.modifier_held)(m));
                if held(next) || held(back) {
                    // The switch combo: pick another macro, run nothing.
                    picks::step(&profile, button, ids.len(), !held(next));
                    crate::overlay::poke();
                    return;
                }
                let at = picks::get(&profile, button, ids.len());
                let id = ids[at].to_string();
                self.start_macro(button, &id);
            }
        }
    }

    /// A held key repeats (Windows sends the key again while it's held): a
    /// key it was changed into repeats too.
    pub fn repeat(&mut self, button: &str) {
        let last = match self.held.get(button) {
            Some(Held::Keys(keys)) => keys.last().copied(),
            _ => None,
        };
        if let Some(k) = last {
            self.with_out(|o| o.key(k, true));
        }
    }

    fn mouse_function(&mut self, device: &str, button: &str, function: &str) {
        if let Some(b) = MouseButton::from_name(function) {
            self.with_out(|o| o.button(b, true));
            self.held.insert(button.to_string(), Held::Button(b));
            return;
        }
        let stages = self.setup.dpi_stages.len();
        match function.to_ascii_lowercase().as_str() {
            "scroll up" => self.with_out(|o| o.wheel(1)),
            "scroll down" => self.with_out(|o| o.wheel(-1)),
            "dpi up" | "dpi down" | "dpi cycle" if stages > 0 => {
                self.stage = match function.to_ascii_lowercase().as_str() {
                    "dpi up" => (self.stage + 1).min(stages - 1),
                    "dpi down" => self.stage.saturating_sub(1),
                    _ => (self.stage + 1) % stages,
                };
                if let Some(dpi) = self.stage_dpi() {
                    (self.set_dpi)(device, dpi);
                }
            }
            _ => self.note(Err(format!("unknown mouse function \"{function}\""))),
        }
    }

    fn release(&mut self, button: &str, device: &str) {
        let Some(held) = self.held.remove(button) else {
            return;
        };
        match held {
            Held::Keys(keys) => {
                self.with_out(|o| keys.iter().rev().try_for_each(|k| o.key(*k, false)))
            }
            Held::Button(b) => self.with_out(|o| o.button(b, false)),
            Held::Sniper => {
                if let Some(dpi) = self.stage_dpi() {
                    if !device.is_empty() {
                        (self.set_dpi)(device, dpi);
                    }
                }
            }
            Held::Macro(stop) => stop.store(true, Ordering::SeqCst),
        }
    }

    fn start_macro(&mut self, button: &str, id: &str) {
        let Some(m) = self.setup.macros.get(id).cloned() else {
            self.note(Err("that macro was deleted".into()));
            return;
        };
        if m.play_mode == PlayMode::Hold {
            self.hold_macro(id, &m);
            return;
        }
        self.playing.retain(|_, stop| !stop.load(Ordering::SeqCst));
        if let Some(stop) = self.playing.get(id) {
            // Pressing a toggle macro again stops it; a macro that's still
            // playing once isn't started twice.
            if m.play_mode == PlayMode::Toggle {
                stop.store(true, Ordering::SeqCst);
                self.playing.remove(id);
            }
            return;
        }
        if m.steps.is_empty() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.playing.insert(id.to_string(), stop.clone());
        if m.play_mode == PlayMode::WhileHeld {
            self.held
                .insert(button.to_string(), Held::Macro(stop.clone()));
        }
        let out = self.out.clone();
        let repeat = m.play_mode != PlayMode::Once;
        let _ = thread::Builder::new().name("macro".into()).spawn(move || {
            play(&out, &m, &stop, repeat);
            stop.store(true, Ordering::SeqCst);
        });
    }
}

/// Shortest time a macro holds a key or mouse button down. Games look at
/// the keyboard about once a frame and miss presses shorter than that.
const MIN_HOLD: Duration = Duration::from_millis(30);

/// Sleeps, waking early if `stop` is set. Returns false if stopped.
fn pause(ms: u32, stop: &AtomicBool) -> bool {
    let until = Instant::now() + Duration::from_millis(ms as u64);
    loop {
        if stop.load(Ordering::SeqCst) {
            return false;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        thread::sleep(left.min(Duration::from_millis(10)));
    }
}

/// Plays a macro (over and over if `repeat`) until it ends or `stop` is
/// set. Keys it pressed are always let go at the end.
fn send(out: &SharedOutput, f: impl FnOnce(&mut dyn Output) -> Result<(), String>) {
    if let Ok(mut o) = out.lock() {
        if let Err(e) = f(o.as_mut()) {
            eprintln!("FreeTheInput macro: {e}");
        }
    }
}

pub fn play(out: &SharedOutput, m: &Macro, stop: &AtomicBool, repeat: bool) {
    // Keys and mouse buttons held by the macro, and when each went down.
    let mut down: Vec<(Key, Instant)> = Vec::new();
    let mut buttons: Vec<(MouseButton, Instant)> = Vec::new();
    'passes: loop {
        for step in &m.steps {
            if stop.load(Ordering::SeqCst) {
                break 'passes;
            }
            match step {
                MacroStep::Wait { ms } => {
                    if m.delay_mode == DelayMode::Recorded && !pause(*ms, stop) {
                        break 'passes;
                    }
                    continue;
                }
                MacroStep::KeyDown { key } => {
                    if let Some(t) = keys::lookup(key) {
                        send(out, |o| o.key(t.key, true));
                        down.push((t.key, Instant::now()));
                    }
                }
                MacroStep::KeyUp { key } => {
                    if let Some(t) = keys::lookup(key) {
                        if let Some(&(_, since)) = down.iter().find(|(k, _)| *k == t.key) {
                            thread::sleep(MIN_HOLD.saturating_sub(since.elapsed()));
                        }
                        send(out, |o| o.key(t.key, false));
                        down.retain(|(k, _)| *k != t.key);
                    }
                }
                MacroStep::Mouse { button } => {
                    if let Some(b) = MouseButton::from_name(button) {
                        send(out, |o| o.button(b, true));
                        thread::sleep(MIN_HOLD);
                        send(out, |o| o.button(b, false));
                    }
                }
                MacroStep::MouseDown { button } => {
                    if let Some(b) = MouseButton::from_name(button) {
                        send(out, |o| o.button(b, true));
                        buttons.push((b, Instant::now()));
                    }
                }
                MacroStep::MouseUp { button } => {
                    if let Some(b) = MouseButton::from_name(button) {
                        if let Some(&(_, since)) = buttons.iter().find(|(x, _)| *x == b) {
                            thread::sleep(MIN_HOLD.saturating_sub(since.elapsed()));
                        }
                        send(out, |o| o.button(b, false));
                        buttons.retain(|(x, _)| *x != b);
                    }
                }
            }
            if m.delay_mode == DelayMode::Fixed && !pause(m.fixed_delay_ms, stop) {
                break 'passes;
            }
        }
        // Between repeats: a short breather, so a macro with no waits
        // doesn't flood the computer.
        if !repeat || !pause(10, stop) {
            break;
        }
    }
    for (k, _) in down.into_iter().rev() {
        send(out, |o| o.key(k, false));
    }
    for (b, _) in buttons.into_iter().rev() {
        send(out, |o| o.button(b, false));
    }
}

// ---------------------------------------------------------------------------
// The one engine the app uses.

fn global() -> &'static Mutex<Option<Engine>> {
    static ENGINE: OnceLock<Mutex<Option<Engine>>> = OnceLock::new();
    ENGINE.get_or_init(|| Mutex::new(None))
}

/// Starts the engine with the real output. Called once at startup.
pub fn init(out: Box<dyn Output>, set_dpi: DpiSetter) {
    if let Ok(mut e) = global().lock() {
        *e = Some(Engine::new(Arc::new(Mutex::new(out)), set_dpi));
    }
}

/// Uses the buttons of a newly applied profile. Returns the last problem
/// sending input, if any, for the "Last sent" log.
pub fn configure(setup: Setup) -> Option<String> {
    let mut e = global().lock().ok()?;
    let engine = e.as_mut()?;
    engine.configure(setup);
    engine.last_error.take()
}

/// A captured button went down or up.
pub fn button(device: &str, button: &str, down: bool) {
    if let Ok(mut e) = global().lock() {
        if let Some(engine) = e.as_mut() {
            engine.button(device, button, down);
        }
    }
}

/// A held keyboard key repeated.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn repeat(button: &str) {
    if let Ok(mut e) = global().lock() {
        if let Some(engine) = e.as_mut() {
            engine.repeat(button);
        }
    }
}

/// Lets go of everything (e.g. a mouse went to sleep mid-press).
pub fn release_all() {
    if let Ok(mut e) = global().lock() {
        if let Some(engine) = e.as_mut() {
            engine.stop_everything();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Binding, Store};

    #[derive(Debug, Clone, PartialEq)]
    enum Ev {
        Key(u16, bool),
        Button(MouseButton, bool),
        Wheel(i32),
        Launch(String),
    }

    #[derive(Clone, Default)]
    struct Recorder(Arc<Mutex<Vec<Ev>>>);

    impl Recorder {
        fn take(&self) -> Vec<Ev> {
            std::mem::take(&mut *self.0.lock().unwrap())
        }
    }

    impl Output for Recorder {
        fn key(&mut self, key: Key, down: bool) -> Result<(), String> {
            self.0.lock().unwrap().push(Ev::Key(key.evdev, down));
            Ok(())
        }
        fn button(&mut self, b: MouseButton, down: bool) -> Result<(), String> {
            self.0.lock().unwrap().push(Ev::Button(b, down));
            Ok(())
        }
        fn wheel(&mut self, clicks: i32) -> Result<(), String> {
            self.0.lock().unwrap().push(Ev::Wheel(clicks));
            Ok(())
        }
        fn launch(&mut self, path: &str) -> Result<(), String> {
            self.0.lock().unwrap().push(Ev::Launch(path.into()));
            Ok(())
        }
    }

    type DpiLog = Arc<Mutex<Vec<(String, u32)>>>;

    fn engine() -> (Engine, Recorder, DpiLog) {
        let rec = Recorder::default();
        let dpi: DpiLog = Arc::default();
        let log = dpi.clone();
        let e = Engine::new(
            Arc::new(Mutex::new(Box::new(rec.clone()))),
            Arc::new(move |dev: &str, d: u32| log.lock().unwrap().push((dev.into(), d))),
        );
        (e, rec, dpi)
    }

    fn profile_with(bindings: Vec<(&str, Action)>) -> Profile {
        let mut p = Store::new_default().profiles.remove(0);
        p.mouse.bindings = bindings
            .into_iter()
            .map(|(input, action)| Binding {
                input: input.into(),
                action,
                label: None,
            })
            .collect();
        p
    }

    fn wait_for(rec: &Recorder, n: usize) -> Vec<Ev> {
        let deadline = Instant::now() + Duration::from_secs(2);
        while rec.0.lock().unwrap().len() < n && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        rec.take()
    }

    fn keystroke(key: &str, ctrl: bool) -> Action {
        Action::Keystroke {
            key: key.into(),
            ctrl,
            shift: false,
            alt: false,
        }
    }

    #[test]
    fn keystroke_is_held_while_the_button_is() {
        let (mut e, rec, _) = engine();
        let p = profile_with(vec![("side_back", keystroke("C", true))]);
        e.configure(Setup::from_profile(&p, &[]));
        e.button("m", "side_back", true);
        assert_eq!(rec.take(), vec![Ev::Key(29, true), Ev::Key(46, true)]);
        e.button("m", "side_back", false);
        assert_eq!(rec.take(), vec![Ev::Key(46, false), Ev::Key(29, false)]);
        // Unbound buttons do nothing here: the mouse handles them.
        e.button("m", "middle", true);
        assert!(rec.take().is_empty());
    }

    #[test]
    fn shifted_symbols_hold_shift() {
        let (mut e, rec, _) = engine();
        let p = profile_with(vec![("g6", keystroke("!", false))]);
        e.configure(Setup::from_profile(&p, &[]));
        e.button("m", "g6", true);
        assert_eq!(rec.take(), vec![Ev::Key(42, true), Ev::Key(2, true)]);
    }

    #[test]
    fn mouse_functions_media_and_launch() {
        let (mut e, rec, _) = engine();
        let f = |s: &str| Action::MouseFunction { function: s.into() };
        let p = profile_with(vec![
            ("g6", f("Back")),
            ("g7", f("Scroll down")),
            (
                "g8",
                Action::Media {
                    function: "Play / Pause".into(),
                },
            ),
            (
                "g9",
                Action::Launch {
                    path: "/usr/bin/obs".into(),
                },
            ),
            ("g10", Action::Disabled),
        ]);
        e.configure(Setup::from_profile(&p, &[]));
        for b in ["g6", "g7", "g8", "g9", "g10"] {
            e.button("m", b, true);
            e.button("m", b, false);
        }
        assert_eq!(
            rec.take(),
            vec![
                Ev::Button(MouseButton::Back, true),
                Ev::Button(MouseButton::Back, false),
                Ev::Wheel(-1),
                Ev::Key(164, true),
                Ev::Key(164, false),
                Ev::Launch("/usr/bin/obs".into()),
            ]
        );
        assert_eq!(e.setup.captured().len(), 5);
    }

    #[test]
    fn dpi_buttons_and_sniper() {
        let (mut e, _, dpi) = engine();
        let f = |s: &str| Action::MouseFunction { function: s.into() };
        let mut p = profile_with(vec![("g6", f("DPI cycle")), ("g7", f("DPI down"))]);
        p.mouse.dpi_stages = vec![400, 800, 1600];
        p.mouse.active_dpi_stage = 1;
        p.mouse.sniper.enabled = true;
        p.mouse.sniper.button = "g8".into();
        p.mouse.sniper.dpi = 200;
        e.configure(Setup::from_profile(&p, &[]));
        assert!(e.setup.captured().contains(&"g8".to_string()));
        e.button("m", "g6", true); // 1600
        e.button("m", "g6", false);
        e.button("m", "g6", true); // wraps to 400
        e.button("m", "g7", true); // stays at 400
        e.button("m", "g8", true); // sniper
        e.button("m", "g8", false); // back to 400
        let got: Vec<u32> = dpi.lock().unwrap().iter().map(|(_, d)| *d).collect();
        assert_eq!(got, vec![1600, 400, 400, 200, 400]);

        // Re-applying the same stages keeps the stage the buttons picked.
        p.name = "Renamed".into();
        e.configure(Setup::from_profile(&p, &[]));
        assert_eq!(e.stage, 0);
    }

    #[test]
    fn shared_macros_only_in_their_profiles() {
        let p = profile_with(vec![("g6", Action::run_macro("m1"))]);
        let mut m = macro_of(PlayMode::Once, DelayMode::NoDelay, tap("A"));
        m.profiles = Some(vec!["someone-else".into()]);
        assert!(!Setup::from_profile(&p, &[m.clone()])
            .macros
            .contains_key("m1"));
        m.profiles = Some(vec![p.id.clone()]);
        assert!(Setup::from_profile(&p, &[m.clone()])
            .macros
            .contains_key("m1"));
        m.profiles = None;
        assert!(Setup::from_profile(&p, &[m]).macros.contains_key("m1"));
    }

    fn macro_of(play_mode: PlayMode, delay_mode: DelayMode, steps: Vec<MacroStep>) -> Macro {
        Macro {
            id: "m1".into(),
            name: "Test".into(),
            delay_mode,
            fixed_delay_ms: 1,
            play_mode,
            steps,
            hidden_in: Vec::new(),
            profiles: None,
        }
    }

    fn tap(key: &str) -> Vec<MacroStep> {
        vec![
            MacroStep::KeyDown { key: key.into() },
            MacroStep::Wait { ms: 5 },
            MacroStep::KeyUp { key: key.into() },
        ]
    }

    #[test]
    fn macro_plays_once_from_a_shared_macro() {
        let (mut e, rec, _) = engine();
        let m = macro_of(PlayMode::Once, DelayMode::Recorded, tap("B"));
        let p = profile_with(vec![("g6", Action::run_macro("m1"))]);
        e.configure(Setup::from_profile(&p, std::slice::from_ref(&m)));
        e.button("m", "g6", true);
        e.button("m", "g6", false);
        assert_eq!(
            wait_for(&rec, 2),
            vec![Ev::Key(48, true), Ev::Key(48, false)]
        );
    }

    #[test]
    fn quick_presses_are_held_long_enough_for_games() {
        let (mut e, rec, _) = engine();
        let steps = vec![
            MacroStep::KeyDown { key: "E".into() },
            MacroStep::KeyUp { key: "E".into() },
        ];
        let mut p = profile_with(vec![("g6", Action::run_macro("m1"))]);
        p.macros = vec![macro_of(PlayMode::Once, DelayMode::NoDelay, steps)];
        e.configure(Setup::from_profile(&p, &[]));
        let started = Instant::now();
        e.button("m", "g6", true);
        assert_eq!(
            wait_for(&rec, 2),
            vec![Ev::Key(18, true), Ev::Key(18, false)]
        );
        assert!(started.elapsed() >= MIN_HOLD, "{:?}", started.elapsed());
    }

    #[test]
    fn recorded_mouse_holds_keep_their_timing() {
        let (mut e, rec, _) = engine();
        let steps = vec![
            MacroStep::MouseDown {
                button: "back".into(),
            },
            MacroStep::Wait { ms: 80 },
            MacroStep::MouseUp {
                button: "back".into(),
            },
            // Held at the end: let go when the macro finishes.
            MacroStep::MouseDown {
                button: "right".into(),
            },
        ];
        let mut p = profile_with(vec![("g6", Action::run_macro("m1"))]);
        p.macros = vec![macro_of(PlayMode::Once, DelayMode::Recorded, steps)];
        e.configure(Setup::from_profile(&p, &[]));
        let started = Instant::now();
        e.button("m", "g6", true);
        assert_eq!(
            wait_for(&rec, 4),
            vec![
                Ev::Button(MouseButton::Back, true),
                Ev::Button(MouseButton::Back, false),
                Ev::Button(MouseButton::Right, true),
                Ev::Button(MouseButton::Right, false),
            ]
        );
        assert!(started.elapsed() >= Duration::from_millis(80));
    }

    #[test]
    fn while_held_macro_stops_on_release_and_lets_go_of_keys() {
        let (mut e, rec, _) = engine();
        // Hold A forever: only releasing the button ends it.
        let steps = vec![
            MacroStep::KeyDown { key: "A".into() },
            MacroStep::Wait { ms: 60_000 },
        ];
        let mut p = profile_with(vec![("g6", Action::run_macro("m1"))]);
        p.macros = vec![macro_of(PlayMode::WhileHeld, DelayMode::Recorded, steps)];
        e.configure(Setup::from_profile(&p, &[]));
        e.button("m", "g6", true);
        assert_eq!(wait_for(&rec, 1), vec![Ev::Key(30, true)]);
        e.button("m", "g6", false);
        assert_eq!(wait_for(&rec, 1), vec![Ev::Key(30, false)]);
    }

    #[test]
    fn hold_macro_keeps_keys_down_until_pressed_again() {
        let (mut e, rec, _) = engine();
        let mut p = profile_with(vec![("g6", Action::run_macro("m1"))]);
        let mut steps = vec![MacroStep::KeyDown {
            key: "Shift".into(),
        }];
        steps.extend(tap("W"));
        steps.push(MacroStep::KeyUp {
            key: "Shift".into(),
        });
        p.macros = vec![macro_of(PlayMode::Hold, DelayMode::Recorded, steps)];
        e.configure(Setup::from_profile(&p, &[]));
        // First press: Shift and W go down and stay down (no repeats).
        e.button("m", "g6", true);
        e.button("m", "g6", false);
        assert_eq!(rec.take(), vec![Ev::Key(42, true), Ev::Key(17, true)]);
        thread::sleep(Duration::from_millis(40));
        assert!(rec.take().is_empty(), "held, not repeated");
        // Second press: let go, in reverse.
        e.button("m", "g6", true);
        e.button("m", "g6", false);
        assert_eq!(rec.take(), vec![Ev::Key(17, false), Ev::Key(42, false)]);
        // Held again, then another profile: let go.
        e.button("m", "g6", true);
        rec.take();
        let mut other = p.clone();
        other.id = "other".into();
        e.configure(Setup::from_profile(&other, &[]));
        assert_eq!(rec.take(), vec![Ev::Key(17, false), Ev::Key(42, false)]);
    }

    #[test]
    fn toggle_macro_repeats_until_pressed_again() {
        let (mut e, rec, _) = engine();
        let mut p = profile_with(vec![("g6", Action::run_macro("m1"))]);
        p.macros = vec![macro_of(PlayMode::Toggle, DelayMode::Fixed, tap("C"))];
        e.configure(Setup::from_profile(&p, &[]));
        e.button("m", "g6", true);
        e.button("m", "g6", false);
        let first = wait_for(&rec, 6);
        assert!(first.len() >= 6, "repeats: {first:?}");
        e.button("m", "g6", true);
        thread::sleep(Duration::from_millis(50));
        rec.take();
        thread::sleep(Duration::from_millis(50));
        assert!(rec.take().is_empty(), "stopped");
    }

    #[test]
    fn a_button_switches_between_macros_with_its_combo() {
        let (mut e, rec, _) = engine();
        let held = Arc::new(Mutex::new(None::<Modifier>));
        let h = held.clone();
        e.modifier_held = Arc::new(move |m| *h.lock().unwrap() == Some(m));
        let list = Action::Macro {
            id: "a".into(),
            switching: true,
            more: vec!["b".into(), "c".into()],
            next: Some(Modifier::Ctrl),
            back: Some(Modifier::Alt),
        };
        let mut p = profile_with(vec![("g20", list)]);
        p.id = "switch-test".into();
        for (id, key) in [("a", "A"), ("b", "B"), ("c", "C")] {
            p.macros.push(Macro {
                id: id.into(),
                ..macro_of(PlayMode::Once, DelayMode::NoDelay, tap(key))
            });
        }
        e.configure(Setup::from_profile(&p, &[]));
        let press = |e: &mut Engine, m: Option<Modifier>| {
            *held.lock().unwrap() = m;
            e.button("mouse", "g20", true);
            e.button("mouse", "g20", false);
        };
        // The first key the macro that ran pressed. Waits for it to finish
        // (a macro still playing isn't started again), so the next press
        // starts cleanly on any system's timer.
        let ran = |rec: &Recorder| {
            let first = wait_for(rec, 2).first().cloned();
            thread::sleep(Duration::from_millis(150));
            rec.take();
            first
        };
        let down = |k: &str| Some(Ev::Key(keys::lookup(k).unwrap().key.evdev, true));
        let nothing = |rec: &Recorder| {
            thread::sleep(Duration::from_millis(60));
            rec.take().is_empty()
        };

        // Runs the first macro.
        press(&mut e, None);
        assert_eq!(ran(&rec), down("A"));
        // Ctrl + the button: next macro, nothing sent.
        press(&mut e, Some(Modifier::Ctrl));
        assert!(nothing(&rec));
        press(&mut e, None);
        assert_eq!(ran(&rec), down("B"));
        // It stays on B.
        press(&mut e, None);
        assert_eq!(ran(&rec), down("B"));
        // Alt: back to A; back again goes round to C.
        press(&mut e, Some(Modifier::Alt));
        press(&mut e, Some(Modifier::Alt));
        assert!(nothing(&rec));
        press(&mut e, None);
        assert_eq!(ran(&rec), down("C"));
    }

    #[test]
    fn switching_off_runs_the_first_macro_and_ignores_the_combo() {
        let (mut e, rec, _) = engine();
        e.modifier_held = Arc::new(|m| m == Modifier::Ctrl);
        let list = Action::Macro {
            id: "a".into(),
            switching: false,
            more: vec!["b".into()],
            next: Some(Modifier::Ctrl),
            back: None,
        };
        let mut p = profile_with(vec![("g21", list)]);
        p.id = "switch-off-test".into();
        for (id, key) in [("a", "A"), ("b", "B")] {
            p.macros.push(Macro {
                id: id.into(),
                ..macro_of(PlayMode::Once, DelayMode::NoDelay, tap(key))
            });
        }
        e.configure(Setup::from_profile(&p, &[]));
        e.button("mouse", "g21", true);
        e.button("mouse", "g21", false);
        let evs = wait_for(&rec, 2);
        assert_eq!(evs[0], Ev::Key(keys::lookup("A").unwrap().key.evdev, true));
    }

    #[test]
    fn keyboard_keys_are_kept_apart_from_mouse_buttons() {
        let (mut e, rec, _) = engine();
        let mut p = profile_with(vec![("g6", keystroke("A", false))]);
        p.keyboard.remaps = vec![Binding {
            input: "CapsLock".into(),
            action: keystroke("Ctrl", false),
            label: None,
        }];
        let setup = Setup::from_profile(&p, &[]);
        assert_eq!(setup.captured(), vec!["g6".to_string()]);
        assert_eq!(
            setup.keyboard_codes(),
            HashSet::from(["CapsLock".to_string()])
        );
        e.configure(setup);
        e.button("keyboard", "kbd:CapsLock", true);
        e.repeat("kbd:CapsLock");
        e.button("keyboard", "kbd:CapsLock", false);
        assert_eq!(
            rec.take(),
            vec![Ev::Key(29, true), Ev::Key(29, true), Ev::Key(29, false)]
        );
    }

    #[test]
    fn a_new_profile_lets_go_of_held_keys() {
        let (mut e, rec, _) = engine();
        let p = profile_with(vec![("g6", keystroke("D", false))]);
        e.configure(Setup::from_profile(&p, &[]));
        e.button("m", "g6", true);
        rec.take();
        e.configure(Setup::from_profile(&profile_with(vec![]), &[]));
        assert_eq!(rec.take(), vec![Ev::Key(32, false)]);
    }

    #[test]
    fn each_profile_picks_up_its_last_dpi() {
        let (mut e, _, dpi) = engine();
        let f = |s: &str| Action::MouseFunction { function: s.into() };
        let mut game = profile_with(vec![("g6", f("DPI cycle"))]);
        game.id = "game".into();
        game.mouse.dpi_stages = vec![400, 800, 1600];
        game.mouse.active_dpi_stage = 1;
        let mut desktop = profile_with(vec![("g6", f("DPI cycle"))]);
        desktop.id = "desktop".into();
        desktop.mouse.dpi_stages = vec![800, 1200];
        desktop.mouse.active_dpi_stage = 0;
        e.configure(Setup::from_profile(&game, &[]));
        // In the game: up to 1600.
        e.button("m", "g6", true);
        e.button("m", "g6", false);
        assert_eq!(e.stage_dpi(), Some(1600));
        // Out to the desktop: its own starting DPI.
        let d = Setup::from_profile(&desktop, &[]);
        assert_eq!(e.stage_for(&d), 0);
        e.configure(d);
        assert_eq!(e.stage_dpi(), Some(800));
        e.button("m", "g6", true);
        e.button("m", "g6", false);
        assert_eq!(e.stage_dpi(), Some(1200));
        // Back into the game: 1600 again, and the desktop's 1200 after.
        let g = Setup::from_profile(&game, &[]);
        assert_eq!(e.stage_for(&g), 2);
        e.configure(g);
        assert_eq!(e.stage_dpi(), Some(1600));
        e.configure(Setup::from_profile(&desktop, &[]));
        assert_eq!(e.stage_dpi(), Some(1200));
        // The game's stages edited meanwhile: its starting stage again.
        game.mouse.dpi_stages = vec![400, 800, 3200];
        e.configure(Setup::from_profile(&game, &[]));
        assert_eq!(e.stage_dpi(), Some(800));
        let sent: Vec<u32> = dpi.lock().unwrap().iter().map(|(_, d)| *d).collect();
        assert_eq!(sent, vec![1600, 1200]);
    }

    #[test]
    fn controller_buttons_join_in() {
        let mut p = Profile::new("p", "P");
        p.controller.bindings.push(Binding {
            input: "a".into(),
            action: Action::Keystroke {
                key: "KeyE".into(),
                ctrl: false,
                shift: false,
                alt: false,
            },
            label: None,
        });
        // Can't stop the button, so "Disabled" is left out.
        p.controller.bindings.push(Binding {
            input: "b".into(),
            action: Action::Disabled,
            label: None,
        });
        let setup = Setup::from_profile(&p, &[]);
        assert!(setup.bindings.contains_key("pad:a"));
        assert!(!setup.bindings.contains_key("pad:b"));
        // Not a mouse button to take over.
        assert!(setup.captured().is_empty());
    }
}
