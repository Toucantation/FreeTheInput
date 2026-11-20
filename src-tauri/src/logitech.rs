//! Logitech mice and keyboards reached directly over USB, wired or through
//! a wireless receiver, using HID++ (see hidpp.rs). This is what makes
//! wireless lighting work where OpenRGB only supports a cable.

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::ffi::CString;
use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

use crate::hidpp::{
    self, feature, Device as HidppDevice, DpiRange, LedFeature, LedZone, Transport,
};
use crate::openrgb::LightingRequest;

pub const VENDOR_ID: u16 = 0x046D;
const HIDPP_USAGE_PAGE: u16 = 0xFF00;
const HIDPP_LONG_USAGE: u16 = 0x0002;
/// Short reports: where receivers send "device connected" notices.
const HIDPP_SHORT_USAGE: u16 = 0x0001;
/// Unifying, Lightspeed and Bolt receivers.
const RECEIVER_IDS: &[u16] = &[
    0xC52B, 0xC52F, 0xC531, 0xC532, 0xC534, 0xC537, 0xC539, 0xC53A, 0xC53D, 0xC53F, 0xC541, 0xC545,
    0xC547, 0xC548, 0xC54D,
];
const PROBE_TIMEOUT: Duration = Duration::from_millis(300);
const APPLY_TIMEOUT: Duration = Duration::from_millis(600);

/// hidapi wants a single instance for the whole program.
fn api() -> Result<std::sync::MutexGuard<'static, HidApi>, String> {
    static API: OnceLock<Result<Mutex<HidApi>, String>> = OnceLock::new();
    match API.get_or_init(|| HidApi::new().map(Mutex::new).map_err(|e| e.to_string())) {
        Ok(m) => m
            .lock()
            .map_err(|_| "Internal error: USB access is locked.".to_string()),
        Err(e) => Err(format!("Couldn't start USB access: {e}")),
    }
}

struct HidTransport(HidDevice);

