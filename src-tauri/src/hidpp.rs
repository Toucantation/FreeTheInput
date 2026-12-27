//! Logitech HID++ 2.0, the protocol Logitech mice and keyboards speak over
//! USB and through their wireless receivers (Lightspeed, Unifying, Bolt).
//!
//! Every request is a 20-byte "long" report:
//! `[0x11, device index, feature index, function << 4 | software id, 16 parameter bytes]`.
//! Devices list the features they support (DPI, buttons, G-keys, ...); the
//! root feature (always index 0) looks up which index a feature lives at.
//! Multi-byte numbers are big-endian.
//!
//! This module only uses the standard library: the actual USB access is
//! behind [`Transport`], so the protocol can be tested with a pretend device.
//! FreeTheInput doesn't use the lighting features; they're only named in
//! the diagnostics.

use std::fmt;
use std::time::{Duration, Instant};

pub const REPORT_SHORT: u8 = 0x10;
pub const REPORT_LONG: u8 = 0x11;
pub const LONG_LEN: usize = 20;
/// Our software id (1–15), so we recognize answers to our own requests.
pub const SW_ID: u8 = 0x0B;
/// Device index for a device plugged in directly (not through a receiver).
pub const DIRECT: u8 = 0xFF;

pub mod feature {
    pub const ROOT: u16 = 0x0000;
    pub const FEATURE_SET: u16 = 0x0001;
    pub const DEVICE_NAME: u16 = 0x0005;
    pub const ADJUSTABLE_DPI: u16 = 0x2201;
    pub const EXTENDED_DPI: u16 = 0x2202;
    pub const REPORT_RATE: u16 = 0x8060;
    pub const EXTENDED_REPORT_RATE: u16 = 0x8061;
    pub const RGB_EFFECTS: u16 = 0x8071;
    pub const PER_KEY_LIGHTING_V2: u16 = 0x8081;
    pub const ONBOARD_PROFILES: u16 = 0x8100;
    pub const MOUSE_BUTTON_SPY: u16 = 0x8110;
    pub const WIRELESS_STATUS: u16 = 0x1D4B;
    pub const BATTERY_STATUS: u16 = 0x1000;
    pub const BATTERY_VOLTAGE: u16 = 0x1001;
    pub const UNIFIED_BATTERY: u16 = 0x1004;
    pub const GKEYS: u16 = 0x8010;
    pub const REPROG_CONTROLS_V4: u16 = 0x1B04;
    pub const REPROG_CONTROLS_V5: u16 = 0x1B05;
    pub const CONTROL_LIST: u16 = 0x1B10;
}

/// Readable name of a feature, for diagnostics.
pub fn feature_name(id: u16) -> &'static str {
    match id {
        0x0000 => "Root",
        0x0001 => "Feature set",
        0x0003 => "Firmware info",
        0x0005 => "Device name",
        0x1000 => "Battery",
        0x1001 => "Battery voltage",
        0x1004 => "Unified battery",
        0x1814 => "Change host",
        0x1B04 => "Reprogrammable buttons v4",
        0x1B05 => "Reprogrammable keys (newer)",
        0x1B10 => "Control list",
        0x8101 => "Profile management",
        0x8040 => "Brightness",
        0x4540 => "Keyboard layout",
        0x1D4B => "Wireless status",
        0x2201 => "Adjustable DPI",
        0x2202 => "Extended DPI",
        0x8060 => "Report rate",
        0x8061 => "Extended report rate",
        0x8070 => "Color LED effects",
        0x8071 => "RGB effects",
        0x8080 => "Per-key lighting",
        0x8081 => "Per-key lighting v2",
        0x8100 => "Onboard profiles",
        0x8110 => "Mouse button spy",
        0x8010 => "G-keys",
        0x8020 => "M-keys",
        _ => "",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No answer in time: usually a wireless device that is asleep or off.
    Timeout,
    /// The device refused the request (HID++ 2.0 error code).
    Device(u8),
    /// The receiver refused the request (HID++ 1.0 error code), e.g. no
    /// device paired at that index.
    Receiver(u8),
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Timeout => write!(f, "no answer (the device may be asleep or switched off)"),
            Error::Device(code) => {
                let what = match code {
                    1 => "unknown",
                    2 => "invalid argument",
                    3 => "out of range",
                    4 => "hardware error",
                    5 => "internal error",
                    6 => "invalid feature index",
                    7 => "invalid function",
                    8 => "busy",
                    9 => "unsupported",
                    _ => "error",
                };
                write!(f, "device said {what} (code {code})")
            }
            Error::Receiver(code) => {
                let what = match code {
                    0x01 => "not supported by this device (HID++ 1.0)",
                    0x08 => "no device at this slot",
                    0x09 => "device not reachable",
                    _ => "error",
                };
                write!(f, "receiver said {what} (code {code:#04x})")
            }
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Something that can send and receive HID reports (a USB handle, or a fake).
pub trait Transport {
    fn write(&mut self, report: &[u8]) -> Result<(), String>;
    /// Returns the next report, or None if nothing arrives within `timeout`.
    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String>;
}

/// Sends one request and waits for its answer. Unrelated reports (key
/// presses, battery news, answers meant for other programs) are skipped.
pub fn request(
    t: &mut dyn Transport,
    device: u8,
    feature_index: u8,
    function: u8,
    params: &[u8],
    timeout: Duration,
) -> Result<[u8; 16], Error> {
    let mut msg = [0u8; LONG_LEN];
    msg[0] = REPORT_LONG;
    msg[1] = device;
    msg[2] = feature_index;
    msg[3] = (function << 4) | SW_ID;
    let n = params.len().min(16);
    msg[4..4 + n].copy_from_slice(&params[..n]);
    t.write(&msg).map_err(Error::Io)?;

    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::Timeout);
        }
        let Some(r) = t.read(left).map_err(Error::Io)? else {
            return Err(Error::Timeout);
        };
        if r.len() < 7 || r[1] != device {
            continue;
        }
        // HID++ 2.0 error: [0x11, dev, 0xFF, feature index, function|sw, code]
        if r[0] == REPORT_LONG && r[2] == 0xFF && r[3] == feature_index && r[4] == msg[3] {
            return Err(Error::Device(r[5]));
        }
        // HID++ 1.0 error: [0x10, dev, 0x8F, feature index, function|sw, code]
        if (r[0] == REPORT_SHORT || r[0] == REPORT_LONG)
            && r[2] == 0x8F
            && r[3] == feature_index
            && r[4] == msg[3]
        {
            return Err(Error::Receiver(r[5]));
        }
        if r[0] == REPORT_LONG && r[2] == feature_index && r[3] == msg[3] && r.len() >= LONG_LEN {
            let mut out = [0u8; 16];
            out.copy_from_slice(&r[4..LONG_LEN]);
            return Ok(out);
        }
    }
}

fn be16(hi: u8, lo: u8) -> u16 {
    u16::from_be_bytes([hi, lo])
}

