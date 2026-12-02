//! FreeTheInput running Corsair Commanders itself while it's open: the fan
//! lighting (the profile's effect, drawn here), the fan speeds (the
//! profile's, or the controller's own settings), and live readings.
//!
//! The Commander stays in software mode the whole time, so nothing blinks
//! (each switch between its own settings and software control does). It's
//! handed back when this is switched off or FreeTheInput closes, and goes
//! back on its own if FreeTheInput stops sending (it crashed).
//!
//! Only the Commander Core XT for now: the others have a pump on port 0,
//! which must never be left without a speed.

use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::corsair::{self, Commander};
use crate::logitech;
use crate::openrgb::{LightingRequest, Look};

/// What the profile wants.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub look: LightingRequest,
    /// Fan speed in percent by Commander key; others keep their own.
    pub fans: BTreeMap<String, u8>,
}

struct Runner {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

fn wanted() -> &'static Mutex<Option<Wanted>> {
    static W: OnceLock<Mutex<Option<Wanted>>> = OnceLock::new();
    W.get_or_init(|| Mutex::new(None))
}

fn runner() -> &'static Mutex<Option<Runner>> {
    static R: OnceLock<Mutex<Option<Runner>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(None))
}

/// The latest readings, by key.
fn live() -> &'static Mutex<BTreeMap<String, Commander>> {
    static L: OnceLock<Mutex<BTreeMap<String, Commander>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// Turns FreeTheInput's control of the Commanders on (with what the
/// profile wants) or off (handing them back, waiting until that's done).
pub fn set(on: Option<Wanted>) {
    let on_now = on.is_some();
    if let Ok(mut w) = wanted().lock() {
        *w = on;
    }
    let mut r = match runner().lock() {
        Ok(r) => r,
        Err(e) => e.into_inner(),
    };
    let finished = r.as_ref().is_some_and(|x| x.handle.is_finished());
    if finished {
        *r = None;
    }
    if on_now && r.is_none() {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        if let Ok(handle) = std::thread::Builder::new()
            .name("corsair-live".into())
            .spawn(move || run(s))
        {
            *r = Some(Runner { stop, handle });
        }
    } else if !on_now {
        if let Some(x) = r.take() {
            x.stop.store(true, Ordering::SeqCst);
            let _ = x.handle.join();
        }
    }
}

/// Hands every Commander back (FreeTheInput is closing).
pub fn shutdown() {
    set(None);
}

/// Whether FreeTheInput is running the Commanders now.
pub fn running() -> bool {
    runner()
        .lock()
        .map(|r| r.as_ref().is_some_and(|x| !x.handle.is_finished()))
        .unwrap_or(false)
}

/// The live readings while running (no device is touched: they're read
/// every second anyway).
pub fn status() -> Option<Vec<Commander>> {
    if !running() {
        return None;
    }
    live().lock().ok().map(|l| l.values().cloned().collect())
}

/// One Commander being run.
struct Live {
    key: String,
    dev: hidapi::HidDevice,
    size: usize,
    status: Commander,
    /// The speed it keeps on its own, per fan port (when the profile has
    /// none for it).
    own: Vec<u8>,
    sent_speeds: Vec<(u8, u8)>,
    speeds_at: Option<Instant>,
    sent_colors: Vec<u8>,
    colors_at: Option<Instant>,
    read_at: Instant,
}

/// The brightness, 0–1.
fn level(look: &LightingRequest) -> f32 {
    f32::from(look.brightness.min(100)) / 100.0
}

/// A color from a hue (0–1) at full saturation, scaled by `level` (0–1).
pub fn hue_rgb(hue: f32, level: f32) -> [u8; 3] {
    let h = hue.rem_euclid(1.0) * 6.0;
    let f = |n: f32| {
        let k = (n + h) % 6.0;
        let v = 1.0 - k.min(4.0 - k).clamp(0.0, 1.0);
        (v * level * 255.0).round() as u8
    };
    [f(5.0), f(3.0), f(1.0)]
}

fn scale(rgb: [u8; 3], level: f32) -> [u8; 3] {
    rgb.map(|c| (f32::from(c) * level).round() as u8)
}

/// Seconds for one round of an effect: speed 0 = slow, 100 = fast.
fn period(look: &LightingRequest, slow: f32, fast: f32) -> f32 {
    slow + (fast - slow) * f32::from(look.speed.min(100)) / 100.0
}

/// Whether the look changes over time (then it's drawn ~25 times a second).
pub fn animated(look: &LightingRequest) -> bool {
    matches!(look.look, Look::Breathing | Look::Cycle | Look::Spectrum)
}