impl Transport for HidTransport {
    fn write(&mut self, report: &[u8]) -> Result<(), String> {
        self.0.write(report).map(|_| ()).map_err(|e| e.to_string())
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let mut buf = [0u8; 64];
        let ms = timeout.as_millis().clamp(1, 60_000) as i32;
        match self.0.read_timeout(&mut buf, ms) {
            Ok(0) => Ok(None),
            Ok(n) => Ok(Some(buf[..n].to_vec())),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// A HID++ interface: a receiver or a directly plugged Logitech device.
#[derive(Debug, Clone)]
struct Interface {
    path: CString,
    product_id: u16,
    product: String,
    receiver: bool,
}

fn interfaces(api: &HidApi) -> Vec<Interface> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for info in api.device_list() {
        if info.vendor_id() != VENDOR_ID
            || info.usage_page() != HIDPP_USAGE_PAGE
            || info.usage() != HIDPP_LONG_USAGE
        {
            continue;
        }
        if !seen.insert(info.path().to_owned()) {
            continue;
        }
        let product = info.product_string().unwrap_or("").to_string();
        out.push(Interface {
            path: info.path().to_owned(),
            product_id: info.product_id(),
            receiver: RECEIVER_IDS.contains(&info.product_id())
                || product.to_ascii_lowercase().contains("receiver"),
            product,
        });
    }
    out
}

/// Paths of all Logitech HID++ interfaces: cheap to read, so it's used to
/// notice plugging and unplugging.
pub fn interface_paths() -> BTreeSet<String> {
    let Ok(mut api) = api() else {
        return BTreeSet::new();
    };
    if api.refresh_devices().is_err() {
        return BTreeSet::new();
    }
    interfaces(&api)
        .into_iter()
        .map(|i| i.path.to_string_lossy().into_owned())
        .collect()
}

/// A Logitech device FreeTheInput can light.
#[derive(Debug, Clone)]
pub struct Found {
    pub path: CString,
    pub product_id: u16,
    pub slot: u8,
    pub name: String,
    /// HID++ kind: 0 keyboard, 3 mouse, ...
    pub kind: u8,
    pub via_receiver: bool,
    pub lighting: Option<LightingCaps>,
    pub dpi: Option<DpiCaps>,
}

/// A device's lighting feature and its zones.
#[derive(Debug, Clone)]
pub struct LightingCaps {
    pub feature: LedFeature,
    pub index: u8,
    pub zones: Vec<LedZone>,
}

/// A mouse's DPI, polling-rate and built-in-profile features.
#[derive(Debug, Clone)]
pub struct DpiCaps {
    pub index: u8,
    pub range: DpiRange,
    /// Report-rate feature index and the rates (Hz) it supports.
    pub rate: Option<(u8, Vec<u32>)>,
    /// Onboard-profiles feature index, if the mouse has built-in profiles.
    pub profiles: Option<u8>,
}

impl Found {
    pub fn key(&self) -> String {
        format!("logitech:{}:{}", self.path.to_string_lossy(), self.slot)
    }

    pub fn is_mouse(&self) -> bool {
        matches!(self.kind, 3..=5)
    }

    pub fn is_keyboard(&self) -> bool {
        matches!(self.kind, 0 | 2)
    }
}

/// What the last look at the USB devices found. Asking every device takes
/// a moment, so this is only redone when needed (see `scan`).
#[derive(Default)]
pub struct Cache {
    paths: BTreeSet<String>,
    found: Vec<Found>,
    status: String,
    probed_at: Option<Instant>,
    sleeping_slots: bool,
}

impl Cache {
    /// Devices found by the last check, without asking them again.
    pub fn found(&self) -> Vec<Found> {
        self.found.clone()
    }
}

/// Finds Logitech devices with lighting FreeTheInput can control.
/// Re-asks the devices when forced, when something was plugged in or
/// unplugged, or (every 30 s at most) when a receiver had no awake device.
pub fn scan(cache: &Mutex<Cache>, force: bool) -> (Vec<Found>, String) {
    let paths = interface_paths();
    let mut c = match cache.lock() {
        Ok(c) => c,
        Err(_) => return (Vec::new(), "Internal error".into()),
    };
    let stale = c
        .probed_at
        .map(|t| c.sleeping_slots && t.elapsed() > Duration::from_secs(30))
        .unwrap_or(true);
    if force || stale || paths != c.paths {
        let (found, status, sleeping) = probe();
        c.found = found;
        c.status = status;
        c.sleeping_slots = sleeping;
        c.paths = paths;
        c.probed_at = Some(Instant::now());
    }
    (c.found.clone(), c.status.clone())
}

fn probe() -> (Vec<Found>, String, bool) {
    let mut api = match api() {
        Ok(api) => api,
        Err(e) => return (Vec::new(), e, false),
    };
    if let Err(e) = api.refresh_devices() {
        return (Vec::new(), format!("Couldn't list USB devices: {e}"), false);
    }
    let ifaces = interfaces(&api);
    if ifaces.is_empty() {
        return (
            Vec::new(),
            "No Logitech receivers or devices found.".into(),
            false,
        );
    }
    let mut found = Vec::new();
    let mut problems = Vec::new();
    let mut sleeping = false;
    for iface in &ifaces {
        let dev = match api.open_path(&iface.path) {
            Ok(d) => d,
            Err(e) => {
                problems.push(format!("couldn't open {} ({e})", iface.product));
                continue;
            }
        };
        let mut t = HidTransport(dev);
        let slots: Vec<u8> = if iface.receiver {
            (1..=6).collect()
        } else {
            vec![hidpp::DIRECT]
        };
        for slot in slots {
            match probe_slot(&mut t, iface, slot) {
                Ok(Some(f)) => found.push(f),
                Ok(None) => {}
                Err(hidpp::Error::Timeout) if iface.receiver => sleeping = true,
                Err(_) => {}
            }
        }
    }
    let lit = found.len();
    let mut status = match lit {
        0 => format!(
            "Found {} Logitech receiver/device(s), but nothing FreeTheInput supports yet.",
            ifaces.len()
        ),
        n => format!("Connected · {n} Logitech device(s)"),
    };
    if sleeping && lit == 0 {
        status.push_str(" A wireless device may be asleep: move it, then click Refresh.");
    }
    if !problems.is_empty() {
        status.push_str(&format!(" Problems: {}.", problems.join("; ")));
    }
    (found, status, sleeping)
}

fn probe_slot(
    t: &mut HidTransport,
    iface: &Interface,
    slot: u8,
) -> Result<Option<Found>, hidpp::Error> {
    let mut dev = HidppDevice {
        transport: t,
        index: slot,
        timeout: PROBE_TIMEOUT,
    };
    let (major, _) = dev.protocol_version()?;
    if major < 2 {
        return Ok(None);
    }
    let (name, kind) = match dev.feature_index(feature::DEVICE_NAME)? {
        Some(i) => (dev.name(i)?, dev.kind(i).unwrap_or(0xFF)),
        None => (iface.product.clone(), 0xFF),
    };
    let is_mouse = matches!(kind, 3..=5);
    let lighting = if let Some(i) = dev.feature_index(feature::COLOR_LED_EFFECTS)? {
        Some((LedFeature::ColorLedEffects, i, dev.led_zones(i)?))
    } else if let (true, Some(i)) = (is_mouse, dev.feature_index(feature::RGB_EFFECTS)?) {
        // RGB Effects is only used for mice for now: keyboards such as the
        // G915 X are known to refuse it, and work through OpenRGB instead.
        let events = if dev.feature_index(feature::KEYBOARD_LAYOUT)?.is_some() {
            7
        } else {
            5
        };
        Some((LedFeature::RgbEffects { events }, i, dev.rgb_clusters(i)?))
    } else {
        None
    }
    .filter(|(_, _, zones)| !zones.is_empty())
    .map(|(feature, index, zones)| LightingCaps {
        feature,
        index,
        zones,
    });

    let dpi = match (is_mouse, dev.feature_index(feature::ADJUSTABLE_DPI)?) {
        (true, Some(index)) => {
            let range = dev.dpi_range(index)?;
            let rate = dev
                .feature_index(feature::REPORT_RATE)?
                .map(|i| (i, dev.report_rates(i).unwrap_or_default()));
            let profiles = dev.feature_index(feature::ONBOARD_PROFILES)?;
            Some(DpiCaps {
                index,
                range,
                rate,
                profiles,
            })
        }
        _ => None,
    };

    if lighting.is_none() && dpi.is_none() {
        return Ok(None);
    }
    Ok(Some(Found {
        path: iface.path.clone(),
        product_id: iface.product_id,
        slot,
        name: if name.is_empty() {
            "Logitech device".into()
        } else {
            name
        },
        kind,
        via_receiver: iface.receiver,
        lighting,
        dpi,
    }))
}

/// Sends lighting to Logitech devices. `skip(key, request)` says whether a
/// device already shows this request (so it isn't restarted for nothing);
/// `done(key, request)` records a successful send.
pub fn apply(
    found: &[Found],
    mouse: LightingRequest,
    keyboard: LightingRequest,
    skip: &dyn Fn(&str, &LightingRequest) -> bool,
    done: &dyn Fn(String, LightingRequest),
) -> Vec<String> {
    let mut lines = Vec::new();
    if found.is_empty() {
        return lines;
    }
    let api = match api() {
        Ok(api) => api,
        Err(e) => return vec![format!("Logitech: {e}")],
    };
    let paths: BTreeSet<&CString> = found.iter().map(|f| &f.path).collect();
    for path in paths {
        let mut t = match api.open_path(path) {
            Ok(d) => HidTransport(d),
            Err(e) => {
                lines.push(format!("Logitech: couldn't open the receiver/device ({e})"));
                continue;
            }
        };
        for f in found.iter().filter(|f| &f.path == path) {
            let Some(lighting) = &f.lighting else {
                continue;
            };
            let (req, kind) = if f.is_mouse() {
                (mouse, "mouse")
            } else if f.is_keyboard() {
                (keyboard, "keyboard")
            } else {
                continue;
            };
            let key = f.key();
            if skip(&key, &req) {
                lines.push(format!("{} ({kind}): unchanged", f.name));
                continue;
            }
            let mut dev = HidppDevice {
                transport: &mut t,
                index: f.slot,
                timeout: APPLY_TIMEOUT,
            };
            match hidpp::apply_lighting(
                &mut dev,
                lighting.feature,
                lighting.index,
                &lighting.zones,
                &req,
            ) {
                Ok(what) => {
                    done(key, req);
                    lines.push(format!("{} ({kind}, direct): {what}", f.name));
                }
                Err(e) => lines.push(format!(
                    "{} ({kind}, direct): couldn't set lighting ({e})",
                    f.name
                )),
            }
        }
    }
    lines
}

/// What FreeTheInput wants a mouse's DPI and polling rate to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpiRequest {
    /// False: leave the mouse on its built-in profile.
    pub takeover: bool,
    pub dpi: u32,
    pub rate_hz: u32,
}

/// Sends DPI and polling rate to Logitech mice. Only when `takeover` is on:
/// the mouse is switched from its built-in profile to computer control.
/// Turning takeover off hands control back to the built-in profile.
pub fn apply_dpi(
    found: &[Found],
    req: DpiRequest,
    sent: &Mutex<HashMap<String, DpiRequest>>,
) -> Vec<String> {
    let mut lines = Vec::new();
    let targets: Vec<&Found> = found
        .iter()
        .filter(|f| f.is_mouse() && f.dpi.is_some())
        .collect();
    if targets.is_empty() {
        return lines;
    }
    let api = match api() {
        Ok(api) => api,
        Err(e) => return vec![format!("Logitech: {e}")],
    };
    for f in targets {
        let Some(caps) = &f.dpi else { continue };
        let key = format!("{}:dpi", f.key());
        let before = sent.lock().ok().and_then(|m| m.get(&key).copied());
        if before == Some(req) {
            continue;
        }
        let mut t = match api.open_path(&f.path) {
            Ok(d) => HidTransport(d),
            Err(e) => {
                lines.push(format!("{}: couldn't open it ({e})", f.name));
                continue;
            }
        };
        let mut dev = HidppDevice {
            transport: &mut t,
            index: f.slot,
            timeout: APPLY_TIMEOUT,
        };
        let result = if req.takeover {
            take_over_dpi(&mut dev, caps, req)
        } else if before.is_some_and(|b| b.takeover) {
            // We had taken over: give control back to the built-in profile.
            match caps.profiles {
                Some(p) => dev
                    .set_onboard_mode(p, hidpp::ONBOARD_MODE)
                    .map(|_| "back on its built-in profile".to_string()),
                None => Ok("left as it is".to_string()),
            }
        } else {
            Ok(String::new())
        };
        match result {
            Ok(what) => {
                if let Ok(mut m) = sent.lock() {
                    m.insert(key, req);
                }
                if !what.is_empty() {
                    lines.push(format!("{} (mouse, direct): {what}", f.name));
                }
            }
            Err(e) => lines.push(format!(
                "{} (mouse, direct): couldn't set DPI ({e})",
                f.name
            )),
        }
    }
    lines
}

fn take_over_dpi(
    dev: &mut HidppDevice,
    caps: &DpiCaps,
    req: DpiRequest,
) -> Result<String, hidpp::Error> {
    if let Some(p) = caps.profiles {
        if dev.onboard_mode(p)? != hidpp::HOST_MODE {
            dev.set_onboard_mode(p, hidpp::HOST_MODE)?;
        }
    }
    let dpi = caps.range.snap(req.dpi);
    dev.set_dpi(caps.index, dpi)?;
    let mut what = format!("{dpi} DPI");
    if let Some((rate_index, rates)) = &caps.rate {
        match hidpp::hz_to_ms(req.rate_hz) {
            Some(ms) if rates.contains(&req.rate_hz) => {
                dev.set_report_rate_ms(*rate_index, ms)?;
                what.push_str(&format!(", {} Hz", req.rate_hz));
            }
            _ => what.push_str(&format!(" ({} Hz isn't supported)", req.rate_hz)),
        }
    }
    Ok(what)
}

/// Listens for wireless devices waking up (or being switched on) and calls
/// `on_wake`. Receivers are asked to send these notices; the listener just
/// waits for them, re-checking which receivers are plugged in every 10 s.
pub fn spawn_wake_listener(on_wake: impl Fn() + Send + 'static) {
    let _ = thread::Builder::new()
        .name("logitech-wake".into())
        .spawn(move || {
            let mut receivers: Vec<HidDevice> = Vec::new();
            let mut checked = Instant::now() - Duration::from_secs(60);
            loop {
                if checked.elapsed() > Duration::from_secs(10) {
                    receivers = open_notification_interfaces();
                    checked = Instant::now();
                }
                if receivers.is_empty() {
                    thread::sleep(Duration::from_secs(3));
                    continue;
                }
                let mut woke = false;
                for r in &receivers {
                    let mut buf = [0u8; 64];
                    if let Ok(n) = r.read_timeout(&mut buf, 250) {
                        if n > 0 && hidpp::woke_up_slot(&buf[..n]).is_some() {
                            woke = true;
                        }
                    }
                }
                if woke {
                    // Give the device a moment to settle before talking to it.
                    thread::sleep(Duration::from_millis(800));
                    on_wake();
                }
            }
        });
}

/// Opens each receiver's notification interface and turns on its
/// "device connected" notices.
fn open_notification_interfaces() -> Vec<HidDevice> {
    let Ok(mut api) = api() else {
        return Vec::new();
    };
    if api.refresh_devices().is_err() {
        return Vec::new();
    }
    let mut seen = BTreeSet::new();
    let paths: Vec<CString> = api
        .device_list()
        .filter(|i| {
            i.vendor_id() == VENDOR_ID
                && i.usage_page() == HIDPP_USAGE_PAGE
                && i.usage() == HIDPP_SHORT_USAGE
                && RECEIVER_IDS.contains(&i.product_id())
        })
        .map(|i| i.path().to_owned())
        .filter(|p| seen.insert(p.clone()))
        .collect();
    let mut out = Vec::new();
    for path in paths {
        if let Ok(dev) = api.open_path(&path) {
            let mut t = HidTransport(dev);
            let _ = hidpp::enable_wireless_notifications(&mut t, PROBE_TIMEOUT);
            out.push(t.0);
        }
    }
    out
}

/// A detailed report of every Logitech interface and device, for finding
/// out why something doesn't work. Safe: it only reads.
pub fn diagnostics() -> String {
    let mut out = String::new();
    let mut api = match api() {
        Ok(api) => api,
        Err(e) => return e,
    };
    if let Err(e) = api.refresh_devices() {
        return format!("Couldn't list USB devices: {e}");
    }
    let _ = writeln!(
        out,
        "FreeTheInput {} · Logitech diagnostics",
        env!("CARGO_PKG_VERSION")
    );
    let _ = writeln!(
        out,
        "OS: {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let _ = writeln!(out, "\nLogitech HID interfaces:");
    let mut any = false;
    for info in api.device_list().filter(|i| i.vendor_id() == VENDOR_ID) {
        any = true;
        let _ = writeln!(
            out,
            "  {:04x}:{:04x} if{} usage {:04x}:{:04x}  {}",
            info.vendor_id(),
            info.product_id(),
            info.interface_number(),
            info.usage_page(),
            info.usage(),
            info.product_string().unwrap_or("?"),
        );
    }
    if !any {
        let _ = writeln!(out, "  (none)");
    }

    for iface in interfaces(&api) {
        let _ = writeln!(
            out,
            "\n{} [{:04x}] {}",
            iface.product,
            iface.product_id,
            if iface.receiver { "receiver" } else { "direct" }
        );
        let dev = match api.open_path(&iface.path) {
            Ok(d) => d,
            Err(e) => {
                let _ = writeln!(out, "  couldn't open: {e}");
                if cfg!(target_os = "linux") {
                    let _ = writeln!(
                        out,
                        "  (on Linux this usually means a missing udev rule; see the README)"
                    );
                }
                continue;
            }
        };
        let mut t = HidTransport(dev);
        let slots: Vec<u8> = if iface.receiver {
            (1..=6).collect()
        } else {
            vec![hidpp::DIRECT]
        };
        for slot in slots {
            describe_slot(&mut out, &mut t, slot);
        }
    }
    out
}

fn describe_slot(out: &mut String, t: &mut HidTransport, slot: u8) {
    let mut dev = HidppDevice {
        transport: t,
        index: slot,
        timeout: PROBE_TIMEOUT,
    };
    let label = if slot == hidpp::DIRECT {
        "device".to_string()
    } else {
        format!("slot {slot}")
    };
    let (major, minor) = match dev.protocol_version() {
        Ok(v) => v,
        Err(e) => {
            let _ = writeln!(out, "  {label}: {e}");
            return;
        }
    };
    let _ = writeln!(out, "  {label}: HID++ {major}.{minor}");
    if major < 2 {
        return;
    }
    if let Ok(Some(i)) = dev.feature_index(feature::DEVICE_NAME) {
        let name = dev.name(i).unwrap_or_else(|e| format!("({e})"));
        let kind = dev.kind(i).map(hidpp::kind_name).unwrap_or("?");
        let _ = writeln!(out, "    name: {name} ({kind})");
    }
    match dev.features() {
        Ok(features) => {
            let _ = writeln!(out, "    features:");
            for f in &features {
                let _ = writeln!(
                    out,
                    "      [{:2}] {:04x} v{} {}",
                    f.index,
                    f.id,
                    f.version,
                    hidpp::feature_name(f.id)
                );
            }
        }
        Err(e) => {
            let _ = writeln!(out, "    features: {e}");
        }
    }
    if let Ok(Some(led)) = dev.feature_index(feature::COLOR_LED_EFFECTS) {
        match dev.led_zones(led) {
            Ok(zones) => {
                for z in zones {
                    let effects: Vec<String> = z
                        .effects
                        .iter()
                        .map(|e| format!("{}={:#04x} {}", e.index, e.id, hidpp::effect_name(e.id)))
                        .collect();
                    let _ = writeln!(
                        out,
                        "    LED zone {} ({}): {}",
                        z.index,
                        hidpp::zone_name(z.location),
                        effects.join(", ")
                    );
                }
            }
            Err(e) => {
                let _ = writeln!(out, "    LED zones: {e}");
            }
        }
    }
    if let Ok(Some(rgb)) = dev.feature_index(feature::RGB_EFFECTS) {
        match dev.rgb_clusters(rgb) {
            Ok(clusters) => {
                for c in clusters {
                    let effects: Vec<String> = c
                        .effects
                        .iter()
                        .map(|e| format!("{}={:#04x} {}", e.index, e.id, hidpp::effect_name(e.id)))
                        .collect();
                    let _ = writeln!(
                        out,
                        "    RGB cluster {} ({}): {}",
                        c.index,
                        hidpp::zone_name(c.location),
                        effects.join(", ")
                    );
                }
            }
            Err(e) => {
                let _ = writeln!(out, "    RGB clusters: {e}");
            }
        }
    }
    if let Ok(Some(dpi)) = dev.feature_index(feature::ADJUSTABLE_DPI) {
        match (dev.dpi_range(dpi), dev.dpi(dpi)) {
            (Ok(r), Ok(now)) => {
                let range = if r.values.is_empty() {
                    format!("{}–{} in steps of {}", r.min, r.max, r.step)
                } else {
                    format!("{:?}", r.values)
                };
                let _ = writeln!(out, "    DPI: now {now}, supports {range}");
            }
            (Err(e), _) | (_, Err(e)) => {
                let _ = writeln!(out, "    DPI: {e}");
            }
        }
    }
    if let Ok(Some(rate)) = dev.feature_index(feature::REPORT_RATE) {
        let rates = dev
            .report_rates(rate)
            .map(|r| format!("{r:?} Hz"))
            .unwrap_or_else(|e| e.to_string());
        let now = dev
            .report_rate_ms(rate)
            .map(|ms| format!("{} Hz", 1000 / (ms.max(1) as u32)))
            .unwrap_or_else(|e| e.to_string());
        let _ = writeln!(out, "    Polling rate: now {now}, supports {rates}");
    }
    if let Ok(Some(p)) = dev.feature_index(feature::ONBOARD_PROFILES) {
        let mode = match dev.onboard_mode(p) {
            Ok(hidpp::ONBOARD_MODE) => "built-in profile (onboard)".to_string(),
            Ok(hidpp::HOST_MODE) => "computer control (host)".to_string(),
            Ok(m) => format!("mode {m}"),
            Err(e) => e.to_string(),
        };
        let _ = writeln!(out, "    Profile mode: {mode}");
    }
    for (id, what) in [
        (
            feature::RGB_EFFECTS,
            "RGB effects (0x8071): used for mice; keyboards stay with OpenRGB for now",
        ),
        (
            feature::PER_KEY_LIGHTING_V2,
            "Per-key lighting (0x8081): not supported yet",
        ),
        (
            feature::ONBOARD_PROFILES,
            "Onboard profiles (0x8100): present",
        ),
        (
            feature::ADJUSTABLE_DPI,
            "Adjustable DPI (0x2201): present, for step 2",
        ),
        (
            feature::EXTENDED_DPI,
            "Extended DPI (0x2202): present, for step 2",
        ),
        (
            feature::REPORT_RATE,
            "Report rate (0x8060): present, for step 2",
        ),
        (
            feature::EXTENDED_REPORT_RATE,
            "Extended report rate (0x8061): present, for step 2",
        ),
        (
            feature::REPROG_CONTROLS_V4,
            "Reprogrammable buttons (0x1B04): present, for step 3",
        ),
    ] {
        if let Ok(Some(_)) = dev.feature_index(id) {
            let _ = writeln!(out, "    note: {what}");
        }
    }
}

/// "g903" from "G903 LIGHTSPEED Wireless Gaming Mouse" or "Logitech G903
/// HERO". Used so the same device isn't controlled twice (directly and
/// through OpenRGB).
pub fn model_token(name: &str) -> Option<String> {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .map(|w| w.to_ascii_lowercase())
        .find(|w| w.len() >= 3 && w.starts_with('g') && w[1..].chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_tokens_match_across_naming_styles() {
        assert_eq!(
            model_token("G903 LIGHTSPEED Wireless Gaming Mouse").as_deref(),
            Some("g903")
        );
        assert_eq!(
            model_token("Logitech G903 HERO Wireless Gaming Mouse (wired)").as_deref(),
            Some("g903")
        );
        assert_eq!(model_token("G915 X").as_deref(), Some("g915"));
        assert_eq!(model_token("MX Master 3S"), None);
        assert_eq!(model_token("Gaming Mouse"), None);
    }

    #[test]
    fn kinds_route_to_mouse_or_keyboard_lighting() {
        let mut f = Found {
            path: CString::new("x").unwrap(),
            product_id: 0xC539,
            slot: 1,
            name: "G903".into(),
            kind: 3,
            via_receiver: true,
            lighting: None,
            dpi: None,
        };
        assert!(f.is_mouse() && !f.is_keyboard());
        f.kind = 0;
        assert!(f.is_keyboard() && !f.is_mouse());
        assert_eq!(f.key(), "logitech:x:1");
    }
}
