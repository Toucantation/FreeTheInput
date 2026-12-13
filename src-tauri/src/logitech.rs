//! Logitech mice and keyboards reached directly over USB, wired or through
//! a wireless receiver, using HID++ (see hidpp.rs). This is what makes
//! wireless lighting work where OpenRGB only supports a cable.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::ffi::CString;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

use crate::hidpp::{
    self, feature, Device as HidppDevice, DpiRange, LedFeature, LedZone, Transport,
};
use crate::openrgb::{LightingRequest, Look};
use crate::reactive;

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
pub(crate) fn api() -> Result<std::sync::MutexGuard<'static, HidApi>, String> {
    static API: OnceLock<Result<Mutex<HidApi>, String>> = OnceLock::new();
    match API.get_or_init(|| HidApi::new().map(Mutex::new).map_err(|e| e.to_string())) {
        Ok(m) => m
            .lock()
            .map_err(|_| "Internal error: USB access is locked.".to_string()),
        Err(e) => Err(format!("Couldn't start USB access: {e}")),
    }
}

pub struct HidTransport(HidDevice);

/// Opens a device's interface for talking HID++ to it (reactive lighting).
pub fn open_transport(path: &CString) -> Option<HidTransport> {
    api().ok()?.open_path(path).ok().map(HidTransport)
}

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

/// Whether a Logitech product is one of its wireless receivers (whose mice
/// and keyboards are found through it).
pub fn is_receiver(product_id: u16, name: &str) -> bool {
    RECEIVER_IDS.contains(&product_id) || name.to_ascii_lowercase().contains("receiver")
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

/// Every Corsair Commander plugged in, and what it reports (corsair.rs).
/// Read at most every 1.5 seconds; nothing is opened while iCUE runs.
/// The Commanders' status. `force` reads them again even if they were
/// read a moment ago (the Cooling page's Refresh button).
pub fn corsair_commanders(force: bool) -> Vec<crate::corsair::Commander> {
    use std::time::{Duration, Instant};
    type Cached = Option<(Instant, Vec<crate::corsair::Commander>)>;
    static LAST: OnceLock<Mutex<Cached>> = OnceLock::new();
    let last = LAST.get_or_init(|| Mutex::new(None));
    if let Ok(l) = last.lock() {
        if let Some((at, list)) = &*l {
            // A Commander that has to be woken to be read blinks its lights
            // each time: read those every 30 s instead of every 1.5 s.
            let every = if list.iter().any(|c| c.woke) {
                Duration::from_secs(30)
            } else {
                Duration::from_millis(1500)
            };
            if !force && at.elapsed() < every {
                return list.clone();
            }
        }
    }
    let list = match api() {
        Ok(mut api) => {
            if api.refresh_devices().is_err() {
                return Vec::new();
            }
            read_commanders(&api)
        }
        Err(_) => Vec::new(),
    };
    if let Ok(mut l) = last.lock() {
        *l = Some((Instant::now(), list.clone()));
    }
    list
}

/// For the diagnostics: how each Corsair HID part says it wants to be
/// talked to (its report lengths), and, on Windows, every part of the
/// Corsair USB devices with the driver Windows uses for it (a part with no
/// HID driver can't be reached through HID).
fn corsair_details(api: &HidApi, out: &mut String) {
    use std::fmt::Write as _;
    let parts: Vec<(CString, String)> = api
        .device_list()
        .filter(|i| i.vendor_id() == crate::corsair::VENDOR_ID)
        .map(|i| {
            (
                i.path().to_owned(),
                format!(
                    "1b1c:{:04x} if{} usage {:04x}:{:04x}",
                    i.product_id(),
                    i.interface_number(),
                    i.usage_page(),
                    i.usage()
                ),
            )
        })
        .collect();
    if parts.is_empty() {
        return;
    }
    let _ = writeln!(out, "\nCorsair HID parts in detail:");
    for (path, name) in parts {
        let _ = writeln!(out, "  {name}");
        match api.open_path(&path) {
            Ok(dev) => {
                let mut desc = [0u8; 4096];
                match dev.get_report_descriptor(&mut desc) {
                    Ok(n) => {
                        let lens: Vec<String> = crate::corsair::report_lengths(&desc[..n])
                            .iter()
                            .map(|r| format!("{} id {} = {} bytes", r.kind, r.id, r.bytes))
                            .collect();
                        let _ = writeln!(
                            out,
                            "    reports: {}",
                            if lens.is_empty() {
                                "none declared".to_string()
                            } else {
                                lens.join(", ")
                            }
                        );
                        let _ = writeln!(
                            out,
                            "    descriptor ({n} bytes): {}",
                            hidpp::hex(&desc[..n])
                        );
                    }
                    Err(e) => {
                        let _ = writeln!(out, "    couldn't read its descriptor ({e})");
                    }
                }
            }
            Err(e) => {
                let _ = writeln!(out, "    couldn't open it ({e})");
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Every Corsair device node with its problem code (Windows' own
        // numbers: 10 = can't start, 43 = stopped, 28 = no driver), and
        // any filter drivers on the nodes or the HID/USB classes, which is
        // where leftovers of other software would sit.
        let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
Get-CimInstance Win32_PnPEntity -Filter "DeviceID LIKE '%VID_1B1C%'" | ForEach-Object {
  $id = $_.DeviceID
  $f = (Get-PnpDeviceProperty -InstanceId $id -KeyName DEVPKEY_Device_UpperFilters, DEVPKEY_Device_LowerFilters | Where-Object { $_.Data } | ForEach-Object { $_.KeyName.Split('_')[-1] + '=' + ($_.Data -join ',') }) -join ' '
  '{0} | {1} | driver {2} | code {3} {4}' -f $id, $_.Name, $_.Service, $_.ConfigManagerErrorCode, $f
}
foreach ($c in @(@('HID class', '{745a17a0-74d3-11d0-b6fe-00a0c91efb8b}'), @('USB class', '{36fc9e60-c465-11cf-8056-444553540000}'))) {
  $k = Get-ItemProperty ('HKLM:\SYSTEM\CurrentControlSet\Control\Class\' + $c[1])
  '{0} filters: upper={1} lower={2}' -f $c[0], ($k.UpperFilters -join ','), ($k.LowerFilters -join ',')
}
"#;
        match std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(o) => {
                let _ = writeln!(
                    out,
                    "  Corsair USB parts in Windows (instance | name | driver | problem code, 0 = fine | filters):"
                );
                for line in String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                {
                    let _ = writeln!(out, "    {}", line.trim());
                }
            }
            Err(e) => {
                let _ = writeln!(out, "  couldn't list the Corsair USB parts ({e})");
            }
        }
    }
}

/// A Corsair Commander's command part, found over HID.
pub struct CorsairPart {
    pub path: CString,
    pub product_id: u16,
    pub name: &'static str,
    pub has_pump: bool,
    /// Tells two of the same model apart (USB serial number, or the HID
    /// path if there's none), e.g. "0c2a:130D2050…".
    pub key: String,
}

/// Every Corsair Commander's command part.
pub fn corsair_parts(api: &HidApi) -> Vec<CorsairPart> {
    api.device_list()
        .filter(|i| {
            i.vendor_id() == crate::corsair::VENDOR_ID
                && crate::corsair::is_control_part(i.interface_number(), i.usage_page(), i.usage())
        })
        .filter_map(|i| {
            let (name, has_pump) = crate::corsair::model(i.product_id())?;
            let id = i
                .serial_number()
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|| i.path().to_string_lossy().into_owned());
            Some(CorsairPart {
                path: i.path().to_owned(),
                product_id: i.product_id(),
                name,
                has_pump,
                key: format!("{:04x}:{id}", i.product_id()),
            })
        })
        .collect()
}

/// Whether a Corsair Commander is plugged in (its command part, or a part
/// of one Windows has switched off). Only looks at the device list, so the
/// Commanders aren't touched (nothing blinks).
pub fn corsair_present() -> bool {
    if crate::corsair_live::running() {
        return true;
    }
    let Ok(mut api) = api() else { return false };
    let _ = api.refresh_devices();
    let found = api.device_list().any(|i| {
        i.vendor_id() == crate::corsair::VENDOR_ID
            && crate::corsair::model(i.product_id()).is_some()
    });
    found
}

/// One conversation with the Commanders at a time (reading, setting fans).
pub fn corsair_lock() -> std::sync::MutexGuard<'static, ()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    let l = L.get_or_init(|| Mutex::new(()));
    l.lock().unwrap_or_else(|e| e.into_inner())
}

fn read_commanders(api: &HidApi) -> Vec<crate::corsair::Commander> {
    // While FreeTheInput runs the Commanders, they're read every second
    // already: those readings, without touching them.
    if let Some(list) = crate::corsair_live::status() {
        return list;
    }
    let _io = corsair_lock();
    let found = corsair_parts(api);
    // A known Commander whose only visible part takes no commands: its
    // control part is switched off in Windows (Device Manager).
    let mut unreachable: Vec<(u16, &'static str)> = Vec::new();
    for i in api.device_list() {
        if i.vendor_id() != crate::corsair::VENDOR_ID {
            continue;
        }
        if let Some((name, _)) = crate::corsair::model(i.product_id()) {
            let pid = i.product_id();
            if !found.iter().any(|f| f.product_id == pid) && !unreachable.iter().any(|u| u.0 == pid)
            {
                unreachable.push((pid, name));
            }
        }
    }
    let mut out: Vec<crate::corsair::Commander> = unreachable
        .into_iter()
        .map(|(pid, name)| crate::corsair::Commander {
            name: name.into(),
            product_id: pid,
            error: Some(crate::corsair::CONTROL_PART_OFF.into()),
            ..Default::default()
        })
        .collect();
    if found.is_empty() {
        return out;
    }
    let icue = crate::corsair::icue_running();
    out.extend(found.into_iter().map(|part| {
        let mut c = if icue {
            crate::corsair::Commander {
                name: part.name.into(),
                product_id: part.product_id,
                error: Some("iCUE is running. Close iCUE (from its tray icon) so FreeTheInput can read this controller.".into()),
                ..Default::default()
            }
        } else {
            match api.open_path(&part.path) {
                Ok(mut dev) => {
                    // Whether this one needed waking last time (then it's
                    // woken straight away, not tried asleep first).
                    static WAKE: OnceLock<Mutex<std::collections::HashMap<String, bool>>> =
                        OnceLock::new();
                    let wake = WAKE.get_or_init(|| Mutex::new(Default::default()));
                    let first = wake
                        .lock()
                        .ok()
                        .and_then(|w| w.get(&part.key).copied())
                        .unwrap_or(false);
                    let c = crate::corsair::read_status(
                        &mut dev,
                        part.name,
                        part.product_id,
                        part.has_pump,
                        first,
                    );
                    if c.error.is_none() {
                        if let Ok(mut w) = wake.lock() {
                            w.insert(part.key.clone(), c.woke);
                        }
                    }
                    c
                }
                Err(e) => crate::corsair::Commander {
                    name: part.name.into(),
                    product_id: part.product_id,
                    error: Some(format!("Couldn't open it: {e}")),
                    ..Default::default()
                },
            }
        };
        c.key = part.key;
        c
    }));
    out
}

/// Every keyboard and mouse collection the system lists, any make (see
/// inputs.rs). Only lists them; nothing is opened.
pub fn hid_inputs() -> Vec<crate::inputs::Collection> {
    let Ok(mut api) = api() else {
        return Vec::new();
    };
    if api.refresh_devices().is_err() {
        return Vec::new();
    }
    // Razer BlackWidow M1–M5 send nothing until switched on (razer.rs).
    crate::razer::enable_macro_keys(&api);
    input_collections(&api)
}

fn input_collections(api: &HidApi) -> Vec<crate::inputs::Collection> {
    api.device_list()
        .filter_map(|i| {
            let kind = crate::inputs::kind_of(i.usage_page(), i.usage())?;
            Some(crate::inputs::Collection {
                vendor_id: i.vendor_id(),
                product_id: i.product_id(),
                kind,
                product: i.product_string().unwrap_or("").to_string(),
                manufacturer: i.manufacturer_string().unwrap_or("").to_string(),
                bus: match i.bus_type() {
                    hidapi::BusType::Usb => crate::inputs::Bus::Usb,
                    hidapi::BusType::Bluetooth => crate::inputs::Bus::Bluetooth,
                    _ => crate::inputs::Bus::Other,
                },
                interface: i.interface_number(),
            })
        })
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
    /// Button spy (0x8110), for mice with built-in profiles.
    pub buttons: Option<ButtonCaps>,
    /// Wireless status feature (0x1D4B): says when the device reconnects.
    pub status_index: Option<u8>,
    /// RGB Effects (0x8071), on any device: used to keep its lights on even
    /// when its colors come from elsewhere (OpenRGB).
    pub rgb_index: Option<u8>,
    /// G-keys on keyboards.
    pub gkeys: Option<GkeyCaps>,
    /// Per-key lighting (0x8081) on keyboards: feature index and the zones
    /// it has. Used for reactive lighting.
    pub per_key: Option<(u8, Vec<u8>)>,
    /// Battery feature and its index, on wireless devices.
    pub battery: Option<(hidpp::BatteryFeature, u8)>,
}

/// How a keyboard reports its G-keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GkeyKind {
    /// G-key feature 0x8010 (G915, G815…): switched to software, reports a
    /// bit mask.
    Mask,
    /// 0x1B05 on newer keyboards (G915 X): reports key numbers once G HUB
    /// has set the keys to a software action; nothing to switch.
    KeyIds,
}

/// A keyboard's G-keys: feature index, how many, and how they're reported.
#[derive(Debug, Clone, Copy)]
pub struct GkeyCaps {
    pub index: u8,
    pub count: u8,
    pub kind: GkeyKind,
}

/// A mouse's button spy: its feature index and number of buttons.
#[derive(Debug, Clone, Copy)]
pub struct ButtonCaps {
    pub index: u8,
    pub count: u8,
}

/// The id profiles use for the button in `slot` (G HUB numbers them G1,
/// G2, ... in the same order).
pub fn button_id(slot: u8) -> String {
    match slot {
        0 => "left".into(),
        1 => "right".into(),
        2 => "middle".into(),
        3 => "side_back".into(),
        4 => "side_front".into(),
        n => format!("g{}", n + 1),
    }
}

pub fn button_label(slot: u8) -> String {
    match slot {
        0 => "Left button".into(),
        1 => "Right button".into(),
        2 => "Wheel click".into(),
        3 => "G4 · Side button – back".into(),
        4 => "G5 · Side button – front".into(),
        n => format!("G{}", n + 1),
    }
}

fn slot_of(id: &str, count: u8) -> Option<u8> {
    (0..count).find(|s| button_id(*s) == id)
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
    /// Receivers (by product id) with a paired device that didn't answer
    /// the last check.
    asleep: Vec<u16>,
}

impl Cache {
    /// Devices found by the last check, without asking them again.
    pub fn found(&self) -> Vec<Found> {
        self.found.clone()
    }

    /// Receivers (by product id) where a paired device didn't answer the
    /// last check, most likely because it's asleep.
    pub fn asleep(&self) -> Vec<u16> {
        self.asleep.clone()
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
        let (found, status, asleep) = probe();
        c.found = found;
        c.status = status;
        c.sleeping_slots = !asleep.is_empty();
        c.asleep = asleep;
        c.paths = paths;
        c.probed_at = Some(Instant::now());
    }
    (c.found.clone(), c.status.clone())
}

/// Asks every Logitech receiver and device what it is. Also returns the
/// receivers (by product id) with a paired device that didn't answer.
fn probe() -> (Vec<Found>, String, Vec<u16>) {
    let mut api = match api() {
        Ok(api) => api,
        Err(e) => return (Vec::new(), e, Vec::new()),
    };
    if let Err(e) = api.refresh_devices() {
        return (
            Vec::new(),
            format!("Couldn't list USB devices: {e}"),
            Vec::new(),
        );
    }
    let ifaces = interfaces(&api);
    if ifaces.is_empty() {
        return (
            Vec::new(),
            "No Logitech receivers or devices found.".into(),
            Vec::new(),
        );
    }
    let mut found = Vec::new();
    let mut problems = Vec::new();
    let mut asleep: Vec<u16> = Vec::new();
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
                Err(hidpp::Error::Timeout) if iface.receiver => {
                    if !asleep.contains(&iface.product_id) {
                        asleep.push(iface.product_id);
                    }
                }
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
    if !asleep.is_empty() && lit == 0 {
        status.push_str(" A wireless device may be asleep: move it, then click Refresh.");
    }
    if !problems.is_empty() {
        status.push_str(&format!(" Problems: {}.", problems.join("; ")));
    }
    (found, status, asleep)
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
    } else if let (true, Some(i)) = (
        is_mouse || kind == 0,
        dev.feature_index(feature::RGB_EFFECTS)?,
    ) {
        // Mice and keyboards (the G915 X shows fixed colors and effects
        // this way once software has control). Events 5, as G HUB uses on
        // both the G903 and the G915 X.
        Some((
            LedFeature::RgbEffects { events: 5 },
            i,
            dev.rgb_clusters(i)?,
        ))
    } else {
        None
    }
    .filter(|(_, _, zones)| !zones.is_empty())
    .map(|(feature, index, zones)| LightingCaps {
        feature,
        index,
        zones,
    });

    let status_index = dev.feature_index(feature::WIRELESS_STATUS)?;
    let rgb_index = dev.feature_index(feature::RGB_EFFECTS)?;
    let gkeys = match dev.feature_index(feature::GKEYS)? {
        Some(i) if !is_mouse => match dev.gkey_count(i) {
            Ok(n) if n > 0 => Some(GkeyCaps {
                index: i,
                count: n.min(32),
                kind: GkeyKind::Mask,
            }),
            _ => None,
        },
        _ => None,
    };
    let gkeys = match (gkeys, kind) {
        (None, 0) => dev
            .feature_index(feature::REPROG_CONTROLS_V5)?
            .map(|index| GkeyCaps {
                index,
                count: hidpp::KEY_ID_GKEY_COUNT,
                kind: GkeyKind::KeyIds,
            }),
        (g, _) => g,
    };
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

    // Buttons can only be taken over in host mode, so only mice with
    // built-in profiles (which have host mode) qualify.
    let buttons = match (&dpi, dev.feature_index(feature::MOUSE_BUTTON_SPY)?) {
        (
            Some(DpiCaps {
                profiles: Some(_), ..
            }),
            Some(index),
        ) => match dev.spy_count(index)? {
            0 => None,
            count => Some(ButtonCaps {
                index,
                count: count.min(16),
            }),
        },
        _ => None,
    };

    let per_key = match (kind, dev.feature_index(feature::PER_KEY_LIGHTING_V2)?) {
        (0, Some(index)) => match dev.per_key_zones(index) {
            Ok(zones) if !zones.is_empty() => Some((index, zones)),
            _ => None,
        },
        _ => None,
    };

    if lighting.is_none() && dpi.is_none() && rgb_index.is_none() && gkeys.is_none() {
        return Ok(None);
    }
    let battery = if let Some(i) = dev.feature_index(feature::UNIFIED_BATTERY)? {
        Some((hidpp::BatteryFeature::Unified, i))
    } else if let Some(i) = dev.feature_index(feature::BATTERY_STATUS)? {
        Some((hidpp::BatteryFeature::Status, i))
    } else {
        dev.feature_index(feature::BATTERY_VOLTAGE)?
            .map(|i| (hidpp::BatteryFeature::Voltage, i))
    };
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
        buttons,
        status_index,
        rgb_index,
        gkeys,
        per_key,
        battery,
    }))
}

