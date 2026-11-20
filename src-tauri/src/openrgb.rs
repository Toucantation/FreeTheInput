//! A small client for the OpenRGB SDK server.
//!
//! OpenRGB (<https://openrgb.org>) already knows how to drive the lighting of
//! hundreds of mice, keyboards and other devices. When it runs with its SDK
//! server turned on, it listens on TCP port 6742 and speaks a simple binary
//! protocol: every message is a 16-byte header ("ORGB", device index, packet
//! id, data length) followed by little-endian data.
//!
//! This module only uses the standard library, so it can be tested on its own.
//! It speaks protocol version 3 (OpenRGB 0.8 and newer answer in the version
//! we ask for), and falls back to version 0 for very old servers.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 6742;
/// The newest protocol version this client understands.
pub const CLIENT_PROTOCOL: u32 = 3;
const MAGIC: &[u8; 4] = b"ORGB";
const MAX_PACKET: usize = 64 * 1024 * 1024;

pub mod packet {
    pub const REQUEST_CONTROLLER_COUNT: u32 = 0;
    pub const REQUEST_CONTROLLER_DATA: u32 = 1;
    pub const REQUEST_PROTOCOL_VERSION: u32 = 40;
    pub const SET_CLIENT_NAME: u32 = 50;
    /// Sent by the server, unasked, whenever its device list changes.
    pub const DEVICE_LIST_UPDATED: u32 = 100;
    /// Asks the server to look for hardware again (OpenRGB 0.9.x and newer).
    pub const REQUEST_RESCAN_DEVICES: u32 = 140;
    pub const UPDATE_LEDS: u32 = 1050;
    pub const UPDATE_MODE: u32 = 1101;
}

pub mod mode_flags {
    pub const HAS_SPEED: u32 = 1 << 0;
    pub const HAS_BRIGHTNESS: u32 = 1 << 4;
    pub const HAS_PER_LED_COLOR: u32 = 1 << 5;
    pub const HAS_MODE_SPECIFIC_COLOR: u32 = 1 << 6;
}

pub const COLOR_MODE_PER_LED: u32 = 1;
pub const COLOR_MODE_SPECIFIC: u32 = 2;

pub const DEVICE_TYPE_KEYBOARD: i32 = 5;
pub const DEVICE_TYPE_MOUSE: i32 = 6;

/// One lighting mode a device offers ("Direct", "Breathing", ...).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mode {
    pub name: String,
    pub value: i32,
    pub flags: u32,
    pub speed_min: u32,
    pub speed_max: u32,
    pub brightness_min: u32,
    pub brightness_max: u32,
    pub colors_min: u32,
    pub colors_max: u32,
    pub speed: u32,
    pub brightness: u32,
    pub direction: u32,
    pub color_mode: u32,
    pub colors: Vec<u32>,
}

impl Mode {
    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

/// One device ("controller" in OpenRGB's words).
#[derive(Debug, Clone, PartialEq)]
pub struct Controller {
    pub index: u32,
    pub device_type: i32,
    pub name: String,
    pub vendor: String,
    #[allow(dead_code)]
    pub description: String,
    #[allow(dead_code)]
    pub serial: String,
    pub location: String,
    pub modes: Vec<Mode>,
    #[allow(dead_code)]
    pub active_mode: i32,
    pub led_count: usize,
}

/// What FreeTheInput wants a device to look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Off,
    Static,
    Breathing,
    Spectrum,
    Cycle,
    Reactive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightingRequest {
    pub look: Look,
    pub rgb: [u8; 3],
    /// 0–100
    pub brightness: u8,
    /// 0–100
    pub speed: u8,
}

// ---------------------------------------------------------------------------
// Reading and writing the binary format

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| "OpenRGB sent a shorter message than expected".to_string())?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }

    /// A u16 length (including the trailing NUL) followed by the bytes.
    fn string(&mut self) -> Result<String, String> {
        let len = self.u16()? as usize;
        let bytes = self.take(len)?;
        let text = bytes.strip_suffix(&[0]).unwrap_or(bytes);
        Ok(String::from_utf8_lossy(text).into_owned())
    }
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_string(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    put_u16(out, (bytes.len() + 1) as u16);
    out.extend_from_slice(bytes);
    out.push(0);
}

