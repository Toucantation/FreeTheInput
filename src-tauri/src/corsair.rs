//! Corsair Commander Core, Core XT and ST (fan and RGB controllers), over
//! USB HID. Read-only for now: firmware, which fan ports are in use, fan
//! (and pump) speeds, the temperature sensors and LEDs per RGB port.
//!
//! The protocol is the one liquidctl documents
//! (docs/developer/protocol/commander_core.md, GPL-3.0-or-later, like
//! FreeTheInput). Firmware 2.x uses 96-byte reports (384 on the Core XT,
//! per OpenRGB; 64 on some): the host sends `08 <command> <data…>` and the
//! device answers `00 <command> 00 <data…>`. Windows refuses a write of the
//! wrong size, so the sizes are tried in turn.
//! Reading means waking the device (it then stays in software mode), and
//! putting it back to sleep afterwards hands it back to its own settings.
//! Nothing is read while iCUE runs: the two would fight over the device.

use serde::Serialize;

/// Corsair's USB vendor id.
pub const VENDOR_ID: u16 = 0x1b1c;
/// The HID interface the protocol runs on, per liquidctl (see is_control_part).
pub const INTERFACE: i32 = 0;

/// Shown for a Commander Windows can see but whose control part is
/// switched off.
pub const CONTROL_PART_OFF: &str = "Windows has this controller's control part switched off, so nothing can send it commands (iCUE can't either). In Device Manager, under Human Interface Devices, enable the \"HID-compliant vendor-defined device\" entries that are switched off (they have a down arrow), then reopen this page.";

/// Vendor-defined usage page of the Commanders' control collection.
pub const USAGE_PAGE: u16 = 0xff42;

/// Whether a HID part of a Commander is the one it's controlled through:
/// its vendor-defined collection ff42:0001 on interface 0, or interface 0
/// where the usage isn't known (Linux). Interface 1 (ff42:0002) only sends
/// and takes no commands.
pub fn is_control_part(interface: i32, usage_page: u16, usage: u16) -> bool {
    if usage_page == 0 {
        return interface == INTERFACE;
    }
    usage_page == USAGE_PAGE && usage == 0x0001
}
/// Report size for firmware 2.x.
const REPORT: usize = 96;
/// The Commander Core XT's report size (OpenRGB).
const REPORT_XT: usize = 384;
/// Some Commanders (OpenRGB: Commander ST).
const REPORT_SMALL: usize = 64;
/// The Commander Core with firmware 1.x (liquidctl, OpenRGB).
const REPORT_V1: usize = 1024;

/// One report a HID collection declares: Input, Output or Feature, its id
/// (0 = none) and its length in bytes (without the id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportLen {
    pub kind: &'static str,
    pub id: u8,
    pub bytes: usize,
}

/// The reports a HID report descriptor declares, with their lengths: to
/// see how a device wants to be talked to.
pub fn report_lengths(desc: &[u8]) -> Vec<ReportLen> {
    #[derive(Clone, Copy, Default)]
    struct Globals {
        size: u32,
        count: u32,
        id: u8,
    }
    let mut g = Globals::default();
    let mut stack: Vec<Globals> = Vec::new();
    let mut bits: Vec<(&'static str, u8, u32)> = Vec::new();
    let mut i = 0;
    while i < desc.len() {
        let prefix = desc[i];
        if prefix == 0xfe {
            // Long item: [fe, size, tag, data…].
            let size = desc.get(i + 1).copied().unwrap_or(0) as usize;
            i += 3 + size;
            continue;
        }
        let size = match prefix & 0x03 {
            3 => 4,
            n => n as usize,
        };
        let mut value = 0u32;
        for k in 0..size {
            value |= u32::from(desc.get(i + 1 + k).copied().unwrap_or(0)) << (8 * k);
        }
        let kind = (prefix >> 2) & 0x03;
        let tag = prefix >> 4;
        match (kind, tag) {
            (0, 0x8 | 0x9 | 0xb) => {
                let name = match tag {
                    0x8 => "Input",
                    0x9 => "Output",
                    _ => "Feature",
                };
                let add = g.size.saturating_mul(g.count);
                match bits.iter_mut().find(|(k, id, _)| *k == name && *id == g.id) {
                    Some(b) => b.2 += add,
                    None => bits.push((name, g.id, add)),
                }
            }
            (1, 0x7) => g.size = value,
            (1, 0x8) => g.id = value as u8,
            (1, 0x9) => g.count = value,
            (1, 0xa) => stack.push(g),
            (1, 0xb) => g = stack.pop().unwrap_or_default(),
            _ => {}
        }
        i += 1 + size;
    }
    bits.into_iter()
        .map(|(kind, id, b)| ReportLen {
            kind,
            id,
            bytes: (b as usize).div_ceil(8),
        })
        .collect()
}

/// Report sizes to try for a product id, most likely first.
pub fn report_sizes(product_id: u16) -> [usize; 4] {
    if product_id == 0x0c2a {
        [REPORT_XT, REPORT, REPORT_SMALL, REPORT_V1]
    } else {
        [REPORT, REPORT_V1, REPORT_SMALL, REPORT_XT]
    }
}

/// Commanders this module knows: product id, name, whether port 0 is a pump.
pub const MODELS: [(u16, &str, bool); 3] = [
    (0x0c1c, "Commander Core", true),
    (0x0c2a, "Commander Core XT", false),
    (0x0c32, "Commander ST", true),
];

const CMD_WAKE: [u8; 4] = [0x01, 0x03, 0x00, 0x02];
const CMD_SLEEP: [u8; 4] = [0x01, 0x03, 0x00, 0x01];
const CMD_FIRMWARE: [u8; 2] = [0x02, 0x13];
const CMD_OPEN: [u8; 2] = [0x0d, 0x00];
const CMD_CLOSE: [u8; 3] = [0x05, 0x01, 0x00];
const CMD_READ: [[u8; 3]; 3] = [[0x08, 0x00, 0x01], [0x08, 0x00, 0x02], [0x08, 0x00, 0x03]];

const MODE_SPEEDS: (&[u8], [u8; 2]) = (&[0x17], [0x06, 0x00]);
const MODE_CONNECTED: (&[u8], [u8; 2]) = (&[0x1a], [0x09, 0x00]);
const MODE_LEDS: (&[u8], [u8; 2]) = (&[0x20], [0x0f, 0x00]);
const MODE_TEMPS: (&[u8], [u8; 2]) = (&[0x21], [0x10, 0x00]);

const CMD_WRITE: [u8; 2] = [0x06, 0x00];
const CMD_WRITE_MORE: [u8; 2] = [0x07, 0x00];

/// The speed settings the controller runs on its own (hardware mode): a
/// mode per port, the fixed percentages, the curves.
const MODE_HW_SPEED_MODE: (&[u8], [u8; 2]) = (&[0x60, 0x6d], [0x03, 0x00]);
const MODE_HW_FIXED: (&[u8], [u8; 2]) = (&[0x61, 0x6d], [0x04, 0x00]);
const MODE_HW_CURVE: (&[u8], [u8; 2]) = (&[0x62, 0x6d], [0x05, 0x00]);
/// Port speed modes.
const SPEED_FIXED: u8 = 0x00;

/// The lowest fan speed FreeTheInput sets, so fans never stop.
pub const MIN_PERCENT: u8 = 25;

/// A controller's own speed settings as read, to put back later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeedConfig {
    pub modes: Vec<u8>,
    pub fixed: Vec<u8>,
    pub curves: Vec<u8>,
}

