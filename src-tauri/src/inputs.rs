//! Every keyboard and mouse plugged in, whatever the make, so each gets a
//! card on the Connected Devices screen. They're found as HID "keyboard"
//! (usage page 1, usage 6) and "mouse" (usage page 1, usage 2) collections;
//! one device usually has several, so they're grouped by device.

use crate::devices::DeviceKind;

/// How a device is connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    Usb,
    Bluetooth,
    Other,
}

/// One keyboard or mouse collection reported by the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub vendor_id: u16,
    pub product_id: u16,
    /// Keyboard (usage 6) or mouse (usage 2).
    pub kind: DeviceKind,
    pub product: String,
    pub manufacturer: String,
    pub bus: Bus,
    /// USB interface number (-1 when not known, e.g. Bluetooth).
    pub interface: i32,
}

/// HID usage page and usages for keyboards and mice.
pub const GENERIC_DESKTOP: u16 = 0x01;
pub const USAGE_MOUSE: u16 = 0x02;
pub const USAGE_KEYBOARD: u16 = 0x06;

/// Which kind a collection is, if it's a keyboard or a mouse.
pub fn kind_of(usage_page: u16, usage: u16) -> Option<DeviceKind> {
    match (usage_page, usage) {
        (GENERIC_DESKTOP, USAGE_KEYBOARD) => Some(DeviceKind::Keyboard),
        (GENERIC_DESKTOP, USAGE_MOUSE) => Some(DeviceKind::Mouse),
        _ => None,
    }
}

/// A keyboard or mouse to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    pub kind: DeviceKind,
    pub name: String,
    pub manufacturer: String,
    pub bus: Bus,
}

impl InputDevice {
    /// A stable id for the device's card.
    pub fn id(&self) -> String {
        let kind = match self.kind {
            DeviceKind::Keyboard => "keyboard",
            DeviceKind::Mouse => "mouse",
        };
        format!("hid-{:04x}-{:04x}-{kind}", self.vendor_id, self.product_id)
    }
}

/// The kind of a device's first interface (the lowest number; when that's
/// not known, the first listed).
fn primary_kind(same: &[&Collection]) -> DeviceKind {
    same.iter()
        .enumerate()
        .min_by_key(|(n, o)| {
            (
                if o.interface < 0 {
                    i32::MAX
                } else {
                    o.interface
                },
                *n,
            )
        })
        .map(|(_, o)| o.kind)
        .unwrap_or(DeviceKind::Keyboard)
}

/// Why a device isn't shown as a card, if it isn't.
pub fn hidden_because(d: &InputDevice) -> Option<&'static str> {
    if d.bus == Bus::Other {
        // Software devices (remote-control apps, virtual drivers) aren't on
        // USB or Bluetooth.
        return Some("not on USB or Bluetooth (a software device)");
    }
    if d.name.to_lowercase().contains("virtual") {
        return Some("a virtual (software) device");
    }
    None
}