/// The last battery reading of each device (by key).
fn batteries() -> &'static Mutex<HashMap<String, hidpp::Battery>> {
    static B: OnceLock<Mutex<HashMap<String, hidpp::Battery>>> = OnceLock::new();
    B.get_or_init(|| Mutex::new(HashMap::new()))
}

/// A device's last battery reading, if it has a battery.
pub fn battery_of(key: &str) -> Option<hidpp::Battery> {
    batteries().lock().ok().and_then(|b| b.get(key).copied())
}

/// Reads the battery of every found device that has one. A device that
/// doesn't answer (asleep, switched off) keeps its last reading. Returns
/// whether any reading changed.
pub fn read_batteries(found: &[Found]) -> bool {
    let with_battery: Vec<&Found> = found.iter().filter(|f| f.battery.is_some()).collect();
    if with_battery.is_empty() {
        return false;
    }
    let mut readings = Vec::new();
    {
        let Ok(api) = api() else { return false };
        for f in with_battery {
            let Some((feature, index)) = f.battery else {
                continue;
            };
            let Ok(d) = api.open_path(&f.path) else {
                continue;
            };
            let mut t = HidTransport(d);
            let mut dev = HidppDevice {
                transport: &mut t,
                index: f.slot,
                timeout: PROBE_TIMEOUT,
            };
            if let Ok(b) = dev.battery(feature, index) {
                readings.push((f.key(), b));
            }
        }
    }
    let Ok(mut known) = batteries().lock() else {
        return false;
    };
    let mut changed = false;
    for (key, b) in readings {
        if known.insert(key, b) != Some(b) {
            changed = true;
        }
    }
    changed
}

/// What "keep lights on" last set on each device (key → on).
fn lights_set() -> &'static Mutex<HashMap<String, bool>> {
    static S: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Devices whose lights are kept on: (path, slot, RGB Effects index).
fn lights_targets() -> &'static Mutex<Vec<(CString, u8, u8)>> {
    static T: OnceLock<Mutex<Vec<(CString, u8, u8)>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(Vec::new()))
}

/// Forgets what "keep lights on" set, so it's set again (after a wake).
pub fn forget_lights_on() {
    if let Ok(mut s) = lights_set().lock() {
        s.clear();
    }
}

/// Takes (or gives back) the power modes of a device's lights and, when
/// taking them, sets full lighting. Keeps the other control flags as they
/// are, so lighting set by OpenRGB isn't disturbed.
fn set_lights_on(dev: &mut HidppDevice, rgb: u8, on: bool) -> Result<(), hidpp::Error> {
    let (control, events) = dev.rgb_sw_control(rgb)?;
    let want = if on {
        control | hidpp::RGB_POWER_MODES
    } else {
        control & !hidpp::RGB_POWER_MODES
    };
    if want != control {
        dev.set_rgb_sw_control(rgb, want, events)?;
    }
    if on {
        dev.set_rgb_power_mode(rgb, hidpp::RGB_FULL)?;
    }
    Ok(())
}

/// "Keep lights on": stops Logitech mice and keyboards from dimming and
/// turning their lights off when idle (or hands that back to them).
pub fn keep_lights_on(found: &[Found], on: bool) -> Vec<String> {
    hidpp::KEEP_LIGHTS_ON.store(on, Ordering::SeqCst);
    let targets: Vec<&Found> = found.iter().filter(|f| f.rgb_index.is_some()).collect();
    if let Ok(mut t) = lights_targets().lock() {
        *t = if on {
            targets
                .iter()
                .filter_map(|f| Some((f.path.clone(), f.slot, f.rgb_index?)))
                .collect()
        } else {
            Vec::new()
        };
    }
    let mut lines = Vec::new();
    let todo: Vec<&Found> = targets
        .into_iter()
        .filter(|f| {
            lights_set()
                .lock()
                .ok()
                .and_then(|s| s.get(&f.key()).copied())
                != Some(on)
        })
        .collect();
    if todo.is_empty() {
        return lines;
    }
    let Ok(api) = api() else { return lines };
    for f in todo {
        let Some(rgb) = f.rgb_index else { continue };
        let Ok(d) = api.open_path(&f.path) else {
            continue;
        };
        let mut t = HidTransport(d);
        let mut dev = HidppDevice {
            transport: &mut t,
            index: f.slot,
            timeout: APPLY_TIMEOUT,
        };
        match set_lights_on(&mut dev, rgb, on) {
            Ok(()) => {
                if let Ok(mut s) = lights_set().lock() {
                    s.insert(f.key(), on);
                }
                if on {
                    lines.push(format!("{}: lights kept on", f.name));
                }
            }
            // Asleep: tried again at the next send.
            Err(e) => lines.push(format!("{}: couldn't keep lights on ({e})", f.name)),
        }
    }
    lines
}

/// While "keep lights on" is on, sets full lighting again every 20 s, in
/// case a device or another program (OpenRGB) changed it.
pub fn spawn_keep_lights_on() {
    let _ = thread::Builder::new()
        .name("keep-lights-on".into())
        .spawn(|| loop {
            thread::sleep(Duration::from_secs(20));
            if !hidpp::KEEP_LIGHTS_ON.load(Ordering::SeqCst) {
                continue;
            }
            let targets = lights_targets()
                .lock()
                .map(|t| t.clone())
                .unwrap_or_default();
            for (path, slot, rgb) in targets {
                let Ok(api) = api() else { break };
                let Ok(d) = api.open_path(&path) else {
                    continue;
                };
                let mut t = HidTransport(d);
                let mut dev = HidppDevice {
                    transport: &mut t,
                    index: slot,
                    timeout: PROBE_TIMEOUT,
                };
                if dev.set_rgb_power_mode(rgb, hidpp::RGB_FULL).is_err() {
                    // Control was lost (e.g. it reconnected): take it again.
                    let _ = set_lights_on(&mut dev, rgb, true);
                }
            }
        });
}