/// `[count, mode…]`.
fn trim_modes(d: &[u8]) -> Vec<u8> {
    let n = *d.first().unwrap_or(&0) as usize;
    d[..(n + 1).min(d.len())].to_vec()
}

/// `[count, (u16 percent)…]`.
fn trim_fixed(d: &[u8]) -> Vec<u8> {
    let n = *d.first().unwrap_or(&0) as usize;
    d[..(n * 2 + 1).min(d.len())].to_vec()
}

/// `[count, per port: (sensor, points, (u16 temp, u16 percent)…)]`.
fn trim_curves(d: &[u8]) -> Vec<u8> {
    let n = *d.first().unwrap_or(&0) as usize;
    let mut at = 1;
    for _ in 0..n {
        let points = d.get(at + 1).copied().unwrap_or(0) as usize;
        at += 2 + 4 * points;
    }
    d[..at.min(d.len())].to_vec()
}

/// Writes one of the device's data "endpoints" (as liquidctl does: read it
/// first, which checks its data type, then open, write, close).
fn write_data(
    dev: &mut dyn Hid,
    size: usize,
    mode: &[u8],
    data_type: [u8; 2],
    data: &[u8],
) -> Result<(), String> {
    read_data(dev, size, mode, data_type)?;
    send(dev, size, &CMD_OPEN, mode)?;
    let len = (data.len() + data_type.len()) as u16;
    // First report: 08 06 00 <len u16> 00 00 <type> <data…> (9 bytes before
    // the data); then 08 07 00 <data…>.
    let first = (size - 9).min(data.len());
    let mut body = Vec::with_capacity(6 + first);
    body.extend_from_slice(&len.to_le_bytes());
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(&data_type);
    body.extend_from_slice(&data[..first]);
    send(dev, size, &CMD_WRITE, &body)?;
    let mut at = first;
    while at < data.len() {
        let n = (size - 3).min(data.len() - at);
        send(dev, size, &CMD_WRITE_MORE, &data[at..at + n])?;
        at += n;
    }
    send(dev, size, &CMD_CLOSE, &[])?;
    Ok(())
}

/// Runs `f` with the controller woken, and always puts it back to sleep
/// (its own settings, now the ones written) afterwards.
fn awake<T>(
    dev: &mut dyn Hid,
    size: usize,
    f: impl FnOnce(&mut dyn Hid) -> Result<T, String>,
) -> Result<T, String> {
    send(dev, size, &CMD_WAKE, &[])?;
    let result = f(dev);
    let _ = send(dev, size, &CMD_SLEEP, &[]);
    result
}

/// Reads the controller's own speed settings.
pub fn read_speed_config(dev: &mut dyn Hid, size: usize) -> Result<SpeedConfig, String> {
    awake(dev, size, |dev| {
        Ok(SpeedConfig {
            modes: trim_modes(&read_data(
                dev,
                size,
                MODE_HW_SPEED_MODE.0,
                MODE_HW_SPEED_MODE.1,
            )?),
            fixed: trim_fixed(&read_data(dev, size, MODE_HW_FIXED.0, MODE_HW_FIXED.1)?),
            curves: trim_curves(&read_data(dev, size, MODE_HW_CURVE.0, MODE_HW_CURVE.1)?),
        })
    })
}

/// The ports that are fans: with a pump, port 0 is the pump's and is never
/// changed.
fn fan_ports(count: usize, has_pump: bool) -> std::ops::Range<usize> {
    usize::from(has_pump)..count
}

/// Sets every fan port to a fixed speed (at least MIN_PERCENT), in the
/// controller's own settings, so it keeps running them after FreeTheInput
/// lets go.
pub fn set_fixed_speed(
    dev: &mut dyn Hid,
    size: usize,
    has_pump: bool,
    percent: u8,
) -> Result<(), String> {
    let percent = u16::from(percent.clamp(MIN_PERCENT, 100));
    awake(dev, size, |dev| {
        let mut modes = trim_modes(&read_data(
            dev,
            size,
            MODE_HW_SPEED_MODE.0,
            MODE_HW_SPEED_MODE.1,
        )?);
        let count = (modes.len() - 1).min(modes[0] as usize);
        if count == 0 {
            return Err("it reports no fan ports".into());
        }
        for port in fan_ports(count, has_pump) {
            modes[port + 1] = SPEED_FIXED;
        }
        write_data(
            dev,
            size,
            MODE_HW_SPEED_MODE.0,
            MODE_HW_SPEED_MODE.1,
            &modes,
        )?;
        let mut fixed = trim_fixed(&read_data(dev, size, MODE_HW_FIXED.0, MODE_HW_FIXED.1)?);
        let count = ((fixed.len() - 1) / 2).min(fixed[0] as usize);
        for port in fan_ports(count, has_pump) {
            fixed[1 + port * 2..3 + port * 2].copy_from_slice(&percent.to_le_bytes());
        }
        write_data(dev, size, MODE_HW_FIXED.0, MODE_HW_FIXED.1, &fixed)
    })
}

/// Puts back speed settings read earlier.
pub fn restore_speed_config(
    dev: &mut dyn Hid,
    size: usize,
    config: &SpeedConfig,
) -> Result<(), String> {
    awake(dev, size, |dev| {
        write_data(dev, size, MODE_HW_CURVE.0, MODE_HW_CURVE.1, &config.curves)?;
        write_data(dev, size, MODE_HW_FIXED.0, MODE_HW_FIXED.1, &config.fixed)?;
        write_data(
            dev,
            size,
            MODE_HW_SPEED_MODE.0,
            MODE_HW_SPEED_MODE.1,
            &config.modes,
        )
    })
}

