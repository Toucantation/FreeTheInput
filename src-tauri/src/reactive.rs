//! Lighting FreeTheInput draws itself on Logitech keyboards with per-key
//! lighting (0x8081), such as the G915 X:
//! - Reactive: every key glows in the chosen color, and a key you press
//!   lights up and sends a ripple of the color out across the keyboard.
//! - Spectrum wave: a rainbow scrolling across the keys.
//!
//! The keyboard's own Ripple and Color wave effects don't run while
//! software controls its lighting (tested on a G915 X), so they're drawn
//! here instead, as per-key frames for the keys that changed.
//!
//! The keyboard's own reactive effect (Ripple) doesn't run while software
//! controls its lighting, so FreeTheInput draws it: key presses come from the
//! keyboard hook (kbhook.rs, Windows), and the colors go out as per-key
//! frames, only for the keys that changed.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::hidpp::{self, Device as HidppDevice};
use crate::kbhook;
use crate::keys;
use crate::openrgb::LightingRequest;

/// A keyboard to draw on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: CString,
    pub slot: u8,
    /// RGB Effects (0x8071) feature index: software control of the lighting.
    pub rgb_index: u8,
    /// Per-key lighting (0x8081) feature index.
    pub per_key_index: u8,
    /// Zones the keyboard has.
    pub zones: Vec<u8>,
}

/// What is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anim {
    /// Ripples from key presses (Reactive).
    Ripple,
    /// A rainbow scrolling left to right (Spectrum wave).
    Wave,
}

/// How it looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub anim: Anim,
    /// A pressed key's color, and the ripple's.
    pub color: [u8; 3],
    /// Every other key's color.
    pub background: [u8; 3],
    /// How long a ripple lasts.
    pub fade: Duration,
    /// How fast a ripple spreads, in key widths per second.
    pub spread: f32,
    /// Wave: brightness (0–1), and how long the rainbow takes to pass one
    /// spot.
    pub level: f32,
    pub period: Duration,
}

impl Style {
    /// The style for a lighting request: the color at its brightness, a
    /// background of the same color at 30% of it, and a ripple that lasts
    /// 2 s and spreads 8 keys a second at speed 0, down to 0.6 s and 30
    /// keys a second at speed 100.
    ///
    /// Spectrum wave: the rainbow passes a key every 10 s at speed 0, down
    /// to every 1 s at speed 100.
    pub fn from_request(req: &LightingRequest) -> Self {
        let scale = |rgb: [u8; 3], pct: u32| rgb.map(|c| ((c as u32 * pct + 50) / 100) as u8);
        let brightness = u32::from(req.brightness.min(100));
        let speed = u64::from(req.speed.min(100));
        Style {
            anim: if req.look == crate::openrgb::Look::Spectrum {
                Anim::Wave
            } else {
                Anim::Ripple
            },
            level: brightness as f32 / 100.0,
            period: Duration::from_millis(10_000 - speed * 90),
            color: scale(req.rgb, brightness),
            background: scale(req.rgb, brightness * 30 / 100),
            fade: Duration::from_millis(2000 - speed * 14),
            spread: 8.0 + speed as f32 * 0.22,
        }
    }
}

