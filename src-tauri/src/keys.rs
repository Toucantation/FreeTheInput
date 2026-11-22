//! Key names as the UI saves them ("A", "F5", "Ctrl", "ArrowUp", "!") and
//! the codes Windows and Linux use for them.

/// One key, as both operating systems know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// Windows virtual-key code.
    pub vk: u16,
    /// Linux input event code (KEY_*).
    pub evdev: u16,
    /// Windows needs the "extended key" flag for these (arrows, Home, ...).
    pub extended: bool,
}

const fn k(vk: u16, evdev: u16) -> Key {
    Key {
        vk,
        evdev,
        extended: false,
    }
}

const fn ext(vk: u16, evdev: u16) -> Key {
    Key {
        vk,
        evdev,
        extended: true,
    }
}

pub const CTRL: Key = k(0x11, 29);
pub const SHIFT: Key = k(0x10, 42);
pub const ALT: Key = k(0x12, 56);

/// A key to press, and whether Shift must be held for it (e.g. "!" is
/// Shift + 1 on a US layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Typed {
    pub key: Key,
    pub shift: bool,
}

/// Looks up a key by the name the UI saved. Case doesn't matter for letters
/// and named keys.
pub fn lookup(name: &str) -> Option<Typed> {
    let plain = |key| Some(Typed { key, shift: false });
    let shifted = |key| Some(Typed { key, shift: true });
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => plain(letter(c)),
            c @ '0'..='9' => plain(digit(c)),
            '`' => plain(k(0xC0, 41)),
            '-' => plain(k(0xBD, 12)),
            '=' => plain(k(0xBB, 13)),
            '[' => plain(k(0xDB, 26)),
            ']' => plain(k(0xDD, 27)),
            '\\' => plain(k(0xDC, 43)),
            ';' => plain(k(0xBA, 39)),
            '\'' => plain(k(0xDE, 40)),
            ',' => plain(k(0xBC, 51)),
            '.' => plain(k(0xBE, 52)),
            '/' => plain(k(0xBF, 53)),
            ' ' => plain(k(0x20, 57)),
            '~' => shifted(k(0xC0, 41)),
            '!' => shifted(digit('1')),
            '@' => shifted(digit('2')),
            '#' => shifted(digit('3')),
            '$' => shifted(digit('4')),
            '%' => shifted(digit('5')),
            '^' => shifted(digit('6')),
            '&' => shifted(digit('7')),
            '*' => shifted(digit('8')),
            '(' => shifted(digit('9')),
            ')' => shifted(digit('0')),
            '_' => shifted(k(0xBD, 12)),
            '+' => shifted(k(0xBB, 13)),
            '{' => shifted(k(0xDB, 26)),
            '}' => shifted(k(0xDD, 27)),
            '|' => shifted(k(0xDC, 43)),
            ':' => shifted(k(0xBA, 39)),
            '"' => shifted(k(0xDE, 40)),
            '<' => shifted(k(0xBC, 51)),
            '>' => shifted(k(0xBE, 52)),
            '?' => shifted(k(0xBF, 53)),
            _ => None,
        };
    }
    let lower = name.to_ascii_lowercase();
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return match n {
            1..=10 => plain(k(0x6F + n, 58 + n)),
            11 | 12 => plain(k(0x6F + n, 76 + n)),
            13..=24 => plain(k(0x6F + n, 170 + n)),
            _ => None,
        };
    }
    let key = match lower.as_str() {
        "ctrl" | "control" | "controlleft" => CTRL,
        "shift" | "shiftleft" => SHIFT,
        "alt" | "altleft" => ALT,
        "altgraph" | "altright" => ext(0xA5, 100),
        "controlright" => ext(0xA3, 97),
        "shiftright" => k(0xA1, 54),
        "win" | "meta" | "super" | "os" | "metaleft" => ext(0x5B, 125),
        "esc" | "escape" => k(0x1B, 1),
        "space" | "spacebar" => k(0x20, 57),
        "enter" | "return" => k(0x0D, 28),
        "tab" => k(0x09, 15),
        "backspace" => k(0x08, 14),
        "delete" | "del" => ext(0x2E, 111),
        "insert" | "ins" => ext(0x2D, 110),
        "home" => ext(0x24, 102),
        "end" => ext(0x23, 107),
        "pageup" | "pgup" => ext(0x21, 104),
        "pagedown" | "pgdn" => ext(0x22, 109),
        "arrowup" | "up" => ext(0x26, 103),
        "arrowdown" | "down" => ext(0x28, 108),
        "arrowleft" | "left" => ext(0x25, 105),
        "arrowright" | "right" => ext(0x27, 106),
        "capslock" => k(0x14, 58),
        "numlock" => ext(0x90, 69),
        "scrolllock" => k(0x91, 70),
        "printscreen" | "print" => ext(0x2C, 99),
        "pause" => k(0x13, 119),
        "contextmenu" | "menu" => ext(0x5D, 127),
        // Media keys (KeyboardEvent.key names and the Media menu's names).
        "audiovolumemute" | "mute" => ext(0xAD, 113),
        "audiovolumedown" | "volume down" => ext(0xAE, 114),
        "audiovolumeup" | "volume up" => ext(0xAF, 115),
        "mediatracknext" | "next track" => ext(0xB0, 163),
        "mediatrackprevious" | "previous track" => ext(0xB1, 165),
        "mediastop" | "stop" => ext(0xB2, 166),
        "mediaplaypause" | "play / pause" => ext(0xB3, 164),
        _ => return None,
    };
    plain(key)
}

