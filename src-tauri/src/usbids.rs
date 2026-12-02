//! Names for USB vendor and product ids, from the USB ID Repository's
//! usb.ids list (trimmed copy in `data/usb.ids`; see the note at its top for
//! where it comes from and its license). Many keyboards and mice report no
//! name, or only "USB Receiver" or "Gaming Keyboard"; this gives them their
//! real one.

use std::collections::HashMap;
use std::sync::OnceLock;

const DATA: &str = include_str!("../data/usb.ids");

struct Vendor {
    name: &'static str,
    products: HashMap<u16, &'static str>,
}

fn table() -> &'static HashMap<u16, Vendor> {
    static T: OnceLock<HashMap<u16, Vendor>> = OnceLock::new();
    T.get_or_init(|| parse(DATA))
}

/// Reads the usb.ids format: `vvvv  Vendor`, then `<TAB>pppp  Product` lines
/// for its products. Interfaces (two tabs), comments and the class lists at
/// the end are skipped.
fn parse(text: &'static str) -> HashMap<u16, Vendor> {
    let mut out: HashMap<u16, Vendor> = HashMap::new();
    let mut current: Option<u16> = None;
    for line in text.lines() {
        if line.starts_with("# List of known device classes") {
            break;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with("\t\t") {
            continue;
        }
        if let Some(rest) = line.strip_prefix('\t') {
            let (Some(vid), Some((pid, name))) = (current, id_and_name(rest)) else {
                continue;
            };
            if let Some(v) = out.get_mut(&vid) {
                v.products.entry(pid).or_insert(name);
            }
        } else if let Some((vid, name)) = id_and_name(line) {
            current = Some(vid);
            out.entry(vid).or_insert(Vendor {
                name,
                products: HashMap::new(),
            });
        } else {
            // Something else (a class line, say): products after it aren't
            // a vendor's.
            current = None;
        }
    }
    out
}

/// `xxxx  Name` → (0xxxxx, "Name").
fn id_and_name(s: &'static str) -> Option<(u16, &'static str)> {
    let id = s.get(..4)?;
    if !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let name = s.get(4..)?;
    if !name.starts_with(' ') {
        return None;
    }
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some((u16::from_str_radix(id, 16).ok()?, name))
}

/// The maker's name for a USB vendor id, without "Inc." and the like
/// ("Logitech, Inc." → "Logitech").
pub fn vendor(vid: u16) -> Option<String> {
    table().get(&vid).map(|v| short_vendor(v.name))
}

/// Devices missing from usb.ids that FreeTheInput names itself (ids as in
/// Linux's hid-ids.h).
const OWN: [(u16, u16, &str); 2] = [
    (0x0b05, 0x1abe, "ROG Ally controller"),
    (0x0b05, 0x1b4c, "ROG Ally X controller"),
];

/// The product's name for a USB vendor and product id, as listed.
pub fn product(vid: u16, pid: u16) -> Option<&'static str> {
    if let Some((_, _, name)) = OWN.iter().find(|(v, p, _)| *v == vid && *p == pid) {
        return Some(name);
    }
    table().get(&vid)?.products.get(&pid).copied()
}

/// Drops company endings: "Razer USA, Ltd" → "Razer USA".
pub fn short_vendor(name: &str) -> String {
    const ENDINGS: [&str; 14] = [
        "Inc.",
        "Inc",
        "Ltd.",
        "Ltd",
        "Corp.",
        "Corp",
        "Corporation",
        "Co.",
        "Co",
        "LLC",
        "GmbH",
        "AG",
        "Limited",
        "S.A.",
    ];
    let mut s = name.trim();
    loop {
        let before = s;
        for e in ENDINGS {
            if let Some(rest) = s.strip_suffix(e) {
                // Only a whole word: "Telco" keeps its "co".
                if rest.ends_with(' ') || rest.ends_with(',') {
                    s = rest.trim_end_matches([' ', ',']);
                    break;
                }
            }
        }
        if s == before {
            break;
        }
    }
    if s.is_empty() {
        name.trim().to_string()
    } else {
        s.to_string()
    }
}

/// Whether a name says nothing about which device it is ("USB Receiver",
/// "2.4G Wireless Keyboard", "HID-compliant mouse").
pub fn is_generic(name: &str) -> bool {
    const WORDS: [&str; 28] = [
        "usb",
        "hid",
        "compliant",
        "wireless",
        "wired",
        "gaming",
        "game",
        "2.4g",
        "2.4ghz",
        "2",
        "4g",
        "ghz",
        "rf",
        "receiver",
        "dongle",
        "device",
        "keyboard",
        "mouse",
        "optical",
        "composite",
        "nano",
        "input",
        "standard",
        "generic",
        "multimedia",
        "backlit",
        "combo",
        "and",
    ];
    name.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '.'))
        .filter(|w| !w.is_empty())
        .all(|w| WORDS.contains(&w))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# comment\n\
        046d  Logitech, Inc.\n\
        \tc52b  Unifying Receiver\n\
        \t\t00  an interface\n\
        \tc539  Lightspeed Receiver\n\
        1a2c  China Resource Semico Co., Ltd\n\
        \t427c  Backlit Keyboard [Cougar Vantar]\n\
        \n\
        # List of known device classes, subclasses and protocols\n\
        C 00  (Defined at Interface level)\n\
        \t01  Audio\n";

    #[test]
    fn the_format_is_read() {
        let t = parse(SAMPLE);
        assert_eq!(t.len(), 2);
        assert_eq!(t[&0x046d].name, "Logitech, Inc.");
        assert_eq!(t[&0x046d].products[&0xc52b], "Unifying Receiver");
        assert_eq!(t[&0x046d].products.len(), 2);
        assert_eq!(
            t[&0x1a2c].products[&0x427c],
            "Backlit Keyboard [Cougar Vantar]"
        );
    }

    #[test]
    fn the_real_list_is_read() {
        assert_eq!(vendor(0x046d).as_deref(), Some("Logitech"));
        assert_eq!(product(0x046d, 0xc52b), Some("Unifying Receiver"));
        assert_eq!(
            product(0x046d, 0xc53a),
            Some("PowerPlay Wireless Charging System")
        );
        assert_eq!(vendor(0x1532).as_deref(), Some("Razer USA"));
        assert_eq!(vendor(0x0b05).as_deref(), Some("ASUSTek Computer"));
        assert_eq!(product(0x0b05, 0x1b4c), Some("ROG Ally X controller"));
        assert!(table().len() > 3000);
    }

    #[test]
    fn company_endings_are_dropped() {
        assert_eq!(short_vendor("Logitech, Inc."), "Logitech");
        assert_eq!(
            short_vendor("China Resource Semico Co., Ltd"),
            "China Resource Semico"
        );
        assert_eq!(short_vendor("Microsoft Corp."), "Microsoft");
        assert_eq!(short_vendor("Telco"), "Telco");
        assert_eq!(short_vendor("Inc."), "Inc.");
    }

    #[test]
    fn generic_names_are_spotted() {
        for n in [
            "USB Receiver",
            "2.4G Wireless Receiver",
            "Gaming Keyboard",
            "HID-compliant mouse",
            "USB Optical Mouse",
            "Keyboard",
        ] {
            assert!(is_generic(n), "{n}");
        }
        for n in ["G915 X", "BlackWidow Keyboard", "Unifying Receiver", "K120"] {
            assert!(!is_generic(n), "{n}");
        }
    }
}