/// Every LED's color at `t` seconds, RGB, in port order (`leds`: LEDs per
/// RGB port, None for an empty port).
pub fn render(look: &LightingRequest, t: f32, leds: &[Option<u16>]) -> Vec<u8> {
    let mut out = Vec::new();
    let lv = level(look);
    for n in leds.iter().flatten() {
        let n = *n as usize;
        for i in 0..n {
            let rgb = match look.look {
                Look::Off => [0, 0, 0],
                Look::Static | Look::Reactive => scale(look.rgb, lv),
                Look::Breathing => {
                    let p = period(look, 6.0, 1.2);
                    let b = 0.5 - 0.5 * (TAU * t / p).cos();
                    scale(look.rgb, lv * b)
                }
                Look::Cycle => hue_rgb(t / period(look, 30.0, 3.0), lv),
                // A rainbow around each fan, turning.
                Look::Spectrum => {
                    hue_rgb(i as f32 / n.max(1) as f32 - t / period(look, 8.0, 0.8), lv)
                }
            };
            out.extend_from_slice(&rgb);
        }
    }
    out
}

/// The speeds to send: the profile's for every fan port, or the
/// controller's own per port.
pub fn speeds_for(wanted: Option<u8>, own: &[u8], ports: usize) -> Vec<(u8, u8)> {
    (0..ports)
        .map(|p| {
            let pct = wanted.unwrap_or_else(|| own.get(p).copied().unwrap_or(50));
            (p as u8, pct.clamp(corsair::MIN_PERCENT, 100))
        })
        .collect()
}