fn letter(c: char) -> Key {
    // Linux numbers letters by their place on a QWERTY keyboard.
    const EVDEV: [u16; 26] = [
        30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17,
        45, 21, 44,
    ];
    let i = (c as u8 - b'A') as usize;
    k(c as u16, EVDEV[i])
}

fn digit(c: char) -> Key {
    let n = c as u16 - '0' as u16;
    // KEY_1 is 2 ... KEY_9 is 10, KEY_0 is 11.
    let evdev = if n == 0 { 11 } else { n + 1 };
    k(c as u16, evdev)
}

/// Physical keys by the name the browser gives them (KeyboardEvent.code,
/// which the Map Keybinds keyboard tab saves), with their scan code (set 1)
/// and whether it's an "extended" (0xE0) key.
const CODES: &[(&str, u16, bool)] = &[
    ("Escape", 0x01, false),
    ("Digit1", 0x02, false),
    ("Digit2", 0x03, false),
    ("Digit3", 0x04, false),
    ("Digit4", 0x05, false),
    ("Digit5", 0x06, false),
    ("Digit6", 0x07, false),
    ("Digit7", 0x08, false),
    ("Digit8", 0x09, false),
    ("Digit9", 0x0A, false),
    ("Digit0", 0x0B, false),
    ("Minus", 0x0C, false),
    ("Equal", 0x0D, false),
    ("Backspace", 0x0E, false),
    ("Tab", 0x0F, false),
    ("KeyQ", 0x10, false),
    ("KeyW", 0x11, false),
    ("KeyE", 0x12, false),
    ("KeyR", 0x13, false),
    ("KeyT", 0x14, false),
    ("KeyY", 0x15, false),
    ("KeyU", 0x16, false),
    ("KeyI", 0x17, false),
    ("KeyO", 0x18, false),
    ("KeyP", 0x19, false),
    ("BracketLeft", 0x1A, false),
    ("BracketRight", 0x1B, false),
    ("Enter", 0x1C, false),
    ("ControlLeft", 0x1D, false),
    ("KeyA", 0x1E, false),
    ("KeyS", 0x1F, false),
    ("KeyD", 0x20, false),
    ("KeyF", 0x21, false),
    ("KeyG", 0x22, false),
    ("KeyH", 0x23, false),
    ("KeyJ", 0x24, false),
    ("KeyK", 0x25, false),
    ("KeyL", 0x26, false),
    ("Semicolon", 0x27, false),
    ("Quote", 0x28, false),
    ("Backquote", 0x29, false),
    ("ShiftLeft", 0x2A, false),
    ("Backslash", 0x2B, false),
    ("KeyZ", 0x2C, false),
    ("KeyX", 0x2D, false),
    ("KeyC", 0x2E, false),
    ("KeyV", 0x2F, false),
    ("KeyB", 0x30, false),
    ("KeyN", 0x31, false),
    ("KeyM", 0x32, false),
    ("Comma", 0x33, false),
    ("Period", 0x34, false),
    ("Slash", 0x35, false),
    ("ShiftRight", 0x36, false),
    ("NumpadMultiply", 0x37, false),
    ("AltLeft", 0x38, false),
    ("Space", 0x39, false),
    ("CapsLock", 0x3A, false),
    ("F1", 0x3B, false),
    ("F2", 0x3C, false),
    ("F3", 0x3D, false),
    ("F4", 0x3E, false),
    ("F5", 0x3F, false),
    ("F6", 0x40, false),
    ("F7", 0x41, false),
    ("F8", 0x42, false),
    ("F9", 0x43, false),
    ("F10", 0x44, false),
    ("Pause", 0x45, false),
    ("ScrollLock", 0x46, false),
    ("Numpad7", 0x47, false),
    ("Numpad8", 0x48, false),
    ("Numpad9", 0x49, false),
    ("NumpadSubtract", 0x4A, false),
    ("Numpad4", 0x4B, false),
    ("Numpad5", 0x4C, false),
    ("Numpad6", 0x4D, false),
    ("NumpadAdd", 0x4E, false),
    ("Numpad1", 0x4F, false),
    ("Numpad2", 0x50, false),
    ("Numpad3", 0x51, false),
    ("Numpad0", 0x52, false),
    ("NumpadDecimal", 0x53, false),
    ("IntlBackslash", 0x56, false),
    ("F11", 0x57, false),
    ("F12", 0x58, false),
    ("F13", 0x64, false),
    ("F14", 0x65, false),
    ("F15", 0x66, false),
    ("F16", 0x67, false),
    ("F17", 0x68, false),
    ("F18", 0x69, false),
    ("F19", 0x6A, false),
    ("F20", 0x6B, false),
    ("F21", 0x6C, false),
    ("F22", 0x6D, false),
    ("F23", 0x6E, false),
    ("F24", 0x76, false),
    ("MediaTrackPrevious", 0x10, true),
    ("MediaTrackNext", 0x19, true),
    ("NumpadEnter", 0x1C, true),
    ("ControlRight", 0x1D, true),
    ("AudioVolumeMute", 0x20, true),
    ("MediaPlayPause", 0x22, true),
    ("MediaStop", 0x24, true),
    ("AudioVolumeDown", 0x2E, true),
    ("AudioVolumeUp", 0x30, true),
    ("NumpadDivide", 0x35, true),
    ("PrintScreen", 0x37, true),
    ("AltRight", 0x38, true),
    ("NumLock", 0x45, true),
    ("Home", 0x47, true),
    ("ArrowUp", 0x48, true),
    ("PageUp", 0x49, true),
    ("ArrowLeft", 0x4B, true),
    ("ArrowRight", 0x4D, true),
    ("End", 0x4F, true),
    ("ArrowDown", 0x50, true),
    ("PageDown", 0x51, true),
    ("Insert", 0x52, true),
    ("Delete", 0x53, true),
    ("MetaLeft", 0x5B, true),
    ("MetaRight", 0x5C, true),
    ("ContextMenu", 0x5D, true),
];

