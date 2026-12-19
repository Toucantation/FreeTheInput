//! Game controller buttons, for profiles that give them something to do
//! (Map Keybinds → Controller): a key, a mouse function, a macro, a media
//! key or a program, like a mouse button.
//!
//! Controllers are read through Windows' XInput, which every Xbox controller
//! (wired or wireless with the adapter) and most PC pads speak, up to four at
//! once; they all count as one ("A" on any of them). A button press goes to
//! the same engine as mouse buttons and keys (actions.rs), as "pad:<button>".
//!
//! Nothing can stop the game from seeing the button too: that would take a
//! driver that makes a pretend controller. So what's set here comes on top
//! of what the button does in the game.
//!
//! Only on Windows. Elsewhere the bindings are saved for when it works.

/// Every button that can be given something to do: (id, label).
pub const BUTTONS: [(&str, &str); 16] = [
    ("a", "A"),
    ("b", "B"),
    ("x", "X"),
    ("y", "Y"),
    ("lb", "LB"),
    ("rb", "RB"),
    ("lt", "LT"),
    ("rt", "RT"),
    ("back", "View"),
    ("start", "Menu"),
    ("ls", "Left stick click"),
    ("rs", "Right stick click"),
    ("up", "D-pad up"),
    ("down", "D-pad down"),
    ("left", "D-pad left"),
    ("right", "D-pad right"),
];

/// The id the action engine knows a controller button by.
pub fn input_id(button: &str) -> String {
    format!("pad:{button}")
}

/// A controller button's name, e.g. "LB" for "lb" (the in-game overlay).
pub fn label(button: &str) -> String {
    BUTTONS
        .iter()
        .find(|(id, _)| *id == button)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| button.to_string())
}

/// XInput's button bits, in BUTTONS' order (triggers have none).
#[cfg_attr(not(windows), allow(dead_code))]
const BITS: [u16; 16] = [
    0x1000, 0x2000, 0x4000, 0x8000, // A B X Y
    0x0100, 0x0200, 0, 0, // LB RB (LT RT)
    0x0020, 0x0010, // Back Start
    0x0040, 0x0080, // stick clicks
    0x0001, 0x0002, 0x0004, 0x0008, // D-pad up down left right
];
#[cfg_attr(not(windows), allow(dead_code))]
const LT: usize = 6;
#[cfg_attr(not(windows), allow(dead_code))]
const RT: usize = 7;

/// A trigger counts as pressed past this far (of 255), and as let go below
/// the second, so one held half-way doesn't flicker.
#[cfg_attr(not(windows), allow(dead_code))]
const TRIGGER_DOWN: u8 = 140;
#[cfg_attr(not(windows), allow(dead_code))]
const TRIGGER_UP: u8 = 100;

/// One controller's buttons, as bits in BUTTONS' order.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn held(buttons: u16, left_trigger: u8, right_trigger: u8, before: u32) -> u32 {
    let mut now = 0u32;
    for (i, bit) in BITS.iter().enumerate() {
        if *bit != 0 && buttons & bit != 0 {
            now |= 1 << i;
        }
    }
    let trigger = |value: u8, i: usize| {
        let was = before & (1 << i) != 0;
        if value >= TRIGGER_DOWN || (was && value > TRIGGER_UP) {
            1 << i
        } else {
            0
        }
    };
    now | trigger(left_trigger, LT) | trigger(right_trigger, RT)
}

/// The buttons that went down (true) or up (false) between two readings.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn changes(before: u32, now: u32) -> Vec<(&'static str, bool)> {
    BUTTONS
        .iter()
        .enumerate()
        .filter_map(|(i, (id, _))| {
            let (was, is) = (before & (1 << i) != 0, now & (1 << i) != 0);
            (was != is).then_some((*id, is))
        })
        .collect()
}

pub fn start() {
    #[cfg(windows)]
    {
        let _ = std::thread::Builder::new()
            .name("gamepad".into())
            .spawn(win::run);
    }
}

#[cfg(windows)]
mod win {
    use std::time::{Duration, Instant};

    use super::{changes, held, input_id};
    use crate::actions;

