//! Sends key presses, mouse clicks and scrolling to the computer, as if they
//! came from a real keyboard or mouse.
//!
//! - Windows: SendInput.
//! - Linux: a virtual input device made through /dev/uinput (works on X11
//!   and Wayland; the udev rule gives the logged-in user access).

use crate::keys::{Key, MouseButton};

/// Marks input sent by FreeTheInput ("FTI!"), so it can be told apart from
/// real key presses (see kbhook.rs).
#[cfg(windows)]
pub const SIGNATURE: usize = 0x4654_4921;

/// Where actions end up. The real one talks to the operating system; tests
/// use a recorder.
pub trait Output: Send {
    fn key(&mut self, key: Key, down: bool) -> Result<(), String>;
    fn button(&mut self, button: MouseButton, down: bool) -> Result<(), String>;
    /// Positive scrolls up.
    fn wheel(&mut self, clicks: i32) -> Result<(), String>;
    fn launch(&mut self, path: &str) -> Result<(), String>;
    /// Gets ready to send input (see `System`).
    fn prepare(&mut self) -> Result<(), String> {
        Ok(())
    }
}

/// The operating system's input.
#[derive(Default)]
pub struct System {
    #[cfg(target_os = "linux")]
    uinput: Option<linux::Uinput>,
}

impl Output for System {
    /// On Linux this creates the virtual device, which takes a moment to be
    /// noticed, so it's done ahead of time.
    fn prepare(&mut self) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        {
            if self.uinput.is_none() {
                self.uinput = Some(linux::Uinput::create()?);
            }
        }
        Ok(())
    }

    fn key(&mut self, key: Key, down: bool) -> Result<(), String> {
        #[cfg(windows)]
        {
            windows::key(key, down)
        }
        #[cfg(target_os = "linux")]
        {
            self.prepare()?;
            match &mut self.uinput {
                Some(u) => u.key(key.evdev, down),
                None => Ok(()),
            }
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = (key, down);
            Err("Sending keys isn't supported on this system.".into())
        }
    }

    fn button(&mut self, button: MouseButton, down: bool) -> Result<(), String> {
        #[cfg(windows)]
        {
            windows::button(button, down)
        }
        #[cfg(target_os = "linux")]
        {
            self.prepare()?;
            match &mut self.uinput {
                Some(u) => u.key(button.evdev(), down),
                None => Ok(()),
            }
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = (button, down);
            Err("Sending clicks isn't supported on this system.".into())
        }
    }

    fn wheel(&mut self, clicks: i32) -> Result<(), String> {
        #[cfg(windows)]
        {
            windows::wheel(clicks)
        }
        #[cfg(target_os = "linux")]
        {
            self.prepare()?;
            match &mut self.uinput {
                Some(u) => u.wheel(clicks),
                None => Ok(()),
            }
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = clicks;
            Err("Scrolling isn't supported on this system.".into())
        }
    }

    fn launch(&mut self, path: &str) -> Result<(), String> {
        launch(path)
    }
}

/// Opens a program, file or web address.
pub fn launch(path: &str) -> Result<(), String> {
    let path = path.trim();
    if path.is_empty() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // "start" opens programs, documents and links alike.
        std::process::Command::new("cmd")
            .args(["/C", "start", "", path])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("couldn't open {path} ({e})"))
    }
    #[cfg(not(windows))]
    {
        let direct = std::process::Command::new(path).spawn();
        if direct.is_ok() {
            return Ok(());
        }
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("couldn't open {path} ({e})"))
    }
}

#[cfg(windows)]
mod windows {
    use super::{Key, MouseButton, SIGNATURE};

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_SCANCODE: u32 = 0x0008;
    /// MapVirtualKey: virtual key to scan code, with 0xE0 for extended keys.
    const MAPVK_VK_TO_VSC_EX: u32 = 4;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    const MOUSEEVENTF_XDOWN: u32 = 0x0080;
    const MOUSEEVENTF_XUP: u32 = 0x0100;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const WHEEL_DELTA: i32 = 120;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        vk: u16,
        scan: u16,
        flags: u32,
        time: u32,
        extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        flags: u32,
        time: u32,
        extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union InputData {
        mouse: MouseInput,
        keyboard: KeybdInput,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        kind: u32,
        data: InputData,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
        fn MapVirtualKeyW(code: u32, map_type: u32) -> u32;
    }