/// Talks to one device (one slot on a receiver, or a directly plugged device).
pub struct Device<'a> {
    pub transport: &'a mut dyn Transport,
    pub index: u8,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureInfo {
    pub index: u8,
    pub id: u16,
    pub version: u8,
}

/// Device kinds reported by the Device Name feature.
pub fn kind_name(kind: u8) -> &'static str {
    match kind {
        0 => "keyboard",
        1 => "remote control",
        2 => "numpad",
        3 => "mouse",
        4 => "touchpad",
        5 => "trackball",
        6 => "presenter",
        7 => "receiver",
        8 => "headset",
        _ => "other",
    }
}

impl Device<'_> {
    fn call(&mut self, feature_index: u8, function: u8, params: &[u8]) -> Result<[u8; 16], Error> {
        request(
            self.transport,
            self.index,
            feature_index,
            function,
            params,
            self.timeout,
        )
    }

    /// Calls a function and returns its raw answer. Only for read-only
    /// functions (diagnostics of features FreeTheInput doesn't know yet).
    pub fn read_raw(
        &mut self,
        feature_index: u8,
        function: u8,
        params: &[u8],
    ) -> Result<[u8; 16], Error> {
        self.call(feature_index, function, params)
    }

    /// HID++ version, e.g. (4, 2). Also a cheap "are you there?" check.
    pub fn protocol_version(&mut self) -> Result<(u8, u8), Error> {
        let p = self.call(0, 1, &[0, 0, 0x5A])?;
        Ok((p[0], p[1]))
    }

    /// Where a feature lives on this device, or None if it doesn't have it.
    pub fn feature_index(&mut self, id: u16) -> Result<Option<u8>, Error> {
        let [hi, lo] = id.to_be_bytes();
        let p = self.call(0, 0, &[hi, lo])?;
        Ok(if p[0] == 0 { None } else { Some(p[0]) })
    }

    /// Every feature the device supports.
    pub fn features(&mut self) -> Result<Vec<FeatureInfo>, Error> {
        let Some(set) = self.feature_index(feature::FEATURE_SET)? else {
            return Ok(Vec::new());
        };
        let count = self.call(set, 0, &[])?[0];
        let mut out = vec![FeatureInfo {
            index: 0,
            id: feature::ROOT,
            version: 0,
        }];
        for i in 1..=count {
            let p = self.call(set, 1, &[i])?;
            out.push(FeatureInfo {
                index: i,
                id: be16(p[0], p[1]),
                version: p[3],
            });
        }
        Ok(out)
    }

    pub fn name(&mut self, name_index: u8) -> Result<String, Error> {
        let len = self.call(name_index, 0, &[])?[0] as usize;
        let mut bytes = Vec::with_capacity(len);
        while bytes.len() < len {
            let p = self.call(name_index, 1, &[bytes.len() as u8])?;
            let take = (len - bytes.len()).min(16);
            bytes.extend_from_slice(&p[..take]);
        }
        let text = String::from_utf8_lossy(&bytes);
        Ok(text.trim_end_matches('\0').trim().to_string())
    }

    pub fn kind(&mut self, name_index: u8) -> Result<u8, Error> {
        Ok(self.call(name_index, 2, &[])?[0])
    }

    /// DPI values the sensor supports (feature 0x2201, sensor 0).
    pub fn dpi_range(&mut self, dpi_index: u8) -> Result<DpiRange, Error> {
        let p = self.call(dpi_index, 1, &[0])?;
        Ok(parse_dpi_list(&p[1..13]))
    }

    pub fn dpi(&mut self, dpi_index: u8) -> Result<u32, Error> {
        let p = self.call(dpi_index, 2, &[0])?;
        Ok(be16(p[1], p[2]) as u32)
    }

    pub fn set_dpi(&mut self, dpi_index: u8, dpi: u32) -> Result<(), Error> {
        let [hi, lo] = (dpi.min(0xDFFF) as u16).to_be_bytes();
        self.call(dpi_index, 3, &[0, hi, lo]).map(|_| ())
    }

    /// Polling rates the device supports, in Hz (feature 0x8060).
    pub fn report_rates(&mut self, rate_index: u8) -> Result<Vec<u32>, Error> {
        let mask = self.call(rate_index, 0, &[])?[0];
        Ok((0..8u32)
            .filter(|bit| mask & (1 << bit) != 0)
            .map(|bit| 1000 / (bit + 1))
            .collect())
    }

    pub fn report_rate_ms(&mut self, rate_index: u8) -> Result<u8, Error> {
        Ok(self.call(rate_index, 1, &[])?[0])
    }

    pub fn set_report_rate_ms(&mut self, rate_index: u8, ms: u8) -> Result<(), Error> {
        self.call(rate_index, 2, &[ms]).map(|_| ())
    }

    /// Whether the mouse follows its built-in profile (ONBOARD_MODE) or
    /// the computer (HOST_MODE). Feature 0x8100.
    pub fn onboard_mode(&mut self, profiles_index: u8) -> Result<u8, Error> {
        Ok(self.call(profiles_index, 2, &[])?[0])
    }

    pub fn set_onboard_mode(&mut self, profiles_index: u8, mode: u8) -> Result<(), Error> {
        self.call(profiles_index, 1, &[mode]).map(|_| ())
    }

    /// Number of G-keys (feature 0x8010).
    pub fn gkey_count(&mut self, gkey_index: u8) -> Result<u8, Error> {
        Ok(self.call(gkey_index, 0, &[])?[0])
    }

    /// On: G-keys stop doing what the keyboard has stored and are reported
    /// to software instead. Off: back to the keyboard's own behavior.
    pub fn set_gkeys_to_software(&mut self, gkey_index: u8, on: bool) -> Result<(), Error> {
        self.call(gkey_index, 2, &[on as u8]).map(|_| ())
    }

    /// Full Key Customization (0x1B05, G915 X): whether it's on now and
    /// whether it comes on at power-up. While it's on, the G-keys report
    /// numbers the keyboard hands out (they can change after a power-up);
    /// while it's off, they type F13–F21.
    pub fn key_customization(&mut self, fkc_index: u8) -> Result<(bool, bool), Error> {
        let now = self.call(fkc_index, 3, &[0, 0, 0])?[0] & 0x01 != 0;
        let at_power_up = self.call(fkc_index, 1, &[0])?[0] != 0;
        Ok((now, at_power_up))
    }

    /// Switches Full Key Customization (0x1B05) on or off, now and at
    /// power-up.
    pub fn set_key_customization(&mut self, fkc_index: u8, on: bool) -> Result<(), Error> {
        self.call(fkc_index, 3, &[0x01, on as u8, 0])?;
        self.call(fkc_index, 1, &[0x01, on as u8]).map(|_| ())
    }

    /// Number of buttons the button spy (feature 0x8110) knows about.
    pub fn spy_count(&mut self, spy_index: u8) -> Result<u8, Error> {
        Ok(self.call(spy_index, 0, &[])?[0])
    }

    /// Starts sending a report every time a button is pressed or released.
    pub fn start_spy(&mut self, spy_index: u8) -> Result<(), Error> {
        self.call(spy_index, 1, &[]).map(|_| ())
    }

    pub fn stop_spy(&mut self, spy_index: u8) -> Result<(), Error> {
        self.call(spy_index, 2, &[]).map(|_| ())
    }

    /// Which normal mouse button each physical button sends: one byte per
    /// button, 1 = left click, 2 = right click, ... and 0 = nothing.
    pub fn spy_mapping(&mut self, spy_index: u8, count: u8) -> Result<Vec<u8>, Error> {
        let p = self.call(spy_index, 3, &[])?;
        Ok(p[..(count as usize).min(16)].to_vec())
    }

    /// Changes what each physical button sends. It only takes effect in host
    /// mode, and the mouse forgets it when it is switched off.
    pub fn set_spy_mapping(&mut self, spy_index: u8, mapping: &[u8]) -> Result<(), Error> {
        self.call(spy_index, 4, mapping).map(|_| ())
    }
}

