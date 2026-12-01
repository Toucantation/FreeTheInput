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
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{OnceLock, RwLock};

/// Told about every physical key press and release (KeyboardEvent.code,
/// down) while watching is on: used for reactive lighting.
pub type KeyListener = Box<dyn Fn(&'static str, bool) + Send + Sync>;

static LISTENER: OnceLock<KeyListener> = OnceLock::new();
static WATCHING: AtomicBool = AtomicBool::new(false);
/// Key events the hook has seen, and how many went to the listener (for
/// the diagnostics).
static HOOK_EVENTS: AtomicUsize = AtomicUsize::new(0);
static HEARD: AtomicUsize = AtomicUsize::new(0);

/// Whether keys are being watched, how many key events the hook has seen,
/// and how many reached the listener (for the diagnostics).
pub fn watch_status() -> String {
    format!(
        "watching keys: {}; hook saw {} key events; {} went to reactive lighting",
        if WATCHING.load(Ordering::SeqCst) {
            "yes"
        } else {
            "no"
        },
        HOOK_EVENTS.load(Ordering::SeqCst),
        HEARD.load(Ordering::SeqCst)
    )
}

/// Sets who hears about key presses (once, at start-up).
pub fn set_key_listener(listener: KeyListener) {
    let _ = LISTENER.set(listener);
}

/// Starts or stops telling the listener about key presses. Returns a note
/// when that isn't possible here.
pub fn watch_keys(on: bool) -> Option<String> {
    WATCHING.store(on, Ordering::SeqCst);
    if !on {
        return None;
    }
    #[cfg(windows)]
    {
        win::install()
    }
    #[cfg(not(windows))]
    {
        Some("Reactive lighting needs Windows for now.".into())
    }
}

/// Whether key presses can be watched on this system.
pub fn can_watch_keys() -> bool {
    cfg!(windows)
}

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

/// The id the action engine uses for a keyboard key.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn input_id(code: &str) -> String {
    format!("kbd:{code}")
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

    use super::{counts_as, input_id, remapped, HEARD, HOOK_EVENTS, LISTENER, WATCHING};
    use crate::actions;
    use crate::inject::SIGNATURE;
    use crate::keys;
    use std::sync::atomic::Ordering;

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
        fn GetMessageW(msg: *mut c_void, hwnd: isize, min: u32, max: u32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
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
                            actions::button("keyboard", &id, true);
                        } else {
                            // The key is being held: Windows repeats it.
                            actions::repeat(&id);
                        }
                    } else {
                        held.remove(code);
                        actions::button("keyboard", &id, false);
                    }
                }
            });
            Mutex::new(tx)
        })
    }

    /// Key events for the key listener (reactive lighting), on their own
    /// worker so the hook answers Windows quickly.
    fn watch_queue() -> &'static Mutex<Sender<(&'static str, bool)>> {
        static Q: OnceLock<Mutex<Sender<(&'static str, bool)>>> = OnceLock::new();
        Q.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<(&'static str, bool)>();
            thread::spawn(move || {
                while let Ok((code, down)) = rx.recv() {
                    if let Some(listener) = LISTENER.get() {
                        HEARD.fetch_add(1, Ordering::Relaxed);
                        listener(code, down);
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
            HOOK_EVENTS.fetch_add(1, Ordering::Relaxed);
            let ours = info.flags & LLKHF_INJECTED != 0 && info.extra_info == SIGNATURE;
            if !ours {
                let extended = info.flags & LLKHF_EXTENDED != 0;
                if let Some(name) = keys::code_for_scan(info.scan_code as u16, extended) {
                    if WATCHING.load(Ordering::Relaxed) {
                        let down = wparam == WM_KEYDOWN || wparam == WM_SYSKEYDOWN;
                        if let Ok(q) = watch_queue().lock() {
                            let _ = q.send((name, down));
                        }
                    }
                    // F13–F21 may really be G-keys (G915 X out of the box).
                    let name = counts_as(name);
                    let changed = remapped().read().map(|r| r.contains(name)).unwrap_or(false);
                    if changed {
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
