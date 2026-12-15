//! Every keyboard, mouse and game controller plugged in, whatever the make,
//! so each gets a card on the Connected Devices screen. They're found as HID
//! "keyboard" (usage page 1, usage 6), "mouse" (usage 2) and "joystick",
//! "gamepad" or "multi-axis controller" (usages 4, 5 and 8) collections; one
//! device usually has several, so they're grouped by device.
//!
//! Wired Xbox controllers count too: Windows gives them a gamepad collection
//! for older games. A Steam Controller acts as a keyboard and mouse without
//! Steam, so it's known by its maker (Valve) or its name instead.

use crate::devices::DeviceKind;
use crate::ratbag;
use crate::usbids;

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

/// HID usage page and usages for keyboards, mice and game controllers.
pub const GENERIC_DESKTOP: u16 = 0x01;
pub const USAGE_MOUSE: u16 = 0x02;
pub const USAGE_JOYSTICK: u16 = 0x04;
pub const USAGE_GAMEPAD: u16 = 0x05;
pub const USAGE_KEYBOARD: u16 = 0x06;
pub const USAGE_MULTI_AXIS: u16 = 0x08;

/// Valve (Steam Controller, Steam Deck).
pub const VALVE: u16 = 0x28de;
/// The pretend Xbox controller Steam makes for games ("Steam Input").
const STEAM_VIRTUAL_GAMEPAD: u16 = 0x11ff;

/// Which kind a collection is, if it's a keyboard, a mouse or a controller.
pub fn kind_of(usage_page: u16, usage: u16) -> Option<DeviceKind> {
    match (usage_page, usage) {
        (GENERIC_DESKTOP, USAGE_KEYBOARD) => Some(DeviceKind::Keyboard),
        (GENERIC_DESKTOP, USAGE_MOUSE) => Some(DeviceKind::Mouse),
        (GENERIC_DESKTOP, USAGE_JOYSTICK | USAGE_GAMEPAD | USAGE_MULTI_AXIS) => {
            Some(DeviceKind::Controller)
        }
        _ => None,
    }
}