/// The KeyboardEvent.code of a physical key, from its scan code.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn code_for_scan(scan: u16, extended: bool) -> Option<&'static str> {
    CODES
        .iter()
        .find(|(_, s, e)| *s == scan && *e == extended)
        .map(|(code, _, _)| *code)
}

/// The scan code of a KeyboardEvent.code, e.g. "CapsLock" → (0x3A, false).
#[cfg_attr(not(test), allow(dead_code))]
pub fn scan_for_code(code: &str) -> Option<(u16, bool)> {
    CODES
        .iter()
        .find(|(c, _, _)| *c == code)
        .map(|(_, s, e)| (*s, *e))
}

/// Mouse buttons FreeTheInput can press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

impl MouseButton {
    /// From a macro step ("left", "back", ...) or a mouse-function name
    /// ("Left click", "Back", ...).
    pub fn from_name(name: &str) -> Option<MouseButton> {
        let lower = name.to_ascii_lowercase();
        Some(match lower.trim_end_matches(" click") {
            "left" => MouseButton::Left,
            "right" => MouseButton::Right,
            "middle" | "wheel" => MouseButton::Middle,
            "back" => MouseButton::Back,
            "forward" => MouseButton::Forward,
            _ => return None,
        })
    }

    /// Linux BTN_* code.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn evdev(self) -> u16 {
        match self {
            MouseButton::Left => 0x110,
            MouseButton::Right => 0x111,
            MouseButton::Middle => 0x112,
            MouseButton::Back => 0x113,
            MouseButton::Forward => 0x114,
        }
    }
}