fn read_mode(r: &mut Reader, protocol: u32) -> Result<Mode, String> {
    let mut m = Mode {
        name: r.string()?,
        value: r.i32()?,
        flags: r.u32()?,
        speed_min: r.u32()?,
        speed_max: r.u32()?,
        ..Mode::default()
    };
    if protocol >= 3 {
        m.brightness_min = r.u32()?;
        m.brightness_max = r.u32()?;
    }
    m.colors_min = r.u32()?;
    m.colors_max = r.u32()?;
    m.speed = r.u32()?;
    if protocol >= 3 {
        m.brightness = r.u32()?;
    }
    m.direction = r.u32()?;
    m.color_mode = r.u32()?;
    let count = r.u16()?;
    for _ in 0..count {
        m.colors.push(r.u32()?);
    }
    Ok(m)
}

/// Encodes a mode the way OpenRGB expects it in UPDATE_MODE.
pub fn write_mode(out: &mut Vec<u8>, m: &Mode, protocol: u32) {
    put_string(out, &m.name);
    put_u32(out, m.value as u32);
    put_u32(out, m.flags);
    put_u32(out, m.speed_min);
    put_u32(out, m.speed_max);
    if protocol >= 3 {
        put_u32(out, m.brightness_min);
        put_u32(out, m.brightness_max);
    }
    put_u32(out, m.colors_min);
    put_u32(out, m.colors_max);
    put_u32(out, m.speed);
    if protocol >= 3 {
        put_u32(out, m.brightness);
    }
    put_u32(out, m.direction);
    put_u32(out, m.color_mode);
    put_u16(out, m.colors.len() as u16);
    for c in &m.colors {
        put_u32(out, *c);
    }
}

/// Decodes the answer to REQUEST_CONTROLLER_DATA.
pub fn parse_controller(data: &[u8], protocol: u32, index: u32) -> Result<Controller, String> {
    let mut r = Reader::new(data);
    let _size = r.u32()?;
    let device_type = r.i32()?;
    let name = r.string()?;
    let vendor = if protocol >= 1 {
        r.string()?
    } else {
        String::new()
    };
    let description = r.string()?;
    let _version = r.string()?;
    let serial = r.string()?;
    let location = r.string()?;

    let mode_count = r.u16()?;
    let active_mode = r.i32()?;
    let mut modes = Vec::with_capacity(mode_count as usize);
    for _ in 0..mode_count {
        modes.push(read_mode(&mut r, protocol)?);
    }

    // Zones: only skipped over; FreeTheInput colors whole devices for now.
    let zone_count = r.u16()?;
    for _ in 0..zone_count {
        let _zone_name = r.string()?;
        let _zone_type = r.i32()?;
        let _leds_min = r.u32()?;
        let _leds_max = r.u32()?;
        let _leds_count = r.u32()?;
        let matrix_len = r.u16()? as usize;
        r.take(matrix_len)?;
    }

    let led_count = r.u16()? as usize;
    for _ in 0..led_count {
        let _led_name = r.string()?;
        let _led_value = r.u32()?;
    }

    Ok(Controller {
        index,
        device_type,
        name,
        vendor,
        description,
        serial,
        location,
        modes,
        active_mode,
        led_count,
    })
}

// ---------------------------------------------------------------------------
// Talking to the server

pub struct Client {
    stream: TcpStream,
    /// Protocol version both sides agreed on.
    pub protocol: u32,
}

impl Client {
    /// Connects and introduces FreeTheInput to the server.
    pub fn connect(host: &str, port: u16) -> Result<Client, String> {
        Client::connect_as(host, port, "FreeTheInput")
    }

