//! Mice and keyboards known to open-source projects: libratbag (the project
//! behind Linux's mouse tool, Piper: names, protocol, buttons, lighting
//! zones, DPI range; `data/ratbag.txt`, MIT) and, for Razer, OpenRazer
//! (names and max DPI of about 250 keyboards and mice;
//! `data/openrazer.txt`, GPL-2.0-or-later). Each list has the script that
//! makes it next to it. FreeTheInput uses them to recognize devices; it
//! can't control the non-Logitech ones yet.

use crate::devices::DeviceKind;
use crate::inputs::Bus;
use std::collections::HashMap;
use std::sync::OnceLock;

const DATA: &str = include_str!("../data/ratbag.txt");
const OPENRAZER: &str = include_str!("../data/openrazer.txt");
const RAZER: u16 = 0x1532;

/// One device libratbag knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub name: &'static str,
    /// Mouse or keyboard; `None` for libratbag's "other" (headsets, the
    /// POWERPLAY mat).
    pub kind: Option<DeviceKind>,
    /// libratbag's driver, e.g. "asus", "steelseries", "hidpp20".
    pub driver: &'static str,
    pub buttons: Option<u8>,
    pub leds: Option<u8>,
    pub dpi_min: Option<u32>,
    pub dpi_max: Option<u32>,
    pub dpi_step: Option<u32>,
    pub wireless: bool,
}

impl Known {
    /// Whose protocol the driver is, for people: "ASUS", "SteelSeries", …
    pub fn protocol(&self) -> &'static str {
        match self.driver {
            "hidpp10" | "hidpp20" | "logitech_g300" | "logitech_g600" => "Logitech",
            "asus" => "ASUS",
            "steelseries" => "SteelSeries",
            "sinowealth" | "sinowealth_nubwo" => "Sinowealth",
            d if d.starts_with("roccat") => "Roccat",
            "gskill" => "G.Skill",
            "marsgaming" => "Mars Gaming",
            "etekcity" => "Etekcity",
            "openinput" => "OpenInput",
            "openrazer" => "Razer",
            other => other,
        }
    }
}

type Key = (&'static str, u16, u16);

fn table() -> &'static HashMap<Key, Known> {
    static T: OnceLock<HashMap<Key, Known>> = OnceLock::new();
    T.get_or_init(|| parse(DATA))
}

/// Reads the tab-separated lines: `bus:vid:pid`, type, driver, name,
/// buttons, leds, dpi min, dpi max, dpi step, wireless.
fn parse(text: &'static str) -> HashMap<Key, Known> {
    let mut out = HashMap::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&'static str> = line.split('\t').collect();
        if f.len() < 4 {
            continue;
        }
        let mut m = f[0].split(':');
        let (Some(bus), Some(vid), Some(pid)) = (m.next(), m.next(), m.next()) else {
            continue;
        };
        let (Ok(vid), Ok(pid)) = (u16::from_str_radix(vid, 16), u16::from_str_radix(pid, 16))
        else {
            continue;
        };
        let bus: &'static str = match bus {
            "usb" => "usb",
            "bluetooth" => "bluetooth",
            _ => continue,
        };
        let get = |i: usize| f.get(i).map(|s| s.trim()).filter(|s| !s.is_empty());
        out.insert(
            (bus, vid, pid),
            Known {
                kind: match f[1] {
                    "mouse" => Some(DeviceKind::Mouse),
                    "keyboard" => Some(DeviceKind::Keyboard),
                    _ => None,
                },
                driver: f[2],
                name: f[3].trim(),
                buttons: get(4).and_then(|s| s.parse().ok()),
                leds: get(5).and_then(|s| s.parse().ok()),
                dpi_min: get(6).and_then(|s| s.parse().ok()),
                dpi_max: get(7).and_then(|s| s.parse().ok()),
                dpi_step: get(8).and_then(|s| s.parse().ok()),
                wireless: get(9) == Some("1"),
            },
        );
    }
    out
}

/// OpenRazer's list: Razer product id → what it is.
fn razer_table() -> &'static HashMap<u16, Known> {
    static T: OnceLock<HashMap<u16, Known>> = OnceLock::new();
    T.get_or_init(|| parse_openrazer(OPENRAZER))
}