/// A keyboard whose G-keys FreeTheInput handles: path, slot, its G-keys, and
/// its listener's stop switch.
type GkeyBoard = (CString, u8, GkeyCaps, Arc<AtomicBool>);

/// Keyboards whose G-keys FreeTheInput handles, by device key.
fn gkey_listeners() -> &'static Mutex<HashMap<String, GkeyBoard>> {
    static L: OnceLock<Mutex<HashMap<String, GkeyBoard>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Takes over the G-keys of Logitech keyboards while the profile changes
/// any of them (`wanted`), and gives them back otherwise (keyboards that
/// report them anyway, 0x1B05, are always listened to). Their presses go
/// to the action engine as "kbd:G1", "kbd:G2", ...
pub fn apply_gkeys(found: &[Found], wanted: bool) -> Vec<String> {
    let mut lines = Vec::new();
    let boards: Vec<&Found> = found.iter().filter(|f| f.gkeys.is_some()).collect();
    if wanted && boards.is_empty() {
        let keyboards: Vec<&str> = found
            .iter()
            .filter(|f| f.is_keyboard())
            .map(|f| f.name.as_str())
            .collect();
        lines.push(if keyboards.is_empty() {
            "G-keys: no Logitech keyboard found directly (USB or receiver), so G1–G5 can't be taken. Check Settings → Logitech.".to_string()
        } else {
            format!(
                "G-keys: {} doesn't offer its G-keys to software (no G-key feature 0x8010). Please send the Logitech diagnostics report.",
                keyboards.join(", ")
            )
        });
    }
    for f in boards {
        let Some(caps) = f.gkeys else {
            continue;
        };
        let GkeyCaps { index, count, kind } = caps;
        // 0x1B05 keyboards report their G-keys anyway, so they're always
        // listened to: pressing one selects it in Map Keybinds, and one
        // that isn't changed does nothing.
        let wanted = wanted || kind == GkeyKind::KeyIds;
        let key = f.key();
        let active = gkey_listeners()
            .lock()
            .map(|l| {
                l.get(&key)
                    .is_some_and(|(_, _, _, stop)| !stop.load(Ordering::SeqCst))
            })
            .unwrap_or(false);
        if active == wanted {
            continue;
        }
        // 0x8010 keyboards are switched over; 0x1B05 ones already report
        // their G-keys, so there's only listening to start or stop.
        let result = match kind {
            GkeyKind::KeyIds => Ok(()),
            GkeyKind::Mask => {
                let Ok(api) = api() else { break };
                match api.open_path(&f.path) {
                    Ok(d) => {
                        let mut t = HidTransport(d);
                        let mut dev = HidppDevice {
                            transport: &mut t,
                            index: f.slot,
                            timeout: APPLY_TIMEOUT,
                        };
                        dev.set_gkeys_to_software(index, wanted)
                    }
                    Err(e) => Err(hidpp::Error::Io(e.to_string())),
                }
            }
        };
        match result {
            Ok(()) if wanted => {
                let stop = Arc::new(AtomicBool::new(false));
                if let Ok(mut l) = gkey_listeners().lock() {
                    l.insert(key.clone(), (f.path.clone(), f.slot, caps, stop.clone()));
                }
                spawn_gkey_listener(key, f.path.clone(), f.slot, caps, stop);
                lines.push(match kind {
                    GkeyKind::Mask => format!(
                        "{} (keyboard, direct): G-keys handled by FreeTheInput ({count} G-keys, feature index {index:#04x})",
                        f.name
                    ),
                    GkeyKind::KeyIds => format!(
                        "{} (keyboard, direct): listening to G1–G5 (feature 0x1B05, index {index:#04x}). If they do nothing, set each G-key to a macro once in G HUB: that makes the keyboard report them, and it remembers this.",
                        f.name
                    ),
                });
            }
            Ok(()) => {
                if let Ok(mut l) = gkey_listeners().lock() {
                    if let Some((_, _, _, stop)) = l.remove(&key) {
                        stop.store(true, Ordering::SeqCst);
                    }
                }
                lines.push(format!(
                    "{} (keyboard, direct): G-keys back to the keyboard",
                    f.name
                ));
            }
            Err(e) => lines.push(format!(
                "{} (keyboard, direct): couldn't take the G-keys ({e})",
                f.name
            )),
        }
    }
    lines
}

/// Forgets which keyboards' G-keys were taken, so they're taken again (after
/// a wake: the keyboard may have reset).
pub fn forget_gkeys() {
    if let Ok(mut l) = gkey_listeners().lock() {
        for (_, (_, _, _, stop)) in l.drain() {
            stop.store(true, Ordering::SeqCst);
        }
    }
    if let Ok(mut s) = fkey_keyboards().lock() {
        s.clear();
    }
}

/// Keyboards already checked to type F13–F21 with their G-keys, by key.
fn fkey_keyboards() -> &'static Mutex<BTreeSet<String>> {
    static S: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(BTreeSet::new()))
}

/// With "Read F13–F21 as G-keys" on: makes G915 X-style keyboards (0x1B05)
/// type F13–F21 with their G-keys, now and after every power-up, by
/// switching their key customization off. With it on, the keyboard hands
/// out G-key numbers that can change at each power-up; F13–F21 never
/// change. Each keyboard is checked once (again after a wake), and only
/// written when customization is on. Nothing is done with the setting off:
/// the G-keys are left as they are.
pub fn gkeys_type_fkeys(found: &[Found], wanted: bool) -> Vec<String> {
    let mut lines = Vec::new();
    if !wanted {
        return lines;
    }
    for f in found {
        let Some(GkeyCaps {
            index,
            kind: GkeyKind::KeyIds,
            ..
        }) = f.gkeys
        else {
            continue;
        };
        let key = f.key();
        if fkey_keyboards().lock().is_ok_and(|s| s.contains(&key)) {
            continue;
        }
        let Ok(api) = api() else { break };
        let result = api
            .open_path(&f.path)
            .map_err(|e| hidpp::Error::Io(e.to_string()))
            .and_then(|d| {
                let mut t = HidTransport(d);
                let mut dev = HidppDevice {
                    transport: &mut t,
                    index: f.slot,
                    timeout: APPLY_TIMEOUT,
                };
                let (now, at_power_up) = dev.key_customization(index)?;
                if now || at_power_up {
                    dev.set_key_customization(index, false)?;
                }
                Ok(now || at_power_up)
            });
        match result {
            Ok(switched) => {
                if let Ok(mut s) = fkey_keyboards().lock() {
                    s.insert(key);
                }
                if switched {
                    lines.push(format!(
                        "{} (keyboard, direct): key customization switched off, so G1–G9 type F13–F21 (read as G-keys)",
                        f.name
                    ));
                }
            }
            Err(e) => lines.push(format!(
                "{} (keyboard, direct): couldn't make the G-keys type F13–F21 ({e})",
                f.name
            )),
        }
    }
    lines
}

/// Gives every keyboard its G-keys back (when the app closes).
pub fn release_gkeys() {
    let all: Vec<(CString, u8, u8)> = match gkey_listeners().lock() {
        Ok(mut l) => l
            .drain()
            .filter_map(|(_, (path, slot, caps, stop))| {
                stop.store(true, Ordering::SeqCst);
                // Only 0x8010 keyboards were switched over.
                (caps.kind == GkeyKind::Mask).then_some((path, slot, caps.index))
            })
            .collect(),
        Err(_) => return,
    };
    let Ok(api) = api() else { return };
    for (path, slot, index) in all {
        if let Ok(d) = api.open_path(&path) {
            let mut t = HidTransport(d);
            let mut dev = HidppDevice {
                transport: &mut t,
                index: slot,
                timeout: APPLY_TIMEOUT,
            };
            let _ = dev.set_gkeys_to_software(index, false);
        }
    }
}

/// The last G-key report seen (for diagnostics): what the keyboard really
/// sends when a G-key is pressed.
fn last_gkey_report() -> &'static Mutex<Option<String>> {
    static R: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(None))
}

/// Which number each G-key sends on keyboards that report them by number
/// (0x1B05), G1 first: learned in Map Keybinds, or the usual G915 X ones.
fn gkey_table() -> &'static Mutex<Vec<u8>> {
    static T: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(hidpp::KEY_ID_GKEYS.to_vec()))
}

/// Uses `ids` (G1 first, from the settings) for G-keys reported by number;
/// none means the usual G915 X numbers.
pub fn set_gkey_table(ids: &[u8]) {
    if let Ok(mut t) = gkey_table().lock() {
        *t = if ids.is_empty() {
            hidpp::KEY_ID_GKEYS.to_vec()
        } else {
            ids.iter().copied().take(32).collect()
        };
    }
}

/// While G-keys are being set up: the key numbers pressed so far, in order.
/// G-key presses do nothing else meanwhile.
fn gkey_learning() -> &'static Mutex<Option<Vec<u8>>> {
    static L: OnceLock<Mutex<Option<Vec<u8>>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(None))
}

/// Starts setting up G-keys: each G-key pressed from now on is recorded.
pub fn learn_gkeys_start() {
    if let Ok(mut l) = gkey_learning().lock() {
        *l = Some(Vec::new());
    }
}

/// The key numbers recorded so far, or None if not setting up G-keys.
pub fn learn_gkeys_heard() -> Option<Vec<u8>> {
    gkey_learning().lock().ok().and_then(|l| l.clone())
}

/// Stops setting up G-keys, returning what was recorded.
pub fn learn_gkeys_stop() -> Vec<u8> {
    gkey_learning()
        .lock()
        .ok()
        .and_then(|mut l| l.take())
        .unwrap_or_default()
}

/// Records the keys in a G-key event while setting up G-keys. Returns
/// whether G-keys are being set up (so the event does nothing else).
fn learn_gkeys(ids: &[u8]) -> bool {
    let Ok(mut l) = gkey_learning().lock() else {
        return false;
    };
    let Some(heard) = l.as_mut() else {
        return false;
    };
    for id in ids {
        if !heard.contains(id) && heard.len() < 32 {
            heard.push(*id);
        }
    }
    true
}

/// Key numbers heard in 0x1B05 G-key events, in the order first pressed:
/// how a keyboard's G-keys (like the G915 X's G6–G9) are found out.
fn gkey_ids_heard() -> &'static Mutex<Vec<u8>> {
    static H: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(Vec::new()))
}

fn note_gkey_report(r: &[u8], kind: GkeyKind) {
    let hex: Vec<String> = r.iter().take(12).map(|b| format!("{b:02x}")).collect();
    if let Ok(mut last) = last_gkey_report().lock() {
        *last = Some(hex.join(" "));
    }
    // An event lists the keys held now.
    if kind == GkeyKind::KeyIds && r.len() > 4 && r[3] == 0x00 {
        if let Ok(mut ids) = gkey_ids_heard().lock() {
            for &id in &r[4..r.len().min(20)] {
                if id != 0 && !ids.contains(&id) && ids.len() < 32 {
                    ids.push(id);
                }
            }
        }
    }
}

/// G-key state for the diagnostics report.
fn gkey_status() -> String {
    let handled: Vec<String> = gkey_listeners()
        .lock()
        .map(|l| l.keys().cloned().collect())
        .unwrap_or_default();
    let last = last_gkey_report()
        .lock()
        .ok()
        .and_then(|l| l.clone())
        .unwrap_or_else(|| "none yet".into());
    let handled = if handled.is_empty() {
        "none".to_string()
    } else {
        handled.join(", ")
    };
    let table = gkey_table().lock().map(|t| t.clone()).unwrap_or_default();
    let ids: Vec<String> = gkey_ids_heard()
        .lock()
        .map(|ids| {
            ids.iter()
                .map(|id| match table.iter().position(|g| g == id) {
                    Some(n) => format!("{id:02x} (G{})", n + 1),
                    None => format!("{id:02x} (new)"),
                })
                .collect()
        })
        .unwrap_or_default();
    let ids = if ids.is_empty() {
        "none yet".to_string()
    } else {
        ids.join(", ")
    };
    let table: Vec<String> = table
        .iter()
        .enumerate()
        .map(|(n, id)| format!("G{}={id:02x}", n + 1))
        .collect();
    format!(
        "G-keys handled now: {handled}; last G-key report: {last}\nG-key numbers heard since FreeTheInput started, in the order first pressed: {ids}\nG-key numbers used (0x1B05 keyboards): {}",
        table.join(" ")
    )
}

