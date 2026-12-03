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
use crate::model::{Effect, GpuCurve, Lighting};
use crate::openrgb::parse_hex;

/// What the profile wants.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub lighting: Lighting,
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
    sent_colors: Vec<u8>,
    colors_at: Option<Instant>,
    read_at: Instant,
    frames: u64,
}

/// The brightness, 0–1.
fn level(l: &Lighting) -> f32 {
    f32::from(l.brightness.min(100)) / 100.0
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

fn mix(a: [u8; 3], b: [u8; 3], f: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * f).round() as u8)
}

/// Seconds for one round of an effect: speed 0 = slow, 100 = fast.
fn period(l: &Lighting, slow: f32, fast: f32) -> f32 {
    slow + (fast - slow) * f32::from(l.speed.min(100)) / 100.0
}

/// Whether the lighting changes over time (then it's drawn ~25 times a
/// second).
pub fn animated(l: &Lighting) -> bool {
    matches!(
        l.effect,
        Effect::Breathing | Effect::Cycle | Effect::Spectrum | Effect::Swirl | Effect::Alternate
    )
}

/// The colors an effect combines; one color alone swirls with dark.
fn palette(l: &Lighting) -> Vec<[u8; 3]> {
    let mut p: Vec<[u8; 3]> = l.palette().iter().filter_map(|c| parse_hex(c)).collect();
    if p.is_empty() {
        p.push([0xC6, 0xF4, 0x32]);
    }
    if p.len() == 1 {
        p.push([0, 0, 0]);
    }
    p
}

/// Where an LED sits around its fan, 0–1. A 16-LED fan (Corsair LL) has two
/// rings: 4 LEDs in the middle, then 12 round the edge; each ring goes
/// round on its own, so patterns turn smoothly on both.
pub fn ring_pos(i: usize, n: usize) -> f32 {
    match n {
        16 if i < 4 => i as f32 / 4.0,
        16 => (i - 4) as f32 / 12.0,
        _ => i as f32 / n.max(1) as f32,
    }
}

/// A color along the palette for the swirl: each color held for most of
/// its share, then blending into the next, so the colors stay distinct
/// (red and blue, not purple all round).
fn swirl_at(p: &[[u8; 3]], x: f32) -> [u8; 3] {
    let n = p.len() as f32;
    let pos = x.rem_euclid(1.0) * n;
    let i = pos.floor() as usize % p.len();
    let f = pos - pos.floor();
    // Held for 60 %, blended over the last 40 %.
    let blend = ((f - 0.6) / 0.4).clamp(0.0, 1.0);
    mix(p[i], p[(i + 1) % p.len()], blend)
}

