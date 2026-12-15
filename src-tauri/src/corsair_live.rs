//! FreeTheInput running Corsair Commanders itself while it's open: the fan
//! speeds (the profile's, following the graphics card, or the controller's
//! own settings) and live readings. FreeTheInput sends no lighting: the
//! LEDs are left to other software.
//!
//! The Commander stays in software mode the whole time, so nothing blinks
//! (each switch between its own settings and software control does). It's
//! handed back when this is switched off or FreeTheInput closes, and goes
//! back on its own if FreeTheInput stops sending (it crashed).
//!
//! Only the Commander Core XT for now: the others have a pump on port 0,
//! which must never be left without a speed.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::corsair::{self, Commander};
use crate::logitech;
use crate::model::GpuCurve;

/// What the profile wants.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    /// Fan speed in percent by Commander key; others keep their own.
    pub fans: BTreeMap<String, u8>,
    /// Commanders whose fans follow the graphics card's temperature, along
    /// `curve` (their own settings while it can't be read).
    pub follow_gpu: std::collections::BTreeSet<String>,
    pub curve: GpuCurve,
}

/// A temperature change smaller than this doesn't change the fans, so they
/// don't rise and fall with every degree.
const GPU_STEP: f32 = 3.0;

/// The temperature the fans go by, from the one just read: it only moves
/// when the reading is GPU_STEP away (or crosses the curve's ends).
pub fn settle(used: Option<f32>, now: Option<f32>, curve: &GpuCurve) -> Option<f32> {
    let now = now?;
    let Some(used) = used else { return Some(now) };
    let (quiet, full) = (f32::from(curve.quiet_temp), f32::from(curve.full_temp));
    let crossed = (now >= full && used < full) || (now <= quiet && used > quiet);
    if crossed || (now - used).abs() >= GPU_STEP {
        Some(now)
    } else {
        Some(used)
    }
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

/// What happened with each Commander, for the diagnostics report.
fn notes() -> &'static Mutex<BTreeMap<String, String>> {
    static N: OnceLock<Mutex<BTreeMap<String, String>>> = OnceLock::new();
    N.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn note(key: &str, text: String) {
    if let Ok(mut n) = notes().lock() {
        n.insert(key.to_string(), text);
    }
}

/// For the diagnostics report.
pub fn report() -> String {
    let mut out = format!(
        "FreeTheInput running the Commanders: {}",
        if running() { "yes" } else { "no" }
    );
    if let Ok(n) = notes().lock() {
        for (k, v) in n.iter() {
            out.push_str(&format!("\n  {k}: {v}"));
        }
    }
    out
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
    read_at: Instant,
}

/// The speeds to send: the profile's for every fan port, or the
/// controller's own per port.
/// The speed a Commander's fans should run at: following the graphics card,
/// fixed, or (None) their own settings.
pub fn fan_percent(w: &Wanted, key: &str, gpu_percent: Option<u8>) -> Option<u8> {
    if w.follow_gpu.contains(key) {
        gpu_percent
    } else {
        w.fans.get(key).copied()
    }
}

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
                            "FreeTheInput runs the fans of the Commander Core XT only for now (the others have a pump)."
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
                read_at: Instant::now(),
            })
        })();
        match taken {
            Ok(l) => {
                failed.remove(&part.key);
                running.push(l);
            }
            Err(e) => {
                note(&part.key, format!("couldn't take it over: {e}"));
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

/// One round for one Commander: speeds, readings.
fn tick(l: &mut Live, w: &Wanted, gpu_percent: Option<u8>) -> Result<(), String> {
    let ports = l.status.fans.len().max(l.own.len()).min(6);
    let speeds = speeds_for(fan_percent(w, &l.key, gpu_percent), &l.own, ports);
    // Sent again every second too: the Commander goes back to its own
    // settings if it hears nothing for a while.
    if !speeds.is_empty() && (speeds != l.sent_speeds || due(l.speeds_at, Duration::from_secs(1))) {
        corsair::sw_speeds(&mut l.dev, l.size, &speeds)
            .map_err(|e| format!("setting speeds: {e}"))?;
        l.sent_speeds = speeds;
        l.speeds_at = Some(Instant::now());
    }
    // Speeds and temperatures every 2 seconds (each reading takes a little
    // time from the drawing; which ports are in use was read at take-over).
    if l.read_at.elapsed() >= Duration::from_secs(2) {
        corsair::sw_speeds_temps(&mut l.dev, l.size, false, &mut l.status)
            .map_err(|e| format!("reading: {e}"))?;
        l.read_at = Instant::now();
        if let Ok(mut map) = live().lock() {
            map.insert(l.key.clone(), l.status.clone());
        }
        note(
            &l.key,
            format!(
                "running, {}-byte reports, speeds {:?}",
                l.size, l.sent_speeds
            ),
        );
    }
    Ok(())
}

/// What a slower helper thread finds every few seconds, so the drawing
/// never waits for it: whether iCUE runs, which Commanders are plugged in,
/// the graphics card's temperature.
struct Seen {
    checked: bool,
    icue: bool,
    keys: Vec<String>,
    /// The graphics card's temperature, or why it can't be read.
    gpu: Result<crate::gpu::GpuTemp, String>,
}

impl Default for Seen {
    fn default() -> Self {
        Seen {
            checked: false,
            icue: false,
            keys: Vec::new(),
            gpu: Err("not read yet".into()),
        }
    }
}

fn watch(stop: Arc<AtomicBool>, seen: Arc<Mutex<Seen>>) {
    while !stop.load(Ordering::SeqCst) {
        let gpu = crate::gpu::read();
        let icue = corsair::icue_running();
        let keys = logitech::api()
            .ok()
            .map(|mut api| {
                let _ = api.refresh_devices();
                logitech::corsair_parts(&api)
                    .into_iter()
                    .map(|p| p.key)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if let Ok(mut s) = seen.lock() {
            *s = Seen {
                checked: true,
                icue,
                keys,
                gpu,
            };
        }
        // The graphics card every 2 seconds in between (a quick reading).
        for i in 1..=50 {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
            if i % 20 == 0 {
                let gpu = crate::gpu::read();
                if let Ok(mut s) = seen.lock() {
                    s.gpu = gpu;
                }
            }
        }
    }
}

fn run(stop: Arc<AtomicBool>) {
    let mut running: Vec<Live> = Vec::new();
    let mut failed: BTreeMap<String, Instant> = BTreeMap::new();
    let seen = Arc::new(Mutex::new(Seen::default()));
    // The graphics card temperature the fans go by (see settle).
    let mut gpu_used: Option<f32> = None;
    let watcher = {
        let (stop, seen) = (stop.clone(), seen.clone());
        std::thread::spawn(move || watch(stop, seen))
    };
    loop {
        let w = wanted().lock().ok().and_then(|w| w.clone());
        let (checked, icue, new, gpu) = seen
            .lock()
            .map(|s| {
                let new = s.keys.iter().any(|k| {
                    !running.iter().any(|l| &l.key == k)
                        && !failed
                            .get(k)
                            .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
                });
                (s.checked, s.icue, new, s.gpu.clone())
            })
            .unwrap_or((false, false, false, Err("not read yet".into())));
        let Some(w) = w.filter(|_| !stop.load(Ordering::SeqCst) && !icue) else {
            break;
        };
        if !checked {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        // Only a Commander plugged in that isn't run yet is opened (that
        // takes a moment); the others keep drawing smoothly.
        if new {
            take_new(&mut running, &mut failed);
        }
        gpu_used = settle(gpu_used, gpu.as_ref().ok().map(|g| g.celsius), &w.curve);
        if gpu.is_err() {
            gpu_used = None;
        }
        let gpu_percent = gpu_used.map(|c| w.curve.percent(c));
        if let Ok(mut n) = notes().lock() {
            if w.follow_gpu.is_empty() {
                n.remove("graphics card");
            } else {
                n.insert(
                    "graphics card".into(),
                    match (&gpu, gpu_used, gpu_percent) {
                        (Ok(g), Some(c), Some(p)) => format!(
                            "{} at {:.0} °C, fans following it go by {c:.0} °C: {p} %",
                            g.name, g.celsius
                        ),
                        (Err(e), _, _) => format!(
                            "can't read it ({e}); fans following it keep their own settings"
                        ),
                        _ => "not read yet".into(),
                    },
                );
            }
        }
        let mut lost = Vec::new();
        {
            let _io = logitech::corsair_lock();
            for (i, l) in running.iter_mut().enumerate() {
                if let Err(e) = tick(l, &w, gpu_percent) {
                    lost.push((i, e));
                }
            }
        }
        // A Commander that stopped answering (unplugged): let go of it and
        // try again later.
        for (i, e) in lost.into_iter().rev() {
            let mut l = running.remove(i);
            note(&l.key, format!("lost it: {e}"));
            corsair::sw_stop(&mut l.dev, l.size);
            failed.insert(l.key.clone(), Instant::now());
            if let Ok(mut map) = live().lock() {
                l.status.error = Some(format!("Lost it: {e}"));
                map.insert(l.key.clone(), l.status.clone());
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    stop.store(true, Ordering::SeqCst);
    let _ = watcher.join();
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

    #[test]
    fn the_gpu_temperature_settles() {
        let c = GpuCurve::default(); // 50 °C quiet, 80 °C full
        assert_eq!(settle(None, Some(60.0), &c), Some(60.0));
        assert_eq!(settle(Some(60.0), None, &c), None);
        // Small changes are ignored, bigger ones followed.
        assert_eq!(settle(Some(60.0), Some(62.0), &c), Some(60.0));
        assert_eq!(settle(Some(60.0), Some(58.5), &c), Some(60.0));
        assert_eq!(settle(Some(60.0), Some(63.0), &c), Some(63.0));
        assert_eq!(settle(Some(60.0), Some(56.0), &c), Some(56.0));
        // Reaching the curve's ends always counts.
        assert_eq!(settle(Some(78.5), Some(80.0), &c), Some(80.0));
        assert_eq!(settle(Some(51.0), Some(49.5), &c), Some(49.5));
    }

    #[test]
    fn fans_follow_the_gpu_fixed_or_their_own() {
        let mut w = Wanted {
            fans: BTreeMap::new(),
            follow_gpu: Default::default(),
            curve: GpuCurve::default(),
        };
        w.fans.insert("A".into(), 60);
        w.fans.insert("B".into(), 40);
        w.follow_gpu.insert("B".into());
        w.follow_gpu.insert("C".into());
        assert_eq!(fan_percent(&w, "A", Some(90)), Some(60));
        assert_eq!(fan_percent(&w, "B", Some(90)), Some(90));
        // Can't read the card: their own settings.
        assert_eq!(fan_percent(&w, "C", None), None);
        assert_eq!(fan_percent(&w, "D", Some(90)), None);
    }
}