    // XINPUT_GAMEPAD and XINPUT_STATE, laid out as XInput writes them; not
    // every field is read.
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    #[allow(dead_code)]
    struct Gamepad {
        buttons: u16,
        left_trigger: u8,
        right_trigger: u8,
        thumb_lx: i16,
        thumb_ly: i16,
        thumb_rx: i16,
        thumb_ry: i16,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    #[allow(dead_code)]
    struct State {
        packet: u32,
        pad: Gamepad,
    }

    type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;

    use core::ffi::c_void;

    // The same as in gpu.rs (declarations must match).
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    /// XInputGetState from the newest XInput Windows has.
    fn load() -> Option<GetState> {
        for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
            let wide: Vec<u16> = dll.encode_utf16().chain(Some(0)).collect();
            // SAFETY: a NUL-terminated name.
            let module = unsafe { LoadLibraryW(wide.as_ptr()) };
            if module.is_null() {
                continue;
            }
            // SAFETY: a NUL-terminated name, in a module just loaded.
            let f = unsafe { GetProcAddress(module, c"XInputGetState".as_ptr().cast()) };
            if !f.is_null() {
                // SAFETY: XInputGetState has this signature.
                return Some(unsafe { std::mem::transmute::<*mut c_void, GetState>(f) });
            }
        }
        None
    }

    const SLOTS: u32 = 4;
    /// How often buttons are read while a controller is connected (about
    /// 125 times a second), and how often empty slots are looked at (asking
    /// an empty slot is slow).
    const READ_EVERY: Duration = Duration::from_millis(8);
    const LOOK_EVERY: Duration = Duration::from_secs(2);

    pub fn run() {
        let Some(get_state) = load() else {
            eprintln!("FreeTheInput: XInput isn't there; controller buttons won't work");
            return;
        };
        let mut connected = [false; SLOTS as usize];
        let mut per_pad = [0u32; SLOTS as usize];
        let mut all_before = 0u32;
        let mut looked: Option<Instant> = None;
        loop {
            let look_all = match looked {
                Some(t) => t.elapsed() >= LOOK_EVERY,
                None => true,
            };
            if look_all {
                looked = Some(Instant::now());
            }
            for slot in 0..SLOTS {
                let i = slot as usize;
                if !connected[i] && !look_all {
                    continue;
                }
                let mut state = State::default();
                // SAFETY: writes one XINPUT_STATE.
                let ok = unsafe { get_state(slot, &mut state) } == 0;
                connected[i] = ok;
                per_pad[i] = if ok {
                    held(
                        state.pad.buttons,
                        state.pad.left_trigger,
                        state.pad.right_trigger,
                        per_pad[i],
                    )
                } else {
                    0
                };
            }
            let all = per_pad.iter().fold(0, |a, b| a | b);
            for (button, down) in changes(all_before, all) {
                actions::button("controller", &input_id(button), down);
            }
            all_before = all;
            std::thread::sleep(if connected.contains(&true) {
                READ_EVERY
            } else {
                LOOK_EVERY
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_and_triggers() {
        // A and D-pad left.
        let now = held(0x1000 | 0x0004, 0, 0, 0);
        assert_eq!(changes(0, now), vec![("a", true), ("left", true)]);
        // The left trigger past the line; A let go.
        let next = held(0x0004, 200, 0, now);
        assert_eq!(changes(now, next), vec![("a", false), ("lt", true)]);
        // Eased off a bit: still held; then let go.
        let eased = held(0x0004, 120, 0, next);
        assert_eq!(eased, next);
        let off = held(0x0004, 90, 0, eased);
        assert_eq!(changes(eased, off), vec![("lt", false)]);
        // Half-way from let go isn't a press.
        assert_eq!(held(0, 120, 120, 0), 0);
    }

    #[test]
    fn every_button_has_a_bit_or_is_a_trigger() {
        for (i, (id, _)) in BUTTONS.iter().enumerate() {
            assert!(BITS[i] != 0 || *id == "lt" || *id == "rt", "{id}");
        }
        assert_eq!(input_id("a"), "pad:a");
        assert_eq!(label("back"), "View");
    }
}
