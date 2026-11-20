//! Logitech mice and keyboards reached directly over USB, wired or through
//! a wireless receiver, using HID++ (see hidpp.rs). This is what makes
//! wireless lighting work where OpenRGB only supports a cable.

use std::collections::BTreeSet;
use std::ffi::CString;
use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

use crate::hidpp::{self, feature, Device as HidppDevice, LedFeature, LedZone, Transport};
use crate::openrgb::LightingRequest;

pub const VENDOR_ID: u16 = 0x046D;
const HIDPP_USAGE_PAGE: u16 = 0xFF00;
const HIDPP_LONG_USAGE: u16 = 0x0002;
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
    /// Which lighting feature it has, and where it lives.
    pub led: LedFeature,
    pub led_index: u8,
    pub zones: Vec<LedZone>,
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
            "Found {} Logitech receiver/device(s), but nothing with lighting FreeTheInput supports yet.",
            ifaces.len()
        ),
        n => format!("Connected · {n} Logitech device(s) with lighting"),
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
    let (led, led_index, zones) = if let Some(i) = dev.feature_index(feature::COLOR_LED_EFFECTS)? {
        (LedFeature::ColorLedEffects, i, dev.led_zones(i)?)
    } else if let (true, Some(i)) = (is_mouse, dev.feature_index(feature::RGB_EFFECTS)?) {
        // RGB Effects is only used for mice for now: keyboards such as the
        // G915 X are known to refuse it, and work through OpenRGB instead.
        let events = if dev.feature_index(feature::KEYBOARD_LAYOUT)?.is_some() {
            7
        } else {
            5
        };
        (LedFeature::RgbEffects { events }, i, dev.rgb_clusters(i)?)
    } else {
        return Ok(None);
    };
    if zones.is_empty() {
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
        led,
        led_index,
        zones,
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
            match hidpp::apply_lighting(&mut dev, f.led, f.led_index, &f.zones, &req) {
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
            led: LedFeature::RgbEffects { events: 5 },
            led_index: 4,
            zones: Vec::new(),
        };
        assert!(f.is_mouse() && !f.is_keyboard());
        f.kind = 0;
        assert!(f.is_keyboard() && !f.is_mouse());
        assert_eq!(f.key(), "logitech:x:1");
    }
}