    /// Connects with a specific client name (shown in OpenRGB's SDK tab).
    pub fn connect_as(host: &str, port: u16, name: &str) -> Result<Client, String> {
        let addr = (host, port)
            .to_socket_addrs()
            .map_err(|e| format!("Couldn't find {host}: {e}"))?
            .next()
            .ok_or_else(|| format!("Couldn't find {host}"))?;
        let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800)).map_err(|_| {
            format!(
                "OpenRGB isn't reachable at {host}:{port}. Make sure OpenRGB is running with its SDK server started."
            )
        })?;
        let _ = stream.set_nodelay(true);
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .map_err(|e| e.to_string())?;
        let mut client = Client {
            stream,
            protocol: 0,
        };

        // Servers older than protocol 1 never answer this, so wait briefly.
        client.send(
            0,
            packet::REQUEST_PROTOCOL_VERSION,
            &CLIENT_PROTOCOL.to_le_bytes(),
        )?;
        client.set_timeout(Duration::from_millis(500))?;
        let server = match client.receive(packet::REQUEST_PROTOCOL_VERSION) {
            Ok(data) if data.len() >= 4 => u32::from_le_bytes([data[0], data[1], data[2], data[3]]),
            _ => 0,
        };
        client.protocol = server.min(CLIENT_PROTOCOL);
        client.set_timeout(Duration::from_secs(3))?;
        let mut client_name = name.as_bytes().to_vec();
        client_name.push(0);
        client.send(0, packet::SET_CLIENT_NAME, &client_name)?;
        Ok(client)
    }

    /// Waits up to `timeout` for a message the server sends on its own, such
    /// as DEVICE_LIST_UPDATED. Returns its packet id, or None if nothing came.
    /// Blocking here costs nothing while waiting.
    pub fn wait_for_notice(&mut self, timeout: Duration) -> Result<Option<u32>, String> {
        self.set_timeout(timeout)?;
        let mut first = [0u8; 1];
        match self.stream.read(&mut first) {
            Ok(0) => return Err("OpenRGB closed the connection.".into()),
            Ok(_) => {}
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Ok(None)
            }
            Err(e) => return Err(format!("Lost the connection to OpenRGB: {e}")),
        }
        // A message has started: read the rest of it normally.
        self.set_timeout(Duration::from_secs(3))?;
        let mut header = [0u8; 16];
        header[0] = first[0];
        self.stream
            .read_exact(&mut header[1..])
            .map_err(|e| format!("Lost the connection to OpenRGB: {e}"))?;
        if &header[0..4] != MAGIC {
            return Err("That port isn't an OpenRGB SDK server.".into());
        }
        let id = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        let size = u32::from_le_bytes([header[12], header[13], header[14], header[15]]) as usize;
        if size > MAX_PACKET {
            return Err("OpenRGB sent an unexpectedly large message.".into());
        }
        let mut data = vec![0u8; size];
        self.stream
            .read_exact(&mut data)
            .map_err(|e| format!("Lost the connection to OpenRGB: {e}"))?;
        Ok(Some(id))
    }

    /// Asks OpenRGB to look for hardware again, e.g. a wireless device that
    /// woke up. OpenRGB announces the result with DEVICE_LIST_UPDATED.
    pub fn request_rescan(&mut self) -> Result<(), String> {
        self.send(0, packet::REQUEST_RESCAN_DEVICES, &[])
    }

    fn set_timeout(&mut self, timeout: Duration) -> Result<(), String> {
        self.stream
            .set_read_timeout(Some(timeout))
            .map_err(|e| e.to_string())
    }

    fn send(&mut self, device: u32, id: u32, data: &[u8]) -> Result<(), String> {
        let mut message = Vec::with_capacity(16 + data.len());
        message.extend_from_slice(MAGIC);
        put_u32(&mut message, device);
        put_u32(&mut message, id);
        put_u32(&mut message, data.len() as u32);
        message.extend_from_slice(data);
        self.stream
            .write_all(&message)
            .map_err(|e| format!("Lost the connection to OpenRGB: {e}"))
    }

    /// Reads messages until one with the expected id arrives. Others (like
    /// "device list changed" notices) are skipped.
    fn receive(&mut self, expected: u32) -> Result<Vec<u8>, String> {
        loop {
            let mut header = [0u8; 16];
            self.stream
                .read_exact(&mut header)
                .map_err(|e| format!("No answer from OpenRGB: {e}"))?;
            if &header[0..4] != MAGIC {
                return Err("That port isn't an OpenRGB SDK server.".into());
            }
            let id = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
            let size =
                u32::from_le_bytes([header[12], header[13], header[14], header[15]]) as usize;
            if size > MAX_PACKET {
                return Err("OpenRGB sent an unexpectedly large message.".into());
            }
            let mut data = vec![0u8; size];
            self.stream
                .read_exact(&mut data)
                .map_err(|e| format!("No answer from OpenRGB: {e}"))?;
            if id == expected {
                return Ok(data);
            }
        }
    }

    pub fn controller_count(&mut self) -> Result<u32, String> {
        self.send(0, packet::REQUEST_CONTROLLER_COUNT, &[])?;
        let data = self.receive(packet::REQUEST_CONTROLLER_COUNT)?;
        Reader::new(&data).u32()
    }

    pub fn controller(&mut self, index: u32) -> Result<Controller, String> {
        let request = if self.protocol >= 1 {
            self.protocol.to_le_bytes().to_vec()
        } else {
            Vec::new()
        };
        self.send(index, packet::REQUEST_CONTROLLER_DATA, &request)?;
        let data = self.receive(packet::REQUEST_CONTROLLER_DATA)?;
        parse_controller(&data, self.protocol, index)
    }

    pub fn controllers(&mut self) -> Result<Vec<Controller>, String> {
        let count = self.controller_count()?;
        (0..count).map(|i| self.controller(i)).collect()
    }

    pub fn update_mode(
        &mut self,
        device: u32,
        mode_index: usize,
        mode: &Mode,
    ) -> Result<(), String> {
        let mut body = Vec::new();
        put_u32(&mut body, mode_index as u32);
        write_mode(&mut body, mode, self.protocol);
        let mut data = Vec::with_capacity(body.len() + 4);
        put_u32(&mut data, (body.len() + 4) as u32);
        data.extend_from_slice(&body);
        self.send(device, packet::UPDATE_MODE, &data)
    }

    pub fn update_leds(&mut self, device: u32, colors: &[u32]) -> Result<(), String> {
        let mut data = Vec::with_capacity(6 + colors.len() * 4);
        put_u32(&mut data, (6 + colors.len() * 4) as u32);
        put_u16(&mut data, colors.len() as u16);
        for c in colors {
            put_u32(&mut data, *c);
        }
        self.send(device, packet::UPDATE_LEDS, &data)
    }
}