/// The mouse follows its built-in (onboard) profile.
pub const ONBOARD_MODE: u8 = 1;
/// The computer is in control of DPI and polling rate.
pub const HOST_MODE: u8 = 2;

/// DPI values a sensor supports: a range with a step, or a short list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DpiRange {
    pub min: u32,
    pub max: u32,
    /// 0 when the device lists separate values instead of a range.
    pub step: u32,
    /// The separate values, when there's no range.
    pub values: Vec<u32>,
}

impl DpiRange {
    /// The closest DPI the sensor can actually do.
    pub fn snap(&self, dpi: u32) -> u32 {
        if !self.values.is_empty() {
            return *self
                .values
                .iter()
                .min_by_key(|v| v.abs_diff(dpi))
                .unwrap_or(&dpi);
        }
        let clamped = dpi.clamp(self.min, self.max.max(self.min));
        if self.step == 0 {
            return clamped;
        }
        let steps = ((clamped - self.min) as f64 / self.step as f64).round() as u32;
        (self.min + steps * self.step).min(self.max)
    }
}

/// Decodes getSensorDpiList: 16-bit entries, ending with 0. An entry whose
/// top three bits are set is a range step (low 13 bits) between the value
/// before it and the value after it.
pub fn parse_dpi_list(bytes: &[u8]) -> DpiRange {
    let mut values = Vec::new();
    let mut step = 0u32;
    for pair in bytes.chunks_exact(2) {
        let e = u16::from_be_bytes([pair[0], pair[1]]);
        if e == 0 {
            break;
        }
        if e >> 13 == 0b111 {
            step = (e & 0x1FFF) as u32;
        } else {
            values.push(e as u32);
        }
    }
    let min = values.first().copied().unwrap_or(0);
    let max = values.last().copied().unwrap_or(0);
    if step > 0 {
        DpiRange {
            min,
            max,
            step,
            values: Vec::new(),
        }
    } else {
        DpiRange {
            min,
            max,
            step: 0,
            values,
        }
    }
}

/// Polling rate in Hz → report interval in ms, if the device can do it.
pub fn hz_to_ms(hz: u32) -> Option<u8> {
    if hz == 0 || 1000 % hz != 0 {
        return None;
    }
    u8::try_from(1000 / hz).ok()
}

/// Sends a short HID++ 1.0 receiver request (index 0xFF) and waits for the
/// answer: [0x10, 0xFF, sub_id, address, 3 bytes].
fn receiver_request(
    t: &mut dyn Transport,
    sub_id: u8,
    address: u8,
    params: [u8; 3],
    timeout: Duration,
) -> Result<[u8; 3], Error> {
    let msg = [
        REPORT_SHORT,
        DIRECT,
        sub_id,
        address,
        params[0],
        params[1],
        params[2],
    ];
    t.write(&msg).map_err(Error::Io)?;
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Some(r) = (if left.is_zero() {
            None
        } else {
            t.read(left).map_err(Error::Io)?
        }) else {
            return Err(Error::Timeout);
        };
        if r.len() < 7 || r[1] != DIRECT {
            continue;
        }
        if r[2] == 0x8F && r[3] == sub_id && r[4] == address {
            return Err(Error::Receiver(r[5]));
        }
        if r[2] == sub_id && r[3] == address {
            return Ok([r[4], r[5], r[6]]);
        }
    }
}

/// What a receiver keeps about a device paired to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paired {
    /// The device's own product id (its receiver has another).
    pub product_id: u16,
    /// As HID++ 2.0 numbers them: 0 keyboard, 3 mouse, 4 touchpad,
    /// 5 trackball; 0xFF anything else.
    pub kind: u8,
    /// Its short name ("M325"), or empty.
    pub name: String,
}