/// Reads the tab-separated lines: product id, type, name, driver mode,
/// max DPI.
fn parse_openrazer(text: &'static str) -> HashMap<u16, Known> {
    let mut out = HashMap::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&'static str> = line.split('\t').collect();
        if f.len() < 3 {
            continue;
        }
        let Ok(pid) = u16::from_str_radix(f[0].trim(), 16) else {
            continue;
        };
        let name = f[2].trim();
        out.insert(
            pid,
            Known {
                name,
                kind: match f[1] {
                    "mouse" => Some(DeviceKind::Mouse),
                    "keyboard" => Some(DeviceKind::Keyboard),
                    _ => None,
                },
                driver: "openrazer",
                buttons: None,
                leds: None,
                dpi_min: None,
                dpi_max: f.get(4).and_then(|s| s.trim().parse().ok()),
                dpi_step: None,
                wireless: name.to_lowercase().contains("wireless"),
            },
        );
    }
    out
}

/// What the open-source lists know about a device, if anything: libratbag
/// first, then OpenRazer for Razer's (USB) devices.
pub fn lookup(bus: Bus, vid: u16, pid: u16) -> Option<&'static Known> {
    let key = match bus {
        Bus::Usb => "usb",
        Bus::Bluetooth => "bluetooth",
        Bus::Other => return None,
    };
    table().get(&(key, vid, pid)).or_else(|| {
        (bus == Bus::Usb && vid == RAZER)
            .then(|| razer_table().get(&pid))
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_read() {
        let t = parse(
            "# notice\n\
             usb:0b05:18e3\tmouse\tasus\tASUS ROG Chakram\t5\t3\t100\t16000\t100\t1\n\
             bluetooth:046d:b35f\tkeyboard\thidpp20\tLogitech G915 TKL\t\t\t\t\t\t\n\
             usb:046d:c53a\tother\thidpp20\tLogitech G POWERPLAY\t\t\t\t\t\t\n",
        );
        let k = &t[&("usb", 0x0b05, 0x18e3)];
        assert_eq!(k.name, "ASUS ROG Chakram");
        assert_eq!(k.kind, Some(DeviceKind::Mouse));
        assert_eq!(k.protocol(), "ASUS");
        assert_eq!((k.buttons, k.leds), (Some(5), Some(3)));
        assert_eq!(
            (k.dpi_min, k.dpi_max, k.dpi_step),
            (Some(100), Some(16000), Some(100))
        );
        assert!(k.wireless);
        let g = &t[&("bluetooth", 0x046d, 0xb35f)];
        assert_eq!(
            (g.kind, g.buttons, g.wireless),
            (Some(DeviceKind::Keyboard), None, false)
        );
        assert_eq!(g.protocol(), "Logitech");
        assert_eq!(t[&("usb", 0x046d, 0xc53a)].kind, None);
    }

    #[test]
    fn the_real_list_is_read() {
        let chakram = lookup(Bus::Usb, 0x0b05, 0x18e3).expect("Chakram");
        assert_eq!(chakram.name, "ASUS ROG Chakram");
        assert_eq!(chakram.dpi_max, Some(16000));
        assert_eq!(
            lookup(Bus::Usb, 0x046d, 0xc33e).map(|k| k.name),
            Some("Logitech G915")
        );
        // Bluetooth ids are only matched as Bluetooth.
        assert!(lookup(Bus::Bluetooth, 0x0b05, 0x18e3).is_none());
        assert!(lookup(Bus::Other, 0x0b05, 0x18e3).is_none());
        assert!(table().len() > 150);
        // Razer devices libratbag doesn't know come from OpenRazer.
        let bw = lookup(Bus::Usb, 0x1532, 0x011A).expect("BlackWidow");
        assert_eq!(bw.name, "Razer BlackWidow Ultimate 2013");
        assert_eq!(
            (bw.kind, bw.protocol()),
            (Some(DeviceKind::Keyboard), "Razer")
        );
        assert!(razer_table().len() > 200);
        assert!(lookup(Bus::Bluetooth, 0x1532, 0x011A).is_none());
    }
}