// ---------------------------------------------------------------------------
// Turning a FreeTheInput lighting choice into OpenRGB commands

/// OpenRGB colors are 0x00BBGGRR.
pub fn pack_color(rgb: [u8; 3], brightness: u8) -> u32 {
    let scale = |c: u8| (c as u32 * brightness.min(100) as u32 + 50) / 100;
    scale(rgb[0]) | (scale(rgb[1]) << 8) | (scale(rgb[2]) << 16)
}

/// Parses "#RRGGBB".
pub fn parse_hex(hex: &str) -> Option<[u8; 3]> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

fn scale(min: u32, max: u32, percent: u8) -> u32 {
    let (min, max, pct) = (min as i64, max as i64, percent.min(100) as i64);
    (min + (max - min) * pct / 100) as u32
}

/// Finds a mode by name: exact (ignoring case) first, then "contains".
fn find_mode(c: &Controller, names: &[&str]) -> Option<usize> {
    for name in names {
        if let Some(i) = c
            .modes
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(name))
        {
            return Some(i);
        }
    }
    for name in names {
        let needle = name.to_ascii_lowercase();
        if let Some(i) = c
            .modes
            .iter()
            .position(|m| m.name.to_ascii_lowercase().contains(&needle))
        {
            return Some(i);
        }
    }
    None
}

fn per_led_mode(c: &Controller) -> Option<usize> {
    find_mode(c, &["Direct", "Custom", "Static"])
        .filter(|&i| c.modes[i].has(mode_flags::HAS_PER_LED_COLOR))
        .or_else(|| {
            c.modes
                .iter()
                .position(|m| m.has(mode_flags::HAS_PER_LED_COLOR))
        })
}