/// "Controller (XBOX 360 For Windows)", Windows' name for a wired Xbox
/// controller, as "Xbox 360 controller".
fn tidy_controller_name(name: &str) -> String {
    let inner = name
        .strip_prefix("Controller (")
        .and_then(|r| r.strip_suffix(')'))
        .and_then(|r| {
            r.strip_suffix(" For Windows")
                .or_else(|| r.strip_suffix(" for Windows"))
        });
    match inner {
        Some(i) if !i.trim().is_empty() => {
            let i = i.trim().replace("XBOX", "Xbox");
            format!("{i} controller")
        }
        _ => name.to_string(),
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
    /// The product name the device reports itself ("USB Receiver", say),
    /// before it's made better from the lists.
    pub reported: String,
    /// What libratbag knows about it.
    pub known: Option<&'static ratbag::Known>,
}

impl InputDevice {
    /// A stable id for the device's card.
    pub fn id(&self) -> String {
        let kind = match self.kind {
            DeviceKind::Keyboard => "keyboard",
            DeviceKind::Mouse => "mouse",
            DeviceKind::Controller => "controller",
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
    if d.vendor_id == VALVE && d.product_id == STEAM_VIRTUAL_GAMEPAD {
        return Some("Steam's pretend controller for games (Steam Input)");
    }
    // A controller's bus isn't always known (some Xbox drivers): shown
    // anyway, unless its name says it's pretend.
    if d.bus == Bus::Other && d.kind != DeviceKind::Controller {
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
        // Bluetooth wins: some systems list a Bluetooth device's collections
        // with an unknown bus too.
        let bus = if same.iter().any(|o| o.bus == Bus::Bluetooth) {
            Bus::Bluetooth
        } else if same.iter().any(|o| o.bus == Bus::Usb) {
            Bus::Usb
        } else {
            Bus::Other
        };
        // The USB ID list names devices that don't name themselves (or only
        // say "USB Receiver"). Only for USB: Bluetooth ids can be from
        // another list.
        let listed = if bus == Bus::Usb {
            usbids::product(c.vendor_id, c.product_id)
                .filter(|n| !usbids::is_generic(n))
                .map(|n| n.replace(" [", " (").replace(']', ")"))
        } else {
            None
        };
        let mut manufacturer = same
            .iter()
            .map(|o| o.manufacturer.trim())
            .find(|m| !m.is_empty())
            .unwrap_or("")
            .to_string();
        if manufacturer.is_empty() && bus == Bus::Usb {
            manufacturer = usbids::vendor(c.vendor_id).unwrap_or_default();
        }
        // "ASUSTeK Computer Inc." → "ASUSTeK Computer".
        manufacturer = usbids::short_vendor(&manufacturer);
        // libratbag's names are the ones on the box ("ASUS ROG Chakram").
        let known = ratbag::lookup(bus, c.vendor_id, c.product_id);
        let listed = known.map(|k| k.name.to_string()).or(listed);
        // Some devices give their maker as their name ("ASUSTeK Computer
        // Inc."): that's no name.
        let own = if !manufacturer.is_empty()
            && usbids::short_vendor(&product).eq_ignore_ascii_case(&manufacturer)
        {
            String::new()
        } else {
            product.clone()
        };
        let generic = own.is_empty() || usbids::is_generic(&own);
        let base = match (&listed, generic) {
            (_, false) => own.clone(),
            (Some(l), true) => l.clone(),
            (None, true) if own.is_empty() || manufacturer.is_empty() => own.clone(),
            // "USB Receiver" from Logitech: "Logitech USB Receiver".
            (None, true) => {
                let first = manufacturer.split_whitespace().next().unwrap_or("");
                if own.to_lowercase().contains(&first.to_lowercase()) {
                    own.clone()
                } else {
                    format!("{manufacturer} {own}")
                }
            }
        };
        let told = known.and_then(|k| k.kind);
        let has = |k: DeviceKind| same.iter().any(|o| o.kind == k);
        let lower = format!("{product} {base}").to_lowercase();
        let named_keyboard = lower.contains("keyboard") || lower.contains("kbd");
        let named_mouse = lower.contains("mouse") || lower.contains("trackball");
        // A receiver or dongle can really be a keyboard and a mouse at once.
        let named_combo = ["receiver", "dongle", "combo"]
            .iter()
            .any(|w| lower.contains(w));
        // A controller: only controller parts, or named one, or Valve's. A
        // keyboard or mouse that can also act as a gamepad (Wooting's
        // analog keyboards) is still a keyboard or mouse.
        let named_controller = ["controller", "gamepad", "game pad", "joystick", "joypad"]
            .iter()
            .any(|w| lower.contains(w));
        let kb_or_mouse = has(DeviceKind::Keyboard) || has(DeviceKind::Mouse);
        let controller = has(DeviceKind::Controller) && !kb_or_mouse
            || (!named_keyboard && !named_mouse && (named_controller || c.vendor_id == VALVE));
        let kinds: Vec<DeviceKind> = match (has(DeviceKind::Keyboard), has(DeviceKind::Mouse)) {
            _ if controller => vec![DeviceKind::Controller],
            // libratbag says which it is.
            (true, true) if told.is_some() => told.into_iter().collect(),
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
        for kind in kinds {
            let what = match kind {
                DeviceKind::Keyboard => "keyboard",
                DeviceKind::Mouse => "mouse",
                DeviceKind::Controller => "controller",
            };
            let name = if base.is_empty() {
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
                format!("{base} ({what})")
            } else if kind == DeviceKind::Controller {
                tidy_controller_name(&base)
            } else {
                base.clone()
            };
            out.push(InputDevice {
                vendor_id: c.vendor_id,
                product_id: c.product_id,
                kind,
                name,
                manufacturer: manufacturer.clone(),
                bus,
                reported: product.clone(),
                known,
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
    fn controllers_are_found() {
        use DeviceKind::{Controller, Keyboard, Mouse};
        let found = group(&[
            // A wired Xbox controller: only a gamepad part, Windows' name.
            Collection {
                manufacturer: String::new(),
                ..c(
                    0x045e,
                    0x02ea,
                    Controller,
                    "Controller (XBOX One For Windows)",
                    Bus::Usb,
                )
            },
            // A DualSense over Bluetooth.
            c(
                0x054c,
                0x0ce6,
                Controller,
                "DualSense Wireless Controller",
                Bus::Bluetooth,
            ),
            // A Steam Controller without Steam: a keyboard and a mouse.
            c(VALVE, 0x1102, Keyboard, "Steam Controller", Bus::Usb),
            c(VALVE, 0x1102, Mouse, "Steam Controller", Bus::Usb),
            // Valve's wireless dongle, with no name of its own.
            Collection {
                manufacturer: String::new(),
                ..c(VALVE, 0x1142, Mouse, "", Bus::Usb)
            },
            // The new Steam Controller's receiver, a "mouse".
            c(VALVE, 0x1304, Mouse, "Steam Controller Puck", Bus::Usb),
            // A keyboard that can also be a gamepad stays a keyboard.
            c(0x31e3, 0x1312, Keyboard, "Wooting 60HE", Bus::Usb),
            c(0x31e3, 0x1312, Controller, "Wooting 60HE", Bus::Usb),
        ]);
        let got: Vec<(&str, DeviceKind)> =
            found.iter().map(|d| (d.name.as_str(), d.kind)).collect();
        assert_eq!(got[0], ("Xbox One controller", Controller));
        assert_eq!(got[1], ("DualSense Wireless Controller", Controller));
        assert_eq!(got[2], ("Steam Controller", Controller));
        assert_eq!(got[3].1, Controller);
        assert_eq!(got[4], ("Steam Controller Puck", Controller));
        assert_eq!(got[5], ("Wooting 60HE", Keyboard));
        assert_eq!(got.len(), 6);
        assert_eq!(found[0].id(), "hid-045e-02ea-controller");
    }

    #[test]
    fn pretend_controllers_are_hidden() {
        use DeviceKind::Controller;
        let shown = |vid, pid, name: &str, bus| {
            let d = &group(&[c(vid, pid, Controller, name, bus)])[0];
            hidden_because(d).is_none()
        };
        // Steam Input's pretend Xbox controller.
        assert!(!shown(
            VALVE,
            0x11ff,
            "Controller (XBOX 360 For Windows)",
            Bus::Usb
        ));
        assert!(!shown(0x045e, 0x028e, "Virtual Gamepad", Bus::Other));
        // A real one whose bus Windows didn't say.
        assert!(shown(
            0x045e,
            0x028e,
            "Controller (XBOX 360 For Windows)",
            Bus::Other
        ));
        assert!(shown(
            0x045e,
            0x028e,
            "Controller (XBOX 360 For Windows)",
            Bus::Usb
        ));
    }

    #[test]
    fn kinds_come_from_usages() {
        assert_eq!(kind_of(1, 6), Some(DeviceKind::Keyboard));
        assert_eq!(kind_of(1, 2), Some(DeviceKind::Mouse));
        assert_eq!(kind_of(0x0C, 1), None);
        assert_eq!(kind_of(0xFF00, 6), None);
        assert_eq!(kind_of(1, 4), Some(DeviceKind::Controller));
        assert_eq!(kind_of(1, 5), Some(DeviceKind::Controller));
        assert_eq!(kind_of(1, 8), Some(DeviceKind::Controller));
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
                ("Maker 2.4G Receiver (keyboard)", Keyboard),
                ("Maker 2.4G Receiver (mouse)", Mouse),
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
    fn usb_ids_name_devices_that_dont_name_themselves() {
        use DeviceKind::{Keyboard, Mouse};
        let blank = |vid, pid, kind, product: &str, bus| Collection {
            manufacturer: String::new(),
            ..c(vid, pid, kind, product, bus)
        };
        let found = group(&[
            // No name at all: the list's name and maker.
            blank(0x046d, 0xc52b, Keyboard, "", Bus::Usb),
            blank(0x046d, 0xc52b, Mouse, "", Bus::Usb),
            // "USB Receiver": the list knows better.
            c(0x046d, 0xc53a, Mouse, "USB Receiver", Bus::Usb),
            // A real name is kept.
            c(0x046d, 0xc232, Keyboard, "G915 X", Bus::Usb),
            // Not in the list: the maker from the list, then what it is.
            blank(0x046d, 0xfffe, Keyboard, "", Bus::Usb),
            // Generic name, not in the list: the maker in front.
            c(0x1234, 0x5678, Keyboard, "Gaming Keyboard", Bus::Usb),
            // The ROG Ally X's controller isn't in usb.ids; its maker loses
            // the "Inc.".
            Collection {
                manufacturer: "ASUSTeK Computer Inc.".into(),
                ..c(0x0b05, 0x1b4c, Mouse, "", Bus::Usb)
            },
            // Its maker as its name: the list's name, or maker and kind.
            Collection {
                manufacturer: "ASUSTeK Computer Inc.".into(),
                ..c(0x0b05, 0x1abe, Mouse, "ASUSTeK Computer Inc.", Bus::Usb)
            },
            Collection {
                manufacturer: "ASUSTeK Computer Inc.".into(),
                ..c(0x0b05, 0xfff0, Mouse, "ASUSTeK Computer Inc.", Bus::Usb)
            },
            // Bluetooth ids aren't looked up.
            blank(0x046d, 0xc539, Keyboard, "", Bus::Bluetooth),
        ]);
        let names: Vec<(&str, &str)> = found
            .iter()
            .map(|d| (d.name.as_str(), d.manufacturer.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("Unifying Receiver (keyboard)", "Logitech"),
                ("Unifying Receiver (mouse)", "Logitech"),
                ("PowerPlay Wireless Charging System", "Maker"),
                ("G915 X", "Maker"),
                ("Logitech keyboard", "Logitech"),
                ("Maker Gaming Keyboard", "Maker"),
                ("ROG Ally X controller", "ASUSTeK Computer"),
                ("ROG Ally controller", "ASUSTeK Computer"),
                ("ASUSTeK Computer mouse", "ASUSTeK Computer"),
                ("Bluetooth keyboard", ""),
            ]
        );
    }

    #[test]
    fn libratbag_names_and_kinds() {
        use DeviceKind::{Keyboard, Mouse};
        let at = |kind, interface, product: &str| Collection {
            interface,
            manufacturer: String::new(),
            ..c(0x0b05, 0x18e3, kind, product, Bus::Usb)
        };
        // An ASUS ROG Chakram with a generic name and its keyboard part
        // first: libratbag says it's a mouse, and its name.
        let found = group(&[at(Keyboard, 0, "USB Gaming Mouse"), at(Mouse, 1, "")]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, Mouse);
        assert_eq!(found[0].name, "ASUS ROG Chakram");
        assert_eq!(found[0].reported, "USB Gaming Mouse");
        assert_eq!(found[0].manufacturer, "ASUSTek Computer");
        let k = found[0].known.expect("known");
        assert_eq!((k.protocol(), k.dpi_max), ("ASUS", Some(16000)));
        // Its own real name is kept.
        let found = group(&[at(Mouse, 0, "ROG CHAKRAM")]);
        assert_eq!(found[0].name, "ROG CHAKRAM");
        assert!(found[0].known.is_some());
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