// ---------------------------------------------------------------------------
// Software mode: FreeTheInput runs the lighting and fans (as OpenLinkHub
// does for the Core XT, GPL-3.0). The color endpoint (0x22) stays open on
// channel 0 the whole time; readings and fan speeds go through channel 1.
// The Commander goes back to its own settings when put to sleep, or by
// itself if nothing is sent for a few seconds.

const CH_DATA: u8 = 0x01;
const MODE_COLOR: &[u8] = &[0x22];
const TYPE_COLOR: [u8; 2] = [0x12, 0x00];
const MODE_SW_SPEED: &[u8] = &[0x18];
const MODE_LED_PORTS: &[u8] = &[0x1e];
const TYPE_LED_PORTS: [u8; 2] = [0x0d, 0x00];
const TYPE_SW_SPEED: [u8; 2] = [0x07, 0x00];

/// Reads an endpoint on the data channel (software mode).
fn sw_read(
    dev: &mut dyn Hid,
    size: usize,
    mode: &[u8],
    data_type: [u8; 2],
) -> Result<Vec<u8>, String> {
    send(dev, size, &[0x05, 0x01, CH_DATA], mode)?;
    send(dev, size, &[0x0d, CH_DATA], mode)?;
    let r = send(dev, size, &[0x08, CH_DATA], &[])?;
    send(dev, size, &[0x05, 0x01, CH_DATA], mode)?;
    if r[3..5] != data_type {
        return Err(format!(
            "unexpected data type {:02x}{:02x} (wanted {:02x}{:02x})",
            r[3], r[4], data_type[0], data_type[1]
        ));
    }
    Ok(r[5..].to_vec())
}

/// Writes an endpoint on the data channel (software mode).
fn sw_write(
    dev: &mut dyn Hid,
    size: usize,
    mode: &[u8],
    data_type: [u8; 2],
    data: &[u8],
) -> Result<(), String> {
    if data.len() + 6 + 2 > size - 1 {
        return Err("data too long".into());
    }
    send(dev, size, &[0x05, 0x01, CH_DATA], mode)?;
    send(dev, size, &[0x0d, CH_DATA], mode)?;
    let mut body = Vec::with_capacity(6 + data.len());
    body.extend_from_slice(&((data.len() + 2) as u16).to_le_bytes());
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(&data_type);
    body.extend_from_slice(data);
    let r = send(dev, size, &[0x06, CH_DATA], &body)?;
    send(dev, size, &[0x05, 0x01, CH_DATA], mode)?;
    if r[2] != 0 {
        return Err(format!("the controller refused it ({:02x})", r[2]));
    }
    Ok(())
}

/// Takes the controller over: software mode, color endpoint open.
pub fn sw_start(dev: &mut dyn Hid, size: usize) -> Result<(), String> {
    send(dev, size, &CMD_WAKE, &[])?;
    // Ready the RGB ports for reading what's on them (OpenLinkHub waits
    // half a second after).
    for port in 1..=6u8 {
        send(dev, size, &[0x14, port, 0x01], &[])?;
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    send(dev, size, &[0x05, 0x01, CH_DATA], MODE_COLOR)?;
    send(dev, size, &[0x0d, 0x00], MODE_COLOR)?;
    Ok(())
}

/// The LED device type code for a fan with this many LEDs (OpenLinkHub's
/// table), or None for a count it doesn't know.
pub fn led_type(leds: u16) -> Option<u8> {
    Some(match leds {
        4 => 0x03,  // ML PRO RGB
        8 => 0x05,  // 8-LED fans (SP Elite, AF Elite…)
        10 => 0x01, // RGB LED strip
        12 => 0x04, // HD RGB
        16 => 0x02, // LL RGB
        34 => 0x06, // QL RGB
        _ => return None,
    })
}

/// Tells the controller what's on each RGB port, so it shows the colors
/// sent in software mode (as iCUE and OpenLinkHub do when they take it
/// over): the LED port, then RGB ports 1-6, each `01 <type>` or `00` (off).
/// Then the ports are powered up again. `leds`: from the LED reading
/// (index 0 = the LED port).
pub fn sw_led_ports(dev: &mut dyn Hid, size: usize, leds: &[Option<u16>]) -> Result<(), String> {
    let mut data = vec![0x07];
    // The LED port: a strip if something's there (its kind isn't known).
    match leds.first().copied().flatten() {
        Some(_) => data.extend_from_slice(&[0x01, 0x01]),
        None => data.push(0x00),
    }
    for port in 1..=6 {
        match leds.get(port).copied().flatten().and_then(led_type) {
            Some(t) => data.extend_from_slice(&[0x01, t]),
            None => data.push(0x00),
        }
    }
    sw_write(dev, size, MODE_LED_PORTS, TYPE_LED_PORTS, &data)?;
    send(dev, size, &[0x15, 0x01], &[])?;
    Ok(())
}

/// Hands the controller back to its own settings.
pub fn sw_stop(dev: &mut dyn Hid, size: usize) {
    let _ = send(dev, size, &CMD_SLEEP, &[]);
}

/// Sends every LED's color, RGB, in port order (the LED port, then RGB
/// ports 1-6, each with as many LEDs as it reports).
pub fn sw_colors(dev: &mut dyn Hid, size: usize, rgb: &[u8]) -> Result<(), String> {
    let mut all = Vec::with_capacity(6 + rgb.len());
    all.extend_from_slice(&((rgb.len() + 2) as u16).to_le_bytes());
    all.extend_from_slice(&[0, 0]);
    all.extend_from_slice(&TYPE_COLOR);
    all.extend_from_slice(rgb);
    // 08 06 00 <chunk>, then 08 07 00 <chunk>: up to size - 3 bytes each.
    for (i, chunk) in all.chunks(size - 3).enumerate() {
        let cmd: &[u8] = if i == 0 { &[0x06, 0x00] } else { &[0x07, 0x00] };
        send(dev, size, cmd, chunk)?;
    }
    Ok(())
}

/// Sets fan speeds in software mode: (port, percent), port 0 = fan 1 on a
/// Core XT.
pub fn sw_speeds(dev: &mut dyn Hid, size: usize, ports: &[(u8, u8)]) -> Result<(), String> {
    let mut data = vec![ports.len() as u8];
    for (port, percent) in ports {
        // [port, 0 = percent, value, 0]
        data.extend_from_slice(&[*port, 0, (*percent).clamp(MIN_PERCENT, 100), 0]);
    }
    sw_write(dev, size, MODE_SW_SPEED, TYPE_SW_SPEED, &data)
}

/// Reads just the fan speeds and temperatures in software mode (quick, for
/// the regular readings; which ports are in use doesn't change).
pub fn sw_speeds_temps(
    dev: &mut dyn Hid,
    size: usize,
    has_pump: bool,
    c: &mut Commander,
) -> Result<(), String> {
    let speeds = parse_speeds(&sw_read(dev, size, MODE_SPEEDS.0, MODE_SPEEDS.1)?);
    c.temps = parse_temps(&sw_read(dev, size, MODE_TEMPS.0, MODE_TEMPS.1)?);
    let connected: Vec<bool> = c.fans.iter().map(|f| f.connected).collect();
    let pump_connected = if has_pump { vec![true] } else { Vec::new() };
    let connected: Vec<bool> = pump_connected.into_iter().chain(connected).collect();
    fill_fans(c, &speeds, &connected, has_pump);
    Ok(())
}

/// Reads speeds, connected fans, temperatures and LEDs in software mode.
pub fn sw_status(
    dev: &mut dyn Hid,
    size: usize,
    has_pump: bool,
    c: &mut Commander,
) -> Result<(), String> {
    let speeds = parse_speeds(&sw_read(dev, size, MODE_SPEEDS.0, MODE_SPEEDS.1)?);
    let connected = parse_connected(&sw_read(dev, size, MODE_CONNECTED.0, MODE_CONNECTED.1)?);
    c.temps = parse_temps(&sw_read(dev, size, MODE_TEMPS.0, MODE_TEMPS.1)?);
    c.rgb_ports = parse_leds(&sw_read(dev, size, MODE_LEDS.0, MODE_LEDS.1)?);
    fill_fans(c, &speeds, &connected, has_pump);
    Ok(())
}

/// The controller's own speed settings as a speed per fan port, to keep
/// the fans as they were while FreeTheInput runs them without a profile
/// speed: a fixed speed as it is, a curve at `temp` °C (its first point
/// below, its last above).
pub fn own_speeds(config: &SpeedConfig, temp: f32) -> Vec<u8> {
    let n = config.modes.first().copied().unwrap_or(0) as usize;
    let mut curves = Vec::new();
    let mut at = 1;
    for _ in 0..config.curves.first().copied().unwrap_or(0) {
        let points = config.curves.get(at + 1).copied().unwrap_or(0) as usize;
        let pts: Vec<(f32, f32)> = (0..points)
            .filter_map(|p| {
                let o = at + 2 + p * 4;
                let t = u16::from_le_bytes([*config.curves.get(o)?, *config.curves.get(o + 1)?]);
                let d =
                    u16::from_le_bytes([*config.curves.get(o + 2)?, *config.curves.get(o + 3)?]);
                Some((f32::from(t) / 10.0, f32::from(d)))
            })
            .collect();
        curves.push(pts);
        at += 2 + 4 * points;
    }
    (0..n)
        .map(|port| {
            let mode = config.modes.get(port + 1).copied().unwrap_or(SPEED_FIXED);
            let pct = if mode == SPEED_FIXED {
                f32::from(u16le(&config.fixed, 1 + port * 2))
            } else {
                curve_at(curves.get(port).map(Vec::as_slice).unwrap_or(&[]), temp)
            };
            (pct.round() as u16).clamp(u16::from(MIN_PERCENT), 100) as u8
        })
        .collect()
}

/// A curve's speed at `temp`, between its points.
fn curve_at(points: &[(f32, f32)], temp: f32) -> f32 {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return 50.0;
    };
    if temp <= first.0 {
        return first.1;
    }
    if temp >= last.0 {
        return last.1;
    }
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if temp >= a.0 && temp <= b.0 {
            let f = if b.0 > a.0 {
                (temp - a.0) / (b.0 - a.0)
            } else {
                0.0
            };
            return a.1 + (b.1 - a.1) * f;
        }
    }
    last.1
}

