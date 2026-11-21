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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn mouse_button_names() {
        assert_eq!(
            MouseButton::from_name("Left click"),
            Some(MouseButton::Left)
        );
        assert_eq!(MouseButton::from_name("back"), Some(MouseButton::Back));
        assert_eq!(MouseButton::from_name("Scroll up"), None);
    }
}