/// Reads a receiver's note about the device paired in `slot` (register
/// 0xB5; only reads). Works while the device is off. Unifying and Nano
/// receivers have it; others may answer with an error.
pub fn paired(t: &mut dyn Transport, slot: u8, timeout: Duration) -> Result<Paired, Error> {
    let info = receiver_info(t, 0x20 + slot - 1, timeout)?;
    let name = receiver_info(t, 0x40 + slot - 1, timeout)
        .map(|n| {
            let len = usize::from(n[1]).min(14);
            String::from_utf8_lossy(&n[2..2 + len])
                .chars()
                .filter(|c| !c.is_control() && *c != char::REPLACEMENT_CHARACTER)
                .collect::<String>()
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    Ok(Paired {
        product_id: be16(info[3], info[4]),
        kind: match info[7] & 0x0F {
            1 => 0,
            2 => 3,
            8 => 5,
            9 => 4,
            _ => 0xFF,
        },
        name,
    })
}

/// Part `part` of a receiver's register 0xB5 (a long answer).
fn receiver_info(t: &mut dyn Transport, part: u8, timeout: Duration) -> Result<[u8; 16], Error> {
    t.write(&[REPORT_SHORT, DIRECT, 0x83, 0xB5, part, 0, 0])
        .map_err(Error::Io)?;
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Some(r) = (if left.is_zero() {
            None
        } else {
            t.read(left).map_err(Error::Io)?
        }) else {
            return Err(Error::Timeout);
        };
        if r.len() >= 7 && r[1] == DIRECT && r[2] == 0x8F && r[3] == 0x83 && r[4] == 0xB5 {
            return Err(Error::Receiver(r[5]));
        }
        if r.len() >= LONG_LEN && r[1] == DIRECT && r[2] == 0x83 && r[3] == 0xB5 && r[4] == part {
            let mut out = [0u8; 16];
            out.copy_from_slice(&r[4..LONG_LEN]);
            return Ok(out);
        }
    }
}

/// Whether an error means a device is paired there but can't be reached now
/// (asleep, switched off, or its receiver was only just plugged in), rather
/// than that nothing is paired there.
pub fn unreachable(e: &Error) -> bool {
    // 4 connection failed, 7 busy, 9 the device didn't answer the receiver.
    matches!(e, Error::Timeout | Error::Receiver(4 | 7 | 9))
}

/// Asks a receiver to announce when its wireless devices connect or wake
/// up (register 0x00, "wireless" flag), keeping any flags already set.
pub fn enable_wireless_notifications(
    t: &mut dyn Transport,
    timeout: Duration,
) -> Result<(), Error> {
    let mut flags = receiver_request(t, 0x81, 0x00, [0, 0, 0], timeout)?;
    if flags[1] & 0x01 != 0 {
        return Ok(());
    }
    flags[1] |= 0x01;
    receiver_request(t, 0x80, 0x00, flags, timeout).map(|_| ())
}

/// If `report` is a receiver's "device connected" notice for a device that
/// just came online (e.g. woke up), returns its slot.
pub fn woke_up_slot(report: &[u8]) -> Option<u8> {
    let connected = report.len() >= 7
        && report[0] == REPORT_SHORT
        && report[2] == 0x41
        && (1..=6).contains(&report[1])
        && report[4] & 0x40 == 0;
    connected.then_some(report[1])
}

/// If `report` is a button-spy report from the device in `slot`, returns
/// which buttons are held: bit n is button n.
pub fn spy_buttons(report: &[u8], slot: u8, spy_index: u8) -> Option<u16> {
    let is_spy = report.len() >= 6
        && report[0] == REPORT_LONG
        && report[1] == slot
        && report[2] == spy_index
        // Notifications carry no software id; answers to our requests do.
        && report[3] == 0x00;
    is_spy.then(|| be16(report[4], report[5]))
}

/// What the flags byte of a reprogrammable-keys control (0x1B04) says, in
/// words: "reprogrammable, divertable, ...".
pub fn control_flags(flags: u8) -> String {
    let names = [
        (0x01, "mouse button"),
        (0x02, "F-key"),
        (0x04, "hotkey"),
        (0x08, "Fn toggle"),
        (0x10, "reprogrammable"),
        (0x20, "divertable"),
        (0x40, "persistently divertable"),
        (0x80, "virtual"),
    ];
    let words: Vec<&str> = names
        .iter()
        .filter(|(bit, _)| flags & bit != 0)
        .map(|(_, name)| *name)
        .collect();
    if words.is_empty() {
        "-".into()
    } else {
        words.join(", ")
    }
}

/// Bytes as "01 02 0a", for diagnostics.
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// If `report` is a G-key report from the device in `slot`, returns which
/// G-keys are held: bit n is G(n+1).
pub fn gkeys_held(report: &[u8], slot: u8, gkey_index: u8) -> Option<u32> {
    let is_gkey = report.len() >= 8
        && report[0] == REPORT_LONG
        && report[1] == slot
        && report[2] == gkey_index
        && report[3] == 0x00;
    is_gkey.then(|| u32::from_le_bytes([report[4], report[5], report[6], report[7]]))
}

/// Key numbers newer keyboards (the G915 X) sent for G1–G5 through 0x1B05
/// on one G915 X: G1 = 0x05, G2 = 0x04, G3 = 0x06, G4 = 0x03, G5 = 0x02.
/// The keys report once G HUB has set them to a software action, and G HUB
/// hands out the numbers as it sets them, so they differ between keyboards:
/// the real ones are learned in Map Keybinds ("Set up G-keys"). These are
/// only used until then.
pub const KEY_ID_GKEYS: [u8; 5] = [0x05, 0x04, 0x06, 0x03, 0x02];

/// G-keys on keyboards that report them by number (the G915 X has G1–G9).
pub const KEY_ID_GKEY_COUNT: u8 = 9;

/// The key numbers a 0x1B05 event says are held, or None if `report` isn't
/// such an event. An empty list means all were released.
pub fn key_ids_held(report: &[u8], slot: u8, index: u8) -> Option<Vec<u8>> {
    let is_event = report.len() >= 5
        && report[0] == REPORT_LONG
        && report[1] == slot
        && report[2] == index
        && report[3] == 0x00;
    is_event.then(|| {
        report[4..report.len().min(20)]
            .iter()
            .copied()
            .filter(|id| *id != 0)
            .collect()
    })
}

/// Which G-keys a 0x1B05 event says are held, as bits (G1 = bit 0), or None
/// if `report` isn't such an event. `table` lists each G-key's number, G1
/// first.
pub fn key_id_gkeys_held(report: &[u8], slot: u8, index: u8, table: &[u8]) -> Option<u32> {
    key_ids_held(report, slot, index).map(|ids| {
        ids.iter()
            .filter_map(|id| table.iter().take(32).position(|g| g == id))
            .fold(0u32, |mask, bit| mask | (1 << bit))
    })
}

/// Which battery feature a device has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryFeature {
    /// 0x1000: a percentage and a charging state.
    Status,
    /// 0x1001: the voltage (the G903 and other older Lightspeed mice); the
    /// percentage is worked out from it.
    Voltage,
    /// 0x1004: a percentage and a charging state (newer devices).
    Unified,
}

/// A battery reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// Charge left, 0–100, when known.
    pub percent: Option<u8>,
    /// Plugged in and charging.
    pub charging: bool,
    /// Plugged in and full.
    pub full: bool,
    /// Getting power (cable or a POWERPLAY pad), whether or not it's
    /// charging just now: a full or topped-up battery isn't charging.
    pub powered: bool,
}

/// Rough charge left for a Li-ion cell at `mv` millivolts, as Logitech's
/// own tables have it (also used by Solaar).
pub fn voltage_percent(mv: u16) -> u8 {
    const CURVE: [(u16, u8); 13] = [
        (4186, 100),
        (4067, 90),
        (3989, 80),
        (3922, 70),
        (3859, 60),
        (3811, 50),
        (3778, 40),
        (3751, 30),
        (3717, 20),
        (3671, 10),
        (3646, 5),
        (3579, 2),
        (3500, 0),
    ];
    if mv >= CURVE[0].0 {
        return 100;
    }
    for pair in CURVE.windows(2) {
        let ((hi_mv, hi_pc), (lo_mv, lo_pc)) = (pair[0], pair[1]);
        if mv >= lo_mv {
            let span = u32::from(hi_mv - lo_mv);
            let part = u32::from(mv - lo_mv) * u32::from(hi_pc - lo_pc);
            return lo_pc + (part / span.max(1)) as u8;
        }
    }
    0
}

/// Reads a 0x1000 answer: [level %, next level %, status].
pub fn parse_battery_status(p: &[u8]) -> Battery {
    let status = p[2];
    Battery {
        percent: (p[0] > 0 && p[0] <= 100).then_some(p[0]),
        // 1 recharging, 2 almost full, 4 slow recharge; 3 full.
        charging: matches!(status, 1 | 2 | 4),
        full: status == 3,
        powered: matches!(status, 1..=4),
    }
}