/// Where each key sits, in key widths from the top left (its center): the
/// same full-size layout as the keyboard drawing in Map Keybinds.
const LAYOUT: &[(&str, f32, f32)] = &[
    ("Escape", 0.500, 0.500),
    ("F1", 2.500, 0.500),
    ("F2", 3.500, 0.500),
    ("F3", 4.500, 0.500),
    ("F4", 5.500, 0.500),
    ("F5", 7.000, 0.500),
    ("F6", 8.000, 0.500),
    ("F7", 9.000, 0.500),
    ("F8", 10.000, 0.500),
    ("F9", 11.500, 0.500),
    ("F10", 12.500, 0.500),
    ("F11", 13.500, 0.500),
    ("F12", 14.500, 0.500),
    ("PrintScreen", 15.750, 0.500),
    ("ScrollLock", 16.750, 0.500),
    ("Pause", 17.750, 0.500),
    ("Backquote", 0.500, 2.000),
    ("Digit1", 1.500, 2.000),
    ("Digit2", 2.500, 2.000),
    ("Digit3", 3.500, 2.000),
    ("Digit4", 4.500, 2.000),
    ("Digit5", 5.500, 2.000),
    ("Digit6", 6.500, 2.000),
    ("Digit7", 7.500, 2.000),
    ("Digit8", 8.500, 2.000),
    ("Digit9", 9.500, 2.000),
    ("Digit0", 10.500, 2.000),
    ("Minus", 11.500, 2.000),
    ("Equal", 12.500, 2.000),
    ("Backspace", 14.000, 2.000),
    ("Insert", 15.750, 2.000),
    ("Home", 16.750, 2.000),
    ("PageUp", 17.750, 2.000),
    ("NumLock", 19.000, 2.000),
    ("NumpadDivide", 20.000, 2.000),
    ("NumpadMultiply", 21.000, 2.000),
    ("NumpadSubtract", 22.000, 2.000),
    ("Tab", 0.750, 3.000),
    ("KeyQ", 2.000, 3.000),
    ("KeyW", 3.000, 3.000),
    ("KeyE", 4.000, 3.000),
    ("KeyR", 5.000, 3.000),
    ("KeyT", 6.000, 3.000),
    ("KeyY", 7.000, 3.000),
    ("KeyU", 8.000, 3.000),
    ("KeyI", 9.000, 3.000),
    ("KeyO", 10.000, 3.000),
    ("KeyP", 11.000, 3.000),
    ("BracketLeft", 12.000, 3.000),
    ("BracketRight", 13.000, 3.000),
    ("Backslash", 14.250, 3.000),
    ("Delete", 15.750, 3.000),
    ("End", 16.750, 3.000),
    ("PageDown", 17.750, 3.000),
    ("Numpad7", 19.000, 3.000),
    ("Numpad8", 20.000, 3.000),
    ("Numpad9", 21.000, 3.000),
    ("CapsLock", 0.875, 4.000),
    ("KeyA", 2.250, 4.000),
    ("KeyS", 3.250, 4.000),
    ("KeyD", 4.250, 4.000),
    ("KeyF", 5.250, 4.000),
    ("KeyG", 6.250, 4.000),
    ("KeyH", 7.250, 4.000),
    ("KeyJ", 8.250, 4.000),
    ("KeyK", 9.250, 4.000),
    ("KeyL", 10.250, 4.000),
    ("Semicolon", 11.250, 4.000),
    ("Quote", 12.250, 4.000),
    ("Enter", 13.875, 4.000),
    ("Numpad4", 19.000, 4.000),
    ("Numpad5", 20.000, 4.000),
    ("Numpad6", 21.000, 4.000),
    ("ShiftLeft", 1.125, 5.000),
    ("KeyZ", 2.750, 5.000),
    ("KeyX", 3.750, 5.000),
    ("KeyC", 4.750, 5.000),
    ("KeyV", 5.750, 5.000),
    ("KeyB", 6.750, 5.000),
    ("KeyN", 7.750, 5.000),
    ("KeyM", 8.750, 5.000),
    ("Comma", 9.750, 5.000),
    ("Period", 10.750, 5.000),
    ("Slash", 11.750, 5.000),
    ("ShiftRight", 13.625, 5.000),
    ("ArrowUp", 16.750, 5.000),
    ("Numpad1", 19.000, 5.000),
    ("Numpad2", 20.000, 5.000),
    ("Numpad3", 21.000, 5.000),
    ("ControlLeft", 0.625, 6.000),
    ("MetaLeft", 1.875, 6.000),
    ("AltLeft", 3.125, 6.000),
    ("Space", 6.875, 6.000),
    ("AltRight", 10.625, 6.000),
    ("MetaRight", 11.875, 6.000),
    ("ContextMenu", 13.125, 6.000),
    ("ControlRight", 14.375, 6.000),
    ("ArrowLeft", 15.750, 6.000),
    ("ArrowDown", 16.750, 6.000),
    ("ArrowRight", 17.750, 6.000),
    ("Numpad0", 19.500, 6.000),
    ("NumpadDecimal", 21.000, 6.000),
    ("NumpadAdd", 22.000, 3.500),
    ("NumpadEnter", 22.000, 5.500),
];

