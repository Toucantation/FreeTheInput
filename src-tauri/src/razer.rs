//! Razer BlackWidow macro keys. On the older BlackWidows (2012–2013) M1–M5
//! send nothing until the keyboard is told to (Razer's Synapse does that);
//! after the "enable macro keys" command they type F13–F17, which
//! FreeTheInput changes like any other key (unchanged, they do nothing:
//! kbhook.rs). The command (a Razer "set
//! device mode" report) is the one Linux's hid-razer driver sends.

use std::collections::HashSet;
use std::ffi::CString;
use std::sync::{Mutex, OnceLock};

use hidapi::HidApi;

pub const VENDOR_ID: u16 = 0x1532;

/// BlackWidows with M1–M5 that take the command below, by product id.
pub const MACRO_KEYBOARDS: [(u16, &str); 4] = [
    (0x010D, "BlackWidow Ultimate 2012"),
    (0x010E, "BlackWidow 2012"),
    (0x011A, "BlackWidow Ultimate 2013"),
    (0x011B, "BlackWidow 2013"),
];

/// The keys M1–M5 type once enabled.
pub const MACRO_KEYS: [(&str, &str); 5] = [
    ("F13", "M1"),
    ("F14", "M2"),
    ("F15", "M3"),
    ("F16", "M4"),
    ("F17", "M5"),
];

/// Whether a keyboard is a BlackWidow whose M1–M5 FreeTheInput enables.
pub fn has_macro_keys(vendor_id: u16, product_id: u16) -> bool {
    vendor_id == VENDOR_ID && MACRO_KEYBOARDS.iter().any(|(p, _)| *p == product_id)
}

/// The feature report (report 0, then Razer's 90-byte message) that
/// switches M1–M5 on: status 0, transaction 0, 2 bytes of arguments,
/// command class 0x00, command 0x04 (device mode), arguments 0x02 0x00,
/// then the checksum (XOR of message bytes 2–87).
pub fn enable_report() -> [u8; 91] {
    let mut r = [0u8; 91];
    let m = &mut r[1..];
    m[5] = 0x02; // argument bytes
    m[6] = 0x00; // command class
    m[7] = 0x04; // command: device mode
    m[8] = 0x02; // mode
    m[9] = 0x00;
    m[88] = m[2..88].iter().fold(0, |a, b| a ^ b);
    r
}

/// Keyboard parts already switched on, by path, so each is sent once per
/// plug-in; and what happened, for the diagnostics.
struct Done {
    paths: HashSet<CString>,
    report: Vec<String>,
}

fn done() -> &'static Mutex<Done> {
    static D: OnceLock<Mutex<Done>> = OnceLock::new();
    D.get_or_init(|| {
        Mutex::new(Done {
            paths: HashSet::new(),
            report: Vec::new(),
        })
    })
}

/// Switches on M1–M5 on every connected BlackWidow that needs it, once per
/// plug-in. Each of the keyboard's HID parts is tried, the third interface
/// (where the keyboard takes the command) first, until one accepts it.
pub fn enable_macro_keys(api: &HidApi) {
    let all: Vec<_> = api
        .device_list()
        .filter(|i| has_macro_keys(i.vendor_id(), i.product_id()))
        .collect();
    crate::kbhook::set_macro_keys(!all.is_empty());
    let mut d = match done().lock() {
        Ok(d) => d,
        Err(e) => e.into_inner(),
    };
    // Unplugged keyboards: send again when they're back.
    let present: HashSet<CString> = all.iter().map(|i| i.path().to_owned()).collect();
    d.paths.retain(|p| present.contains(p));
    // One keyboard (its serial and id) at a time.
    let mut boards: Vec<(u16, String)> = all
        .iter()
        .map(|i| (i.product_id(), i.serial_number().unwrap_or("").to_string()))
        .collect();
    boards.sort();
    boards.dedup();
    for (pid, serial) in boards {
        let mut parts: Vec<_> = all
            .iter()
            .filter(|i| i.product_id() == pid && i.serial_number().unwrap_or("") == serial)
            .collect();
        if parts.iter().any(|i| d.paths.contains(i.path())) {
            continue;
        }
        parts.sort_by_key(|i| (i.interface_number() != 2, i.interface_number()));
        let name = MACRO_KEYBOARDS
            .iter()
            .find(|(p, _)| *p == pid)
            .map(|(_, n)| *n)
            .unwrap_or("BlackWidow");
        let mut errors = Vec::new();
        let mut ok = None;
        for part in &parts {
            match api
                .open_path(part.path())
                .and_then(|dev| dev.send_feature_report(&enable_report()))
            {
                Ok(()) => {
                    ok = Some(part.interface_number());
                    break;
                }
                Err(e) => errors.push(format!("interface {}: {e}", part.interface_number())),
            }
        }
        let line = match ok {
            Some(n) => {
                for part in &parts {
                    d.paths.insert(part.path().to_owned());
                }
                format!("Razer {name} ({VENDOR_ID:04x}:{pid:04x}): M1–M5 switched on (interface {n}); they type F13–F17")
            }
            None => format!(
                "Razer {name} ({VENDOR_ID:04x}:{pid:04x}): couldn't switch on M1–M5 ({})",
                if errors.is_empty() {
                    "no part to send to".to_string()
                } else {
                    errors.join("; ")
                }
            ),
        };
        d.report.retain(|l| !l.contains(&format!("{pid:04x})")));
        d.report.push(line);
    }
}

/// What happened, for the diagnostics.
pub fn report() -> Vec<String> {
    done().lock().map(|d| d.report.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_enable_report_is_hid_razers() {
        let r = enable_report();
        assert_eq!(r.len(), 91);
        // As in Linux's hid-razer.c: report 0, then the message.
        assert_eq!(&r[..11], &[0, 0, 0, 0, 0, 0, 0x02, 0x00, 0x04, 0x02, 0x00]);
        assert!(r[11..89].iter().all(|b| *b == 0));
        assert_eq!(&r[89..], &[0x04, 0x00]);
    }

    #[test]
    fn which_keyboards() {
        assert!(has_macro_keys(0x1532, 0x011A));
        assert!(has_macro_keys(0x1532, 0x010D));
        assert!(!has_macro_keys(0x1532, 0x0001));
        assert!(!has_macro_keys(0x046d, 0x011A));
    }
}