    fn send(input: Input) -> Result<(), String> {
        // SAFETY: one fully initialised INPUT, with its real size.
        let sent = unsafe { SendInput(1, &input, std::mem::size_of::<Input>() as i32) };
        if sent == 1 {
            Ok(())
        } else {
            Err(
                "Windows blocked the input (is the focused window running as administrator?)"
                    .into(),
            )
        }
    }

    /// Media and volume keys work by their virtual-key code; games ignore them.
    fn is_media(vk: u16) -> bool {
        (0xA6..=0xB7).contains(&vk)
    }

    pub fn key(key: Key, down: bool) -> Result<(), String> {
        // SAFETY: a plain lookup with no pointers.
        let scan = unsafe { MapVirtualKeyW(key.vk as u32, MAPVK_VK_TO_VSC_EX) };
        let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
        let (vk, scan_code) = if scan != 0 && !is_media(key.vk) {
            // Sent as the key's scan code, like a real keyboard: most games
            // read scan codes and ignore keys sent only by name.
            flags |= KEYEVENTF_SCANCODE;
            if scan & 0xFF00 == 0xE000 || key.extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            (0, (scan & 0xFF) as u16)
        } else {
            if key.extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            (key.vk, (scan & 0xFF) as u16)
        };
        send(Input {
            kind: INPUT_KEYBOARD,
            data: InputData {
                keyboard: KeybdInput {
                    vk,
                    scan: scan_code,
                    flags,
                    time: 0,
                    extra_info: SIGNATURE,
                },
            },
        })
    }

    fn mouse(flags: u32, mouse_data: u32) -> Result<(), String> {
        send(Input {
            kind: INPUT_MOUSE,
            data: InputData {
                mouse: MouseInput {
                    dx: 0,
                    dy: 0,
                    mouse_data,
                    flags,
                    time: 0,
                    extra_info: SIGNATURE,
                },
            },
        })
    }