/// Switches to `mode_index`, with speed/brightness/color taken from the request.
fn set_effect_mode(
    client: &mut Client,
    c: &Controller,
    mode_index: usize,
    req: &LightingRequest,
    use_color: bool,
) -> Result<(), String> {
    let mut m = c.modes[mode_index].clone();
    let has_brightness = m.has(mode_flags::HAS_BRIGHTNESS) && client.protocol >= 3;
    if m.has(mode_flags::HAS_SPEED) {
        m.speed = scale(m.speed_min, m.speed_max, req.speed);
    }
    if has_brightness {
        m.brightness = scale(m.brightness_min, m.brightness_max, req.brightness);
    }
    if use_color && m.has(mode_flags::HAS_MODE_SPECIFIC_COLOR) && m.colors_max >= 1 {
        // With a brightness control, send the pure color and let the device dim it.
        let color = pack_color(req.rgb, if has_brightness { 100 } else { req.brightness });
        m.color_mode = COLOR_MODE_SPECIFIC;
        m.colors = vec![color; m.colors_min.max(1) as usize];
    }
    client.update_mode(c.index, mode_index, &m)
}

/// Sets every LED to one color using a per-LED mode such as "Direct".
fn set_solid(client: &mut Client, c: &Controller, color: u32) -> Result<bool, String> {
    if let Some(i) = per_led_mode(c) {
        let mut m = c.modes[i].clone();
        m.color_mode = COLOR_MODE_PER_LED;
        client.update_mode(c.index, i, &m)?;
        client.update_leds(c.index, &vec![color; c.led_count])?;
        return Ok(true);
    }
    Ok(false)
}

/// Applies a lighting choice to one device. Returns a short description of
/// what was done, for the log.
pub fn apply(client: &mut Client, c: &Controller, req: &LightingRequest) -> Result<String, String> {
    let solid = pack_color(req.rgb, req.brightness);
    let effect_names: &[&str] = match req.look {
        Look::Breathing => &["Breathing", "Pulse"],
        Look::Spectrum => &["Rainbow Wave", "Spectrum Wave", "Wave", "Rainbow"],
        Look::Cycle => &["Spectrum Cycle", "Color Cycle", "Cycle"],
        Look::Reactive => &["Reactive", "Ripple", "Keypress", "Key Press"],
        Look::Off | Look::Static => &[],
    };

    match req.look {
        Look::Off => {
            if let Some(i) = find_mode(c, &["Off"]) {
                client.update_mode(c.index, i, &c.modes[i])?;
                return Ok("off".into());
            }
            if set_solid(client, c, 0)? {
                return Ok("off (all LEDs black)".into());
            }
            Err("this device has no way to turn its lights off".into())
        }
        Look::Static => static_color(client, c, req, solid),
        _ => match find_mode(c, effect_names) {
            Some(i) => {
                let use_color = matches!(req.look, Look::Breathing | Look::Reactive);
                set_effect_mode(client, c, i, req, use_color)?;
                Ok(format!("mode \"{}\"", c.modes[i].name))
            }
            None => {
                let done = static_color(client, c, req, solid)?;
                Ok(format!("{done} (this device has no matching effect)"))
            }
        },
    }
}

fn static_color(
    client: &mut Client,
    c: &Controller,
    req: &LightingRequest,
    solid: u32,
) -> Result<String, String> {
    if set_solid(client, c, solid)? {
        return Ok("solid color".into());
    }
    if let Some(i) = find_mode(c, &["Static"]) {
        set_effect_mode(client, c, i, req, true)?;
        return Ok("mode \"Static\"".into());
    }
    Err("this device has no single-color mode".into())
}