/// Every LED's color at `t` seconds, RGB, in port order (`leds`: LEDs per
/// RGB port, None for an empty port).
pub fn render(l: &Lighting, t: f32, leds: &[Option<u16>]) -> Vec<u8> {
    let mut out = Vec::new();
    let lv = level(l);
    let base = parse_hex(&l.color).unwrap_or([0xC6, 0xF4, 0x32]);
    let pal = palette(l);
    for (fan, n) in leds.iter().flatten().enumerate() {
        let n = *n as usize;
        for i in 0..n {
            let around = ring_pos(i, n);
            let rgb = match l.effect {
                Effect::Off => [0, 0, 0],
                Effect::Static | Effect::Reactive => scale(base, lv),
                Effect::Breathing => {
                    let p = period(l, 6.0, 1.2);
                    let b = 0.5 - 0.5 * (TAU * t / p).cos();
                    scale(base, lv * b)
                }
                Effect::Cycle => hue_rgb(t / period(l, 30.0, 3.0), lv),
                // A rainbow around each fan, turning.
                Effect::Spectrum => hue_rgb(around - t / period(l, 8.0, 0.8), lv),
                // The colors around each fan, turning (red and blue: police).
                Effect::Swirl => scale(swirl_at(&pal, around - t / period(l, 6.0, 0.6)), lv),
                // The colors taking turns, neighbouring fans out of step.
                Effect::Alternate => {
                    let step = (t / period(l, 2.0, 0.15)).floor() as usize;
                    scale(pal[(step + fan) % pal.len()], lv)
                }
            };
            out.extend_from_slice(&rgb);
        }
    }
    out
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
            // What's on each RGB port, so the colors sent are shown.
            corsair::sw_led_ports(&mut dev, size, &status.rgb_ports)?;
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
                frames: 0,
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

/// One round for one Commander: colors, speeds, readings.
fn tick(l: &mut Live, w: &Wanted, t: f32, gpu_percent: Option<u8>) -> Result<(), String> {
    let colors = render(&w.lighting, t, &l.status.rgb_ports);
    let keepalive = due(l.colors_at, Duration::from_millis(1000));
    if !colors.is_empty() && (colors != l.sent_colors || keepalive) {
        corsair::sw_colors(&mut l.dev, l.size, &colors)
            .map_err(|e| format!("sending colors: {e}"))?;
        l.sent_colors = colors;
        l.colors_at = Some(Instant::now());
        l.frames += 1;
    }
    let ports = l.status.fans.len().max(l.own.len()).min(6);
    let speeds = speeds_for(fan_percent(w, &l.key, gpu_percent), &l.own, ports);
    if !speeds.is_empty() && (speeds != l.sent_speeds || due(l.speeds_at, Duration::from_secs(5))) {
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
                "running, {}-byte reports, LEDs per port {:?}, {} color frames sent ({} bytes, first {:02x?}), speeds {:?}",
                l.size,
                l.status.rgb_ports,
                l.frames,
                l.sent_colors.len(),
                &l.sent_colors[..l.sent_colors.len().min(6)],
                l.sent_speeds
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
    let start = Instant::now();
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
        let t = start.elapsed().as_secs_f32();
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
                if let Err(e) = tick(l, &w, t, gpu_percent) {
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
        std::thread::sleep(Duration::from_millis(if animated(&w.lighting) {
            40
        } else {
            200
        }));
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

    fn look(effect: Effect) -> Lighting {
        Lighting {
            effect,
            color: "#C86400".into(),
            brightness: 50,
            speed: 50,
            ..Lighting::default()
        }
    }

    #[test]
    fn colors_cover_every_led_in_port_order() {
        let leds = [None, Some(16), Some(8)];
        let c = render(&look(Effect::Static), 0.0, &leds);
        assert_eq!(c.len(), 24 * 3);
        assert_eq!(&c[..3], &[100, 50, 0]);
        assert!(render(&look(Effect::Off), 0.0, &leds)
            .iter()
            .all(|b| *b == 0));
        // Breathing starts dark and brightens.
        let b0 = render(&look(Effect::Breathing), 0.0, &leds);
        let b1 = render(&look(Effect::Breathing), 1.0, &leds);
        assert_eq!(&b0[..3], &[0, 0, 0]);
        assert!(b1[0] > 0);
        // The spectrum differs around a fan.
        let s = render(&look(Effect::Spectrum), 0.0, &leds);
        assert_ne!(&s[..3], &s[24..27]);
        assert!(animated(&look(Effect::Spectrum)));
        assert!(!animated(&look(Effect::Static)));
    }

    #[test]
    fn police_swirl_and_alternate() {
        let mut l = look(Effect::Swirl);
        l.color = "#FF0000".into();
        l.colors = vec!["#0000FF".into()];
        l.brightness = 100;
        let leds = [None, Some(16), Some(16)];
        let c = render(&l, 0.0, &leds);
        let led = |i: usize| [c[i * 3], c[i * 3 + 1], c[i * 3 + 2]];
        // Outer ring (LEDs 4-15): red for the first part, blue half way
        // round, a blend just before blue.
        assert_eq!(led(4), [255, 0, 0]);
        assert_eq!(led(4 + 6), [0, 0, 255]);
        assert_eq!(led(4 + 2), [255, 0, 0]);
        let blend = led(4 + 5);
        assert!(blend[0] > 0 && blend[2] > 0);
        // The middle ring goes round on its own: red, then blue.
        assert_eq!(led(0), [255, 0, 0]);
        assert_eq!(led(2), [0, 0, 255]);
        // Turning: later, the first LED isn't red any more.
        assert_ne!(&render(&l, 1.0, &leds)[..3], &[255, 0, 0]);
        // Alternate: whole fans, neighbours out of step, swapping.
        l.effect = Effect::Alternate;
        let a = render(&l, 0.0, &leds);
        assert_eq!(
            (&a[..3], &a[16 * 3..16 * 3 + 3]),
            (&[255, 0, 0][..], &[0, 0, 255][..])
        );
        let later = render(&l, period(&l, 2.0, 0.15) * 1.01, &leds);
        assert_eq!(&later[..3], &[0, 0, 255]);
        // One color alone swirls with dark.
        l.effect = Effect::Swirl;
        l.colors.clear();
        assert_eq!(palette(&l).len(), 2);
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
            lighting: Lighting::default(),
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