/// Reads a 0x1001 answer: [voltage (mV, big-endian), flags]. Flag 0x80:
/// external power; then the low bits: 0 charging, 1 full, 2 not charging.
pub fn parse_battery_voltage(p: &[u8]) -> Battery {
    let mv = be16(p[0], p[1]);
    let flags = p[2];
    let powered = flags & 0x80 != 0;
    let state = flags & 0x07;
    Battery {
        percent: (mv > 0).then(|| voltage_percent(mv)),
        charging: powered && state == 0,
        full: powered && state == 1,
        powered,
    }
}

/// Reads a 0x1004 status answer: [charge %, level flags, charging status,
/// external power]. Charging status: 0 discharging, 1 charging, 2 slow
/// charging, 3 complete, 4 error.
pub fn parse_unified_battery(p: &[u8]) -> Battery {
    Battery {
        percent: (p[0] <= 100 && p[0] > 0).then_some(p[0]),
        charging: matches!(p[2], 1 | 2),
        full: p[2] == 3,
        powered: p[3] != 0 || matches!(p[2], 1..=3),
    }
}

impl Device<'_> {
    /// Reads the battery through whichever battery feature the device has.
    pub fn battery(&mut self, feature: BatteryFeature, index: u8) -> Result<Battery, Error> {
        Ok(match feature {
            BatteryFeature::Status => parse_battery_status(&self.call(index, 0, &[])?),
            BatteryFeature::Voltage => parse_battery_voltage(&self.call(index, 0, &[])?),
            BatteryFeature::Unified => parse_unified_battery(&self.call(index, 1, &[])?),
        })
    }
}

/// Whether `report` is a "wireless status" notice (feature 0x1D4B) from the
/// device in `slot`: it reconnected and may have forgotten its settings.
pub fn reconnected(report: &[u8], slot: u8, status_index: u8) -> bool {
    report.len() >= 4
        && report[0] == REPORT_LONG
        && report[1] == slot
        && report[2] == status_index
        && report[3] & 0x0F == 0
}

/// The button mapping a mouse normally uses: button n sends button n+1.
pub fn identity_mapping(count: u8) -> Vec<u8> {
    (1..=count.min(16)).collect()
}

#[cfg(test)]
pub(crate) mod testing {
    //! A pretend HID++ device for tests.
    use super::*;
    use std::collections::VecDeque;

    pub struct FakeDevice {
        pub index: u8,
        pub features: Vec<u16>,
        pub name: String,
        pub kind: u8,
        pub asleep: bool,
        pub dpi: u32,
        pub dpi_list: Vec<u16>,
        pub rate_ms: u8,
        pub onboard_mode: u8,
        /// Whether to refuse DPI/report-rate changes in onboard mode, like
        /// some real mice do.
        pub strict_onboard: bool,
        /// Button spy (0x8110): what each button sends, and whether it reports.
        pub spy_mapping: Vec<u8>,
        pub spying: bool,
        pub sent: Vec<Vec<u8>>,
        queue: VecDeque<Vec<u8>>,
    }

    impl FakeDevice {
        pub fn g903() -> FakeDevice {
            FakeDevice {
                index: 1,
                features: vec![
                    feature::ROOT,
                    feature::FEATURE_SET,
                    feature::DEVICE_NAME,
                    feature::ADJUSTABLE_DPI,
                    feature::ONBOARD_PROFILES,
                ],
                name: "G903 LIGHTSPEED Wireless Gaming Mouse".into(),
                kind: 3,
                asleep: false,
                dpi: 800,
                dpi_list: vec![100, 0xE032, 16_000, 0],
                rate_ms: 1,
                onboard_mode: ONBOARD_MODE,
                strict_onboard: true,
                spy_mapping: identity_mapping(11),
                spying: false,
                sent: Vec::new(),
                queue: VecDeque::new(),
            }
        }

        /// Like the real G903 HERO: report rate and button spy too.
        pub fn g903_hero() -> FakeDevice {
            let mut d = FakeDevice::g903();
            d.name = "G903 LIGHTSPEED Wireless Gaming Mouse w/ HERO".into();
            d.features = vec![
                feature::ROOT,
                feature::FEATURE_SET,
                feature::DEVICE_NAME,
                feature::ONBOARD_PROFILES,
                feature::REPORT_RATE,
                feature::ADJUSTABLE_DPI,
                feature::MOUSE_BUTTON_SPY,
            ];
            d
        }

        fn reply(&mut self, req: &[u8], params: &[u8]) {
            let mut r = vec![0u8; LONG_LEN];
            r[0] = REPORT_LONG;
            r[1] = req[1];
            r[2] = req[2];
            r[3] = req[3];
            r[4..4 + params.len()].copy_from_slice(params);
            // Something unrelated first, which the client must skip.
            self.queue
                .push_back(vec![REPORT_SHORT, self.index, 0x41, 0x04, 0, 0, 0]);
            self.queue.push_back(r);
        }

        fn error(&mut self, req: &[u8], code: u8) {
            let mut r = vec![0u8; LONG_LEN];
            r[0] = REPORT_LONG;
            r[1] = req[1];
            r[2] = 0xFF;
            r[3] = req[2];
            r[4] = req[3];
            r[5] = code;
            self.queue.push_back(r);
        }
    }