fn spawn_gkey_listener(
    key: String,
    path: CString,
    slot: u8,
    caps: GkeyCaps,
    stop: Arc<AtomicBool>,
) {
    let GkeyCaps { index, count, kind } = caps;
    let _ = thread::Builder::new()
        .name("logitech-gkeys".into())
        .spawn(move || {
            let mut held: u32 = 0;
            let release_all = |held: &mut u32| {
                for bit in 0..count.min(32) {
                    if *held & (1 << bit) != 0 {
                        hook_button(&key, &format!("kbd:G{}", bit + 1), false);
                    }
                }
                *held = 0;
            };
            while !stop.load(Ordering::SeqCst) {
                let opened = api().ok().and_then(|a| a.open_path(&path).ok());
                let Some(d) = opened else {
                    thread::sleep(Duration::from_secs(2));
                    continue;
                };
                let mut t = HidTransport(d);
                while !stop.load(Ordering::SeqCst) {
                    match t.read(Duration::from_millis(200)) {
                        Ok(Some(r)) => {
                            // Anything from the G-key feature is noted for the
                            // diagnostics, even in a format not expected here.
                            if r.len() > 3 && r[1] == slot && r[2] == index {
                                note_gkey_report(&r, kind);
                            }
                            // Fn+1 on a G915 X switches key customization
                            // back on (event 6, bit 0). With F13–F21 read as
                            // G-keys, it's switched off again, or the G-keys
                            // would stop typing F13–F21.
                            if kind == GkeyKind::KeyIds
                                && r.len() > 4
                                && r[1] == slot
                                && r[2] == index
                                && r[3] == 0x60
                                && r[4] & 0x01 != 0
                                && crate::kbhook::gkey_fkeys()
                            {
                                let mut dev = HidppDevice {
                                    transport: &mut t,
                                    index: slot,
                                    timeout: APPLY_TIMEOUT,
                                };
                                let _ = dev.set_key_customization(index, false);
                                continue;
                            }
                            let held_now = match kind {
                                GkeyKind::Mask => hidpp::gkeys_held(&r, slot, index),
                                GkeyKind::KeyIds => {
                                    let ids = hidpp::key_ids_held(&r, slot, index);
                                    if ids.as_deref().is_some_and(learn_gkeys) {
                                        // Setting up G-keys: let go of any
                                        // held one, do nothing else.
                                        release_all(&mut held);
                                        continue;
                                    }
                                    let table =
                                        gkey_table().lock().map(|t| t.clone()).unwrap_or_default();
                                    hidpp::key_id_gkeys_held(&r, slot, index, &table)
                                }
                            };
                            if let Some(now) = held_now {
                                for bit in 0..count.min(32) {
                                    let mask = 1u32 << bit;
                                    if (held ^ now) & mask != 0 {
                                        hook_button(
                                            &key,
                                            &format!("kbd:G{}", bit + 1),
                                            now & mask != 0,
                                        );
                                    }
                                }
                                held = now;
                            }
                        }
                        Ok(None) => {}
                        Err(_) => {
                            release_all(&mut held);
                            thread::sleep(Duration::from_secs(2));
                            break;
                        }
                    }
                }
            }
            release_all(&mut held);
        });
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
            // Reactive and Spectrum wave on a per-key keyboard: FreeTheInput
            // draws them (the keyboard's own versions don't run under
            // software control).
            let drawn = match req.look {
                Look::Reactive => Some((
                    reactive::Anim::Ripple,
                    "Reactive (key presses ripple across the keyboard)",
                )),
                Look::Spectrum => Some((reactive::Anim::Wave, "Spectrum wave (drawn key by key)")),
                _ => None,
            };
            if let (Some((anim, what)), true) = (drawn, f.is_keyboard()) {
                if let (Some((per_key_index, zones)), LedFeature::RgbEffects { .. }, true) =
                    (&f.per_key, lighting.feature, reactive::available(anim))
                {
                    forget_lighting(&key);
                    let target = reactive::Target {
                        path: f.path.clone(),
                        slot: f.slot,
                        rgb_index: lighting.index,
                        per_key_index: *per_key_index,
                        zones: zones.clone(),
                    };
                    let note = reactive::start(&key, target, reactive::Style::from_request(&req));
                    done(key, req);
                    lines.push(match note {
                        None => format!("{} ({kind}, direct): {what}", f.name),
                        Some(n) => format!("{} ({kind}, direct): {n}", f.name),
                    });
                    continue;
                }
            }
            let was_drawing = reactive::stop(&key);
            let mut dev = HidppDevice {
                transport: &mut t,
                index: f.slot,
                timeout: APPLY_TIMEOUT,
            };
            if was_drawing {
                // The keyboard was showing per-key frames: hand its lighting
                // back for a moment, so it drops them before the new effect
                // (apply_lighting takes control again).
                if let LedFeature::RgbEffects { .. } = lighting.feature {
                    let _ = dev.set_rgb_sw_control(lighting.index, 0, 0);
                }
            }
            match hidpp::apply_lighting(
                &mut dev,
                lighting.feature,
                lighting.index,
                &lighting.zones,
                &req,
            ) {
                Ok(what) => {
                    remember_lighting(&key, f, lighting, req);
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

/// Lighting last shown on a directly controlled device.
struct Shown {
    path: CString,
    slot: u8,
    caps: LightingCaps,
    req: LightingRequest,
}

/// Lighting last shown on each device (by device key), re-sent now and then
/// in case the device went back to its own lighting.
fn shown_lighting() -> &'static Mutex<HashMap<String, Shown>> {
    static S: OnceLock<Mutex<HashMap<String, Shown>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remember_lighting(key: &str, f: &Found, caps: &LightingCaps, req: LightingRequest) {
    if let Ok(mut shown) = shown_lighting().lock() {
        shown.insert(
            key.to_string(),
            Shown {
                path: f.path.clone(),
                slot: f.slot,
                caps: caps.clone(),
                req,
            },
        );
    }
}

fn forget_lighting(key: &str) {
    if let Ok(mut shown) = shown_lighting().lock() {
        shown.remove(key);
    }
}

/// How often lighting is checked and re-sent.
const LIGHTING_REFRESH: Duration = Duration::from_secs(30);

/// Whether a lighting request is re-sent every time (it looks the same when
/// re-sent), or only when the device has taken its lighting back (re-sending
/// an animation would restart it, which shows).
fn resend_always(req: &LightingRequest) -> bool {
    matches!(req.look, Look::Static | Look::Reactive | Look::Off)
}

/// Keeps RGB Effects devices (such as the G915 X) showing FreeTheInput's
/// lighting: every 30 s, a still color is sent again, and an animation is
/// sent again if the device no longer lets software control its lighting
/// (it went back to its own effect, or reset).
pub fn spawn_lighting_refresh() {
    let _ = thread::Builder::new()
        .name("lighting-refresh".into())
        .spawn(|| loop {
            thread::sleep(LIGHTING_REFRESH);
            let targets: Vec<(String, CString, u8, LightingCaps, LightingRequest)> =
                shown_lighting()
                    .lock()
                    .map(|s| {
                        s.iter()
                            .filter(|(_, v)| {
                                matches!(v.caps.feature, LedFeature::RgbEffects { .. })
                            })
                            .map(|(k, v)| {
                                (k.clone(), v.path.clone(), v.slot, v.caps.clone(), v.req)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            for (key, path, slot, caps, req) in targets {
                // Holding the HID lock: lighting isn't being applied right
                // now. Only re-send if this is still what the device should
                // show; it may have been changed while this waited, and
                // sending the old look would undo the new one.
                let Ok(api) = api() else { break };
                let current = shown_lighting()
                    .lock()
                    .map(|s| s.get(&key).map(|v| v.req) == Some(req))
                    .unwrap_or(false);
                if !current {
                    continue;
                }
                let Ok(d) = api.open_path(&path) else {
                    continue;
                };
                let mut t = HidTransport(d);
                let mut dev = HidppDevice {
                    transport: &mut t,
                    index: slot,
                    timeout: PROBE_TIMEOUT,
                };
                let lost = match dev.rgb_sw_control(caps.index) {
                    Ok((control, _)) => control & hidpp::RGB_ALL_CLUSTERS == 0,
                    // Asleep or gone: try again next time.
                    Err(_) => continue,
                };
                if lost || resend_always(&req) {
                    let _ = hidpp::apply_lighting(
                        &mut dev,
                        caps.feature,
                        caps.index,
                        &caps.zones,
                        &req,
                    );
                }
            }
        });
}

/// The DPI each mouse was at when a profile was left: (mouse key, profile
/// id) → (the profile's DPI then, the mouse's DPI).
type LeftAt = HashMap<(String, String), (u32, u32)>;

fn left_at() -> &'static Mutex<LeftAt> {
    static L: OnceLock<Mutex<LeftAt>> = OnceLock::new();
    L.get_or_init(Mutex::default)
}

/// The DPI to send a mouse for a profile: the one it was at when that
/// profile was last left (its DPI buttons may have changed it), unless the
/// profile's DPI was changed since, or it doesn't resume.
pub fn resume_dpi(left: &LeftAt, key: &str, req: &HostRequest) -> u32 {
    if !req.resume {
        return req.dpi;
    }
    match left.get(&(key.to_string(), req.profile.clone())) {
        Some((then, was)) if *then == req.dpi => *was,
        _ => req.dpi,
    }
}

/// Sends a profile's DPI stages and polling rate to SteelSeries mice
/// (steelseries.rs). Returns lines for the "Last sent" log.
pub fn steelseries_apply(stages: &[u32], active: usize, rate_hz: u32) -> Vec<String> {
    let Ok(api) = api() else {
        return Vec::new();
    };
    crate::steelseries::apply(&api, stages, active, rate_hz)
}

/// What FreeTheInput wants a Logitech mouse to do in host mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRequest {
    /// False: leave the mouse on its built-in profile.
    pub takeover: bool,
    /// The profile's DPI (its starting stage, or "Always use one DPI").
    pub dpi: u32,
    /// The profile it's for, and whether coming back to it picks up the DPI
    /// the mouse was at when it was left (see resume_dpi).
    pub profile: String,
    pub resume: bool,
    pub rate_hz: u32,
    /// Ids of buttons FreeTheInput handles itself (their normal click is
    /// switched off). The left button is never taken.
    pub captured: Vec<String>,
}

/// Called when a captured button goes down or up: (device key, button id,
/// down), and when a device needs its settings sent again.
pub type ButtonHook = Box<dyn Fn(&str, &str, bool) + Send + Sync>;

pub struct Hooks {
    pub button: ButtonHook,
    pub wake: Box<dyn Fn() + Send + Sync>,
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

pub fn set_hooks(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

fn hook_button(device: &str, button: &str, down: bool) {
    if let Some(h) = HOOKS.get() {
        (h.button)(device, button, down);
    }
}

fn hook_wake() {
    if let Some(h) = HOOKS.get() {
        thread::spawn(|| (h.wake)());
    }
}

/// A mouse FreeTheInput has switched to host mode.
struct Controlled {
    path: CString,
    slot: u8,
    dpi: DpiCaps,
    buttons: Option<ButtonCaps>,
    /// The button mapping before FreeTheInput changed it, put back when
    /// handing control back.
    baseline: Option<Vec<u8>>,
    /// The mapping the mouse should have now; the listener checks it.
    expected: Arc<Mutex<Vec<u8>>>,
    stop: Arc<AtomicBool>,
}

fn controlled() -> &'static Mutex<HashMap<String, Controlled>> {
    static C: OnceLock<Mutex<HashMap<String, Controlled>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Sends DPI, polling rate and button capture to Logitech mice. Only when
/// `takeover` is on: the mouse is switched from its built-in profile to
/// computer control. Turning takeover off hands control back.
///
/// Switching modes can clear a mouse's lights, so the keys of mice that
/// switched are returned: their lighting must be sent again.
pub fn apply_host(
    found: &[Found],
    req: &HostRequest,
    sent: &Mutex<HashMap<String, HostRequest>>,
) -> (Vec<String>, Vec<String>) {
    let mut lines = Vec::new();
    let mut switched = Vec::new();
    let targets: Vec<&Found> = found
        .iter()
        .filter(|f| f.is_mouse() && f.dpi.is_some())
        .collect();
    if targets.is_empty() {
        return (lines, switched);
    }
    let api = match api() {
        Ok(api) => api,
        Err(e) => return (vec![format!("Logitech: {e}")], switched),
    };
    for f in targets {
        let Some(caps) = &f.dpi else { continue };
        let key = f.key();
        let sent_key = format!("{key}:host");
        let before = sent.lock().ok().and_then(|m| m.get(&sent_key).cloned());
        if before.as_ref() == Some(req) {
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
        // Leaving a profile: remember the DPI the mouse is at now, for
        // coming back to it (DPI buttons can change it without FreeTheInput
        // knowing).
        if let Some(b) = before
            .as_ref()
            .filter(|b| b.takeover && b.resume && b.profile != req.profile)
        {
            if let Ok(now) = dev.dpi(caps.index) {
                if let Ok(mut l) = left_at().lock() {
                    l.insert((key.clone(), b.profile.clone()), (b.dpi, now));
                }
            }
        }
        let mut wanted = req.clone();
        wanted.dpi = left_at()
            .lock()
            .map(|l| resume_dpi(&l, &key, req))
            .unwrap_or(req.dpi);
        let result = if req.takeover {
            take_over(&mut dev, f, caps, &wanted)
        } else if before.as_ref().is_some_and(|b| b.takeover) {
            hand_back(&mut dev, &key, caps.profiles).map(|what| (what, true))
        } else {
            Ok((String::new(), false))
        };
        match result {
            Ok((what, did_switch)) => {
                if did_switch {
                    switched.push(key.clone());
                }
                if let Ok(mut m) = sent.lock() {
                    m.insert(sent_key, req.clone());
                }
                if !what.is_empty() {
                    lines.push(format!("{} (mouse, direct): {what}", f.name));
                }
            }
            Err(e) => lines.push(format!(
                "{} (mouse, direct): couldn't take control ({e})",
                f.name
            )),
        }
    }
    (lines, switched)
}

fn take_over(
    dev: &mut HidppDevice,
    f: &Found,
    caps: &DpiCaps,
    req: &HostRequest,
) -> Result<(String, bool), hidpp::Error> {
    let mut was_onboard = false;
    if let Some(p) = caps.profiles {
        if dev.onboard_mode(p)? != hidpp::HOST_MODE {
            was_onboard = true;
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

    let key = f.key();
    let mut all = controlled().lock().map_err(|_| hidpp::Error::Timeout)?;
    let entry = all.entry(key.clone()).or_insert_with(|| Controlled {
        path: f.path.clone(),
        slot: f.slot,
        dpi: caps.clone(),
        buttons: f.buttons,
        baseline: None,
        expected: Arc::default(),
        stop: Arc::new(AtomicBool::new(true)),
    });
    entry.dpi = caps.clone();
    entry.buttons = f.buttons;

    if let Some(b) = f.buttons {
        // Remember the normal mapping the first time, so it can be put back.
        // A mapping with buttons switched off is one FreeTheInput left behind
        // (e.g. after a crash), not the normal one.
        if was_onboard || entry.baseline.is_none() {
            let now = dev.spy_mapping(b.index, b.count)?;
            if !now.contains(&0) && now.len() == b.count as usize {
                entry.baseline = Some(now);
            }
        }
        let mut mapping = entry
            .baseline
            .clone()
            .unwrap_or_else(|| hidpp::identity_mapping(b.count));
        let mut taken = 0;
        for id in &req.captured {
            if let Some(slot) = slot_of(id, b.count).filter(|s| *s != 0) {
                mapping[slot as usize] = 0;
                taken += 1;
            }
        }
        dev.set_spy_mapping(b.index, &mapping)?;
        dev.start_spy(b.index)?;
        // What the mouse really took, so the listener's check doesn't keep
        // re-sending a mapping it won't accept.
        let actual = dev.spy_mapping(b.index, b.count).unwrap_or(mapping);
        if let Ok(mut e) = entry.expected.lock() {
            *e = actual;
        }
        if taken > 0 {
            what.push_str(&format!(", {taken} button(s) handled by FreeTheInput"));
        }
        if entry.stop.load(Ordering::SeqCst) {
            entry.stop = Arc::new(AtomicBool::new(false));
            spawn_listener(
                key,
                f.path.clone(),
                f.slot,
                b,
                f.status_index,
                caps.profiles,
                entry.expected.clone(),
                entry.stop.clone(),
            );
        }
    }
    Ok((what, was_onboard))
}

/// Gives a mouse back to its built-in profile: buttons as they were, button
/// reports off, onboard mode on.
fn hand_back(
    dev: &mut HidppDevice,
    key: &str,
    profiles: Option<u8>,
) -> Result<String, hidpp::Error> {
    let entry = controlled().lock().ok().and_then(|mut c| c.remove(key));
    if let Some(entry) = &entry {
        entry.stop.store(true, Ordering::SeqCst);
        if let Some(b) = entry.buttons {
            let _ = dev.stop_spy(b.index);
            let mapping = entry
                .baseline
                .clone()
                .unwrap_or_else(|| hidpp::identity_mapping(b.count));
            dev.set_spy_mapping(b.index, &mapping)?;
        }
    }
    match profiles {
        Some(p) => dev
            .set_onboard_mode(p, hidpp::ONBOARD_MODE)
            .map(|_| "back on its built-in profile".to_string()),
        None => Ok("left as it is".to_string()),
    }
}

/// Hands every mouse back to its built-in profile (when the app closes, or
/// Logitech devices are turned off). Returns whether any mouse was controlled.
pub fn hand_back_all() -> bool {
    let keys: Vec<(String, CString, u8, Option<u8>)> = match controlled().lock() {
        Ok(c) => c
            .iter()
            .map(|(k, e)| (k.clone(), e.path.clone(), e.slot, e.dpi.profiles))
            .collect(),
        Err(_) => return false,
    };
    if keys.is_empty() {
        return false;
    }
    let api = api().ok();
    for (key, path, slot, profiles) in keys {
        if let Some(d) = api.as_ref().and_then(|a| a.open_path(&path).ok()) {
            let mut t = HidTransport(d);
            let mut dev = HidppDevice {
                transport: &mut t,
                index: slot,
                timeout: APPLY_TIMEOUT,
            };
            let _ = hand_back(&mut dev, &key, profiles);
        }
    }
    // A mouse that couldn't be reached is let go too: it goes back to its
    // built-in profile on its own when it's next switched on.
    if let Ok(mut c) = controlled().lock() {
        for (_, e) in c.drain() {
            e.stop.store(true, Ordering::SeqCst);
        }
    }
    true
}

/// Sets a controlled mouse's DPI right away (DPI buttons, sniper mode).
/// Requests are queued so they arrive in order without holding up the
/// button handling.
pub fn set_dpi_now(device: &str, dpi: u32) {
    static QUEUE: OnceLock<Mutex<mpsc::Sender<(String, u32)>>> = OnceLock::new();
    let tx = QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(String, u32)>();
        thread::spawn(move || {
            while let Ok((device, dpi)) = rx.recv() {
                // A DPI key on the keyboard changes every controlled mouse.
                let targets: Vec<(CString, u8, DpiCaps)> = controlled()
                    .lock()
                    .map(|c| {
                        let one = c.contains_key(&device);
                        c.iter()
                            .filter(|(k, _)| !one || **k == device)
                            .map(|(_, e)| (e.path.clone(), e.slot, e.dpi.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                let Ok(api) = api() else { continue };
                for (path, slot, caps) in targets {
                    if let Ok(d) = api.open_path(&path) {
                        let mut t = HidTransport(d);
                        let mut dev = HidppDevice {
                            transport: &mut t,
                            index: slot,
                            timeout: APPLY_TIMEOUT,
                        };
                        let _ = dev.set_dpi(caps.index, caps.range.snap(dpi));
                    }
                }
            }
        });
        Mutex::new(tx)
    });
    if let Ok(tx) = tx.lock() {
        let _ = tx.send((device.to_string(), dpi));
    }
}

/// Reports a change in held buttons: every bit that changed is a press or
/// a release.
fn report_changes(device: &str, before: u16, now: u16) {
    for bit in 0..16u8 {
        let mask = 1u16 << bit;
        if (before ^ now) & mask != 0 {
            hook_button(device, &button_id(bit), now & mask != 0);
        }
    }
}

/// Reads a controlled mouse's button reports. It also notices when the mouse
/// woke up or reconnected without its settings (a quick check every 15 s
/// while no button is held), and asks for everything to be sent again.
#[allow(clippy::too_many_arguments)]
fn spawn_listener(
    key: String,
    path: CString,
    slot: u8,
    buttons: ButtonCaps,
    status_index: Option<u8>,
    profiles: Option<u8>,
    expected: Arc<Mutex<Vec<u8>>>,
    stop: Arc<AtomicBool>,
) {
    let _ = thread::Builder::new()
        .name("logitech-buttons".into())
        .spawn(move || {
            let mut held: u16 = 0;
            let mut last_wake = Instant::now() - Duration::from_secs(60);
            let mut wake = |held: &mut u16| {
                report_changes(&key, *held, 0);
                *held = 0;
                if last_wake.elapsed() > Duration::from_secs(5) {
                    last_wake = Instant::now();
                    hook_wake();
                }
            };
            let mut first = true;
            while !stop.load(Ordering::SeqCst) {
                let opened = api().ok().and_then(|a| a.open_path(&path).ok());
                let Some(d) = opened else {
                    thread::sleep(Duration::from_secs(2));
                    continue;
                };
                if !first {
                    // The receiver or mouse came back: set it up again.
                    wake(&mut held);
                }
                first = false;
                let mut t = HidTransport(d);
                let mut checked = Instant::now();
                while !stop.load(Ordering::SeqCst) {
                    let report = match t.read(Duration::from_millis(200)) {
                        Ok(r) => r,
                        Err(_) => {
                            report_changes(&key, held, 0);
                            held = 0;
                            thread::sleep(Duration::from_secs(2));
                            break;
                        }
                    };
                    if let Some(r) = report {
                        if let Some(now) = hidpp::spy_buttons(&r, slot, buttons.index) {
                            report_changes(&key, held, now);
                            held = now;
                        } else if hidpp::woke_up_slot(&r) == Some(slot)
                            || status_index.is_some_and(|i| hidpp::reconnected(&r, slot, i))
                        {
                            wake(&mut held);
                        }
                    }
                    if held == 0 && checked.elapsed() > Duration::from_secs(15) {
                        checked = Instant::now();
                        if lost_settings(&mut t, slot, buttons, profiles, &expected) {
                            wake(&mut held);
                        }
                    }
                }
            }
            report_changes(&key, held, 0);
        });
}

/// Whether a mouse dropped out of host mode or forgot its button mapping
/// (it does when switched off, and may when it sleeps).
fn lost_settings(
    t: &mut HidTransport,
    slot: u8,
    buttons: ButtonCaps,
    profiles: Option<u8>,
    expected: &Mutex<Vec<u8>>,
) -> bool {
    let mut dev = HidppDevice {
        transport: t,
        index: slot,
        timeout: PROBE_TIMEOUT,
    };
    if let Some(p) = profiles {
        match dev.onboard_mode(p) {
            Ok(hidpp::HOST_MODE) => {}
            Ok(_) => return true,
            // Asleep or busy: check again later.
            Err(_) => return false,
        }
    }
    let want = expected.lock().map(|e| e.clone()).unwrap_or_default();
    match dev.spy_mapping(buttons.index, buttons.count) {
        Ok(now) => !want.is_empty() && now != want,
        Err(_) => false,
    }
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
    let _ = writeln!(out, "{}", crate::notify::status());
    if let Some(hangs) = crate::hangwatch::recent() {
        let _ = writeln!(out, "{hangs}");
    }
    let crashes = crate::crashlog::recent(3);
    if !crashes.is_empty() {
        let _ = writeln!(out, "Recent crashes (crash.log in the settings folder):");
        for c in crashes {
            let _ = writeln!(out, "  {c}");
        }
    }
    let mut others: Vec<String> = api
        .device_list()
        .filter(|i| i.vendor_id() != VENDOR_ID)
        .map(|i| {
            format!(
                "  {:04x}:{:04x} {} {}",
                i.vendor_id(),
                i.product_id(),
                i.manufacturer_string().unwrap_or(""),
                i.product_string().unwrap_or("")
            )
        })
        .collect();
    others.sort();
    others.dedup();
    let _ = writeln!(out, "\nOther USB devices with HID parts (not Logitech):");
    if others.is_empty() {
        let _ = writeln!(out, "  none");
    }
    for o in others {
        let _ = writeln!(out, "{}", o.trim_end());
    }
    let _ = writeln!(out, "\nCorsair Commanders:");
    let commanders = read_commanders(&api);
    if commanders.is_empty() {
        let _ = writeln!(out, "  none found");
        // Everything Corsair that Windows shows, to see why.
        let corsair: Vec<String> = api
            .device_list()
            .filter(|i| i.vendor_id() == crate::corsair::VENDOR_ID)
            .map(|i| {
                format!(
                    "    1b1c:{:04x} if{} usage {:04x}:{:04x} {}",
                    i.product_id(),
                    i.interface_number(),
                    i.usage_page(),
                    i.usage(),
                    i.product_string().unwrap_or("")
                )
            })
            .collect();
        if corsair.is_empty() {
            let _ = writeln!(
                out,
                "  No Corsair USB device is visible at all. A Commander needs its USB cable plugged into a USB 2.0 header on the motherboard (and power from the PSU)."
            );
        } else {
            let _ = writeln!(out, "  Corsair USB devices seen (not a known Commander):");
            for c in corsair {
                let _ = writeln!(out, "{c}");
            }
        }
    }
    for c in commanders {
        let _ = writeln!(
            out,
            "  {} ({:04x}) · firmware {}",
            c.name,
            c.product_id,
            if c.firmware.is_empty() {
                "?"
            } else {
                &c.firmware
            }
        );
        if let Some(e) = &c.error {
            let _ = writeln!(out, "    {e}");
        }
        if let Some(p) = c.pump_rpm {
            let _ = writeln!(out, "    Pump {p} rpm");
        }
        for f in &c.fans {
            let _ = writeln!(
                out,
                "    Fan {}: {} · {} rpm",
                f.fan,
                if f.connected { "connected" } else { "empty" },
                f.rpm
            );
        }
        for (i, t) in c.temps.iter().enumerate() {
            match t {
                Some(t) => {
                    let _ = writeln!(out, "    Temperature sensor {}: {t:.1} °C", i + 1);
                }
                None => {
                    let _ = writeln!(out, "    Temperature sensor {}: not plugged in", i + 1);
                }
            }
        }
        for (i, leds) in c.rgb_ports.iter().enumerate() {
            match leds {
                Some(n) => {
                    let _ = writeln!(out, "    RGB port {}: {n} LEDs", i + 1);
                }
                None => {
                    let _ = writeln!(out, "    RGB port {}: nothing", i + 1);
                }
            }
        }
    }
    corsair_details(&api, &mut out);
    let _ = writeln!(out, "{}", crate::corsair_live::report());
    let _ = writeln!(out, "\nKeyboards and mice (any make):");
    let collections = input_collections(&api);
    for d in crate::inputs::group(&collections) {
        let hidden = crate::inputs::hidden_because(&d)
            .map(|why| format!(" · not shown: {why}"))
            .unwrap_or_default();
        let parts: Vec<String> = collections
            .iter()
            .filter(|c| c.vendor_id == d.vendor_id && c.product_id == d.product_id)
            .map(|c| format!("{:?}@{}", c.kind, c.interface))
            .collect();
        // Where the name came from, when it isn't the device's own.
        let reported = if d.reported != d.name {
            format!(" (reports \"{}\")", d.reported)
        } else {
            String::new()
        };
        let known = d
            .known
            .map(|k| {
                format!(
                    " · known to {}: {}",
                    if k.driver == "openrazer" {
                        "OpenRazer"
                    } else {
                        "libratbag"
                    },
                    k.name
                )
            })
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "  {:?} · {}{reported} · {:04x}:{:04x} · {:?} · parts {}{known}{hidden}",
            d.kind,
            d.name,
            d.vendor_id,
            d.product_id,
            d.bus,
            parts.join(" ")
        );
    }
    // Razer keyboards: their parts, and M1–M5 (razer.rs).
    let razer: Vec<_> = api
        .device_list()
        .filter(|i| i.vendor_id() == crate::razer::VENDOR_ID)
        .collect();
    if !razer.is_empty() {
        let _ = writeln!(out, "\nRazer HID interfaces:");
        for info in razer {
            let _ = writeln!(
                out,
                "  {:04x}:{:04x} if{} usage {:04x}:{:04x}  {}{}",
                info.vendor_id(),
                info.product_id(),
                info.interface_number(),
                info.usage_page(),
                info.usage(),
                info.product_string().unwrap_or("?"),
                if crate::razer::has_macro_keys(info.vendor_id(), info.product_id()) {
                    "  (M1–M5: known)"
                } else {
                    ""
                }
            );
        }
        for line in crate::razer::report() {
            let _ = writeln!(out, "  {line}");
        }
    }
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
    let _ = writeln!(out, "\n{}", gkey_status());
    let _ = writeln!(out, "{}", reactive::status());
    out
}

/// Lists the keys of the reprogrammable-keys feature (0x1B04), the raw
/// answers of the newer one (0x1B05, whose layout isn't known) and the
/// control list (0x1B10), plus the "about" answer (function 0) of other
/// keyboard features nobody has documented. Only uses functions that read.
/// For finding out how a keyboard's G-keys can be handed to software.
fn describe_controls(out: &mut String, dev: &mut HidppDevice) {
    if let Ok(Some(index)) = dev.feature_index(feature::REPROG_CONTROLS_V4) {
        let count = match dev.read_raw(index, 0, &[]) {
            Ok(p) => p[0],
            Err(e) => {
                let _ = writeln!(out, "    0x1B04 (index {index:#04x}): count failed ({e})");
                0
            }
        };
        let _ = writeln!(out, "    0x1B04 (index {index:#04x}): {count} keys");
        for n in 0..count.min(160) {
            match dev.read_raw(index, 1, &[n]) {
                Ok(p) => {
                    let cid = u16::from_be_bytes([p[0], p[1]]);
                    let tid = u16::from_be_bytes([p[2], p[3]]);
                    let _ = writeln!(
                        out,
                        "      #{n:<3} id {cid:#06x} task {tid:#06x} flags {:#04x} ({}) · raw {}",
                        p[4],
                        hidpp::control_flags(p[4]),
                        hidpp::hex(&p[..12])
                    );
                }
                Err(e) => {
                    let _ = writeln!(out, "      #{n:<3} failed ({e})");
                    break;
                }
            }
        }
    }
    if let Ok(Some(index)) = dev.feature_index(feature::REPROG_CONTROLS_V5) {
        match dev.read_raw(index, 0, &[]) {
            Ok(p) => {
                let _ = writeln!(
                    out,
                    "    0x1B05 (index {index:#04x}) fn0: {}",
                    hidpp::hex(&p)
                );
                for n in 0..p[0].min(16) {
                    match dev.read_raw(index, 1, &[n]) {
                        Ok(q) => {
                            let _ = writeln!(out, "      fn1({n}): {}", hidpp::hex(&q));
                        }
                        Err(e) => {
                            let _ = writeln!(out, "      fn1({n}) failed ({e})");
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                let _ = writeln!(out, "    0x1B05 (index {index:#04x}): fn0 failed ({e})");
            }
        }
    }
    if let Ok(Some(index)) = dev.feature_index(feature::CONTROL_LIST) {
        // Function 1 answers eight key ids at a time, from the position given.
        match dev.read_raw(index, 0, &[]) {
            Ok(p) => {
                let count = p[0];
                let mut ids = Vec::new();
                let mut at = 0u8;
                while at < count {
                    match dev.read_raw(index, 1, &[at]) {
                        Ok(q) => {
                            for pair in q.chunks(2).take(8) {
                                ids.push(format!("{:02x}{:02x}", pair[0], pair[1]));
                            }
                        }
                        Err(e) => {
                            ids.push(format!("(failed at {at}: {e})"));
                            break;
                        }
                    }
                    at = at.saturating_add(8);
                    if at == u8::MAX {
                        break;
                    }
                }
                ids.truncate(count as usize + 1);
                let _ = writeln!(
                    out,
                    "    0x1B10 (index {index:#04x}) fn0: {} · {count} key ids:",
                    hidpp::hex(&p[..4])
                );
                for row in ids.chunks(16) {
                    let _ = writeln!(out, "      {}", row.join(" "));
                }
            }
            Err(e) => {
                let _ = writeln!(out, "    0x1B10 (index {index:#04x}): fn0 failed ({e})");
            }
        }
    }
    for (id, name) in [
        (0x4523u16, "0x4523"),
        (0x8051, "0x8051"),
        (0x8101, "0x8101"),
    ] {
        if let Ok(Some(index)) = dev.feature_index(id) {
            match dev.read_raw(index, 0, &[]) {
                Ok(p) => {
                    let _ = writeln!(
                        out,
                        "    {name} (index {index:#04x}) fn0: {}",
                        hidpp::hex(&p)
                    );
                }
                Err(e) => {
                    let _ = writeln!(out, "    {name} (index {index:#04x}) fn0 failed ({e})");
                }
            }
        }
    }
}

/// One thing heard while listening: a report, or a note such as "lost the
/// interface" when another program (like G HUB) resets the device.
struct Heard {
    at: Duration,
    source: usize,
    what: Result<Vec<u8>, String>,
}

/// An interface to listen to, and how to find it again if it disappears.
struct Source {
    path: CString,
    label: String,
    product_id: u16,
    interface: i32,
    usage_page: u16,
    usage: u16,
}

/// Feature index → feature id, per (interface, device index).
type FeatureTables = HashMap<(usize, u8), Option<Vec<(u8, u16)>>>;

/// Most reports kept while listening; more are only counted.
const LISTEN_MAX: usize = 60_000;
/// Answers to other programs that are exactly alike are shown this many
/// times; the rest are only counted (G HUB sends lighting many times a
/// second, which would bury everything else).
const SAME_ANSWER_SHOWN: usize = 2;
/// Answers of one kind (device, feature, function) shown at most.
const ANSWER_KIND_SHOWN: usize = 40;

/// Opens a listened-to interface: at its old path, or wherever the same
/// interface is now (its path can change when the device restarts).
fn reopen(source: &Source) -> Result<HidDevice, String> {
    let mut api = api()?;
    if let Ok(d) = api.open_path(&source.path) {
        return Ok(d);
    }
    api.refresh_devices().map_err(|e| e.to_string())?;
    let found = api
        .device_list()
        .find(|i| {
            i.vendor_id() == VENDOR_ID
                && i.product_id() == source.product_id
                && i.interface_number() == source.interface
                && i.usage_page() == source.usage_page
                && i.usage() == source.usage
        })
        .map(|i| i.path().to_owned());
    match found {
        Some(path) => api.open_path(&path).map_err(|e| e.to_string()),
        None => Err("not connected".into()),
    }
}

/// Records every report the Logitech vendor interfaces send for a while,
/// for finding out what an unknown key sends and what another program
/// (such as G HUB) asks the device. Only listens: it sends nothing until
/// the listening is over, and then only reads feature lists so the report
/// can name the features it heard. If an interface goes away (another
/// program restarted the device), it is opened again and listening goes on.
pub fn listen(seconds: u64) -> String {
    let seconds = seconds.clamp(3, 120);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "FreeTheInput {} · listened to Logitech devices for {seconds} s",
        env!("CARGO_PKG_VERSION")
    );
    let mut sources: Vec<Source> = Vec::new();
    {
        let mut api = match api() {
            Ok(a) => a,
            Err(e) => return e,
        };
        if let Err(e) = api.refresh_devices() {
            return format!("Couldn't list USB devices: {e}");
        }
        let mut seen = BTreeSet::new();
        for info in api.device_list() {
            if info.vendor_id() != VENDOR_ID || info.usage_page() < 0xFF00 {
                continue;
            }
            if !seen.insert(info.path().to_owned()) {
                continue;
            }
            sources.push(Source {
                path: info.path().to_owned(),
                label: format!(
                    "{} [{:04x}] if{} {:04x}:{:04x}",
                    info.product_string().unwrap_or("?"),
                    info.product_id(),
                    info.interface_number(),
                    info.usage_page(),
                    info.usage()
                ),
                product_id: info.product_id(),
                interface: info.interface_number(),
                usage_page: info.usage_page(),
                usage: info.usage(),
            });
        }
    }
    if sources.is_empty() {
        let _ = writeln!(out, "No Logitech vendor interfaces found.");
        return out;
    }
    let sources = Arc::new(sources);

    let start = Instant::now();
    let deadline = start + Duration::from_secs(seconds);
    let heard: Arc<Mutex<Vec<Heard>>> = Arc::new(Mutex::new(Vec::new()));
    let dropped = Arc::new(Mutex::new(0usize));
    let mut threads = Vec::new();
    for n in 0..sources.len() {
        let sources = Arc::clone(&sources);
        let heard = Arc::clone(&heard);
        let dropped = Arc::clone(&dropped);
        let spawned = thread::Builder::new()
            .name("logitech-listen".into())
            .spawn(move || {
                let note = |what: Result<Vec<u8>, String>| {
                    let at = start.elapsed();
                    let Ok(mut list) = heard.lock() else {
                        return;
                    };
                    if list.len() < LISTEN_MAX || what.is_err() {
                        list.push(Heard {
                            at,
                            source: n,
                            what,
                        });
                    } else if let Ok(mut d) = dropped.lock() {
                        *d += 1;
                    }
                };
                let source = &sources[n];
                let mut connected = true;
                let mut last_error = String::new();
                while Instant::now() < deadline {
                    let mut t = match reopen(source) {
                        Ok(d) => {
                            if !connected {
                                note(Err("open again, listening".into()));
                            }
                            connected = true;
                            HidTransport(d)
                        }
                        Err(e) => {
                            if connected || e != last_error {
                                note(Err(format!("can't open: {e}")));
                            }
                            connected = false;
                            last_error = e;
                            thread::sleep(Duration::from_millis(300));
                            continue;
                        }
                    };
                    while Instant::now() < deadline {
                        match t.read(Duration::from_millis(100)) {
                            Ok(Some(bytes)) => note(Ok(bytes)),
                            Ok(None) => {}
                            Err(e) => {
                                note(Err(format!("lost it: {e}")));
                                connected = false;
                                last_error.clear();
                                thread::sleep(Duration::from_millis(300));
                                break;
                            }
                        }
                    }
                }
            });
        if let Ok(handle) = spawned {
            threads.push(handle);
        }
    }
    for handle in threads {
        let _ = handle.join();
    }

    let _ = writeln!(out, "\nInterfaces:");
    for (n, source) in sources.iter().enumerate() {
        let _ = writeln!(out, "  [{n}] {}", source.label);
    }

    let mut heard = heard
        .lock()
        .map(|mut h| std::mem::take(&mut *h))
        .unwrap_or_default();
    heard.sort_by_key(|h| h.at);
    let dropped = dropped.lock().map(|d| *d).unwrap_or(0);

    // Names for the features heard, read now that listening is over.
    let mut tables: FeatureTables = HashMap::new();
    for h in &heard {
        if let Ok(bytes) = &h.what {
            if is_hidpp(bytes) {
                tables.entry((h.source, bytes[1])).or_insert(None);
            }
        }
    }
    for ((source, dev_index), table) in tables.iter_mut() {
        let Ok(d) = reopen(&sources[*source]) else {
            continue;
        };
        let mut t = HidTransport(d);
        let mut dev = HidppDevice {
            transport: &mut t,
            index: *dev_index,
            timeout: PROBE_TIMEOUT,
        };
        if let Ok(list) = dev.features() {
            *table = Some(list.iter().map(|f| (f.index, f.id)).collect());
        }
    }
    let name_of = |source: usize, dev_index: u8, feature_index: u8| -> Option<u16> {
        tables
            .get(&(source, dev_index))
            .and_then(|t| t.as_ref())
            .and_then(|t| t.iter().find(|(i, _)| *i == feature_index))
            .map(|(_, id)| *id)
    };

    let reports = heard.iter().filter(|h| h.what.is_ok()).count();
    let _ = writeln!(
        out,
        "\nHeard: {reports} reports{}",
        if dropped > 0 {
            format!(" (and {dropped} more not kept)")
        } else {
            String::new()
        }
    );
    let _ = writeln!(
        out,
        "Events and notes are all shown. Answers to programs (like G HUB) are \
         shown {SAME_ANSWER_SHOWN} times when exactly alike and {ANSWER_KIND_SHOWN} \
         times per kind; the summary counts everything."
    );
    let mut summary: BTreeMap<String, usize> = BTreeMap::new();
    let mut same: HashMap<(usize, Vec<u8>), usize> = HashMap::new();
    let mut kinds: HashMap<String, usize> = HashMap::new();
    let mut hidden = 0usize;
    for h in &heard {
        match &h.what {
            Ok(bytes) => {
                let what = describe_heard(bytes, |dev, idx| name_of(h.source, dev, idx));
                let kind = format!("[{}] {}", h.source, what);
                *summary.entry(kind.clone()).or_insert(0) += 1;
                let answer = is_hidpp(bytes) && bytes[3] & 0x0F != 0;
                if answer {
                    let alike = same
                        .entry((h.source, trim_zeros(bytes).to_vec()))
                        .or_insert(0);
                    *alike += 1;
                    let of_kind = kinds.entry(kind).or_insert(0);
                    *of_kind += 1;
                    if *alike > SAME_ANSWER_SHOWN || *of_kind > ANSWER_KIND_SHOWN {
                        hidden += 1;
                        continue;
                    }
                }
                let _ = writeln!(
                    out,
                    "  +{:>6.2}s [{}] {} · {}",
                    h.at.as_secs_f32(),
                    h.source,
                    what,
                    hidpp::hex(trim_zeros(bytes))
                );
            }
            Err(note) => {
                let _ = writeln!(
                    out,
                    "  +{:>6.2}s [{}] -- {note}",
                    h.at.as_secs_f32(),
                    h.source
                );
            }
        }
    }
    if hidden > 0 {
        let _ = writeln!(out, "  ({hidden} repeated answers not shown)");
    }
    if !summary.is_empty() {
        let _ = writeln!(out, "\nSummary:");
        for (what, n) in summary {
            let _ = writeln!(out, "  {n:>4} × {what}");
        }
    }
    out
}

/// One line of a test recipe.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    /// Use the device whose name contains this text.
    Device(String),
    /// Send a request: feature id, function, parameters.
    Send(u16, u8, Vec<u8>),
    /// Record everything the device sends for this many seconds.
    Listen(u32),
    /// Pause for this many milliseconds.
    Wait(u32),
}

/// Most a recipe may listen for in total, in seconds.
const RECIPE_MAX_SECONDS: u32 = 300;

/// Reads a test recipe: one step per line, `#` starts a comment.
/// `device <name>`, `send <feature hex> <function> [byte hex …]`,
/// `listen <seconds>`, `wait <ms>`.
fn parse_recipe(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    let mut listening = 0u32;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let bad = |why: &str| format!("Line {}: {why} ({line})", n + 1);
        let mut words = line.split_whitespace();
        let word = words.next().unwrap_or("").to_ascii_lowercase();
        let rest: Vec<&str> = words.collect();
        let hex = |w: &str| u8::from_str_radix(w.trim_start_matches("0x"), 16);
        match word.as_str() {
            "device" => {
                if rest.is_empty() {
                    return Err(bad("which device?"));
                }
                steps.push(Step::Device(rest.join(" ")));
            }
            "send" => {
                if rest.len() < 2 {
                    return Err(bad("send needs a feature and a function"));
                }
                let feature = u16::from_str_radix(rest[0].trim_start_matches("0x"), 16)
                    .map_err(|_| bad("the feature should be hex, like 8051"))?;
                let function = rest[1]
                    .parse::<u8>()
                    .ok()
                    .filter(|f| *f < 16)
                    .ok_or_else(|| bad("the function should be 0–15"))?;
                let params = rest[2..]
                    .iter()
                    .map(|w| hex(w))
                    .collect::<Result<Vec<u8>, _>>()
                    .map_err(|_| bad("parameters should be hex bytes, like 01 ff"))?;
                if params.len() > 16 {
                    return Err(bad("at most 16 parameter bytes"));
                }
                steps.push(Step::Send(feature, function, params));
            }
            "listen" => {
                let s = rest
                    .first()
                    .and_then(|w| w.parse::<u32>().ok())
                    .filter(|s| (1..=60).contains(s))
                    .ok_or_else(|| bad("listen needs 1–60 seconds"))?;
                listening += s;
                steps.push(Step::Listen(s));
            }
            "wait" => {
                let ms = rest
                    .first()
                    .and_then(|w| w.parse::<u32>().ok())
                    .filter(|ms| *ms <= 10_000)
                    .ok_or_else(|| bad("wait needs 0–10000 milliseconds"))?;
                steps.push(Step::Wait(ms));
            }
            _ => return Err(bad("unknown step")),
        }
    }
    if listening > RECIPE_MAX_SECONDS {
        return Err(format!(
            "The recipe listens for {listening} s in total; the most is {RECIPE_MAX_SECONDS} s."
        ));
    }
    if steps.len() > 400 {
        return Err("The recipe has more than 400 steps.".into());
    }
    Ok(steps)
}

/// Finds a HID++ 2.0 device: one whose name contains `wanted`, or the first
/// keyboard. Returns its interface path, device index and name.
fn find_device(wanted: Option<&str>) -> Result<(CString, u8, String), String> {
    let mut api = api()?;
    api.refresh_devices()
        .map_err(|e| format!("Couldn't list USB devices: {e}"))?;
    let wanted = wanted.map(|w| w.to_lowercase());
    for iface in interfaces(&api) {
        let Ok(d) = api.open_path(&iface.path) else {
            continue;
        };
        let mut t = HidTransport(d);
        let slots: Vec<u8> = if iface.receiver {
            (1..=6).collect()
        } else {
            vec![hidpp::DIRECT]
        };
        for slot in slots {
            let mut dev = HidppDevice {
                transport: &mut t,
                index: slot,
                timeout: PROBE_TIMEOUT,
            };
            let Ok((2.., _)) = dev.protocol_version() else {
                continue;
            };
            let (name, kind) = match dev.feature_index(feature::DEVICE_NAME) {
                Ok(Some(i)) => (
                    dev.name(i).unwrap_or_else(|_| iface.product.clone()),
                    dev.kind(i).unwrap_or(0xFF),
                ),
                _ => (iface.product.clone(), 0xFF),
            };
            let hit = match &wanted {
                Some(w) => name.to_lowercase().contains(w.as_str()),
                None => kind == 0,
            };
            if hit {
                return Ok((iface.path.clone(), slot, name));
            }
        }
    }
    Err(match wanted {
        Some(w) => format!("No Logitech device named like \"{w}\" answered."),
        None => "No Logitech keyboard answered.".into(),
    })
}

/// Runs a test recipe (see [`parse_recipe`]) against one device and reports
/// every answer and everything the device sent while listening. For working
/// out undocumented features, such as how the G915 X hands its G-keys to
/// software. Sends exactly what the recipe says, nothing else.
pub fn run_recipe(text: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "FreeTheInput {} · test recipe",
        env!("CARGO_PKG_VERSION")
    );
    let steps = match parse_recipe(text) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(out, "Not run: {e}");
            return out;
        }
    };
    let wanted = steps.iter().find_map(|s| match s {
        Step::Device(d) => Some(d.clone()),
        _ => None,
    });
    let (path, index, name) = match find_device(wanted.as_deref()) {
        Ok(t) => t,
        Err(e) => {
            let _ = writeln!(out, "Not run: {e}");
            return out;
        }
    };
    let device = match api().and_then(|a| a.open_path(&path).map_err(|e| e.to_string())) {
        Ok(d) => d,
        Err(e) => {
            let _ = writeln!(out, "Not run: couldn't open {name}: {e}");
            return out;
        }
    };
    let mut t = HidTransport(device);
    let mut dev = HidppDevice {
        transport: &mut t,
        index,
        timeout: Duration::from_millis(1500),
    };
    let table: Vec<(u8, u16)> = dev
        .features()
        .map(|f| f.iter().map(|f| (f.index, f.id)).collect())
        .unwrap_or_default();
    let _ = writeln!(out, "Device: {name} (index {index:#04x})\n");
    let start = Instant::now();
    let stamp = |start: Instant| format!("+{:>6.2}s", start.elapsed().as_secs_f32());
    let mut events_total = 0usize;
    for (n, step) in steps.iter().enumerate() {
        match step {
            Step::Device(_) => {}
            Step::Wait(ms) => thread::sleep(Duration::from_millis(u64::from(*ms))),
            Step::Send(id, function, params) => {
                let label = format!("send {id:04x} fn {function} [{}]", hidpp::hex(params));
                let Some(fi) = table.iter().find(|(_, f)| f == id).map(|(i, _)| *i) else {
                    let _ = writeln!(
                        out,
                        "{} {label}: the device doesn't have {id:04x}",
                        stamp(start)
                    );
                    continue;
                };
                match dev.read_raw(fi, *function, params) {
                    Ok(p) => {
                        let _ = writeln!(
                            out,
                            "{} {label} → {}",
                            stamp(start),
                            hidpp::hex(trim_zeros(&p))
                        );
                    }
                    Err(e) => {
                        let _ = writeln!(out, "{} {label} → error: {e}", stamp(start));
                    }
                }
            }
            Step::Listen(seconds) => {
                let _ = writeln!(out, "{} listen {seconds} s (step {}):", stamp(start), n + 1);
                let until = Instant::now() + Duration::from_secs(u64::from(*seconds));
                let mut heard = 0usize;
                while Instant::now() < until {
                    match dev.transport.read(Duration::from_millis(100)) {
                        Ok(Some(r)) => {
                            let what = describe_heard(&r, |d, i| {
                                (d == index)
                                    .then(|| table.iter().find(|(x, _)| *x == i).map(|(_, f)| *f))
                                    .flatten()
                            });
                            let event = is_hidpp(&r) && r[3] & 0x0F == 0 && r[2] != 0xFF;
                            if event {
                                events_total += 1;
                            }
                            heard += 1;
                            let _ = writeln!(
                                out,
                                "  {} {}{what} · {}",
                                stamp(start),
                                if event { "★ " } else { "" },
                                hidpp::hex(trim_zeros(&r))
                            );
                        }
                        Ok(None) => {}
                        Err(e) => {
                            let _ = writeln!(out, "  {} stopped listening: {e}", stamp(start));
                            break;
                        }
                    }
                }
                if heard == 0 {
                    let _ = writeln!(out, "  (nothing)");
                }
            }
        }
    }
    let _ = writeln!(
        out,
        "\nDone. Events heard (marked ★): {events_total}. If the keyboard acts oddly, unplug it and plug it back in."
    );
    out
}

/// Whether a report is HID++ (short, long or very long).
fn is_hidpp(r: &[u8]) -> bool {
    r.len() >= 4 && matches!(r[0], 0x10..=0x12)
}

/// A short description of a heard report: which device and feature it
/// came from, and whether it's an event or the answer to a request.
fn describe_heard(r: &[u8], feature_id: impl Fn(u8, u8) -> Option<u16>) -> String {
    if !is_hidpp(r) {
        return format!("report {:#04x}", r.first().copied().unwrap_or(0));
    }
    let dev = r[1];
    if r[2] == 0xFF || r[2] == 0x8F {
        return format!("dev {dev:#04x} error answer");
    }
    if r[0] == 0x10 && (0x80..=0x83).contains(&r[2]) {
        return format!("dev {dev:#04x} receiver register {:#04x} answer", r[3]);
    }
    if r[0] == 0x10 && (0x40..0x50).contains(&r[2]) {
        return format!("dev {dev:#04x} receiver notice {:#04x}", r[2]);
    }
    let function = r[3] >> 4;
    let sw = r[3] & 0x0F;
    let feature = match feature_id(dev, r[2]) {
        Some(id) => {
            let name = hidpp::feature_name(id);
            if name.is_empty() {
                format!("{id:04x}")
            } else {
                format!("{id:04x} {name}")
            }
        }
        None => format!("index {:#04x}", r[2]),
    };
    let kind = match sw {
        0 => "event".to_string(),
        0x0B => "answer to FreeTheInput".to_string(),
        n => format!("answer to software id {n:#x}"),
    };
    format!("dev {dev:#04x} feature {feature} fn {function} {kind}")
}

/// A report without its trailing zero bytes (keeps the first four).
fn trim_zeros(r: &[u8]) -> &[u8] {
    let end = r.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    &r[..end.max(4).min(r.len())]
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
    // Keys software might be able to take (read-only: counts and details).
    describe_controls(out, &mut dev);
    if let Ok(Some(g)) = dev.feature_index(feature::GKEYS) {
        let n = dev
            .gkey_count(g)
            .map(|n| n.to_string())
            .unwrap_or_else(|e| e.to_string());
        let _ = writeln!(out, "    G-keys: {n} (feature index {g:#04x})");
    }
    if let Ok(Some(rgb)) = dev.feature_index(feature::RGB_EFFECTS) {
        let mode = match dev.rgb_power_mode(rgb) {
            Ok(hidpp::RGB_FULL) => "full".to_string(),
            Ok(hidpp::RGB_POWER_SAVE) => "power save (dimmed)".to_string(),
            Ok(hidpp::RGB_POWER_OFF) => "off (asleep)".to_string(),
            Ok(m) => format!("mode {m}"),
            Err(e) => e.to_string(),
        };
        let control = match dev.rgb_sw_control(rgb) {
            Ok((c, e)) => format!("software control {c:#04x}, events {e:#04x}"),
            Err(e) => e.to_string(),
        };
        let _ = writeln!(out, "    Lights power: {mode}; {control}");
    }
    if let Ok(Some(pk)) = dev.feature_index(feature::PER_KEY_LIGHTING_V2) {
        let line = match dev.per_key_zones(pk) {
            Ok(z) => format!("{} zones", z.len()),
            Err(e) => e.to_string(),
        };
        let _ = writeln!(
            out,
            "    Per-key lighting: {line} (feature index {pk:#04x})"
        );
    }
    for (id, kind) in [
        (feature::UNIFIED_BATTERY, hidpp::BatteryFeature::Unified),
        (feature::BATTERY_STATUS, hidpp::BatteryFeature::Status),
        (feature::BATTERY_VOLTAGE, hidpp::BatteryFeature::Voltage),
    ] {
        if let Ok(Some(index)) = dev.feature_index(id) {
            let raw = dev.read_raw(
                index,
                if id == feature::UNIFIED_BATTERY { 1 } else { 0 },
                &[],
            );
            let line = match raw {
                Ok(p) => format!("{:?} · {}", dev.battery(kind, index), hidpp::hex(&p[..4])),
                Err(e) => e.to_string(),
            };
            let _ = writeln!(out, "    Battery {id:#06x} (index {index:#04x}): {line}");
        }
    }
    if let Ok(Some(spy)) = dev.feature_index(feature::MOUSE_BUTTON_SPY) {
        let line = match dev.spy_count(spy) {
            Ok(n) => match dev.spy_mapping(spy, n) {
                Ok(map) => format!("{n} buttons, mapping {map:?}"),
                Err(e) => format!("{n} buttons ({e})"),
            },
            Err(e) => e.to_string(),
        };
        let _ = writeln!(out, "    Button spy: {line}");
    }
    for (id, what) in [
        (
            feature::RGB_EFFECTS,
            "RGB effects (0x8071): lighting for mice and keyboards",
        ),
        (
            feature::PER_KEY_LIGHTING_V2,
            "Per-key lighting (0x8081): used for Reactive",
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
    fn only_still_lighting_is_resent_every_time() {
        let req = |look| LightingRequest {
            look,
            rgb: [1, 2, 3],
            brightness: 100,
            speed: 50,
        };
        assert!(resend_always(&req(Look::Static)));
        assert!(resend_always(&req(Look::Off)));
        assert!(!resend_always(&req(Look::Breathing)));
        assert!(!resend_always(&req(Look::Spectrum)));
        assert!(!resend_always(&req(Look::Cycle)));
    }

    #[test]
    fn recipes_are_read() {
        let steps = parse_recipe(
            "# comment\ndevice G915 X\nsend 8051 1\nsend 1b05 4 01 FF # note\n\nlisten 8\nwait 200",
        )
        .unwrap();
        assert_eq!(
            steps,
            vec![
                Step::Device("G915 X".into()),
                Step::Send(0x8051, 1, vec![]),
                Step::Send(0x1B05, 4, vec![0x01, 0xFF]),
                Step::Listen(8),
                Step::Wait(200),
            ]
        );
        assert!(parse_recipe("send 8051").is_err());
        assert!(parse_recipe("send 8051 16").is_err());
        assert!(parse_recipe("send 8051 1 zz").is_err());
        assert!(parse_recipe("listen 0").is_err());
        assert!(parse_recipe("jump 3").is_err());
        assert!(parse_recipe(&"listen 60\n".repeat(6)).is_err());
    }

    #[test]
    fn heard_reports_are_described() {
        let names = |dev: u8, idx: u8| (dev == 0xFF && idx == 0x0E).then_some(0x8051u16);
        let event = [0x11, 0xFF, 0x0E, 0x00, 0x01, 0, 0, 0];
        assert_eq!(
            describe_heard(&event, names),
            "dev 0xff feature 8051 fn 0 event"
        );
        let answer = [0x11, 0xFF, 0x06, 0x5B, 0x01];
        assert_eq!(
            describe_heard(&answer, names),
            "dev 0xff feature index 0x06 fn 5 answer to FreeTheInput"
        );
        let ghub = [0x11, 0xFF, 0x0E, 0x2C, 0x01];
        assert!(describe_heard(&ghub, names).ends_with("fn 2 answer to software id 0xc"));
        let notice = [0x10, 0x01, 0x41, 0x04, 0x61, 0x8a, 0x40];
        assert_eq!(
            describe_heard(&notice, names),
            "dev 0x01 receiver notice 0x41"
        );
        let register = [0x10, 0xFF, 0x81, 0x00, 0x00, 0x01, 0x00];
        assert_eq!(
            describe_heard(&register, names),
            "dev 0xff receiver register 0x00 answer"
        );
        assert_eq!(describe_heard(&[0x01, 0x02], names), "report 0x01");
        assert_eq!(trim_zeros(&event), &event[..5]);
        assert_eq!(trim_zeros(&[0x11, 0, 0, 0, 0, 0]), &[0x11, 0, 0, 0]);
    }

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
    fn button_ids_follow_g_hub_numbering() {
        assert_eq!(button_id(0), "left");
        assert_eq!(button_id(4), "side_front");
        assert_eq!(button_id(5), "g6");
        assert_eq!(button_label(10), "G11");
        assert_eq!(slot_of("g6", 11), Some(5));
        assert_eq!(slot_of("g12", 11), None);
        assert_eq!(slot_of("dpi", 11), None);
    }

    #[test]
    fn taking_over_buttons_and_handing_back() {
        use crate::hidpp::testing::FakeDevice;
        let t = Duration::from_millis(50);
        let mut fake = FakeDevice::g903_hero();
        let (caps, spy) = {
            let mut dev = HidppDevice {
                transport: &mut fake,
                index: 1,
                timeout: t,
            };
            let index = dev.feature_index(feature::ADJUSTABLE_DPI).unwrap().unwrap();
            let rate = dev.feature_index(feature::REPORT_RATE).unwrap().unwrap();
            let caps = DpiCaps {
                index,
                range: dev.dpi_range(index).unwrap(),
                rate: Some((rate, dev.report_rates(rate).unwrap())),
                profiles: dev.feature_index(feature::ONBOARD_PROFILES).unwrap(),
            };
            let spy = dev
                .feature_index(feature::MOUSE_BUTTON_SPY)
                .unwrap()
                .unwrap();
            (caps, spy)
        };
        let f = Found {
            path: CString::new("test-takeover").unwrap(),
            product_id: 0xC53A,
            slot: 1,
            name: "G903".into(),
            kind: 3,
            via_receiver: true,
            lighting: None,
            dpi: Some(caps.clone()),
            buttons: Some(ButtonCaps {
                index: spy,
                count: 11,
            }),
            status_index: None,
            rgb_index: None,
            gkeys: None,
            per_key: None,
            battery: None,
        };
        let req = HostRequest {
            takeover: true,
            dpi: 1600,
            profile: "a".into(),
            resume: true,
            rate_hz: 500,
            // The left button is never taken; unknown ids are ignored.
            captured: vec![
                "left".into(),
                "side_back".into(),
                "g6".into(),
                "nope".into(),
            ],
        };
        let what = {
            let mut dev = HidppDevice {
                transport: &mut fake,
                index: 1,
                timeout: t,
            };
            take_over(&mut dev, &f, &caps, &req).unwrap().0
        };
        assert!(what.contains("2 button(s)"), "{what}");
        assert_eq!(fake.onboard_mode, hidpp::HOST_MODE);
        assert!(fake.spying);
        assert_eq!(fake.dpi, 1600);
        assert_eq!(fake.rate_ms, 2);
        assert_eq!(fake.spy_mapping, vec![1, 2, 3, 0, 5, 0, 7, 8, 9, 10, 11]);

        let what = {
            let mut dev = HidppDevice {
                transport: &mut fake,
                index: 1,
                timeout: t,
            };
            hand_back(&mut dev, &f.key(), caps.profiles).unwrap()
        };
        assert!(what.contains("built-in"));
        assert_eq!(fake.spy_mapping, hidpp::identity_mapping(11));
        assert!(!fake.spying);
        assert_eq!(fake.onboard_mode, hidpp::ONBOARD_MODE);
        assert!(controlled().lock().unwrap().get(&f.key()).is_none());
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
            buttons: None,
            status_index: None,
            rgb_index: None,
            gkeys: None,
            per_key: None,
            battery: None,
        };
        assert!(f.is_mouse() && !f.is_keyboard());
        f.kind = 0;
        assert!(f.is_keyboard() && !f.is_mouse());
        assert_eq!(f.key(), "logitech:x:1");
    }

    #[test]
    fn coming_back_to_a_profile_picks_up_its_dpi() {
        let req = |profile: &str, dpi, resume| HostRequest {
            takeover: true,
            dpi,
            profile: profile.into(),
            resume,
            rate_hz: 1000,
            captured: Vec::new(),
        };
        let mut left = LeftAt::new();
        // Never left: the profile's own DPI.
        assert_eq!(resume_dpi(&left, "m", &req("game", 800, true)), 800);
        // Left at 1600 (DPI button): back at 1600.
        left.insert(("m".into(), "game".into()), (800, 1600));
        assert_eq!(resume_dpi(&left, "m", &req("game", 800, true)), 1600);
        // Another mouse, or another profile: their own.
        assert_eq!(resume_dpi(&left, "other", &req("game", 800, true)), 800);
        assert_eq!(resume_dpi(&left, "m", &req("desktop", 400, true)), 400);
        // The profile's DPI changed since: the new one.
        assert_eq!(resume_dpi(&left, "m", &req("game", 1200, true)), 1200);
        // "Always use one DPI": always that one.
        assert_eq!(resume_dpi(&left, "m", &req("game", 800, false)), 800);
    }
}
