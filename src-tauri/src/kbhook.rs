//! Changes what keyboard keys do (Map Keybinds → Keyboard), for any keyboard.
//!
//! Windows: a low-level keyboard hook sees every key press. A key the
//! active profile changes is swallowed and handed to the action engine
//! (actions.rs) instead; every other key goes through untouched. Keys
//! FreeTheInput sends itself are recognised by their signature and let
//! through, so a key can be changed into another key.
//!
//! Linux: not yet (it needs exclusive access to the keyboard device).

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

/// Physical keys (KeyboardEvent.code) the active profile changes.
fn remapped() -> &'static RwLock<HashSet<String>> {
    static R: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();
    R.get_or_init(|| RwLock::new(HashSet::new()))
}

/// G-keys on keyboards that type F13–F21 for G1–G9 until G HUB sets them up
/// (the G915 X out of the box).
const GKEY_FKEYS: [(&str, &str); 9] = [
    ("F13", "G1"),
    ("F14", "G2"),
    ("F15", "G3"),
    ("F16", "G4"),
    ("F17", "G5"),
    ("F18", "G6"),
    ("F19", "G7"),
    ("F20", "G8"),
    ("F21", "G9"),
];

static GKEY_FKEYS_ON: AtomicBool = AtomicBool::new(false);

/// While on, F13–F21 count as G1–G9: a changed G-key is handled when its
/// F-key comes in, and an unchanged one still types its F-key. On while a
/// keyboard whose G-keys may type F13–F21 (G915 X) is connected.
pub fn set_gkey_fkeys(on: bool) {
    GKEY_FKEYS_ON.store(on, Ordering::SeqCst);
}

/// Whether F13–F21 count as G1–G9 now.
pub fn gkey_fkeys() -> bool {
    GKEY_FKEYS_ON.load(Ordering::SeqCst)
}

/// The key a physical key counts as: G1–G9 for F13–F21 while that's on.
#[cfg_attr(not(windows), allow(dead_code))]
fn counts_as(code: &'static str) -> &'static str {
    if GKEY_FKEYS_ON.load(Ordering::Relaxed) {
        if let Some((_, g)) = GKEY_FKEYS.iter().find(|(f, _)| *f == code) {
            return g;
        }
    }
    code
}

type OnKey = Box<dyn Fn(&str, bool) + Send + Sync>;

/// Told when a changed key goes down or up (its id, see [`input_id`]).
static ON_KEY: OnceLock<OnKey> = OnceLock::new();

/// A changed key is swallowed, so FreeTheInput's own window never sees it
/// either: this is how Map Keybinds hears it was pressed. Keys that aren't
/// changed are never told.
pub fn set_on_key(f: OnKey) {
    let _ = ON_KEY.set(f);
}

#[cfg_attr(not(windows), allow(dead_code))]
fn tell(id: &str, down: bool) {
    if let Some(f) = ON_KEY.get() {
        f(id, down);
    }
}

/// Whether Map Keybinds shows the keyboard drawing.
static KEYS_PAGE: AtomicBool = AtomicBool::new(false);

/// While on, and FreeTheInput is the window in front, PrtSc is swallowed and
/// told to the window like a changed key. Windows never sends a window that
/// press, and would open the Snipping Tool.
pub fn set_keys_page(open: bool) {
    KEYS_PAGE.store(open, Ordering::SeqCst);
    #[cfg(windows)]
    if open {
        let _ = win::install();
    }
}

/// The id the action engine uses for a keyboard key.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn input_id(code: &str) -> String {
    format!("kbd:{code}")
}