    impl Transport for FakeDevice {
        fn write(&mut self, m: &[u8]) -> Result<(), String> {
            assert_eq!(m.len(), LONG_LEN, "always long reports");
            assert_eq!(m[3] & 0x0F, SW_ID);
            self.sent.push(m.to_vec());
            if m[1] != self.index {
                // Empty receiver slot.
                let r = vec![REPORT_SHORT, m[1], 0x8F, m[2], m[3], 0x08, 0];
                self.queue.push_back(r);
                return Ok(());
            }
            if self.asleep {
                return Ok(());
            }
            let fi = m[2] as usize;
            let func = m[3] >> 4;
            let Some(&fid) = self.features.get(fi) else {
                self.error(m, 6);
                return Ok(());
            };
            let p = &m[4..];
            match (fid, func) {
                (feature::ROOT, 0) => {
                    let id = be16(p[0], p[1]);
                    let idx = self.features.iter().position(|f| *f == id).unwrap_or(0) as u8;
                    self.reply(m, &[idx, 0, 0]);
                }
                (feature::ROOT, 1) => self.reply(m, &[4, 2, p[2]]),
                (feature::FEATURE_SET, 0) => {
                    let n = self.features.len() as u8 - 1;
                    self.reply(m, &[n]);
                }
                (feature::FEATURE_SET, 1) => {
                    let [hi, lo] = self.features[p[0] as usize].to_be_bytes();
                    self.reply(m, &[hi, lo, 0, 1]);
                }
                (feature::DEVICE_NAME, 0) => {
                    let n = self.name.len() as u8;
                    self.reply(m, &[n]);
                }
                (feature::DEVICE_NAME, 1) => {
                    let start = p[0] as usize;
                    let end = (start + 16).min(self.name.len());
                    let chunk = self.name.as_bytes()[start..end].to_vec();
                    self.reply(m, &chunk);
                }
                (feature::DEVICE_NAME, 2) => {
                    let k = self.kind;
                    self.reply(m, &[k]);
                }
                (feature::ADJUSTABLE_DPI, 1) => {
                    let mut r = vec![0u8];
                    for e in &self.dpi_list {
                        r.extend_from_slice(&e.to_be_bytes());
                    }
                    self.reply(m, &r);
                }
                (feature::ADJUSTABLE_DPI, 2) => {
                    let [hi, lo] = (self.dpi as u16).to_be_bytes();
                    self.reply(m, &[0, hi, lo, 0x03, 0x20]);
                }
                (feature::ADJUSTABLE_DPI, 3) | (feature::REPORT_RATE, 2)
                    if self.strict_onboard && self.onboard_mode == ONBOARD_MODE =>
                {
                    self.error(m, 5)
                }
                (feature::ADJUSTABLE_DPI, 3) => {
                    self.dpi = be16(p[1], p[2]) as u32;
                    let echo = [p[0], p[1], p[2]];
                    self.reply(m, &echo);
                }
                // 1, 2, 4 and 8 ms (1000, 500, 250, 125 Hz).
                (feature::REPORT_RATE, 0) => self.reply(m, &[0b1000_1011]),
                (feature::REPORT_RATE, 1) => {
                    let ms = self.rate_ms;
                    self.reply(m, &[ms]);
                }
                (feature::REPORT_RATE, 2) => {
                    self.rate_ms = p[0];
                    self.reply(m, &[]);
                }
                (feature::ONBOARD_PROFILES, 1) => {
                    self.onboard_mode = p[0];
                    self.reply(m, &[]);
                }
                (feature::ONBOARD_PROFILES, 2) => {
                    let mode = self.onboard_mode;
                    self.reply(m, &[mode]);
                }
                (feature::MOUSE_BUTTON_SPY, 0) => {
                    let n = self.spy_mapping.len() as u8;
                    self.reply(m, &[n]);
                }
                (feature::MOUSE_BUTTON_SPY, 1) => {
                    self.spying = true;
                    self.reply(m, &[]);
                }
                (feature::MOUSE_BUTTON_SPY, 2) => {
                    self.spying = false;
                    self.reply(m, &[]);
                }
                (feature::MOUSE_BUTTON_SPY, 3) => {
                    let map = self.spy_mapping.clone();
                    self.reply(m, &map);
                }
                (feature::MOUSE_BUTTON_SPY, 4) => {
                    // Like the real mice: ignored unless in host mode.
                    if self.onboard_mode == HOST_MODE {
                        let n = self.spy_mapping.len();
                        self.spy_mapping = p[..n].to_vec();
                    }
                    self.reply(m, &[]);
                }
                _ => self.error(m, 7),
            }
            Ok(())
        }

        fn read(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.queue.pop_front())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::FakeDevice;
    use super::*;

    /// Answers every request by echoing it (refusing function 6 zone 0xAA),
    /// and records how many were waiting at most.
    struct Echo {
        queue: std::collections::VecDeque<Vec<u8>>,
        waiting: usize,
        most_waiting: usize,
    }

    impl Transport for Echo {
        fn write(&mut self, report: &[u8]) -> Result<(), String> {
            let mut r = report.to_vec();
            if report[3] >> 4 == 6 && report[7] == 0xAA {
                r = vec![0x11, report[1], 0xFF, report[2], report[3], 2, 0, 0];
                r.resize(20, 0);
            }
            self.queue.push_back(r);
            self.waiting += 1;
            self.most_waiting = self.most_waiting.max(self.waiting);
            Ok(())
        }
        fn read(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, String> {
            let r = self.queue.pop_front();
            if r.is_some() {
                self.waiting -= 1;
            }
            Ok(r)
        }
    }

    #[test]
    fn key_customization_reads_then_switches_off() {
        let mut t = Echo {
            queue: Default::default(),
            waiting: 0,
            most_waiting: 0,
        };
        let mut dev = Device {
            transport: &mut t,
            index: 0xFF,
            timeout: Duration::from_millis(10),
        };
        // The echo answers with the parameters: reads (all zero) say off.
        assert_eq!(dev.key_customization(0x0d), Ok((false, false)));
        assert_eq!(dev.set_key_customization(0x0d, false), Ok(()));
    }