/// Groups collections into devices, by vendor and product id: one device's
/// collections don't always all carry its name. A device that has both
/// keyboard and mouse collections is one or the other by its name
/// ("… Keyboard", "… Mouse"): gaming mice often have a keyboard collection
/// for their macro keys, and keyboards a mouse one. Only when the name
/// doesn't say (a receiver for a keyboard and a mouse, say) does it get
/// both cards.
pub fn group(collections: &[Collection]) -> Vec<InputDevice> {
    let mut seen: Vec<(u16, u16)> = Vec::new();
    let mut out = Vec::new();
    for c in collections {
        let key = (c.vendor_id, c.product_id);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let same: Vec<&Collection> = collections
            .iter()
            .filter(|o| o.vendor_id == c.vendor_id && o.product_id == c.product_id)
            .collect();
        let product = same
            .iter()
            .map(|o| o.product.trim())
            .find(|p| !p.is_empty())
            .unwrap_or("")
            .to_string();
        let has = |k: DeviceKind| same.iter().any(|o| o.kind == k);
        let lower = product.to_lowercase();
        let named_keyboard = lower.contains("keyboard") || lower.contains("kbd");
        let named_mouse = lower.contains("mouse") || lower.contains("trackball");
        // A receiver or dongle can really be a keyboard and a mouse at once.
        let named_combo = ["receiver", "dongle", "combo"]
            .iter()
            .any(|w| lower.contains(w));
        let kinds: Vec<DeviceKind> = match (has(DeviceKind::Keyboard), has(DeviceKind::Mouse)) {
            (true, true) if named_keyboard && !named_mouse => vec![DeviceKind::Keyboard],
            (true, true) if named_mouse && !named_keyboard => vec![DeviceKind::Mouse],
            (true, true) if named_combo => vec![DeviceKind::Keyboard, DeviceKind::Mouse],
            // Otherwise it's what its first interface is: a keyboard starts
            // with its keyboard, a mouse with its mouse; the other part is
            // for extra keys (media keys, macro keys, mouse keys).
            (true, true) => vec![primary_kind(&same)],
            (true, false) => vec![DeviceKind::Keyboard],
            (false, true) => vec![DeviceKind::Mouse],
            (false, false) => Vec::new(),
        };
        let both = kinds.len() > 1;
        // Bluetooth wins: some systems list a Bluetooth device's collections
        // with an unknown bus too.
        let bus = if same.iter().any(|o| o.bus == Bus::Bluetooth) {
            Bus::Bluetooth
        } else if same.iter().any(|o| o.bus == Bus::Usb) {
            Bus::Usb
        } else {
            Bus::Other
        };
        let manufacturer = same
            .iter()
            .map(|o| o.manufacturer.trim())
            .find(|m| !m.is_empty())
            .unwrap_or("")
            .to_string();
        for kind in kinds {
            let what = match kind {
                DeviceKind::Keyboard => "keyboard",
                DeviceKind::Mouse => "mouse",
            };
            let name = if product.is_empty() {
                let maker = if manufacturer.is_empty() {
                    match bus {
                        Bus::Bluetooth => "Bluetooth",
                        Bus::Usb => "USB",
                        Bus::Other => "Other",
                    }
                } else {
                    manufacturer.as_str()
                };
                format!("{maker} {what}")
            } else if both {
                format!("{product} ({what})")
            } else {
                product.clone()
            };
            out.push(InputDevice {
                vendor_id: c.vendor_id,
                product_id: c.product_id,
                kind,
                name,
                manufacturer: manufacturer.clone(),
                bus,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(vid: u16, pid: u16, kind: DeviceKind, product: &str, bus: Bus) -> Collection {
        // Keyboards' keyboard parts come first, mice's mouse parts.
        let interface = match (kind, product.to_lowercase().contains("mouse")) {
            (DeviceKind::Keyboard, false) | (DeviceKind::Mouse, true) => 0,
            _ => 1,
        };
        Collection {
            interface,
            vendor_id: vid,
            product_id: pid,
            kind,
            product: product.into(),
            manufacturer: "Maker".into(),
            bus,
        }
    }

    #[test]
    fn kinds_come_from_usages() {
        assert_eq!(kind_of(1, 6), Some(DeviceKind::Keyboard));
        assert_eq!(kind_of(1, 2), Some(DeviceKind::Mouse));
        assert_eq!(kind_of(0x0C, 1), None);
        assert_eq!(kind_of(0xFF00, 6), None);
    }

    #[test]
    fn devices_are_grouped_and_named() {
        use DeviceKind::{Keyboard, Mouse};
        let list = vec![
            // A keyboard with two keyboard collections and a mouse one.
            c(0x1532, 1, Keyboard, "BlackWidow Keyboard", Bus::Usb),
            c(0x1532, 1, Keyboard, "BlackWidow Keyboard", Bus::Usb),
            c(0x1532, 1, Mouse, "BlackWidow Keyboard", Bus::Usb),
            // A gaming mouse with a keyboard collection for its macros.
            c(0x1038, 2, Mouse, "Rival 3 Gaming Mouse", Bus::Usb),
            c(0x1038, 2, Keyboard, "Rival 3 Gaming Mouse", Bus::Usb),
            // A receiver for a keyboard and a mouse.
            c(0x25a7, 3, Keyboard, "2.4G Receiver", Bus::Usb),
            c(0x25a7, 3, Mouse, "2.4G Receiver", Bus::Usb),
            // Bluetooth, no name.
            c(0x05ac, 4, Keyboard, "", Bus::Bluetooth),
            // A device whose second collection has no name: still one card.
            c(0x046d, 5, Keyboard, "K120 Keyboard", Bus::Usb),
            c(0x046d, 5, Keyboard, "", Bus::Usb),
        ];
        let found = group(&list);
        let names: Vec<(&str, DeviceKind)> =
            found.iter().map(|d| (d.name.as_str(), d.kind)).collect();
        assert_eq!(
            names,
            vec![
                ("BlackWidow Keyboard", Keyboard),
                ("Rival 3 Gaming Mouse", Mouse),
                ("2.4G Receiver (keyboard)", Keyboard),
                ("2.4G Receiver (mouse)", Mouse),
                ("Maker keyboard", Keyboard),
                ("K120 Keyboard", Keyboard),
            ]
        );
        assert_eq!(found[4].bus, Bus::Bluetooth);
        assert_eq!(found[0].id(), "hid-1532-0001-keyboard");
        assert_ne!(found[2].id(), found[3].id());
    }

    #[test]
    fn a_keyboard_with_a_mouse_part_is_one_keyboard() {
        use DeviceKind::{Keyboard, Mouse};
        let at = |kind, interface, product: &str| Collection {
            interface,
            ..c(0x258a, 9, kind, product, Bus::Usb)
        };
        // Named neither keyboard nor mouse: the first interface decides.
        let found = group(&[
            at(Mouse, 2, "Gaming KB"),
            at(Keyboard, 0, "Gaming KB"),
            at(Keyboard, 1, "Gaming KB"),
        ]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, Keyboard);
        let found = group(&[at(Keyboard, 1, "Viper V2"), at(Mouse, 0, "Viper V2")]);
        assert_eq!((found.len(), found[0].kind), (1, Mouse));
        // Not known (Bluetooth): the first listed.
        let found = group(&[at(Mouse, -1, "MX Thing"), at(Keyboard, -1, "MX Thing")]);
        assert_eq!((found.len(), found[0].kind), (1, Mouse));
    }

    #[test]
    fn software_devices_are_hidden() {
        use DeviceKind::{Keyboard, Mouse};
        let found = group(&[
            c(0x1234, 1, Keyboard, "Unified Virtual HID", Bus::Other),
            c(0x1234, 1, Mouse, "Unified Virtual HID", Bus::Other),
            c(0x1235, 2, Keyboard, "Some Virtual Keyboard", Bus::Usb),
            c(0x1236, 3, Keyboard, "", Bus::Other),
            c(0x1532, 4, Keyboard, "BlackWidow Keyboard", Bus::Usb),
        ]);
        let shown: Vec<&str> = found
            .iter()
            .filter(|d| hidden_because(d).is_none())
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(shown, vec!["BlackWidow Keyboard"]);
    }
}