/// One fan port.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FanStatus {
    /// 1-6, as printed on the controller.
    pub fan: u8,
    pub connected: bool,
    pub rpm: u16,
}

/// What a Commander reports.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Commander {
    /// e.g. "Commander Core XT".
    pub name: String,
    /// Tells two of the same model apart, e.g. "0c2a:130D2050…" (where
    /// profiles keep its fan speed).
    pub key: String,
    pub product_id: u16,
    /// e.g. "2.10.219"; empty if it couldn't be read.
    pub firmware: String,
    pub fans: Vec<FanStatus>,
    /// The pump's speed (Commander Core and ST, with an AIO).
    pub pump_rpm: Option<u16>,
    /// Each temperature sensor in °C, None when nothing is plugged in.
    pub temps: Vec<Option<f32>>,
    /// LEDs on each RGB port, None when nothing is plugged in.
    pub rgb_ports: Vec<Option<u16>>,
    /// Why it couldn't be read, if it couldn't.
    pub error: Option<String>,
    /// Whether it had to be woken (software mode) to be read. Waking
    /// switches its lights to software control until it's put back to
    /// sleep, so they blink: such a Commander is read less often.
    pub woke: bool,
}

/// The little HID access the protocol needs (a real device, or a test one).
pub trait Hid {
    fn write(&mut self, data: &[u8]) -> Result<(), String>;
    /// Reads one report; Ok(0) when nothing came within `timeout_ms`.
    fn read(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, String>;
}

impl Hid for hidapi::HidDevice {
    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        hidapi::HidDevice::write(self, data)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    fn read(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, String> {
        self.read_timeout(buf, timeout_ms)
            .map_err(|e| e.to_string())
    }
}

/// A write the device refused (Windows: wrong report size), as opposed to
/// one it didn't answer.
const REFUSED: &str = "write refused: ";

/// Sends one command (in `size`-byte reports) and returns the device's
/// answer to it.
fn send(dev: &mut dyn Hid, size: usize, command: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    // Drop anything left over from before.
    let mut scratch = vec![0u8; size + 1];
    for _ in 0..32 {
        if dev.read(&mut scratch, 0)? == 0 {
            break;
        }
    }
    let mut out = vec![0u8; size + 1];
    out[1] = 0x08;
    let body = [command, data].concat();
    if body.len() > size - 1 {
        return Err("command too long".into());
    }
    out[2..2 + body.len()].copy_from_slice(&body);
    dev.write(&out).map_err(|e| format!("{REFUSED}{e}"))?;
    for _ in 0..8 {
        let mut buf = vec![0u8; size + 1];
        let n = dev.read(&mut buf, 500)?;
        if n == 0 {
            return Err(format!("no answer to command {:02x}", command[0]));
        }
        if buf[0] == 0x00 && buf[1] == command[0] {
            return Ok(buf);
        }
    }
    Err(format!("no matching answer to command {:02x}", command[0]))
}

/// Reads one of the device's data "endpoints".
fn read_data(
    dev: &mut dyn Hid,
    size: usize,
    mode: &[u8],
    data_type: [u8; 2],
) -> Result<Vec<u8>, String> {
    send(dev, size, &CMD_OPEN, mode)?;
    let mut parts = Vec::new();
    // With 96-byte reports the data comes in three parts; bigger reports
    // hold it all in the first.
    let reads = if size > REPORT { 1 } else { CMD_READ.len() };
    for read in &CMD_READ[..reads] {
        parts.push(send(dev, size, read, &[])?);
    }
    send(dev, size, &CMD_CLOSE, &[])?;
    join_reads(&parts, data_type)
}

/// Puts the answers to a read together: the first starts with its data
/// type, the others are more data.
fn join_reads(parts: &[Vec<u8>], data_type: [u8; 2]) -> Result<Vec<u8>, String> {
    let first = parts.first().ok_or("nothing read")?;
    if first[3..5] != data_type {
        return Err(format!(
            "unexpected data type {:02x}{:02x} (wanted {:02x}{:02x})",
            first[3], first[4], data_type[0], data_type[1]
        ));
    }
    let mut out = first[5..].to_vec();
    for p in &parts[1..] {
        out.extend_from_slice(&p[3..]);
    }
    Ok(out)
}

fn u16le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([
        b.get(at).copied().unwrap_or(0),
        b.get(at + 1).copied().unwrap_or(0),
    ])
}

/// Speeds: [count, (u16 rpm)…].
pub fn parse_speeds(d: &[u8]) -> Vec<u16> {
    let n = *d.first().unwrap_or(&0) as usize;
    (0..n.min(16)).map(|i| u16le(d, 1 + i * 2)).collect()
}

/// Which speed ports have something plugged in: [count, (0x07 = yes)…].
pub fn parse_connected(d: &[u8]) -> Vec<bool> {
    let n = *d.first().unwrap_or(&0) as usize;
    (0..n.min(16))
        .map(|i| d.get(1 + i) == Some(&0x07))
        .collect()
}

/// Temperatures: [count, (0x00 = plugged in, u16 tenths of °C)…].
pub fn parse_temps(d: &[u8]) -> Vec<Option<f32>> {
    let n = *d.first().unwrap_or(&0) as usize;
    (0..n.min(8))
        .map(|i| {
            let at = 1 + i * 3;
            (d.get(at) == Some(&0x00)).then(|| f32::from(u16le(d, at + 1)) / 10.0)
        })
        .collect()
}

/// LEDs per RGB port: [count, (u16 mode: 2 = connected, u16 LEDs)…].
pub fn parse_leds(d: &[u8]) -> Vec<Option<u16>> {
    let n = *d.first().unwrap_or(&0) as usize;
    (0..n.min(16))
        .map(|i| {
            let at = 1 + i * 4;
            (u16le(d, at) == 2).then(|| u16le(d, at + 2))
        })
        .collect()
}

/// Reads a Commander's status. If it has to be woken for that, it's always
/// put back to sleep (its own settings) afterwards.
/// `wake_first`: wake it before reading (known to need it); otherwise it's
/// read as it is, and woken only if that fails.
pub fn read_status(
    dev: &mut dyn Hid,
    name: &str,
    product_id: u16,
    has_pump: bool,
    wake_first: bool,
) -> Commander {
    let mut c = Commander {
        name: name.to_string(),
        product_id,
        ..Commander::default()
    };
    let size = match find_size(dev, product_id) {
        Ok((size, firmware)) => {
            c.firmware = firmware;
            size
        }
        Err(e) => {
            c.error = Some(format!("Couldn't read the firmware version: {e}"));
            return c;
        }
    };
    // Read without waking it first: waking hands its lights to software
    // until it sleeps again, which makes them blink. Only if that doesn't
    // work is it woken (and put back to sleep).
    if !wake_first {
        match read_all(dev, size, has_pump, &mut c) {
            Ok(()) => return c,
            Err(_) => {
                let _ = send(dev, size, &CMD_CLOSE, &[]);
                c.fans.clear();
                c.temps.clear();
                c.rgb_ports.clear();
                c.pump_rpm = None;
            }
        }
    }
    c.woke = true;
    if let Err(e) = send(dev, size, &CMD_WAKE, &[]) {
        c.error = Some(format!("Couldn't wake it: {e}"));
        return c;
    }
    let result = read_all(dev, size, has_pump, &mut c);
    // Back to the device's own settings, whatever happened.
    let _ = send(dev, size, &CMD_SLEEP, &[]);
    if let Err(e) = result {
        c.error = Some(format!("Couldn't read it: {e}"));
    }
    c
}

/// Asks for the firmware version (it needs no wake), which finds the report
/// size the device takes (it differs by model and firmware; Windows refuses
/// a write of the wrong size). Returns the size and the version.
pub fn find_size(dev: &mut dyn Hid, product_id: u16) -> Result<(usize, String), String> {
    let mut last = Err(String::new());
    for size in report_sizes(product_id) {
        match send(dev, size, &CMD_FIRMWARE, &[]) {
            // Any firmware: what differs between 1.x and 2.x is the report
            // size, and the one the device took is used from here on.
            Ok(r) => return Ok((size, format!("{}.{}.{}", r[3], r[4], r[5]))),
            Err(e) if e.starts_with(REFUSED) => last = Err(e),
            Err(e) => return Err(e),
        }
    }
    last
}

/// Reads speeds, connected fans, temperatures and LEDs into `c`.
fn read_all(
    dev: &mut dyn Hid,
    size: usize,
    has_pump: bool,
    c: &mut Commander,
) -> Result<(), String> {
    let speeds = parse_speeds(&read_data(dev, size, MODE_SPEEDS.0, MODE_SPEEDS.1)?);
    let connected = parse_connected(&read_data(dev, size, MODE_CONNECTED.0, MODE_CONNECTED.1)?);
    c.temps = parse_temps(&read_data(dev, size, MODE_TEMPS.0, MODE_TEMPS.1)?);
    c.rgb_ports = parse_leds(&read_data(dev, size, MODE_LEDS.0, MODE_LEDS.1)?);
    fill_fans(c, &speeds, &connected, has_pump);
    Ok(())
}

/// Fills in the pump and fans from speeds and connected ports.
fn fill_fans(c: &mut Commander, speeds: &[u16], connected: &[bool], has_pump: bool) {
    // With a pump, port 0 is the pump (AIO); fans are ports 1-6.
    let first_fan = usize::from(has_pump);
    if has_pump {
        c.pump_rpm = speeds.first().copied();
    }
    c.fans = (first_fan..speeds.len().max(connected.len()))
        .map(|port| FanStatus {
            fan: (port - first_fan + 1) as u8,
            connected: connected.get(port).copied().unwrap_or(false),
            rpm: speeds.get(port).copied().unwrap_or(0),
        })
        .take(6)
        .collect();
}

/// The Commander model for a product id.
pub fn model(product_id: u16) -> Option<(&'static str, bool)> {
    MODELS
        .iter()
        .find(|(id, _, _)| *id == product_id)
        .map(|(_, name, pump)| (*name, *pump))
}

/// Whether iCUE is running (Windows). Checked at most every 10 seconds.
pub fn icue_running() -> bool {
    #[cfg(windows)]
    {
        use std::sync::{Mutex, OnceLock};
        use std::time::{Duration, Instant};
        static LAST: OnceLock<Mutex<Option<(Instant, bool)>>> = OnceLock::new();
        let last = LAST.get_or_init(|| Mutex::new(None));
        if let Ok(l) = last.lock() {
            if let Some((at, running)) = *l {
                if at.elapsed() < Duration::from_secs(10) {
                    return running;
                }
            }
        }
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let running = std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq iCUE.exe", "/NH", "/FO", "CSV"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .to_ascii_lowercase()
                    .contains("icue.exe")
            })
            .unwrap_or(false);
        if let Ok(mut l) = last.lock() {
            *l = Some((Instant::now(), running));
        }
        running
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_report_lengths_from_a_descriptor() {
        // Vendor page ff42: 64-byte input and output, 32-byte feature id 5.
        let desc = [
            0x06, 0x42, 0xff, 0x09, 0x01, 0xa1, 0x01, 0x75, 0x08, 0x95, 0x40, 0x09, 0x01, 0x81,
            0x02, 0x09, 0x01, 0x91, 0x02, 0x85, 0x05, 0x95, 0x20, 0x09, 0x02, 0xb1, 0x02, 0xc0,
        ];
        assert_eq!(
            report_lengths(&desc),
            vec![
                ReportLen {
                    kind: "Input",
                    id: 0,
                    bytes: 64
                },
                ReportLen {
                    kind: "Output",
                    id: 0,
                    bytes: 64
                },
                ReportLen {
                    kind: "Feature",
                    id: 5,
                    bytes: 32
                },
            ]
        );
        assert!(report_lengths(&[]).is_empty());
    }