    #[test]
    fn key_customization_requests() {
        struct Log(Vec<Vec<u8>>, std::collections::VecDeque<Vec<u8>>);
        impl Transport for Log {
            fn write(&mut self, report: &[u8]) -> Result<(), String> {
                self.0.push(report[2..7].to_vec());
                // Customization on, now and at power-up.
                let mut r = report.to_vec();
                r[4] = 0x01;
                r.resize(20, 0);
                self.1.push_back(r);
                Ok(())
            }
            fn read(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, String> {
                Ok(self.1.pop_front())
            }
        }
        let mut t = Log(Vec::new(), Default::default());
        let mut dev = Device {
            transport: &mut t,
            index: 0xFF,
            timeout: Duration::from_millis(10),
        };
        assert_eq!(dev.key_customization(0x0d), Ok((true, true)));
        dev.set_key_customization(0x0d, false).unwrap();
        let sw = SW_ID;
        assert_eq!(
            t.0,
            vec![
                vec![0x0d, 0x30 | sw, 0, 0, 0],
                vec![0x0d, 0x10 | sw, 0, 0, 0],
                vec![0x0d, 0x30 | sw, 0x01, 0x00, 0],
                vec![0x0d, 0x10 | sw, 0x01, 0x00, 0],
            ]
        );
    }

    #[test]
    fn battery_readings() {
        // G903-style voltage: 3.92 V on battery, about 70 %.
        let b = parse_battery_voltage(&[0x0F, 0x50, 0x00]);
        assert_eq!(b.percent, Some(69));
        assert!(!b.charging && !b.full);
        // Plugged in and charging, then full.
        assert!(parse_battery_voltage(&[0x0F, 0x50, 0x80]).charging);
        let full = parse_battery_voltage(&[0x10, 0x5A, 0x81]);
        assert!(full.full && !full.charging);
        assert_eq!(full.percent, Some(100));
        // On power but not charging (topped up on a POWERPLAY pad).
        let idle = parse_battery_voltage(&[0x0F, 0x50, 0x82]);
        assert!(!idle.charging && !idle.full && idle.powered);
        assert!(!parse_battery_voltage(&[0x0F, 0x50, 0x00]).powered);
        assert_eq!(voltage_percent(3400), 0);
        assert_eq!(voltage_percent(4300), 100);
        assert_eq!(voltage_percent(3811), 50);

        let b = parse_battery_status(&[55, 50, 1]);
        assert_eq!((b.percent, b.charging, b.full), (Some(55), true, false));
        assert!(parse_battery_status(&[100, 0, 3]).full);
        assert_eq!(parse_battery_status(&[0, 0, 0]).percent, None);

        let u = parse_unified_battery(&[82, 0x08, 2, 1]);
        assert_eq!((u.percent, u.charging, u.full), (Some(82), true, false));
        assert!(parse_unified_battery(&[100, 0x08, 3, 1]).full);
        assert!(parse_unified_battery(&[90, 0x08, 0, 1]).powered);
        assert!(!parse_unified_battery(&[90, 0x08, 0, 0]).powered);
    }

    #[test]
    fn key_id_gkeys_are_read() {
        let mut r = [0u8; 20];
        r[..5].copy_from_slice(&[0x11, 0xFF, 0x0D, 0x00, 0x05]);
        assert_eq!(
            key_id_gkeys_held(&r, 0xFF, 0x0D, &KEY_ID_GKEYS),
            Some(0b00001)
        );
        r[4] = 0x02;
        assert_eq!(
            key_id_gkeys_held(&r, 0xFF, 0x0D, &KEY_ID_GKEYS),
            Some(0b10000)
        );
        r[5] = 0x06;
        assert_eq!(
            key_id_gkeys_held(&r, 0xFF, 0x0D, &KEY_ID_GKEYS),
            Some(0b10100)
        );
        r[4] = 0;
        r[5] = 0;
        assert_eq!(key_id_gkeys_held(&r, 0xFF, 0x0D, &KEY_ID_GKEYS), Some(0));
        // An answer (software id set) or another feature isn't an event.
        r[3] = 0x1B;
        assert_eq!(key_id_gkeys_held(&r, 0xFF, 0x0D, &KEY_ID_GKEYS), None);
        r[3] = 0;
        assert_eq!(key_id_gkeys_held(&r, 0xFF, 0x0E, &KEY_ID_GKEYS), None);
        // A learned table: the same number can be another G-key.
        r[4] = 0x05;
        assert_eq!(
            key_id_gkeys_held(&r, 0xFF, 0x0D, &[0x03, 0x02, 0x01, 0x05]),
            Some(0b1000)
        );
        assert_eq!(key_ids_held(&r, 0xFF, 0x0D), Some(vec![0x05]));
    }

    const T: Duration = Duration::from_millis(50);

    #[test]
    fn reads_name_kind_and_features() {
        let mut fake = FakeDevice::g903();
        let mut dev = Device {
            transport: &mut fake,
            index: 1,
            timeout: T,
        };
        assert_eq!(dev.protocol_version().unwrap(), (4, 2));
        let name_idx = dev.feature_index(feature::DEVICE_NAME).unwrap().unwrap();
        assert_eq!(
            dev.name(name_idx).unwrap(),
            "G903 LIGHTSPEED Wireless Gaming Mouse"
        );
        assert_eq!(kind_name(dev.kind(name_idx).unwrap()), "mouse");
        assert_eq!(dev.feature_index(feature::RGB_EFFECTS).unwrap(), None);
        let features = dev.features().unwrap();
        assert_eq!(features.len(), 5);
        assert_eq!(features[3].id, feature::ADJUSTABLE_DPI);
        assert_eq!(feature_name(features[4].id), "Onboard profiles");
    }

    #[test]
    fn empty_slot_and_sleeping_device_are_errors_not_hangs() {
        let mut fake = FakeDevice::g903();
        let mut empty = Device {
            transport: &mut fake,
            index: 2,
            timeout: T,
        };
        assert_eq!(empty.protocol_version(), Err(Error::Receiver(0x08)));

        let mut sleepy = FakeDevice::g903();
        sleepy.asleep = true;
        let mut dev = Device {
            transport: &mut sleepy,
            index: 1,
            timeout: T,
        };
        assert_eq!(dev.protocol_version(), Err(Error::Timeout));
        assert!(Error::Timeout.to_string().contains("asleep"));
    }

    #[test]
    fn dpi_lists_ranges_and_snapping() {
        // 100 to 16000 in steps of 50: [100, step 50, 16000, end]
        let range = parse_dpi_list(&[0x00, 0x64, 0xE0, 0x32, 0x3E, 0x80, 0, 0]);
        assert_eq!((range.min, range.max, range.step), (100, 16_000, 50));
        assert_eq!(range.snap(1234), 1250);
        assert_eq!(range.snap(20), 100);
        assert_eq!(range.snap(99_999), 16_000);
        // A short list: 400, 800, 1600
        let list = parse_dpi_list(&[0x01, 0x90, 0x03, 0x20, 0x06, 0x40, 0, 0, 0x01, 0x90]);
        assert_eq!(
            list.values,
            vec![400, 800, 1600],
            "stops at the 0 terminator"
        );
        assert_eq!(list.snap(1000), 800);
        assert_eq!(list.snap(1300), 1600);
    }

    #[test]
    fn polling_rates_and_intervals() {
        assert_eq!(hz_to_ms(1000), Some(1));
        assert_eq!(hz_to_ms(125), Some(8));
        assert_eq!(hz_to_ms(333), None);
        let mut fake = FakeDevice::g903_hero();
        let mut dev = Device {
            transport: &mut fake,
            index: 1,
            timeout: T,
        };
        let rate = dev.feature_index(feature::REPORT_RATE).unwrap().unwrap();
        assert_eq!(dev.report_rates(rate).unwrap(), vec![1000, 500, 250, 125]);
        assert_eq!(dev.report_rate_ms(rate).unwrap(), 1);
    }

    #[test]
    fn dpi_needs_host_mode_on_strict_mice() {
        let mut fake = FakeDevice::g903_hero();
        let mut dev = Device {
            transport: &mut fake,
            index: 1,
            timeout: T,
        };
        let dpi = dev.feature_index(feature::ADJUSTABLE_DPI).unwrap().unwrap();
        let profiles = dev
            .feature_index(feature::ONBOARD_PROFILES)
            .unwrap()
            .unwrap();
        assert_eq!(dev.dpi_range(dpi).unwrap().max, 16_000);
        assert_eq!(dev.onboard_mode(profiles).unwrap(), ONBOARD_MODE);
        assert_eq!(dev.set_dpi(dpi, 1600), Err(Error::Device(5)));
        dev.set_onboard_mode(profiles, HOST_MODE).unwrap();
        dev.set_dpi(dpi, 1600).unwrap();
        assert_eq!(dev.dpi(dpi).unwrap(), 1600);
    }

    #[test]
    fn button_spy_mapping_and_reports() {
        let mut fake = FakeDevice::g903_hero();
        let mut dev = Device {
            transport: &mut fake,
            index: 1,
            timeout: T,
        };
        let spy = dev
            .feature_index(feature::MOUSE_BUTTON_SPY)
            .unwrap()
            .unwrap();
        let profiles = dev
            .feature_index(feature::ONBOARD_PROFILES)
            .unwrap()
            .unwrap();
        let n = dev.spy_count(spy).unwrap();
        assert_eq!(n, 11);
        assert_eq!(dev.spy_mapping(spy, n).unwrap(), identity_mapping(11));

        // Muting button 3 only works in host mode.
        let mut muted = identity_mapping(11);
        muted[3] = 0;
        dev.set_spy_mapping(spy, &muted).unwrap();
        assert_eq!(dev.spy_mapping(spy, n).unwrap(), identity_mapping(11));
        dev.set_onboard_mode(profiles, HOST_MODE).unwrap();
        dev.set_spy_mapping(spy, &muted).unwrap();
        assert_eq!(dev.spy_mapping(spy, n).unwrap(), muted);
        dev.start_spy(spy).unwrap();
        assert!(fake.spying);

        // Buttons 3 and 8 held.
        let mut report = vec![0u8; LONG_LEN];
        report[..6].copy_from_slice(&[REPORT_LONG, 1, spy, 0x00, 0x01, 0x08]);
        assert_eq!(spy_buttons(&report, 1, spy), Some(0x0108));
        // Not for this slot, or an answer to a request (software id set).
        assert_eq!(spy_buttons(&report, 2, spy), None);
        report[3] = SW_ID;
        assert_eq!(spy_buttons(&report, 1, spy), None);
    }

    #[test]
    fn gkey_reports() {
        // G1 and G4 held.
        let mut r = vec![0u8; LONG_LEN];
        r[..5].copy_from_slice(&[REPORT_LONG, 2, 0x10, 0x00, 0b1001]);
        assert_eq!(gkeys_held(&r, 2, 0x10), Some(0b1001));
        assert_eq!(gkeys_held(&r, 1, 0x10), None);
        r[3] = SW_ID;
        assert_eq!(gkeys_held(&r, 2, 0x10), None, "an answer, not a key report");
    }

    #[test]
    fn describes_control_flags() {
        assert_eq!(control_flags(0x30), "reprogrammable, divertable");
        assert_eq!(control_flags(0), "-");
        assert_eq!(hex(&[1, 0x2a, 0xff]), "01 2a ff");
    }

    #[test]
    fn wireless_status_notice() {
        let report = [REPORT_LONG, 1, 7, 0x00, 1, 1, 0];
        assert!(reconnected(&report, 1, 7));
        assert!(!reconnected(&report, 2, 7));
        assert!(!reconnected(&[REPORT_LONG, 1, 7, SW_ID, 0, 0, 0], 1, 7));
    }

    /// A receiver with an M325 paired in slot 2.
    struct PairedReceiver(std::collections::VecDeque<Vec<u8>>);

    impl Transport for PairedReceiver {
        fn write(&mut self, m: &[u8]) -> Result<(), String> {
            assert_eq!(m[..4], [REPORT_SHORT, 0xFF, 0x83, 0xB5], "only reads");
            let mut r = vec![REPORT_LONG, 0xFF, 0x83, 0xB5, m[4]];
            match m[4] {
                0x21 => r.extend([0x07, 0x08, 0x40, 0x0A, 0x04, 0x02, 0x02]),
                0x41 => r.extend(b"\x04M325"),
                _ => r = vec![REPORT_SHORT, 0xFF, 0x8F, 0x83, 0xB5, 0x03, 0],
            }
            if r[0] == REPORT_LONG {
                r.resize(LONG_LEN, 0);
            }
            // Something else arrives first.
            self.0
                .push_back(vec![REPORT_SHORT, 2, 0x41, 0x04, 0x01, 0x0A, 0x40]);
            self.0.push_back(r);
            Ok(())
        }

        fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.0.pop_front())
        }
    }

