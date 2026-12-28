//! Changes what mouse buttons do on any mouse (Map Keybinds → Mouse), the
//! way kbhook.rs does for keys.
//!
//! Windows: a low-level mouse hook sees every button press. The right
//! button, the wheel click and the two side buttons (back, forward) reach
//! Windows the same way on every mouse, so a profile can change them on any
//! brand. A changed one is swallowed and handed to the action engine
//! (actions.rs); everything else goes through untouched. The left button is
//! never taken, so you can always click. Clicks FreeTheInput sends itself
//! are recognised by their signature and let through.
//!
//! Buttons a controlled Logitech mouse hands to FreeTheInput directly
//! (logitech.rs) never reach Windows as clicks, so they aren't handled
//! twice. Other buttons (a mouse's extra ones beyond these five) need
//! support for that mouse.
//!
//! Linux: not yet.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

/// The buttons any mouse's changes can be made to, by profile id.
pub const ANY_MOUSE: [&str; 4] = ["right", "middle", "side_back", "side_front"];

/// Buttons (profile ids) the active profile changes.
fn remapped() -> &'static RwLock<HashSet<String>> {
    static R: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();
    R.get_or_init(|| RwLock::new(HashSet::new()))
}

/// Whether Map Keybinds → Mouse is open.
static PICKING: AtomicBool = AtomicBool::new(false);

type OnButton = Box<dyn Fn(&str, bool) + Send + Sync>;
static ON_BUTTON: OnceLock<OnButton> = OnceLock::new();

/// Told when a button is pressed or let go while picking (see [`set_picking`]).
pub fn set_on_button(f: OnButton) {
    let _ = ON_BUTTON.set(f);
}

/// While on, and FreeTheInput is the window in front, the buttons any mouse
/// has (not the left) only pick themselves in Map Keybinds. What they're
/// set to, or what Windows does with them (Back, automatic scrolling, a
/// menu), would get in the way there, such as by stopping the wheel.
pub fn set_picking(on: bool) {
    PICKING.store(on, Ordering::SeqCst);
    #[cfg(windows)]
    if on {
        let _ = win::install();
    }
}

/// Whether a button pressed now only picks itself.
pub fn picking() -> bool {
    PICKING.load(Ordering::Relaxed) && in_front()
}