#[cfg(test)]
pub(crate) mod testing {
    //! A pretend OpenRGB server and data builders, for tests.
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    /// Builds controller data the way an OpenRGB server would.
    pub fn encode_controller(
        protocol: u32,
        device_type: i32,
        name: &str,
        modes: &[Mode],
        leds: usize,
    ) -> Vec<u8> {
        let mut b = Vec::new();
        put_u32(&mut b, device_type as u32);
        put_string(&mut b, name);
        if protocol >= 1 {
            put_string(&mut b, "TestVendor");
        }
        put_string(&mut b, "A test device");
        put_string(&mut b, "1.0");
        put_string(&mut b, "SN123");
        put_string(&mut b, "HID: /dev/test");
        put_u16(&mut b, modes.len() as u16);
        put_u32(&mut b, 0);
        for m in modes {
            write_mode(&mut b, m, protocol);
        }
        // One zone with an 2x2 matrix, to prove matrices are skipped correctly.
        put_u16(&mut b, 1);
        put_string(&mut b, "Main");
        put_u32(&mut b, 2);
        put_u32(&mut b, leds as u32);
        put_u32(&mut b, leds as u32);
        put_u32(&mut b, leds as u32);
        put_u16(&mut b, (2 + 4) * 4);
        put_u32(&mut b, 2);
        put_u32(&mut b, 2);
        for i in 0..4 {
            put_u32(&mut b, i);
        }
        put_u16(&mut b, leds as u16);
        for i in 0..leds {
            put_string(&mut b, &format!("LED {i}"));
            put_u32(&mut b, i as u32);
        }
        put_u16(&mut b, leds as u16);
        for _ in 0..leds {
            put_u32(&mut b, 0);
        }
        let mut out = Vec::new();
        put_u32(&mut out, (b.len() + 4) as u32);
        out.extend_from_slice(&b);
        out
    }

    pub fn mode(name: &str, flags: u32) -> Mode {
        Mode {
            name: name.into(),
            flags,
            speed_min: 0,
            speed_max: 100,
            brightness_min: 0,
            brightness_max: 255,
            colors_min: 1,
            colors_max: 1,
            colors: vec![0],
            ..Mode::default()
        }
    }

    pub fn keyboard_modes() -> Vec<Mode> {
        use mode_flags::*;
        vec![
            mode("Direct", HAS_PER_LED_COLOR),
            mode("Static", HAS_MODE_SPECIFIC_COLOR | HAS_BRIGHTNESS),
            mode(
                "Breathing",
                HAS_SPEED | HAS_MODE_SPECIFIC_COLOR | HAS_BRIGHTNESS,
            ),
            mode("Rainbow Wave", HAS_SPEED),
            mode("Off", 0),
        ]
    }

    pub type Log = Arc<Mutex<Vec<(u32, u32, Vec<u8>)>>>;

