//! Reactive lighting on Logitech keyboards with per-key lighting (0x8081),
//! such as the G915 X: every key is lit dimly, and a key you press flashes
//! in the chosen color and fades back.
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

/// How it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    /// A pressed key's color.
    pub color: [u8; 3],
    /// Every other key's color.
    pub background: [u8; 3],
    /// How long a key takes to fade back.
    pub fade: Duration,
}

impl Style {
    /// The style for a lighting request: the color at its brightness, a
    /// background of the same color at 30% of it, and a fade from 2 s (speed 0) to
    /// 0.15 s (speed 100).
    pub fn from_request(req: &LightingRequest) -> Self {
        let scale = |rgb: [u8; 3], pct: u32| rgb.map(|c| ((c as u32 * pct + 50) / 100) as u8);
        let brightness = u32::from(req.brightness.min(100));
        let fade_ms = 2000 - u64::from(req.speed.min(100)) * 1850 / 100;
        Style {
            color: scale(req.rgb, brightness),
            background: scale(req.rgb, brightness * 30 / 100),
            fade: Duration::from_millis(fade_ms),
        }
    }
}

/// How often frames go out (about 30 a second).
const TICK: Duration = Duration::from_millis(33);
/// How often the whole keyboard is drawn again, in case it reset.
const REPAINT: Duration = Duration::from_secs(30);
/// Fading colors are rounded to this many steps, so fewer frames are sent.
const STEPS: u32 = 24;
/// Most zones one write can color.
const PER_WRITE: usize = 13;

struct Running {
    target: Target,
    style: Style,
    stop: Arc<AtomicBool>,
    presses: Sender<u8>,
}

/// Keyboards being drawn on, by device key.
fn running() -> &'static Mutex<HashMap<String, Running>> {
    static R: OnceLock<Mutex<HashMap<String, Running>>> = OnceLock::new();
    R.get_or_init(|| {
        kbhook::set_key_listener(Box::new(key));
        Mutex::new(HashMap::new())
    })
}

/// Whether reactive lighting can run here (it needs key presses).
pub fn available() -> bool {
    kbhook::can_watch_keys()
}