/// Whether a modifier key is held down now (either side), for a macro
/// button's switch combo.
pub fn modifier_held(m: crate::model::Modifier) -> bool {
    #[cfg(windows)]
    {
        use crate::model::Modifier;
        #[link(name = "user32")]
        extern "system" {
            fn GetAsyncKeyState(vk: i32) -> i16;
        }
        let vk = match m {
            Modifier::Shift => 0x10,
            Modifier::Ctrl => 0x11,
            Modifier::Alt => 0x12,
        };
        // SAFETY: a plain Win32 call with a virtual-key code.
        unsafe { GetAsyncKeyState(vk) < 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = m;
        false
    }
}

/// Uses the keys of a newly applied profile. Returns a note for the "Last
/// sent" log when changed keys can't work here.
pub fn set_remapped(codes: HashSet<String>) -> Option<String> {
    let any = !codes.is_empty();
    if let Ok(mut r) = remapped().write() {
        *r = codes;
    }
    if !any {
        return None;
    }
    #[cfg(windows)]
    {
        win::install()
    }
    #[cfg(not(windows))]
    {
        Some("Changed keyboard keys only work on Windows for now.".into())
    }
}

#[cfg(windows)]
mod win {
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Mutex, OnceLock};
    use std::thread;

    use std::sync::atomic::Ordering;

    use super::{counts_as, input_id, remapped, tell, KEYS_PAGE};
    use crate::actions;
    use crate::inject::SIGNATURE;
    use crate::keys;

    const WH_KEYBOARD_LL: i32 = 13;
    const HC_ACTION: i32 = 0;
    const WM_KEYDOWN: usize = 0x0100;
    const WM_SYSKEYDOWN: usize = 0x0104;
    const LLKHF_EXTENDED: u32 = 0x01;
    const LLKHF_INJECTED: u32 = 0x10;

    #[repr(C)]
    #[allow(dead_code)]
    struct KbdLlHook {
        vk_code: u32,
        scan_code: u32,
        flags: u32,
        time: u32,
        extra_info: usize,
    }

    type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowsHookExW(id: i32, proc: HookProc, module: isize, thread: u32) -> isize;
        fn CallNextHookEx(hook: isize, code: i32, wparam: usize, lparam: isize) -> isize;
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, process: *mut u32) -> u32;
        fn GetMessageW(msg: *mut c_void, hwnd: isize, min: u32, max: u32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    /// Whether the window in front is FreeTheInput's.
    fn in_front() -> bool {
        let mut process = 0;
        // SAFETY: plain Win32 calls; a null window gives process 0.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
        process == std::process::id()
    }

    /// Key events for the worker thread: (code, down). The hook itself must
    /// answer Windows quickly, so the actions run elsewhere, in order.
    fn queue() -> &'static Mutex<Sender<(&'static str, bool)>> {
        static Q: OnceLock<Mutex<Sender<(&'static str, bool)>>> = OnceLock::new();
        Q.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<(&'static str, bool)>();
            thread::spawn(move || {
                let mut held: HashSet<&'static str> = HashSet::new();
                while let Ok((code, down)) = rx.recv() {
                    let id = input_id(code);
                    if down {
                        if held.insert(code) {
                            // First, so the window knows before the keys the
                            // action types get there.
                            tell(&id, true);
                            actions::button("keyboard", &id, true);
                        } else {
                            // The key is being held: Windows repeats it.
                            actions::repeat(&id);
                        }
                    } else {
                        held.remove(code);
                        tell(&id, false);
                        actions::button("keyboard", &id, false);
                    }
                }
            });
            Mutex::new(tx)
        })
    }

    extern "system" fn hook(code: i32, wparam: usize, lparam: isize) -> isize {
        if code == HC_ACTION && lparam != 0 {
            // SAFETY: for WH_KEYBOARD_LL, lparam points at a KBDLLHOOKSTRUCT.
            let info = unsafe { &*(lparam as *const KbdLlHook) };
            let ours = info.flags & LLKHF_INJECTED != 0 && info.extra_info == SIGNATURE;
            if !ours {
                let extended = info.flags & LLKHF_EXTENDED != 0;
                if let Some(name) = keys::code_for_scan(info.scan_code as u16, extended) {
                    // F13–F21 may really be G-keys (G915 X out of the box).
                    let name = counts_as(name);
                    let changed = remapped().read().map(|r| r.contains(name)).unwrap_or(false);
                    let picking =
                        name == "PrintScreen" && KEYS_PAGE.load(Ordering::Relaxed) && in_front();
                    if changed || picking {
                        let down = wparam == WM_KEYDOWN || wparam == WM_SYSKEYDOWN;
                        if let Ok(q) = queue().lock() {
                            let _ = q.send((name, down));
                        }
                        // Swallowed: the program in front never sees the key.
                        return 1;
                    }
                }
            }
        }
        // SAFETY: passing the event on, as every hook must.
        unsafe { CallNextHookEx(0, code, wparam, lparam) }
    }

    /// Installs the hook once, on its own thread (a hook needs a thread that
    /// keeps reading messages).
    pub fn install() -> Option<String> {
        static INSTALLED: OnceLock<Result<(), String>> = OnceLock::new();
        let result = INSTALLED.get_or_init(|| {
            let (tx, rx) = mpsc::channel();
            let spawned = thread::Builder::new()
                .name("keyboard-hook".into())
                .spawn(move || {
                    // SAFETY: plain Win32 calls; the hook procedure lives for
                    // the whole program.
                    let handle = unsafe {
                        SetWindowsHookExW(
                            WH_KEYBOARD_LL,
                            hook,
                            GetModuleHandleW(std::ptr::null()),
                            0,
                        )
                    };
                    let _ = tx.send(handle != 0);
                    if handle == 0 {
                        return;
                    }
                    // A MSG is 48 bytes on 64-bit Windows; this has room to spare.
                    let mut msg = [0u64; 8];
                    // SAFETY: the buffer is larger than a MSG.
                    while unsafe { GetMessageW(msg.as_mut_ptr().cast(), 0, 0, 0) } > 0 {}
                });
            match spawned.ok().and_then(|_| rx.recv().ok()) {
                Some(true) => Ok(()),
                _ => Err("Couldn't watch the keyboard, so changed keys won't work.".to_string()),
            }
        });
        result.as_ref().err().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f13_to_f21_count_as_gkeys_only_when_on() {
        set_gkey_fkeys(false);
        assert_eq!(counts_as("F13"), "F13");
        set_gkey_fkeys(true);
        assert_eq!(counts_as("F13"), "G1");
        assert_eq!(counts_as("F21"), "G9");
        assert_eq!(counts_as("F22"), "F22");
        assert_eq!(counts_as("KeyA"), "KeyA");
        set_gkey_fkeys(false);
    }
}