    /// A pretend OpenRGB server on a random local port. It records every
    /// packet it receives as (device, id, data).
    pub fn fake_server(protocol: Option<u32>, controllers: Vec<Vec<u8>>) -> (u16, Log) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let log: Log = Arc::new(Mutex::new(Vec::new()));
        let seen = log.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut s = match stream {
                    Ok(s) => s,
                    Err(_) => return,
                };
                loop {
                    let mut h = [0u8; 16];
                    if s.read_exact(&mut h).is_err() {
                        break;
                    }
                    let dev = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
                    let id = u32::from_le_bytes([h[8], h[9], h[10], h[11]]);
                    let len = u32::from_le_bytes([h[12], h[13], h[14], h[15]]) as usize;
                    let mut data = vec![0u8; len];
                    if s.read_exact(&mut data).is_err() {
                        break;
                    }
                    seen.lock().unwrap().push((dev, id, data.clone()));
                    let reply = |s: &mut TcpStream, id: u32, body: &[u8]| {
                        let mut m = MAGIC.to_vec();
                        put_u32(&mut m, dev);
                        put_u32(&mut m, id);
                        put_u32(&mut m, body.len() as u32);
                        m.extend_from_slice(body);
                        s.write_all(&m).unwrap();
                    };
                    match id {
                        packet::REQUEST_PROTOCOL_VERSION => {
                            if let Some(v) = protocol {
                                // Send an unrelated notice first; the client must skip it.
                                reply(&mut s, 100, &[]);
                                reply(&mut s, id, &v.to_le_bytes());
                            }
                        }
                        packet::REQUEST_CONTROLLER_COUNT => {
                            reply(&mut s, id, &(controllers.len() as u32).to_le_bytes())
                        }
                        packet::REQUEST_RESCAN_DEVICES => {
                            reply(&mut s, packet::DEVICE_LIST_UPDATED, &[])
                        }
                        packet::REQUEST_CONTROLLER_DATA => {
                            reply(&mut s, id, &controllers[dev as usize])
                        }
                        _ => {}
                    }
                }
            }
        });
        (port, log)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn colors_are_packed_bgr_and_dimmed() {
        assert_eq!(pack_color([0x11, 0x22, 0x33], 100), 0x0033_2211);
        assert_eq!(pack_color([200, 100, 0], 50), 0x0000_3264);
        assert_eq!(parse_hex("#C6F432"), Some([0xC6, 0xF4, 0x32]));
        assert_eq!(parse_hex("C6F432"), None);
        assert_eq!(parse_hex("#ZZZZZZ"), None);
    }

    #[test]
    fn parses_controllers_in_old_and_new_protocols() {
        for protocol in [0, 1, 3] {
            let data = encode_controller(
                protocol,
                DEVICE_TYPE_KEYBOARD,
                "Test Keyboard",
                &keyboard_modes(),
                7,
            );
            let c = parse_controller(&data, protocol, 4).unwrap();
            assert_eq!(c.name, "Test Keyboard");
            assert_eq!(c.index, 4);
            assert_eq!(c.device_type, DEVICE_TYPE_KEYBOARD);
            assert_eq!(c.modes.len(), 5);
            assert_eq!(c.modes[2].name, "Breathing");
            assert_eq!(c.led_count, 7);
            assert_eq!(c.vendor, if protocol >= 1 { "TestVendor" } else { "" });
        }
    }

    #[test]
    fn truncated_data_is_an_error_not_a_panic() {
        let data = encode_controller(3, DEVICE_TYPE_MOUSE, "Mouse", &keyboard_modes(), 2);
        for cut in [0, 5, 30, data.len() / 2] {
            assert!(parse_controller(&data[..cut], 3, 0).is_err());
        }
    }

    #[test]
    fn lists_devices_from_a_server() {
        let (port, _log) = fake_server(
            Some(4),
            vec![
                encode_controller(3, DEVICE_TYPE_MOUSE, "Test Mouse", &keyboard_modes(), 2),
                encode_controller(
                    3,
                    DEVICE_TYPE_KEYBOARD,
                    "Test Keyboard",
                    &keyboard_modes(),
                    104,
                ),
            ],
        );
        let mut client = Client::connect("127.0.0.1", port).unwrap();
        assert_eq!(client.protocol, 3, "uses the lower of the two versions");
        let list = client.controllers().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].name, "Test Keyboard");
        assert_eq!(list[1].led_count, 104);
    }

    #[test]
    fn falls_back_to_protocol_0_for_old_servers() {
        let (port, _log) = fake_server(
            None,
            vec![encode_controller(
                0,
                DEVICE_TYPE_MOUSE,
                "Old Mouse",
                &keyboard_modes(),
                1,
            )],
        );
        let mut client = Client::connect("127.0.0.1", port).unwrap();
        assert_eq!(client.protocol, 0);
        assert_eq!(client.controllers().unwrap()[0].name, "Old Mouse");
    }

    #[test]
    fn static_color_uses_direct_mode_and_sets_every_led() {
        let (port, log) = fake_server(
            Some(3),
            vec![encode_controller(
                3,
                DEVICE_TYPE_KEYBOARD,
                "K",
                &keyboard_modes(),
                3,
            )],
        );
        let mut client = Client::connect("127.0.0.1", port).unwrap();
        let c = client.controller(0).unwrap();
        let req = LightingRequest {
            look: Look::Static,
            rgb: [255, 0, 0],
            brightness: 100,
            speed: 50,
        };
        assert_eq!(apply(&mut client, &c, &req).unwrap(), "solid color");
        drop(client);
        thread::sleep(Duration::from_millis(100));

        let log = log.lock().unwrap();
        let mode = log
            .iter()
            .find(|p| p.1 == packet::UPDATE_MODE)
            .expect("UPDATE_MODE sent");
        let mut r = Reader::new(&mode.2);
        assert_eq!(r.u32().unwrap() as usize, mode.2.len());
        assert_eq!(r.u32().unwrap(), 0, "Direct is mode 0");
        assert_eq!(r.string().unwrap(), "Direct");

        let leds = log
            .iter()
            .find(|p| p.1 == packet::UPDATE_LEDS)
            .expect("UPDATE_LEDS sent");
        let mut r = Reader::new(&leds.2);
        assert_eq!(r.u32().unwrap() as usize, leds.2.len());
        assert_eq!(r.u16().unwrap(), 3);
        for _ in 0..3 {
            assert_eq!(r.u32().unwrap(), 0x0000_00FF);
        }
    }

    #[test]
    fn breathing_sets_speed_color_and_brightness() {
        let (port, log) = fake_server(
            Some(3),
            vec![encode_controller(
                3,
                DEVICE_TYPE_MOUSE,
                "M",
                &keyboard_modes(),
                2,
            )],
        );
        let mut client = Client::connect("127.0.0.1", port).unwrap();
        let c = client.controller(0).unwrap();
        let req = LightingRequest {
            look: Look::Breathing,
            rgb: [0, 255, 0],
            brightness: 40,
            speed: 25,
        };
        assert_eq!(apply(&mut client, &c, &req).unwrap(), "mode \"Breathing\"");
        drop(client);
        thread::sleep(Duration::from_millis(100));

        let log = log.lock().unwrap();
        let sent = log.iter().find(|p| p.1 == packet::UPDATE_MODE).unwrap();
        let mut r = Reader::new(&sent.2);
        r.u32().unwrap();
        assert_eq!(r.u32().unwrap(), 2, "Breathing is mode 2");
        let m = read_mode(&mut r, 3).unwrap();
        assert_eq!(m.speed, 25);
        assert_eq!(m.brightness, 102, "40% of 0..255");
        assert_eq!(m.color_mode, COLOR_MODE_SPECIFIC);
        assert_eq!(
            m.colors,
            vec![0x0000_FF00],
            "full color; the device dims it"
        );
    }

    #[test]
    fn missing_effects_fall_back_to_a_solid_color() {
        let modes = vec![mode("Direct", mode_flags::HAS_PER_LED_COLOR)];
        let (port, _log) = fake_server(
            Some(3),
            vec![encode_controller(3, DEVICE_TYPE_MOUSE, "M", &modes, 1)],
        );
        let mut client = Client::connect("127.0.0.1", port).unwrap();
        let c = client.controller(0).unwrap();
        let req = LightingRequest {
            look: Look::Reactive,
            rgb: [1, 2, 3],
            brightness: 100,
            speed: 50,
        };
        let done = apply(&mut client, &c, &req).unwrap();
        assert!(done.starts_with("solid color"), "{done}");
        let off = LightingRequest {
            look: Look::Off,
            ..req
        };
        assert_eq!(
            apply(&mut client, &c, &off).unwrap(),
            "off (all LEDs black)"
        );
    }

    #[test]
    fn notices_arrive_and_quiet_times_out() {
        let (port, log) = fake_server(
            Some(3),
            vec![encode_controller(
                3,
                DEVICE_TYPE_MOUSE,
                "M",
                &keyboard_modes(),
                1,
            )],
        );
        let mut client = Client::connect_as("127.0.0.1", port, "FreeTheInput (watcher)").unwrap();
        // Nothing to say yet: returns None after the timeout instead of blocking forever.
        assert_eq!(
            client.wait_for_notice(Duration::from_millis(200)).unwrap(),
            None
        );
        // A rescan request makes the server announce a new device list.
        client.request_rescan().unwrap();
        assert_eq!(
            client.wait_for_notice(Duration::from_secs(2)).unwrap(),
            Some(packet::DEVICE_LIST_UPDATED)
        );
        // The connection still works for normal requests afterwards.
        assert_eq!(client.controller_count().unwrap(), 1);
        drop(client);
        thread::sleep(Duration::from_millis(100));
        let log = log.lock().unwrap();
        let name = log.iter().find(|p| p.1 == packet::SET_CLIENT_NAME).unwrap();
        assert_eq!(name.2, b"FreeTheInput (watcher)\0".to_vec());
    }

    #[test]
    fn a_closed_port_gives_a_helpful_error() {
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let err = Client::connect("127.0.0.1", port).err().unwrap();
        assert!(err.contains("SDK server"), "{err}");
    }
}