    #[test]
    fn finds_the_control_part() {
        // The Commander Core XT on Windows: interface 0 (ff42:0001) takes
        // commands; interface 1 (ff42:0002) only sends.
        assert!(is_control_part(0, 0xff42, 0x0001));
        assert!(!is_control_part(1, 0xff42, 0x0002));
        // Usage unknown (Linux): interface 0.
        assert!(is_control_part(0, 0, 0));
        assert!(!is_control_part(1, 0, 0));
        assert!(!is_control_part(0, 0x0001, 0x0006));
    }
    use std::collections::VecDeque;

    #[test]
    fn answers_are_read_as_liquidctl_documents() {
        // Core XT: 6 fans, fans 1 and 2 plugged in.
        let speeds = [6, 0xb1, 0x0a, 0xe2, 0x0a, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(parse_speeds(&speeds), vec![2737, 2786, 0, 0, 0, 0]);
        let connected = [6, 0x07, 0x07, 0x01, 0x01, 0x01, 0x01];
        assert_eq!(
            parse_connected(&connected),
            vec![true, true, false, false, false, false]
        );
        // 3b:01 = 315 = 31.5 °C; the second sensor isn't plugged in.
        let temps = [2, 0x00, 0x3b, 0x01, 0x01, 0x00, 0x00];
        assert_eq!(parse_temps(&temps), vec![Some(31.5), None]);
        // Port 1: 8 LEDs; port 2: nothing.
        let leds = [2, 0x02, 0x00, 0x08, 0x00, 0x03, 0x00, 0x00, 0x00];
        assert_eq!(parse_leds(&leds), vec![Some(8), None]);
        // Short or empty answers don't panic.
        assert!(parse_speeds(&[]).is_empty());
        assert_eq!(parse_temps(&[1]), vec![None]);
    }

    /// A pretend Commander Core XT: answers each command as the protocol
    /// notes say, and records what it was sent.
    struct FakeXt {
        sent: Vec<Vec<u8>>,
        queue: VecDeque<Vec<u8>>,
        mode: u8,
        read_step: u8,
        /// The only report size it takes (Windows refuses others).
        size: usize,
        firmware: [u8; 3],
        /// Whether it answers data reads only once woken.
        needs_wake: bool,
        awake: bool,
        /// Its own speed settings: modes, fixed percentages, curves (data,
        /// after the data type).
        hw: [Vec<u8>; 3],
        /// A write in progress: bytes still expected, and what came so far.
        writing: Option<(usize, Vec<u8>)>,
        /// The endpoint open on channels 0 and 1.
        modes: [u8; 2],
        /// Color frames received, and the last software fan speeds.
        colors: Vec<Vec<u8>>,
        sw_speeds: Vec<u8>,
        led_ports: Vec<u8>,
    }

    /// A Core XT's own settings out of the box: fans 1-3 on a curve,
    /// 4-6 fixed at 40 %.
    fn factory_hw() -> [Vec<u8>; 3] {
        let mut curves = vec![6];
        for _ in 0..6 {
            // Sensor 0, 2 points: 30 °C 30 %, 50 °C 80 %.
            curves.extend([0, 2, 0x2c, 0x01, 30, 0, 0xf4, 0x01, 80, 0]);
        }
        [
            vec![6, 2, 2, 2, 0, 0, 0],
            vec![6, 40, 0, 40, 0, 40, 0, 40, 0, 40, 0, 40, 0],
            curves,
        ]
    }

    impl FakeXt {
        fn new() -> Self {
            Self::with_size(REPORT)
        }
        fn with_size(size: usize) -> Self {
            FakeXt {
                sent: Vec::new(),
                queue: VecDeque::new(),
                mode: 0,
                read_step: 0,
                size,
                firmware: [2, 10, 219],
                needs_wake: true,
                awake: false,
                hw: factory_hw(),
                writing: None,
                modes: [0, 0],
                colors: Vec::new(),
                sw_speeds: Vec::new(),
                led_ports: Vec::new(),
            }
        }
        fn answer(&mut self, cmd: u8, data: &[u8]) {
            let mut r = vec![0u8; self.size];
            r[1] = cmd;
            r[3..3 + data.len()].copy_from_slice(data);
            self.queue.push_back(r);
        }
    }

    impl Hid for FakeXt {
        fn write(&mut self, data: &[u8]) -> Result<(), String> {
            if data.len() != self.size + 1 {
                return Err("WriteFile: (0x00000001) Incorrect function.".into());
            }
            assert_eq!(data[1], 0x08);
            self.sent.push(data[2..8].to_vec());
            let cmd = data[2];
            if self.needs_wake && !self.awake && matches!(cmd, 0x0d | 0x08 | 0x05) {
                // Asleep: no data (an answer without the data type).
                self.answer(cmd, &[]);
                return Ok(());
            }
            match cmd {
                0x01 => {
                    self.awake = data[5] == 0x02;
                    self.answer(cmd, &[]);
                }
                0x02 => {
                    let f = self.firmware;
                    self.answer(cmd, &f)
                }
                0x0d => {
                    let ch = data[3] as usize & 1;
                    self.modes[ch] = data[4];
                    self.mode = data[4];
                    self.read_step = 0;
                    self.answer(cmd, &[]);
                }
                0x06 | 0x07 => {
                    let ch = data[3] as usize & 1;
                    if cmd == 0x06 {
                        let len = u16::from_le_bytes([data[4], data[5]]) as usize - 2;
                        let first = (self.size - 9).min(len);
                        self.writing = Some((len, data[10..10 + first].to_vec()));
                    } else if let Some((len, got)) = &mut self.writing {
                        let n = (self.size - 3).min(*len - got.len());
                        got.extend_from_slice(&data[4..4 + n]);
                    }
                    if self
                        .writing
                        .as_ref()
                        .is_some_and(|(len, got)| got.len() == *len)
                    {
                        let (_, got) = self.writing.take().unwrap();
                        match self.modes[ch] {
                            m @ 0x60..=0x62 => self.hw[(m - 0x60) as usize] = got,
                            0x22 => self.colors.push(got),
                            0x18 => self.sw_speeds = got,
                            0x1e => self.led_ports = got,
                            m => panic!("write to endpoint {m:02x}"),
                        }
                    }
                    self.answer(cmd, &[]);
                }
                0x05 => {
                    assert!(self.writing.is_none(), "write cut short");
                    self.answer(cmd, &[]);
                }
                0x08 => {
                    let ch = data[3] as usize & 1;
                    let mode = self.modes[ch];
                    self.read_step += 1;
                    if ch == 1 || self.read_step == 1 {
                        let payload: Vec<u8> = match mode {
                            0x17 => vec![
                                0x06, 0x00, 6, 0xb1, 0x0a, 0xe2, 0x0a, 0, 0, 0, 0, 0, 0, 0, 0,
                            ],
                            0x1a => vec![0x09, 0x00, 6, 7, 7, 1, 1, 1, 1],
                            0x21 => vec![0x10, 0x00, 2, 0, 0x3b, 0x01, 1, 0, 0],
                            0x20 => vec![0x0f, 0x00, 3, 3, 0, 0, 0, 2, 0, 16, 0, 2, 0, 8, 0],
                            0x60..=0x62 => {
                                let slot = (mode - 0x60) as usize;
                                let mut p = vec![3 + slot as u8, 0x00];
                                p.extend_from_slice(&self.hw[slot]);
                                p
                            }
                            _ => vec![0xff, 0xff],
                        };
                        self.answer(cmd, &payload);
                    } else {
                        self.answer(cmd, &[]);
                    }
                }
                _ => self.answer(cmd, &[]),
            }
            Ok(())
        }
        fn read(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, String> {
            if timeout_ms == 0 {
                return Ok(0);
            }
            match self.queue.pop_front() {
                Some(r) => {
                    buf[..r.len()].copy_from_slice(&r);
                    Ok(r.len())
                }
                None => Ok(0),
            }
        }
    }

    #[test]
    fn a_core_xt_is_read_and_put_back_to_sleep() {
        let mut dev = FakeXt::new();
        let c = read_status(&mut dev, "Commander Core XT", 0x0c2a, false, true);
        assert_eq!(c.error, None);
        assert_eq!(c.firmware, "2.10.219");
        assert_eq!(c.fans.len(), 6);
        assert_eq!(
            (c.fans[0].fan, c.fans[0].connected, c.fans[0].rpm),
            (1, true, 2737)
        );
        assert_eq!((c.fans[1].rpm, c.fans[2].connected), (2786, false));
        assert_eq!(c.pump_rpm, None);
        assert_eq!(c.temps, vec![Some(31.5), None]);
        assert_eq!(c.rgb_ports, vec![None, Some(16), Some(8)]);
        // Woken first (after the firmware), asleep last: the device goes
        // back to its own settings.
        assert_eq!(dev.sent[1][..4], CMD_WAKE);
        assert_eq!(dev.sent.last().unwrap()[..4], CMD_SLEEP);
        // Nothing that changes settings was sent (no 0x06/0x07 writes).
        assert!(dev.sent.iter().all(|s| s[0] != 0x06 && s[0] != 0x07));
    }

    #[test]
    fn the_report_size_the_device_takes_is_found() {
        // A Core XT taking 384-byte reports (OpenRGB) and one taking 96.
        for size in [384, 96] {
            let mut dev = FakeXt::with_size(size);
            let c = read_status(&mut dev, "Commander Core XT", 0x0c2a, false, true);
            assert_eq!(c.error, None, "size {size}");
            assert_eq!(c.fans[0].rpm, 2737);
            assert_eq!(dev.sent.last().unwrap()[..4], CMD_SLEEP);
        }
        // None fits: the refusal is reported.
        let mut dev = FakeXt::with_size(200);
        let c = read_status(&mut dev, "Commander Core XT", 0x0c2a, false, true);
        assert!(c.error.unwrap().contains("Incorrect function"));
    }

    #[test]
    fn a_pump_is_port_zero_on_a_commander_core() {
        let mut dev = FakeXt::new();
        let c = read_status(&mut dev, "Commander Core", 0x0c1c, true, true);
        assert_eq!(c.pump_rpm, Some(2737));
        assert_eq!(
            (c.fans[0].fan, c.fans[0].rpm, c.fans[0].connected),
            (1, 2786, true)
        );
        assert_eq!(c.fans.len(), 5);
    }

    #[test]
    fn read_without_waking_when_it_answers_asleep() {
        let mut dev = FakeXt::new();
        dev.needs_wake = false;
        let c = read_status(&mut dev, "Commander Core XT", 0x0c2a, false, false);
        assert_eq!((c.error.as_deref(), c.woke), (None, false));
        assert_eq!(c.fans[0].rpm, 2737);
        // Never woken, so its lights stay as they are.
        assert!(dev.sent.iter().all(|s| s[0] != 0x01));
    }

    #[test]
    fn woken_only_when_it_has_to_be_and_put_back_to_sleep() {
        let mut dev = FakeXt::new();
        let c = read_status(&mut dev, "Commander Core XT", 0x0c2a, false, false);
        assert_eq!((c.error.as_deref(), c.woke), (None, true));
        assert_eq!(c.fans.len(), 6);
        assert_eq!(c.fans[1].rpm, 2786);
        assert_eq!(dev.sent.last().unwrap()[..4], CMD_SLEEP);
        assert!(!dev.awake);
    }

    #[test]
    fn fixed_speed_is_written_and_put_back() {
        for size in [96, 384] {
            let mut dev = FakeXt::with_size(size);
            let (size, _) = find_size(&mut dev, 0x0c2a).unwrap();
            let before = read_speed_config(&mut dev, size).unwrap();
            assert_eq!(before.modes, factory_hw()[0]);
            assert_eq!(before.curves, factory_hw()[2]);
            // 10 % is raised to the minimum; every fan port is fixed.
            set_fixed_speed(&mut dev, size, false, 10).unwrap();
            assert_eq!(dev.hw[0], vec![6, 0, 0, 0, 0, 0, 0]);
            assert_eq!(dev.hw[1], vec![6, 25, 0, 25, 0, 25, 0, 25, 0, 25, 0, 25, 0]);
            set_fixed_speed(&mut dev, size, false, 70).unwrap();
            assert_eq!(dev.hw[1][1..3], [70, 0]);
            assert!(!dev.awake, "put back to sleep");
            restore_speed_config(&mut dev, size, &before).unwrap();
            assert_eq!(dev.hw, factory_hw());
        }
    }

    #[test]
    fn the_pump_port_is_left_alone() {
        let mut dev = FakeXt::new();
        dev.hw[0] = vec![7, 2, 2, 2, 2, 2, 2, 2];
        dev.hw[1] = vec![7, 90, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0];
        set_fixed_speed(&mut dev, 96, true, 50).unwrap();
        assert_eq!(dev.hw[0], vec![7, 2, 0, 0, 0, 0, 0, 0]);
        assert_eq!(dev.hw[1][1..5], [90, 0, 50, 0]);
    }

    #[test]
    fn long_writes_are_split() {
        // A curve block longer than one 96-byte report.
        let mut dev = FakeXt::new();
        let mut curves = vec![6];
        for _ in 0..6 {
            curves.extend([0, 7]);
            curves.extend([0u8; 28]);
        }
        let config = SpeedConfig {
            modes: factory_hw()[0].clone(),
            fixed: factory_hw()[1].clone(),
            curves: curves.clone(),
        };
        restore_speed_config(&mut dev, 96, &config).unwrap();
        assert_eq!(dev.hw[2], curves);
    }

    #[test]
    fn software_mode_runs_lights_and_fans() {
        for size in [96, 384] {
            let mut dev = FakeXt::with_size(size);
            sw_start(&mut dev, size).unwrap();
            assert!(dev.awake);
            assert_eq!(dev.modes[0], 0x22, "color endpoint open on channel 0");
            // 24 LEDs (port 1: 16, port 2: 8): 72 bytes; at 96 bytes per
            // report that's two reports.
            let rgb: Vec<u8> = (0..72).collect();
            sw_colors(&mut dev, size, &rgb).unwrap();
            assert_eq!(dev.colors, vec![rgb.clone()]);
            // Readings and speeds go through channel 1; colors stay open.
            let mut c = Commander::default();
            sw_status(&mut dev, size, false, &mut c).unwrap();
            assert_eq!((c.fans[0].rpm, c.fans[1].rpm), (2737, 2786));
            assert_eq!(c.rgb_ports, vec![None, Some(16), Some(8)]);
            // The quick reading keeps which fans are in use.
            sw_speeds_temps(&mut dev, size, false, &mut c).unwrap();
            assert_eq!(
                (c.fans[0].rpm, c.fans[0].connected, c.fans[2].connected),
                (2737, true, false)
            );
            assert_eq!(c.temps[0], Some(31.5));
            // What's on the ports: nothing on the LED port, an LL fan (16
            // LEDs), an 8-LED fan; the rest off.
            sw_led_ports(&mut dev, size, &c.rgb_ports).unwrap();
            assert_eq!(
                dev.led_ports,
                vec![0x07, 0x00, 0x01, 0x02, 0x01, 0x05, 0, 0, 0, 0]
            );
            sw_speeds(&mut dev, size, &[(0, 60), (1, 10)]).unwrap();
            assert_eq!(dev.sw_speeds, vec![2, 0, 0, 60, 0, 1, 0, 25, 0]);
            assert_eq!(dev.modes[0], 0x22);
            sw_colors(&mut dev, size, &rgb).unwrap();
            assert_eq!(dev.colors.len(), 2);
            sw_stop(&mut dev, size);
            assert!(!dev.awake);
            // Its own settings were never written.
            assert_eq!(dev.hw, factory_hw());
        }
    }

    #[test]
    fn own_speeds_follow_its_settings() {
        let hw = factory_hw();
        let config = SpeedConfig {
            modes: hw[0].clone(),
            fixed: hw[1].clone(),
            curves: hw[2].clone(),
        };
        // Fans 1-3 on the curve (30 °C 30 %, 50 °C 80 %), 4-6 fixed 40 %.
        assert_eq!(own_speeds(&config, 40.0), vec![55, 55, 55, 40, 40, 40]);
        assert_eq!(own_speeds(&config, 20.0), vec![30, 30, 30, 40, 40, 40]);
        assert_eq!(own_speeds(&config, 90.0), vec![80, 80, 80, 40, 40, 40]);
    }

    #[test]
    fn firmware_1_is_read_too() {
        // The user's Core XTs: firmware 1.4.62, 384-byte reports.
        let mut dev = FakeXt::with_size(384);
        dev.firmware = [1, 4, 62];
        let c = read_status(&mut dev, "Commander Core XT", 0x0c2a, false, true);
        assert_eq!(c.firmware, "1.4.62");
        assert_eq!(c.error, None);
        assert_eq!(c.fans[1].rpm, 2786);
    }

    #[test]
    fn models_are_known() {
        assert_eq!(model(0x0c2a), Some(("Commander Core XT", false)));
        assert_eq!(model(0x0c1c), Some(("Commander Core", true)));
        assert_eq!(model(0x1234), None);
    }
}