/// Every key code `lookup` can return, for setting up the Linux virtual
/// keyboard.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn all_evdev_keys() -> Vec<u16> {
    let mut codes: Vec<u16> = (1..=127).chain(163..=166).chain(183..=194).collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

/// The USB HID usage (keyboard page) of a physical key (KeyboardEvent.code),
/// for per-key lighting. Media keys and F13–F24 aren't included.
pub fn hid_usage(code: &str) -> Option<u8> {
    let b = code.as_bytes();
    // KeyA–KeyZ, Digit1–Digit9 / Digit0, F1–F12, Numpad1–9 / Numpad0.
    if let Some(l) = code.strip_prefix("Key") {
        if let [c @ b'A'..=b'Z'] = l.as_bytes() {
            return Some(0x04 + (c - b'A'));
        }
    }
    if let Some(d) = code.strip_prefix("Digit") {
        return match d.as_bytes() {
            [b'0'] => Some(0x27),
            [c @ b'1'..=b'9'] => Some(0x1E + (c - b'1')),
            _ => None,
        };
    }
    if let Some(d) = code.strip_prefix("Numpad") {
        match d.as_bytes() {
            [b'0'] => return Some(0x62),
            [c @ b'1'..=b'9'] => return Some(0x59 + (c - b'1')),
            _ => {}
        }
    }
    if b.first() == Some(&b'F') {
        if let Ok(n @ 1..=12) = code[1..].parse::<u8>() {
            return Some(0x3A + n - 1);
        }
    }
    Some(match code {
        "Enter" => 0x28,
        "Escape" => 0x29,
        "Backspace" => 0x2A,
        "Tab" => 0x2B,
        "Space" => 0x2C,
        "Minus" => 0x2D,
        "Equal" => 0x2E,
        "BracketLeft" => 0x2F,
        "BracketRight" => 0x30,
        "Backslash" => 0x31,
        "Semicolon" => 0x33,
        "Quote" => 0x34,
        "Backquote" => 0x35,
        "Comma" => 0x36,
        "Period" => 0x37,
        "Slash" => 0x38,
        "CapsLock" => 0x39,
        "PrintScreen" => 0x46,
        "ScrollLock" => 0x47,
        "Pause" => 0x48,
        "Insert" => 0x49,
        "Home" => 0x4A,
        "PageUp" => 0x4B,
        "Delete" => 0x4C,
        "End" => 0x4D,
        "PageDown" => 0x4E,
        "ArrowRight" => 0x4F,
        "ArrowLeft" => 0x50,
        "ArrowDown" => 0x51,
        "ArrowUp" => 0x52,
        "NumLock" => 0x53,
        "NumpadDivide" => 0x54,
        "NumpadMultiply" => 0x55,
        "NumpadSubtract" => 0x56,
        "NumpadAdd" => 0x57,
        "NumpadEnter" => 0x58,
        "NumpadDecimal" => 0x63,
        "IntlBackslash" => 0x64,
        "ContextMenu" => 0x65,
        "ControlLeft" => 0xE0,
        "ShiftLeft" => 0xE1,
        "AltLeft" => 0xE2,
        "MetaLeft" => 0xE3,
        "ControlRight" => 0xE4,
        "ShiftRight" => 0xE5,
        "AltRight" => 0xE6,
        "MetaRight" => 0xE7,
        _ => return None,
    })
}