/// How wide a ripple's ring is, in key widths.
const RING: f32 = 1.4;

/// A ripple from a key press.
#[derive(Debug, Clone, Copy)]
struct Ripple {
    x: f32,
    y: f32,
    at: Instant,
}

/// Each zone that has a place on the layout, with its center.
fn positions(zones: &[u8]) -> Vec<(u8, f32, f32)> {
    LAYOUT
        .iter()
        .filter_map(|(code, x, y)| {
            let zone = keys::lighting_zone(code)?;
            zones.contains(&zone).then_some((zone, *x, *y))
        })
        .collect()
}

/// How lit (0–1) a key at (x, y) is by the ripples at `now`.
fn glow(style: &Style, ripples: &[Ripple], x: f32, y: f32, now: Instant) -> f32 {
    let life = style.fade.as_secs_f32().max(0.05);
    ripples
        .iter()
        .map(|r| {
            let t = now.saturating_duration_since(r.at).as_secs_f32();
            if t >= life {
                return 0.0;
            }
            let fade = 1.0 - t / life;
            let d = ((x - r.x).powi(2) + (y - r.y).powi(2)).sqrt();
            let ring = (1.0 - (d - t * style.spread).abs() / RING).max(0.0);
            // The key that was pressed stays lit a little longer.
            let key = if d < 0.5 {
                (1.0 - 2.0 * t / life).max(0.0)
            } else {
                0.0
            };
            ring.max(key) * fade
        })
        .fold(0.0, f32::max)
}

/// The color for a glow (0–1), rounded to [`STEPS`] steps so fewer writes
/// are needed.
fn shade(style: &Style, v: f32) -> [u8; 3] {
    let step = (v.clamp(0.0, 1.0) * STEPS as f32).round() / STEPS as f32;
    let mix = |hi: u8, lo: u8| (lo as f32 + (hi as f32 - lo as f32) * step).round() as u8;
    [
        mix(style.color[0], style.background[0]),
        mix(style.color[1], style.background[1]),
        mix(style.color[2], style.background[2]),
    ]
}

/// How often frames go out (about 30 a second), counted from the start of
/// one frame to the next, so the time spent sending doesn't slow it down.
const TICK: Duration = Duration::from_millis(33);
/// How often the whole keyboard is drawn again, in case it reset.
const REPAINT: Duration = Duration::from_secs(30);
/// Ripple colors are rounded to this many steps, so fewer writes are sent.
const STEPS: u32 = 8;
/// Most zones one write can color.
const PER_WRITE: usize = 13;
/// Writes sent ahead without waiting for their answers.
const PIPELINE: usize = 8;

struct Running {
    target: Target,
    style: Style,
    stop: Arc<AtomicBool>,
    presses: Sender<u8>,
    thread: Option<thread::JoinHandle<()>>,
}

/// Stops a drawing and waits (up to a second) until its thread has sent
/// its last frame, so no frame of it lands after what comes next.
fn finish(r: Running) {
    r.stop.store(true, Ordering::SeqCst);
    if let Some(handle) = r.thread {
        let deadline = Instant::now() + Duration::from_secs(1);
        while !handle.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        if handle.is_finished() {
            let _ = handle.join();
        }
    }
}