/// Opens and takes over the Core XTs not run yet.
fn take_new(running: &mut Vec<Live>, failed: &mut BTreeMap<String, Instant>) {
    // USB access first, then the Commanders (the order readings use).
    let Ok(mut api) = logitech::api() else { return };
    let _ = api.refresh_devices();
    let _io = logitech::corsair_lock();
    let parts = logitech::corsair_parts(&api);
    for part in parts {
        if running.iter().any(|l| l.key == part.key) {
            continue;
        }
        if failed
            .get(&part.key)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
        {
            continue;
        }
        if part.has_pump {
            // Not run here (pump): shown with a note.
            if let Ok(mut l) = live().lock() {
                l.insert(
                    part.key.clone(),
                    Commander {
                        name: part.name.into(),
                        key: part.key.clone(),
                        product_id: part.product_id,
                        error: Some(
                            "FreeTheInput runs the lighting of the Commander Core XT only for now."
                                .into(),
                        ),
                        ..Default::default()
                    },
                );
            }
            continue;
        }
        let taken = (|| -> Result<Live, String> {
            let mut dev = api.open_path(&part.path).map_err(|e| e.to_string())?;
            let (size, firmware) = corsair::find_size(&mut dev, part.product_id)?;
            // Its own speed settings, to keep the fans as they were when the
            // profile sets no speed.
            let config = corsair::read_speed_config(&mut dev, size)?;
            corsair::sw_start(&mut dev, size)?;
            let mut status = Commander {
                name: part.name.into(),
                key: part.key.clone(),
                product_id: part.product_id,
                firmware,
                ..Default::default()
            };
            corsair::sw_status(&mut dev, size, false, &mut status)?;
            let probe = status
                .temps
                .iter()
                .flatten()
                .next()
                .copied()
                .unwrap_or(35.0);
            let own = corsair::own_speeds(&config, probe);
            Ok(Live {
                key: part.key.clone(),
                dev,
                size,
                status,
                own,
                sent_speeds: Vec::new(),
                speeds_at: None,
                sent_colors: Vec::new(),
                colors_at: None,
                read_at: Instant::now(),
            })
        })();
        match taken {
            Ok(l) => {
                failed.remove(&part.key);
                running.push(l);
            }
            Err(e) => {
                failed.insert(part.key.clone(), Instant::now());
                if let Ok(mut l) = live().lock() {
                    l.insert(
                        part.key.clone(),
                        Commander {
                            name: part.name.into(),
                            key: part.key.clone(),
                            product_id: part.product_id,
                            error: Some(format!("Couldn't take it over: {e}")),
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }
}

/// One round for one Commander: colors, speeds, readings.
fn tick(l: &mut Live, w: &Wanted, t: f32) -> Result<(), String> {
    let colors = render(&w.look, t, &l.status.rgb_ports);
    let keepalive = due(l.colors_at, Duration::from_millis(1000));
    if !colors.is_empty() && (colors != l.sent_colors || keepalive) {
        corsair::sw_colors(&mut l.dev, l.size, &colors)?;
        l.sent_colors = colors;
        l.colors_at = Some(Instant::now());
    }
    let ports = l.status.fans.len().max(l.own.len()).min(6);
    let speeds = speeds_for(w.fans.get(&l.key).copied(), &l.own, ports);
    if !speeds.is_empty() && (speeds != l.sent_speeds || due(l.speeds_at, Duration::from_secs(5))) {
        corsair::sw_speeds(&mut l.dev, l.size, &speeds)?;
        l.sent_speeds = speeds;
        l.speeds_at = Some(Instant::now());
    }
    if l.read_at.elapsed() >= Duration::from_secs(1) {
        corsair::sw_status(&mut l.dev, l.size, false, &mut l.status)?;
        l.read_at = Instant::now();
        if let Ok(mut map) = live().lock() {
            map.insert(l.key.clone(), l.status.clone());
        }
    }
    Ok(())
}

fn run(stop: Arc<AtomicBool>) {
    let mut running: Vec<Live> = Vec::new();
    let mut failed: BTreeMap<String, Instant> = BTreeMap::new();
    let mut scanned: Option<Instant> = None;
    let start = Instant::now();
    loop {
        let w = wanted().lock().ok().and_then(|w| w.clone());
        let icue = corsair::icue_running();
        let Some(w) = w.filter(|_| !stop.load(Ordering::SeqCst) && !icue) else {
            break;
        };
        if due(scanned, Duration::from_secs(5)) {
            take_new(&mut running, &mut failed);
            scanned = Some(Instant::now());
        }
        let t = start.elapsed().as_secs_f32();
        let mut lost = Vec::new();
        {
            let _io = logitech::corsair_lock();
            for (i, l) in running.iter_mut().enumerate() {
                if let Err(e) = tick(l, &w, t) {
                    lost.push((i, e));
                }
            }
        }
        // A Commander that stopped answering (unplugged): let go of it and
        // try again later.
        for (i, e) in lost.into_iter().rev() {
            let mut l = running.remove(i);
            corsair::sw_stop(&mut l.dev, l.size);
            failed.insert(l.key.clone(), Instant::now());
            if let Ok(mut map) = live().lock() {
                l.status.error = Some(format!("Lost it: {e}"));
                map.insert(l.key.clone(), l.status.clone());
            }
        }
        std::thread::sleep(Duration::from_millis(if animated(&w.look) {
            40
        } else {
            200
        }));
    }
    // Back to their own settings.
    let _io = logitech::corsair_lock();
    for mut l in running {
        corsair::sw_stop(&mut l.dev, l.size);
    }
    if let Ok(mut map) = live().lock() {
        map.clear();
    }
}

/// Whether `at` is unset or at least `d` ago.
fn due(at: Option<Instant>, d: Duration) -> bool {
    !at.is_some_and(|at| at.elapsed() < d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(look: Look) -> LightingRequest {
        LightingRequest {
            look,
            rgb: [200, 100, 0],
            brightness: 50,
            speed: 50,
        }
    }

    #[test]
    fn colors_cover_every_led_in_port_order() {
        let leds = [None, Some(16), Some(8)];
        let c = render(&look(Look::Static), 0.0, &leds);
        assert_eq!(c.len(), 24 * 3);
        assert_eq!(&c[..3], &[100, 50, 0]);
        assert!(render(&look(Look::Off), 0.0, &leds).iter().all(|b| *b == 0));
        // Breathing starts dark and brightens.
        let b0 = render(&look(Look::Breathing), 0.0, &leds);
        let b1 = render(&look(Look::Breathing), 1.0, &leds);
        assert_eq!(&b0[..3], &[0, 0, 0]);
        assert!(b1[0] > 0);
        // The spectrum differs around a fan.
        let s = render(&look(Look::Spectrum), 0.0, &leds);
        assert_ne!(&s[..3], &s[24..27]);
        assert!(animated(&look(Look::Spectrum)));
        assert!(!animated(&look(Look::Static)));
    }

    #[test]
    fn hues_are_full_colors() {
        assert_eq!(hue_rgb(0.0, 1.0), [255, 0, 0]);
        assert_eq!(hue_rgb(1.0 / 3.0, 1.0), [0, 255, 0]);
        assert_eq!(hue_rgb(2.0 / 3.0, 1.0), [0, 0, 255]);
    }

    #[test]
    fn speeds_are_the_profiles_or_its_own() {
        assert_eq!(
            speeds_for(Some(70), &[40, 40], 3),
            vec![(0, 70), (1, 70), (2, 70)]
        );
        assert_eq!(
            speeds_for(None, &[40, 10], 3),
            vec![(0, 40), (1, 25), (2, 50)]
        );
    }
}