    #[test]
    fn receivers_name_their_paired_devices() {
        let mut t = PairedReceiver(std::collections::VecDeque::new());
        let ms = Duration::from_millis(50);
        assert_eq!(
            paired(&mut t, 2, ms),
            Ok(Paired {
                product_id: 0x400A,
                kind: 3,
                name: "M325".into()
            })
        );
        assert_eq!(paired(&mut t, 1, ms), Err(Error::Receiver(3)));
    }

    #[test]
    fn unreachable_is_not_empty() {
        assert!(unreachable(&Error::Timeout));
        assert!(unreachable(&Error::Receiver(9)));
        assert!(!unreachable(&Error::Receiver(8)), "nothing paired there");
    }

    #[test]
    fn receiver_wake_notices() {
        // [0x10, slot, 0x41, protocol, flags, wpid lo, wpid hi]
        assert_eq!(
            woke_up_slot(&[0x10, 1, 0x41, 0x04, 0x01, 0x86, 0x40]),
            Some(1)
        );
        assert_eq!(
            woke_up_slot(&[0x10, 1, 0x41, 0x04, 0x41, 0x86, 0x40]),
            None,
            "link lost"
        );
        assert_eq!(woke_up_slot(&[0x11, 1, 0x41, 0, 0, 0, 0]), None);
        assert_eq!(woke_up_slot(&[0x10, 0xFF, 0x41, 0, 0, 0, 0]), None);
    }

    /// A receiver that only knows its notification register.
    struct FakeReceiver {
        flags: [u8; 3],
        sent: Vec<Vec<u8>>,
        queue: std::collections::VecDeque<Vec<u8>>,
    }

    impl Transport for FakeReceiver {
        fn write(&mut self, m: &[u8]) -> Result<(), String> {
            assert_eq!(m.len(), 7, "receiver registers use short reports");
            self.sent.push(m.to_vec());
            match m[2] {
                0x81 => self.queue.push_back(vec![
                    0x10,
                    0xFF,
                    0x81,
                    0x00,
                    self.flags[0],
                    self.flags[1],
                    self.flags[2],
                ]),
                0x80 => {
                    self.flags = [m[4], m[5], m[6]];
                    self.queue.push_back(vec![0x10, 0xFF, 0x80, 0x00, 0, 0, 0]);
                }
                _ => {}
            }
            Ok(())
        }
        fn read(&mut self, _t: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.queue.pop_front())
        }
    }

    #[test]
    fn wireless_notifications_are_added_to_existing_flags() {
        let mut rx = FakeReceiver {
            flags: [0x00, 0x08, 0x00], // "software present", set by someone else
            sent: Vec::new(),
            queue: Default::default(),
        };
        enable_wireless_notifications(&mut rx, T).unwrap();
        assert_eq!(rx.flags, [0x00, 0x09, 0x00]);
        // Already on: nothing is written the second time.
        let writes = rx.sent.len();
        enable_wireless_notifications(&mut rx, T).unwrap();
        assert_eq!(rx.sent.len(), writes + 1, "only a read");
    }
}