/// Keyboards being drawn on, by device key.
fn running() -> &'static Mutex<HashMap<String, Running>> {
    static R: OnceLock<Mutex<HashMap<String, Running>>> = OnceLock::new();
    R.get_or_init(|| {
        kbhook::set_key_listener(Box::new(key));
        Mutex::new(HashMap::new())
    })
}

/// Whether a look can be drawn here: ripples need key presses (Windows);
/// the wave works everywhere.
pub fn available(anim: Anim) -> bool {
    anim == Anim::Wave || kbhook::can_watch_keys()
}

/// Draws reactive lighting on a keyboard (restarting only if something
/// changed). Returns a note if key presses can't be watched.
pub fn start(key: &str, target: Target, style: Style) -> Option<String> {
    let old = {
        let mut all = match running().lock() {
            Ok(r) => r,
            Err(_) => return Some("Reactive lighting couldn't start.".into()),
        };
        if let Some(r) = all.get(key) {
            if r.target == target && r.style == style && !r.stop.load(Ordering::SeqCst) {
                return None;
            }
        }
        all.remove(key)
    };
    if let Some(old) = old {
        finish(old);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let handle = spawn(key.to_string(), target.clone(), style, stop.clone(), rx);
    let mut all = match running().lock() {
        Ok(r) => r,
        Err(_) => return Some("Reactive lighting couldn't start.".into()),
    };
    all.insert(
        key.to_string(),
        Running {
            target,
            style,
            stop,
            presses: tx,
            thread: handle,
        },
    );
    watch_if_needed(&all)
}

/// Watches key presses while any keyboard draws ripples, and not otherwise.
/// Returns a note if watching isn't possible here.
fn watch_if_needed(all: &HashMap<String, Running>) -> Option<String> {
    let wanted = all.values().any(|r| r.style.anim == Anim::Ripple);
    let note = kbhook::watch_keys(wanted);
    if let Ok(mut n) = watch_note().lock() {
        n.clone_from(&note);
    }
    note
}

/// Stops drawing on a keyboard (another look was chosen), waiting until
/// its last frame is out. Returns whether one was running.
pub fn stop(key: &str) -> bool {
    let old = {
        let Ok(mut all) = running().lock() else {
            return false;
        };
        let old = all.remove(key);
        watch_if_needed(&all);
        old
    };
    let Some(old) = old else {
        return false;
    };
    finish(old);
    if let Ok(mut s) = statuses().lock() {
        s.remove(key);
    }
    true
}

/// Stops everything (the app is closing, or devices are scanned again).
pub fn stop_all() {
    let old: Vec<Running> = match running().lock() {
        Ok(mut all) => all.drain().map(|(_, r)| r).collect(),
        Err(_) => Vec::new(),
    };
    for r in old {
        finish(r);
    }
    kbhook::watch_keys(false);
}

/// A physical key went down or up.
fn key(code: &'static str, down: bool) {
    if !down {
        return;
    }
    let Some(zone) = keys::lighting_zone(code) else {
        return;
    };
    if let Ok(all) = running().lock() {
        for r in all.values() {
            if r.presses.send(zone).is_ok() {
                PRESSES_SENT.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Groups zones by color for writing: color → zones.
fn by_color(colors: &HashMap<u8, [u8; 3]>) -> Vec<([u8; 3], Vec<u8>)> {
    let mut groups: Vec<([u8; 3], Vec<u8>)> = Vec::new();
    let mut sorted: Vec<(&u8, &[u8; 3])> = colors.iter().collect();
    sorted.sort();
    for (zone, rgb) in sorted {
        match groups.iter_mut().find(|(c, _)| c == rgb) {
            Some((_, zones)) => zones.push(*zone),
            None => groups.push((*rgb, vec![*zone])),
        }
    }
    groups
}

/// What each drawing is doing, by device key (for the diagnostics).
fn statuses() -> &'static Mutex<HashMap<String, String>> {
    static S: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn set_status(key: &str, text: String) {
    if let Ok(mut s) = statuses().lock() {
        s.insert(key.to_string(), text);
    }
}

/// The note from the last time key watching was switched on, if any.
fn watch_note() -> &'static Mutex<Option<String>> {
    static N: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    N.get_or_init(|| Mutex::new(None))
}

/// Key presses handed to drawings (for the diagnostics).
static PRESSES_SENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Reactive lighting state for the diagnostics report.
pub fn status() -> String {
    let all = statuses().lock().map(|s| s.clone()).unwrap_or_default();
    let note = watch_note().lock().ok().and_then(|n| n.clone());
    let keys = format!(
        "Reactive lighting keys: {}; {} presses handed to drawings{}",
        kbhook::watch_status(),
        PRESSES_SENT.load(Ordering::SeqCst),
        note.map(|n| format!("; note: {n}")).unwrap_or_default()
    );
    if all.is_empty() {
        return format!("Reactive lighting: not running\n{keys}");
    }
    let mut lines: Vec<String> = all
        .into_iter()
        .map(|(k, v)| format!("Reactive lighting ({k}): {v}"))
        .collect();
    lines.sort();
    lines.push(keys);
    lines.join("\n")
}

/// How wide one rainbow is, in key widths (about the keyboard's width).
const WAVE_WIDTH: f32 = 22.0;

/// A color from a hue (0–1, red → yellow → green → … → red) at full
/// saturation and the given level (0–1).
fn hue_rgb(hue: f32, level: f32) -> [u8; 3] {
    let h = hue.rem_euclid(1.0) * 6.0;
    let f = |n: f32| {
        let k = (n + h) % 6.0;
        let v = 1.0 - (k.min(4.0 - k).clamp(0.0, 1.0));
        (v * level * 255.0).round() as u8
    };
    [f(5.0), f(3.0), f(1.0)]
}

/// The wave's color for a key at x, `elapsed` after it started: the rainbow
/// moves left to right.
fn wave_color(style: &Style, x: f32, elapsed: Duration) -> [u8; 3] {
    let shift = elapsed.as_secs_f32() / style.period.as_secs_f32().max(0.1);
    hue_rgb(x / WAVE_WIDTH - shift, style.level)
}

/// Sends zone colors and shows them. A write the keyboard refuses is tried
/// zone by zone, and zones it refuses on their own are left out from then
/// on (`bad`), so one odd zone can't keep the whole keyboard dark. Only a
/// lost connection is an error.
/// How a drawing sends its colors.
struct Writer {
    /// Zones the keyboard refused: left out from then on.
    bad: HashSet<u8>,
    /// Whether "four zones, each its own color" writes (0x8081 function 1)
    /// work on this keyboard; turned off if they're refused.
    individual: bool,
}

/// Writes for a frame. Two ways: one color for up to 13 zones (function 6),
/// best when few colors are shown (ripples), or four zones each with its
/// own color (function 1), best when every key differs (the wave). Picks
/// whichever needs fewer writes.
fn frame_requests(usable: &HashMap<u8, [u8; 3]>, individual: bool) -> Vec<(u8, [u8; 16])> {
    let groups = by_color(usable);
    let grouped: usize = groups
        .iter()
        .map(|(_, z)| z.len().div_ceil(PER_WRITE))
        .sum();
    let mut requests: Vec<(u8, [u8; 16])> = Vec::new();
    if individual && usable.len().div_ceil(4) < grouped {
        let mut zones: Vec<(&u8, &[u8; 3])> = usable.iter().collect();
        zones.sort();
        for four in zones.chunks(4) {
            let mut p = [0u8; 16];
            for (slot, (zone, rgb)) in four.iter().enumerate() {
                p[slot * 4] = **zone;
                p[slot * 4 + 1..slot * 4 + 4].copy_from_slice(*rgb);
            }
            requests.push((1, p));
        }
    } else {
        for (rgb, zones) in groups {
            for chunk in zones.chunks(PER_WRITE) {
                let mut p = [0u8; 16];
                p[..3].copy_from_slice(&rgb);
                p[3..3 + chunk.len()].copy_from_slice(chunk);
                requests.push((6, p));
            }
        }
    }
    requests.push((7, [0u8; 16]));
    requests
}

fn write(
    dev: &mut HidppDevice,
    target: &Target,
    colors: &HashMap<u8, [u8; 3]>,
    how: &mut Writer,
) -> Result<(), hidpp::Error> {
    let bad = &mut how.bad;
    let usable: HashMap<u8, [u8; 3]> = colors
        .iter()
        .filter(|(z, _)| !bad.contains(z))
        .map(|(z, c)| (*z, *c))
        .collect();
    // Fast way first: every write sent without waiting for each answer.
    let requests = frame_requests(&usable, how.individual);
    if dev.send_pipelined(target.per_key_index, &requests, PIPELINE)? {
        return Ok(());
    }
    // If that used four-zone writes, the keyboard may not take them: from
    // now on use the one-color writes, which are known to work.
    if requests.iter().any(|(f, _)| *f == 1) {
        how.individual = false;
    }
    // Something was refused or lost: again one by one, to find out which.
    for (rgb, zones) in by_color(&usable) {
        for chunk in zones.chunks(PER_WRITE) {
            match dev.set_per_key_zones(target.per_key_index, rgb, chunk) {
                Ok(()) => {}
                Err(hidpp::Error::Device(_)) => {
                    for zone in chunk {
                        match dev.set_per_key_zones(target.per_key_index, rgb, &[*zone]) {
                            Ok(()) => {}
                            Err(hidpp::Error::Device(_)) => {
                                bad.insert(*zone);
                            }
                            Err(e) => return Err(e),
                        }
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
    dev.per_key_frame_end(target.per_key_index)
}

fn spawn(
    key: String,
    target: Target,
    style: Style,
    stop: Arc<AtomicBool>,
    presses: Receiver<u8>,
) -> Option<thread::JoinHandle<()>> {
    thread::Builder::new()
        .name("reactive-lighting".into())
        .spawn(move || {
            let places = positions(&target.zones);
            // The wave also colors keys that aren't on the layout (G-keys,
            // media keys, the logo), as if at the left edge.
            let mut wave_places = places.clone();
            for zone in &target.zones {
                if !places.iter().any(|(z, _, _)| z == zone) {
                    wave_places.push((*zone, 0.0, 0.0));
                }
            }
            let started = Instant::now();
            let mut ripples: Vec<Ripple> = Vec::new();
            let mut how = Writer {
                bad: HashSet::new(),
                individual: true,
            };
            let mut presses_seen = 0u64;
            set_status(&key, format!("starting ({} zones)", target.zones.len()));
            while !stop.load(Ordering::SeqCst) {
                let Some(mut t) = crate::logitech::open_transport(&target.path) else {
                    set_status(&key, "couldn't open the keyboard; trying again".into());
                    thread::sleep(Duration::from_secs(2));
                    continue;
                };
                // Opening may have waited for other lighting being applied:
                // don't draw over it if this drawing was stopped meanwhile.
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let mut dev = HidppDevice {
                    transport: &mut t,
                    index: target.slot,
                    timeout: Duration::from_millis(500),
                };
                // Software control, and every key in the background color.
                let background: HashMap<u8, [u8; 3]> = target
                    .zones
                    .iter()
                    .map(|z| (*z, style.background))
                    .collect();
                // Software also takes the power modes and keeps the lights at
                // full: a keyboard that dimmed or switched its lights off
                // when idle would otherwise show none of the frames.
                let painted = dev
                    .take_rgb_control_with(target.rgb_index, 5, true)
                    .and_then(|_| write(&mut dev, &target, &background, &mut how));
                if let Err(e) = painted {
                    set_status(&key, format!("couldn't draw ({e}); trying again"));
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }
                let drawing = |presses_seen: u64, bad: &HashSet<u8>| {
                    let mut refused: Vec<String> =
                        bad.iter().map(|z| format!("{z:#04x}")).collect();
                    refused.sort();
                    format!(
                        "drawing {} zones, background {:?}, {} key presses seen{}",
                        target.zones.len() - bad.len(),
                        style.background,
                        presses_seen,
                        if refused.is_empty() {
                            String::new()
                        } else {
                            format!(", zones refused: {}", refused.join(" "))
                        }
                    )
                };
                set_status(&key, drawing(presses_seen, &how.bad));
                let mut shown: HashMap<u8, [u8; 3]> = background;
                let mut last_paint = Instant::now();
                let mut failed = false;
                while !stop.load(Ordering::SeqCst) && !failed {
                    let now = Instant::now();
                    let before = presses_seen;
                    for zone in presses.try_iter() {
                        presses_seen += 1;
                        if let Some((_, x, y)) = places.iter().find(|(z, _, _)| *z == zone) {
                            ripples.push(Ripple {
                                x: *x,
                                y: *y,
                                at: now,
                            });
                        }
                    }
                    if presses_seen != before {
                        set_status(&key, drawing(presses_seen, &how.bad));
                    }
                    ripples.retain(|r| now.saturating_duration_since(r.at) < style.fade);
                    let mut changes: HashMap<u8, [u8; 3]> = HashMap::new();
                    match style.anim {
                        Anim::Ripple => {
                            for (zone, x, y) in &places {
                                let want = shade(&style, glow(&style, &ripples, *x, *y, now));
                                if shown.get(zone) != Some(&want) {
                                    changes.insert(*zone, want);
                                }
                            }
                        }
                        Anim::Wave => {
                            let elapsed = now - started;
                            for (zone, x, _) in &wave_places {
                                let want = wave_color(&style, *x, elapsed);
                                if shown.get(zone) != Some(&want) {
                                    changes.insert(*zone, want);
                                }
                            }
                        }
                    }
                    if last_paint.elapsed() >= REPAINT {
                        // Everything again, in case the keyboard reset.
                        let _ = dev.take_rgb_control_with(target.rgb_index, 5, true);
                        for (zone, rgb) in &shown {
                            changes.entry(*zone).or_insert(*rgb);
                        }
                        last_paint = now;
                    }
                    if !changes.is_empty() {
                        match write(&mut dev, &target, &changes, &mut how) {
                            Ok(()) => shown.extend(changes),
                            Err(e) => {
                                set_status(&key, format!("lost the keyboard ({e}); trying again"));
                                failed = true;
                            }
                        }
                    }
                    // Sleep only what's left of this frame's time.
                    if let Some(left) = TICK.checked_sub(now.elapsed()) {
                        thread::sleep(left);
                    }
                }
                if failed {
                    thread::sleep(Duration::from_secs(2));
                }
            }
        })
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openrgb::Look;

    fn style() -> Style {
        Style::from_request(&LightingRequest {
            look: Look::Reactive,
            rgb: [200, 100, 0],
            brightness: 100,
            speed: 50,
        })
    }

    #[test]
    fn style_follows_the_request() {
        let s = style();
        assert_eq!(s.color, [200, 100, 0]);
        assert_eq!(s.background, [60, 30, 0]);
        assert_eq!(s.fade, Duration::from_millis(1300));
        assert!((s.spread - 19.0).abs() < 0.01);
    }

    #[test]
    fn a_ripple_spreads_out_and_fades() {
        let s = style();
        let start = Instant::now();
        let ripples = [Ripple {
            x: 5.0,
            y: 3.0,
            at: start,
        }];
        // At the start only the pressed key is lit.
        assert_eq!(glow(&s, &ripples, 5.0, 3.0, start), 1.0);
        assert_eq!(glow(&s, &ripples, 10.0, 3.0, start), 0.0);
        // A bit later the ring is 5 keys out (19 keys a second).
        let later = start + Duration::from_secs_f32(5.0 / 19.0);
        assert!(glow(&s, &ripples, 10.0, 3.0, later) > 0.5);
        assert!(glow(&s, &ripples, 7.5, 3.0, later) < 0.1);
        // Once it's over, nothing is lit.
        assert_eq!(glow(&s, &ripples, 5.0, 3.0, start + s.fade), 0.0);
        assert_eq!(shade(&s, 0.0), s.background);
        assert_eq!(shade(&s, 1.0), s.color);
    }

    #[test]
    fn every_key_on_the_layout_has_a_zone() {
        let all: Vec<u8> = (1..=0xFE).collect();
        assert_eq!(positions(&all).len(), LAYOUT.len());
    }

    #[test]
    fn the_wave_is_a_moving_rainbow() {
        let mut s = style();
        s.anim = Anim::Wave;
        s.level = 1.0;
        s.period = Duration::from_secs(4);
        assert_eq!(hue_rgb(0.0, 1.0), [255, 0, 0]);
        assert_eq!(hue_rgb(1.0 / 3.0, 1.0), [0, 255, 0]);
        assert_eq!(hue_rgb(2.0 / 3.0, 1.0), [0, 0, 255]);
        assert_eq!(hue_rgb(0.0, 0.5), [128, 0, 0]);
        // Keys across the keyboard show different colors…
        let left = wave_color(&s, 0.0, Duration::ZERO);
        let middle = wave_color(&s, WAVE_WIDTH / 2.0, Duration::ZERO);
        assert_ne!(left, middle);
        // …and each key's color moves on with time, coming back after a
        // full period.
        assert_ne!(wave_color(&s, 0.0, Duration::from_secs(1)), left);
        assert_eq!(wave_color(&s, 0.0, Duration::from_secs(4)), left);
    }

    #[test]
    fn spectrum_draws_the_wave() {
        let s = Style::from_request(&LightingRequest {
            look: Look::Spectrum,
            rgb: [1, 2, 3],
            brightness: 50,
            speed: 100,
        });
        assert_eq!(s.anim, Anim::Wave);
        assert_eq!(s.period, Duration::from_millis(1000));
        assert!((s.level - 0.5).abs() < 0.001);
    }

    #[test]
    fn frames_use_the_fewest_writes() {
        // A few colors: one-color writes (function 6).
        let few: HashMap<u8, [u8; 3]> = (1..=20).map(|z| (z, [9, 9, 9])).collect();
        let r = frame_requests(&few, true);
        assert_eq!(r.iter().filter(|(f, _)| *f == 6).count(), 2);
        assert_eq!(r.last().unwrap().0, 7);
        // Every key different: four-zone writes (function 1), zone then RGB.
        let many: HashMap<u8, [u8; 3]> = (1..=20).map(|z| (z, [z, 0, 0])).collect();
        let r = frame_requests(&many, true);
        assert_eq!(r.iter().filter(|(f, _)| *f == 1).count(), 5);
        assert_eq!(&r[0].1[..8], &[1, 1, 0, 0, 2, 2, 0, 0]);
        // Not if the keyboard refused them before.
        let r = frame_requests(&many, false);
        assert!(r.iter().all(|(f, _)| *f != 1));
    }

    #[test]
    fn zones_are_grouped_by_color() {
        let colors: HashMap<u8, [u8; 3]> = [(3, [1, 1, 1]), (1, [1, 1, 1]), (2, [9, 9, 9])]
            .into_iter()
            .collect();
        assert_eq!(
            by_color(&colors),
            vec![([1, 1, 1], vec![1, 3]), ([9, 9, 9], vec![2])]
        );
    }
}