/// Draws reactive lighting on a keyboard (restarting only if something
/// changed). Returns a note if key presses can't be watched.
pub fn start(key: &str, target: Target, style: Style) -> Option<String> {
    let mut all = match running().lock() {
        Ok(r) => r,
        Err(_) => return Some("Reactive lighting couldn't start.".into()),
    };
    if let Some(r) = all.get(key) {
        if r.target == target && r.style == style && !r.stop.load(Ordering::SeqCst) {
            return None;
        }
    }
    if let Some(old) = all.remove(key) {
        old.stop.store(true, Ordering::SeqCst);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    spawn(key.to_string(), target.clone(), style, stop.clone(), rx);
    all.insert(
        key.to_string(),
        Running {
            target,
            style,
            stop,
            presses: tx,
        },
    );
    let note = kbhook::watch_keys(true);
    if let Ok(mut n) = watch_note().lock() {
        n.clone_from(&note);
    }
    note
}

/// Stops drawing on a keyboard (another look was chosen).
pub fn stop(key: &str) {
    let Ok(mut all) = running().lock() else {
        return;
    };
    if let Some(old) = all.remove(key) {
        old.stop.store(true, Ordering::SeqCst);
        if let Ok(mut s) = statuses().lock() {
            s.remove(key);
        }
    }
    if all.is_empty() {
        kbhook::watch_keys(false);
    }
}

/// Stops everything (the app is closing, or devices are scanned again).
pub fn stop_all() {
    if let Ok(mut all) = running().lock() {
        for (_, r) in all.drain() {
            r.stop.store(true, Ordering::SeqCst);
        }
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

/// The color of a key pressed `elapsed` ago, rounded to [`STEPS`] steps;
/// None once it has faded back.
fn fading(style: &Style, elapsed: Duration) -> Option<[u8; 3]> {
    if elapsed >= style.fade || style.fade.is_zero() {
        return None;
    }
    let left = 1.0 - elapsed.as_secs_f32() / style.fade.as_secs_f32();
    let step = (left * STEPS as f32).ceil() / STEPS as f32;
    let mix = |hi: u8, lo: u8| (lo as f32 + (hi as f32 - lo as f32) * step).round() as u8;
    Some([
        mix(style.color[0], style.background[0]),
        mix(style.color[1], style.background[1]),
        mix(style.color[2], style.background[2]),
    ])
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

/// Sends zone colors and shows them. A write the keyboard refuses is tried
/// zone by zone, and zones it refuses on their own are left out from then
/// on (`bad`), so one odd zone can't keep the whole keyboard dark. Only a
/// lost connection is an error.
fn write(
    dev: &mut HidppDevice,
    target: &Target,
    colors: &HashMap<u8, [u8; 3]>,
    bad: &mut HashSet<u8>,
) -> Result<(), hidpp::Error> {
    let usable: HashMap<u8, [u8; 3]> = colors
        .iter()
        .filter(|(z, _)| !bad.contains(z))
        .map(|(z, c)| (*z, *c))
        .collect();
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

fn spawn(key: String, target: Target, style: Style, stop: Arc<AtomicBool>, presses: Receiver<u8>) {
    let _ = thread::Builder::new()
        .name("reactive-lighting".into())
        .spawn(move || {
            let mut lit: HashMap<u8, Instant> = HashMap::new();
            let mut bad: HashSet<u8> = HashSet::new();
            let mut presses_seen = 0u64;
            set_status(&key, format!("starting ({} zones)", target.zones.len()));
            while !stop.load(Ordering::SeqCst) {
                let Some(mut t) = crate::logitech::open_transport(&target.path) else {
                    set_status(&key, "couldn't open the keyboard; trying again".into());
                    thread::sleep(Duration::from_secs(2));
                    continue;
                };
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
                    .and_then(|_| write(&mut dev, &target, &background, &mut bad));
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
                set_status(&key, drawing(presses_seen, &bad));
                let mut shown: HashMap<u8, [u8; 3]> = background;
                let mut last_paint = Instant::now();
                let mut failed = false;
                while !stop.load(Ordering::SeqCst) && !failed {
                    let now = Instant::now();
                    let before = presses_seen;
                    for zone in presses.try_iter() {
                        presses_seen += 1;
                        if target.zones.contains(&zone) {
                            lit.insert(zone, now);
                        }
                    }
                    if presses_seen != before {
                        set_status(&key, drawing(presses_seen, &bad));
                    }
                    let mut changes: HashMap<u8, [u8; 3]> = HashMap::new();
                    lit.retain(|zone, pressed| {
                        let rgb = fading(&style, now - *pressed);
                        let want = rgb.unwrap_or(style.background);
                        if shown.get(zone) != Some(&want) {
                            changes.insert(*zone, want);
                        }
                        rgb.is_some()
                    });
                    if last_paint.elapsed() >= REPAINT {
                        // Everything again, in case the keyboard reset.
                        let _ = dev.take_rgb_control_with(target.rgb_index, 5, true);
                        changes = shown.clone();
                        for (zone, rgb) in changes.iter_mut() {
                            if !lit.contains_key(zone) {
                                *rgb = style.background;
                            }
                        }
                        last_paint = now;
                    }
                    if !changes.is_empty() {
                        match write(&mut dev, &target, &changes, &mut bad) {
                            Ok(()) => shown.extend(changes),
                            Err(e) => {
                                set_status(&key, format!("lost the keyboard ({e}); trying again"));
                                failed = true;
                            }
                        }
                    }
                    thread::sleep(TICK);
                }
                if failed {
                    thread::sleep(Duration::from_secs(2));
                }
            }
        });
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
        assert_eq!(s.fade, Duration::from_millis(1075));
    }

    #[test]
    fn a_pressed_key_fades_back() {
        let s = style();
        assert_eq!(fading(&s, Duration::ZERO), Some(s.color));
        let half = fading(&s, s.fade / 2).unwrap();
        assert!(half[0] < s.color[0] && half[0] > s.background[0]);
        assert_eq!(fading(&s, s.fade), None);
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