/// The per-key lighting zone (feature 0x8081) of a physical key on Logitech
/// keyboards: HID usage − 3, and modifiers (usage 0xE0–0xE7) at 0x68–0x6F.
/// Checked on a G915 X.
pub fn lighting_zone(code: &str) -> Option<u8> {
    let usage = hid_usage(code)?;
    Some(if usage >= 0xE0 {
        usage - 0x78
    } else {
        usage - 3
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_in_the_pick_list_can_be_sent() {
        // The list in Map Keybinds (ui/js/key-list.js): letters, digits and
        // F1–F24 are made in code there; the rest are written out.
        let js = include_str!("../../ui/js/key-list.js");
        let mut names: Vec<String> = ('A'..='Z').chain('0'..='9').map(String::from).collect();
        names.extend((1..=24).map(|n| format!("F{n}")));
        for quote in ['\'', '"'] {
            let start = format!("key: {quote}");
            let mut rest = js;
            while let Some(at) = rest.find(&start) {
                let after = &rest[at + start.len()..];
                let end = after.find(quote).unwrap();
                names.push(after[..end].replace("\\\\", "\\"));
                rest = &after[end..];
            }
        }
        assert!(names.len() > 90, "found {} keys", names.len());
        for name in &names {
            assert!(
                lookup(name).is_some(),
                "{name:?} is in the pick list but can't be sent"
            );
        }
    }

    #[test]
    fn lighting_zones_follow_hid_usages() {
        assert_eq!(lighting_zone("KeyA"), Some(0x01));
        assert_eq!(lighting_zone("KeyQ"), Some(0x11));
        assert_eq!(lighting_zone("KeyW"), Some(0x17));
        assert_eq!(lighting_zone("KeyZ"), Some(0x1A));
        assert_eq!(lighting_zone("Digit1"), Some(0x1B));
        assert_eq!(lighting_zone("Digit0"), Some(0x24));
        assert_eq!(lighting_zone("F1"), Some(0x37));
        assert_eq!(lighting_zone("F12"), Some(0x42));
        assert_eq!(lighting_zone("Numpad0"), Some(0x5F));
        assert_eq!(lighting_zone("ControlLeft"), Some(0x68));
        assert_eq!(lighting_zone("MetaRight"), Some(0x6F));
        assert_eq!(lighting_zone("F13"), None);
        assert_eq!(lighting_zone("MediaPlayPause"), None);
        // Every key FreeTheInput knows maps to a zone or to nothing, never panics.
        for (code, _, _) in CODES {
            let _ = lighting_zone(code);
        }
    }

    #[test]
    fn letters_digits_and_symbols() {
        let a = lookup("a").unwrap();
        assert_eq!((a.key.vk, a.key.evdev, a.shift), (0x41, 30, false));
        assert_eq!(lookup("Z").unwrap().key.evdev, 44);
        assert_eq!(lookup("0").unwrap().key.evdev, 11);
        assert_eq!(lookup("7").unwrap().key.evdev, 8);
        let bang = lookup("!").unwrap();
        assert!(bang.shift);
        assert_eq!(bang.key, lookup("1").unwrap().key);
    }

    #[test]
    fn named_keys() {
        assert_eq!(lookup("F1").unwrap().key.vk, 0x70);
        assert_eq!(lookup("F1").unwrap().key.evdev, 59);
        assert_eq!(lookup("F12").unwrap().key.evdev, 88);
        assert_eq!(lookup("F13").unwrap().key.evdev, 183);
        assert_eq!(lookup("f24").unwrap().key.vk, 0x87);
        assert_eq!(lookup("Ctrl").unwrap().key, CTRL);
        assert!(lookup("ArrowUp").unwrap().key.extended);
        assert_eq!(lookup("Esc").unwrap().key.evdev, 1);
        assert_eq!(lookup("Play / Pause").unwrap().key.evdev, 164);
        assert_eq!(lookup("Nonsense"), None);
        assert_eq!(lookup("F99"), None);
    }

    #[test]
    fn every_key_is_on_the_virtual_keyboard() {
        let all = all_evdev_keys();
        let names = [
            "A",
            "M",
            "5",
            "F1",
            "F11",
            "F24",
            "Ctrl",
            "Win",
            "Delete",
            "Mute",
            "Next track",
            "/",
        ];
        for n in names {
            let code = lookup(n).unwrap().key.evdev;
            assert!(all.contains(&code), "{n} ({code})");
        }
    }

    #[test]
    fn physical_key_codes() {
        assert_eq!(scan_for_code("CapsLock"), Some((0x3A, false)));
        assert_eq!(code_for_scan(0x1D, false), Some("ControlLeft"));
        assert_eq!(code_for_scan(0x1D, true), Some("ControlRight"));
        assert_eq!(code_for_scan(0x48, true), Some("ArrowUp"));
        assert_eq!(code_for_scan(0x48, false), Some("Numpad8"));
        assert_eq!(code_for_scan(0x7F, false), None);
        // Every code is listed once, and so is every scan code.
        for (code, scan, ext) in CODES {
            assert_eq!(scan_for_code(code), Some((*scan, *ext)), "{code}");
            assert_eq!(code_for_scan(*scan, *ext), Some(*code), "{code}");
        }
    }

    #[test]
    fn mouse_button_names() {
        assert_eq!(
            MouseButton::from_name("Left click"),
            Some(MouseButton::Left)
        );
        assert_eq!(MouseButton::from_name("back"), Some(MouseButton::Back));
        assert_eq!(MouseButton::from_name("Scroll up"), None);
    }
}