    pub fn button(button: MouseButton, down: bool) -> Result<(), String> {
        let (flags, data) = match (button, down) {
            (MouseButton::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0),
            (MouseButton::Left, false) => (MOUSEEVENTF_LEFTUP, 0),
            (MouseButton::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
            (MouseButton::Right, false) => (MOUSEEVENTF_RIGHTUP, 0),
            (MouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
            (MouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0),
            (MouseButton::Back, true) => (MOUSEEVENTF_XDOWN, 1),
            (MouseButton::Back, false) => (MOUSEEVENTF_XUP, 1),
            (MouseButton::Forward, true) => (MOUSEEVENTF_XDOWN, 2),
            (MouseButton::Forward, false) => (MOUSEEVENTF_XUP, 2),
        };
        mouse(flags, data)
    }

    pub fn wheel(clicks: i32) -> Result<(), String> {
        mouse(MOUSEEVENTF_WHEEL, (clicks * WHEEL_DELTA) as u32)
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::fs::{File, OpenOptions};
    use std::io::Write;
    use std::os::raw::{c_int, c_ulong};
    use std::os::unix::io::AsRawFd;
    use std::time::Duration;

    use crate::keys;

    const EV_SYN: u16 = 0;
    const EV_KEY: u16 = 1;
    const EV_REL: u16 = 2;
    const SYN_REPORT: u16 = 0;
    const REL_X: u16 = 0;
    const REL_Y: u16 = 1;
    const REL_WHEEL: u16 = 8;

    // ioctl numbers from <linux/uinput.h>.
    const UI_SET_EVBIT: c_ulong = 0x4004_5564;
    const UI_SET_KEYBIT: c_ulong = 0x4004_5565;
    const UI_SET_RELBIT: c_ulong = 0x4004_5566;
    const UI_DEV_SETUP: c_ulong = 0x405C_5503;
    const UI_DEV_CREATE: c_ulong = 0x5501;
    const UI_DEV_DESTROY: c_ulong = 0x5502;
    const BUS_VIRTUAL: u16 = 0x06;

    extern "C" {
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    }

    #[repr(C)]
    struct InputId {
        bustype: u16,
        vendor: u16,
        product: u16,
        version: u16,
    }

    #[repr(C)]
    struct UinputSetup {
        id: InputId,
        name: [u8; 80],
        ff_effects_max: u32,
    }

    pub struct Uinput {
        file: File,
    }

    fn check(what: &str, result: c_int) -> Result<(), String> {
        if result < 0 {
            Err(format!(
                "couldn't set up the virtual keyboard ({what}: {})",
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(())
        }
    }

    impl Uinput {
        pub fn create() -> Result<Uinput, String> {
            let file = OpenOptions::new()
                .write(true)
                .open("/dev/uinput")
                .map_err(|e| {
                    format!(
                        "can't send keys: no access to /dev/uinput ({e}). Install the FreeTheInput udev rule (see README), then log out and back in."
                    )
                })?;
            let fd = file.as_raw_fd();
            let mut name = [0u8; 80];
            let label = b"FreeTheInput virtual input";
            name[..label.len()].copy_from_slice(label);
            let setup = UinputSetup {
                id: InputId {
                    bustype: BUS_VIRTUAL,
                    vendor: 0x1209,
                    product: 0x0F71,
                    version: 1,
                },
                name,
                ff_effects_max: 0,
            };
            // SAFETY: ioctls on a file we own, with the argument types
            // <linux/uinput.h> defines for each request.
            unsafe {
                check("keys", ioctl(fd, UI_SET_EVBIT, EV_KEY as c_int))?;
                for code in keys::all_evdev_keys() {
                    check("key", ioctl(fd, UI_SET_KEYBIT, code as c_int))?;
                }
                for code in 0x110..=0x114 {
                    check("button", ioctl(fd, UI_SET_KEYBIT, code as c_int))?;
                }
                check("motion", ioctl(fd, UI_SET_EVBIT, EV_REL as c_int))?;
                for code in [REL_X, REL_Y, REL_WHEEL] {
                    check("axis", ioctl(fd, UI_SET_RELBIT, code as c_int))?;
                }
                check(
                    "setup",
                    ioctl(fd, UI_DEV_SETUP, &setup as *const UinputSetup),
                )?;
                check("create", ioctl(fd, UI_DEV_CREATE))?;
            }
            // Give the desktop a moment to notice the new device, or the
            // first key presses are lost.
            std::thread::sleep(Duration::from_millis(250));
            Ok(Uinput { file })
        }

        fn event(&mut self, kind: u16, code: u16, value: i32) -> Result<(), String> {
            // struct input_event on 64-bit Linux: a 16-byte timestamp (the
            // kernel fills it in), then type, code and value.
            let mut buf = [0u8; 24];
            buf[16..18].copy_from_slice(&kind.to_ne_bytes());
            buf[18..20].copy_from_slice(&code.to_ne_bytes());
            buf[20..24].copy_from_slice(&value.to_ne_bytes());
            self.file
                .write_all(&buf)
                .map_err(|e| format!("couldn't send input ({e})"))
        }

        fn sync(&mut self) -> Result<(), String> {
            self.event(EV_SYN, SYN_REPORT, 0)
        }

        pub fn key(&mut self, code: u16, down: bool) -> Result<(), String> {
            self.event(EV_KEY, code, down as i32)?;
            self.sync()
        }

        pub fn wheel(&mut self, clicks: i32) -> Result<(), String> {
            self.event(EV_REL, REL_WHEEL, clicks)?;
            self.sync()
        }
    }

    impl Drop for Uinput {
        fn drop(&mut self) {
            // SAFETY: as above; the device goes away with the file anyway.
            unsafe {
                ioctl(self.file.as_raw_fd(), UI_DEV_DESTROY);
            }
        }
    }
}