/// Whether the window in front is FreeTheInput's.
fn in_front() -> bool {
    #[cfg(windows)]
    {
        win::front_process() == std::process::id()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Which button a Windows mouse message is, and whether it's going down:
/// (message, the high word of mouseData for the side buttons).
#[cfg_attr(not(windows), allow(dead_code))]
fn button_of(message: usize, x_button: u16) -> Option<(&'static str, bool)> {
    const WM_RBUTTONDOWN: usize = 0x0204;
    const WM_RBUTTONUP: usize = 0x0205;
    const WM_MBUTTONDOWN: usize = 0x0207;
    const WM_MBUTTONUP: usize = 0x0208;
    const WM_XBUTTONDOWN: usize = 0x020B;
    const WM_XBUTTONUP: usize = 0x020C;
    let side = || match x_button {
        1 => Some("side_back"),
        2 => Some("side_front"),
        _ => None,
    };
    Some(match message {
        WM_RBUTTONDOWN => ("right", true),
        WM_RBUTTONUP => ("right", false),
        WM_MBUTTONDOWN => ("middle", true),
        WM_MBUTTONUP => ("middle", false),
        WM_XBUTTONDOWN => (side()?, true),
        WM_XBUTTONUP => (side()?, false),
        _ => return None,
    })
}

/// Uses the mouse buttons of a newly applied profile (only those any mouse
/// has; see ANY_MOUSE). Returns a note for the "Last sent" log when changed
/// buttons can't work here.
pub fn set_remapped(ids: HashSet<String>) -> Option<String> {
    let ids: HashSet<String> = ids
        .into_iter()
        .filter(|id| ANY_MOUSE.contains(&id.as_str()))
        .collect();
    let any = !ids.is_empty();
    if let Ok(mut r) = remapped().write() {
        *r = ids;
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
        Some("Changed mouse buttons on other mice only work on Windows for now.".into())
    }
}

#[cfg(windows)]
mod win {
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Mutex, OnceLock};
    use std::thread;

    use super::{button_of, picking, remapped, ON_BUTTON};
    use crate::actions;
    use crate::inject::SIGNATURE;

    const WH_MOUSE_LL: i32 = 14;
    const HC_ACTION: i32 = 0;
    const LLMHF_INJECTED: u32 = 0x01;

    #[repr(C)]
    #[allow(dead_code)]
    struct MsLlHook {
        x: i32,
        y: i32,
        mouse_data: u32,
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

    /// The process whose window is in front (0: none).
    pub fn front_process() -> u32 {
        let mut process = 0;
        // SAFETY: plain Win32 calls; a null window leaves process at 0.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
        process
    }

    /// Button events for the worker thread: (id, down). The hook itself must
    /// answer Windows quickly, so the actions run elsewhere, in order.
    fn queue() -> &'static Mutex<Sender<(&'static str, bool)>> {
        static Q: OnceLock<Mutex<Sender<(&'static str, bool)>>> = OnceLock::new();
        Q.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<(&'static str, bool)>();
            thread::spawn(move || {
                let mut held: HashSet<&'static str> = HashSet::new();
                // Pressed while picking: their release does nothing either.
                let mut picked: HashSet<&'static str> = HashSet::new();
                while let Ok((id, down)) = rx.recv() {
                    // A press is one down and one up, whatever Windows sends.
                    if down && !held.insert(id) {
                        continue;
                    }
                    if !down && !held.remove(id) {
                        continue;
                    }
                    if if down { picking() } else { picked.contains(id) } {
                        if down {
                            picked.insert(id);
                        } else {
                            picked.remove(id);
                        }
                        if let Some(f) = ON_BUTTON.get() {
                            f(id, down);
                        }
                        continue;
                    }
                    actions::button("mouse", id, down);
                }
            });
            Mutex::new(tx)
        })
    }

    /// Buttons whose press was swallowed and are still down.
    fn taken() -> &'static Mutex<HashSet<&'static str>> {
        static T: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
        T.get_or_init(Mutex::default)
    }

    extern "system" fn hook(code: i32, wparam: usize, lparam: isize) -> isize {
        if code == HC_ACTION && lparam != 0 {
            // SAFETY: for WH_MOUSE_LL, lparam points at an MSLLHOOKSTRUCT.
            let info = unsafe { &*(lparam as *const MsLlHook) };
            let ours = info.flags & LLMHF_INJECTED != 0 && info.extra_info == SIGNATURE;
            if !ours {
                if let Some((id, down)) = button_of(wparam, (info.mouse_data >> 16) as u16) {
                    let changed = remapped().read().map(|r| r.contains(id)).unwrap_or(false);
                    // A press and its release go the same way, whichever
                    // window is in front by then.
                    let ours_now = if down {
                        let take = changed || picking();
                        if let Ok(mut t) = taken().lock() {
                            if take {
                                t.insert(id);
                            } else {
                                t.remove(id);
                            }
                        }
                        take
                    } else {
                        taken().lock().is_ok_and(|mut t| t.remove(id))
                    };
                    if ours_now {
                        if let Ok(q) = queue().lock() {
                            let _ = q.send((id, down));
                        }
                        // Swallowed: the program in front never sees it.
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
                .name("mouse-hook".into())
                .spawn(move || {
                    // SAFETY: plain Win32 calls; the hook procedure lives for
                    // the whole program.
                    let handle = unsafe {
                        SetWindowsHookExW(WH_MOUSE_LL, hook, GetModuleHandleW(std::ptr::null()), 0)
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
                _ => Err(
                    "Couldn't watch the mouse, so changed buttons on other mice won't work."
                        .to_string(),
                ),
            }
        });
        result.as_ref().err().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_messages_are_buttons() {
        assert_eq!(button_of(0x0204, 0), Some(("right", true)));
        assert_eq!(button_of(0x0208, 0), Some(("middle", false)));
        assert_eq!(button_of(0x020B, 1), Some(("side_back", true)));
        assert_eq!(button_of(0x020C, 2), Some(("side_front", false)));
        // Left button and moves: never.
        assert_eq!(button_of(0x0201, 0), None);
        assert_eq!(button_of(0x0200, 0), None);
        assert_eq!(button_of(0x020B, 3), None);
    }

    #[test]
    fn only_buttons_every_mouse_has() {
        // Not on Windows, the note says so; on Windows it installs the hook.
        let note = set_remapped(
            ["left", "g6", "side_back"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        );
        assert_eq!(
            remapped()
                .read()
                .unwrap()
                .iter()
                .cloned()
                .collect::<Vec<_>>(),
            vec!["side_back".to_string()]
        );
        assert_eq!(note.is_some(), !cfg!(windows));
        assert_eq!(set_remapped(["left".into()].into_iter().collect()), None);
    }
}
