//! Listing HID devices without bothering them.
//!
//! On Windows, hidapi's `refresh_devices` opens every HID device and asks it
//! for its serial number, maker and name, which are USB requests the device
//! has to answer. Corsair's fan and lighting controllers (Commander Core and
//! the like) are run by other software, such as HYTE Nexus or iCUE, in
//! several steps per reading, and requests from a second program in between
//! can upset them. So:
//! - whether something was plugged in or unplugged is read from Windows' own
//!   list of device paths (`present`), which no device is asked for;
//! - details are asked for with `refresh`, which leaves those controllers out.

use std::collections::BTreeSet;
use std::sync::Mutex;

use hidapi::{HidApi, HidResult};

const CORSAIR: u16 = 0x1B1C;

/// Corsair's fan, pump, lighting and power supply controllers, which
/// FreeTheInput has nothing to do with. Its keyboards, mice and headsets use
/// other product ids.
#[cfg_attr(not(windows), allow(dead_code))]
fn left_alone(vendor_id: u16, product_id: u16) -> bool {
    vendor_id == CORSAIR && matches!(product_id >> 8, 0x0C | 0x1C)
}

/// The vendor and product ids in a Windows HID path, when it has them:
/// `\\?\hid#vid_1b1c&pid_0c2a&mi_00#…`, or over Bluetooth
/// `\\?\hid#{…}_dev_vid&02046d_pid&b35b_…`, where the vendor id comes after
/// two digits saying who gave it out.
#[cfg_attr(not(windows), allow(dead_code))]
fn ids_in_path(path: &str) -> Option<(u16, u16)> {
    let path = path.to_ascii_lowercase();
    let hex = |key: &str| {
        let rest = &path[path.find(key)? + key.len()..];
        let digits = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
        // The last four digits are the id.
        let start = digits.checked_sub(4)?;
        u16::from_str_radix(&rest[start..digits], 16).ok()
    };
    let vendor = hex("vid_").or_else(|| hex("vid&"))?;
    let product = hex("pid_").or_else(|| hex("pid&"))?;
    Some((vendor, product))
}

/// Which vendor and product ids to ask for details, when a device that's to
/// be left alone is connected. `None`: there's none, so ask everything.
/// `ids` finds the ids of a path that doesn't say them.
#[cfg_attr(not(windows), allow(dead_code))]
fn to_ask(
    paths: &BTreeSet<String>,
    ids: impl Fn(&str) -> Option<(u16, u16)>,
) -> Option<BTreeSet<(u16, u16)>> {
    let mut any_left_alone = false;
    let mut out = BTreeSet::new();
    for path in paths {
        let Some((vendor, product)) = ids_in_path(path).or_else(|| ids(path)) else {
            continue;
        };
        if left_alone(vendor, product) {
            any_left_alone = true;
        } else if vendor != 0 && product != 0 {
            // (To hidapi, 0 means "any", which would ask them all.)
            out.insert((vendor, product));
        }
    }
    any_left_alone.then_some(out)
}

/// What was connected when the list was last read. (There's one `HidApi` for
/// the whole program, so one list.)
static LISTED: Mutex<Option<BTreeSet<String>>> = Mutex::new(None);

fn listed() -> std::sync::MutexGuard<'static, Option<BTreeSet<String>>> {
    LISTED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads the device list again, leaving Corsair's controllers out.
pub fn refresh(api: &mut HidApi) -> HidResult<()> {
    // Taken first: something plugged in meanwhile counts as a change.
    let now = present();
    *listed() = None;
    list(api, now.as_ref())?;
    *listed() = now;
    Ok(())
}

/// Reads the device list again only if something was plugged in or unplugged
/// since the last time (always, where the system can't say).
pub fn refresh_if_changed(api: &mut HidApi) -> HidResult<()> {
    let now = present();
    if now.is_some() && now == *listed() {
        return Ok(());
    }
    refresh(api)
}

#[cfg_attr(not(windows), allow(unused_variables))]
fn list(api: &mut HidApi, paths: Option<&BTreeSet<String>>) -> HidResult<()> {
    #[cfg(windows)]
    if let Some(ask) = paths.and_then(|p| to_ask(p, windows::ids_of)) {
        api.reset_devices()?;
        for (vendor, product) in ask {
            // One that was just unplugged isn't a reason to lose the rest.
            let _ = api.add_devices(vendor, product);
        }
        return Ok(());
    }
    api.refresh_devices()
}

/// The paths of the HID devices that are connected, without opening or
/// asking any of them. `None` where the system doesn't have such a list.
pub fn present() -> Option<BTreeSet<String>> {
    #[cfg(windows)]
    {
        windows::paths()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
mod windows {
    use std::collections::BTreeSet;
    use std::ffi::c_void;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    /// HIDD_ATTRIBUTES
    #[repr(C)]
    struct Attributes {
        size: u32,
        vendor_id: u16,
        product_id: u16,
        version: u16,
    }

    /// GUID_DEVINTERFACE_HID
    const HID: Guid = Guid {
        data1: 0x4D1E_55B2,
        data2: 0xF16F,
        data3: 0x11CF,
        data4: [0x88, 0xCB, 0x00, 0x11, 0x11, 0x00, 0x00, 0x30],
    };
    const CR_SUCCESS: u32 = 0;
    const CR_BUFFER_SMALL: u32 = 0x1A;
    const PRESENT: u32 = 0;
    const SHARE_READ_WRITE: u32 = 3;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE: isize = -1;

    #[link(name = "cfgmgr32")]
    extern "system" {
        fn CM_Get_Device_Interface_List_SizeW(
            len: *mut u32,
            class: *const Guid,
            device: *const u16,
            flags: u32,
        ) -> u32;
        fn CM_Get_Device_Interface_ListW(
            class: *const Guid,
            device: *const u16,
            buffer: *mut u16,
            len: u32,
            flags: u32,
        ) -> u32;
    }

    #[link(name = "hid")]
    extern "system" {
        fn HidD_GetAttributes(device: isize, attributes: *mut Attributes) -> u8;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const c_void,
            creation: u32,
            flags: u32,
            template: isize,
        ) -> isize;
        fn CloseHandle(handle: isize) -> i32;
    }

    pub fn paths() -> Option<BTreeSet<String>> {
        // Again when something was plugged in between the two calls.
        for _ in 0..4 {
            let mut len = 0u32;
            // SAFETY: both pointers are to live values; no device filter.
            let got = unsafe {
                CM_Get_Device_Interface_List_SizeW(&mut len, &HID, std::ptr::null(), PRESENT)
            };
            if got != CR_SUCCESS {
                return None;
            }
            let mut buffer = vec![0u16; len as usize];
            // SAFETY: the buffer holds `len` characters.
            let got = unsafe {
                CM_Get_Device_Interface_ListW(
                    &HID,
                    std::ptr::null(),
                    buffer.as_mut_ptr(),
                    len,
                    PRESENT,
                )
            };
            match got {
                CR_SUCCESS => {
                    return Some(
                        buffer
                            .split(|c| *c == 0)
                            .filter(|p| !p.is_empty())
                            .map(String::from_utf16_lossy)
                            .collect(),
                    )
                }
                CR_BUFFER_SMALL => continue,
                _ => return None,
            }
        }
        None
    }

    /// The ids of a device whose path doesn't say them (a laptop's own
    /// keyboard, say). Windows already knows them; the device isn't asked.
    pub fn ids_of(path: &str) -> Option<(u16, u16)> {
        let name: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `name` ends in a 0; no access is asked for, as hidapi does.
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                0,
                SHARE_READ_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                0,
            )
        };
        if handle == INVALID_HANDLE {
            return None;
        }
        let mut a = Attributes {
            size: std::mem::size_of::<Attributes>() as u32,
            vendor_id: 0,
            product_id: 0,
            version: 0,
        };
        // SAFETY: an open handle and a correctly sized HIDD_ATTRIBUTES.
        let ok = unsafe { HidD_GetAttributes(handle, &mut a) } != 0;
        // SAFETY: opened above, closed once.
        unsafe { CloseHandle(handle) };
        ok.then_some((a.vendor_id, a.product_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMANDER: &str =
        r"\\?\HID#VID_1B1C&PID_0C2A&MI_00#8&1c2d3e4f&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
    const CORSAIR_KEYBOARD: &str =
        r"\\?\HID#VID_1B1C&PID_1B2D&MI_00#8&2c2d3e4f&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
    const G915: &str = r"\\?\HID#VID_046D&PID_C547&MI_02&Col01#9&aabbccd&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
    const BLUETOOTH: &str = r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02046d_PID&b35b_REV&0014_c0ffee#a&1&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
    const LAPTOP_KEYBOARD: &str =
        r"\\?\HID#ConvertedDevice&Col01#5&1&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";

    fn paths(p: &[&str]) -> BTreeSet<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn ids_are_read_from_paths() {
        assert_eq!(ids_in_path(COMMANDER), Some((0x1B1C, 0x0C2A)));
        assert_eq!(ids_in_path(G915), Some((0x046D, 0xC547)));
        assert_eq!(ids_in_path(BLUETOOTH), Some((0x046D, 0xB35B)));
        assert_eq!(ids_in_path(LAPTOP_KEYBOARD), None);
        assert_eq!(ids_in_path("vid_1&pid_2"), None);
        assert_eq!(ids_in_path(""), None);
    }

    #[test]
    fn only_corsair_controllers_are_left_alone() {
        // Commander Core XT, Commander Core, iCUE LINK hub, Commander PRO,
        // Lighting Node CORE, a power supply.
        for pid in [0x0C2A, 0x0C1C, 0x0C3F, 0x0C10, 0x1C1A, 0x1C08] {
            assert!(left_alone(CORSAIR, pid), "{pid:04x}");
        }
        // Keyboards, mice and a headset.
        for pid in [0x1B2D, 0x1B2E, 0x1B5E, 0x2B10, 0x0A14] {
            assert!(!left_alone(CORSAIR, pid), "{pid:04x}");
        }
        assert!(!left_alone(0x046D, 0x0C2A));
    }

    #[test]
    fn everything_but_the_controllers_is_asked() {
        // Another program's fan controller is connected.
        let all = paths(&[
            COMMANDER,
            CORSAIR_KEYBOARD,
            G915,
            BLUETOOTH,
            LAPTOP_KEYBOARD,
        ]);
        let ask = to_ask(&all, |_| Some((0x045E, 0x0001))).unwrap();
        let want = [
            (0x045E, 0x0001),
            (0x046D, 0xB35B),
            (0x046D, 0xC547),
            (CORSAIR, 0x1B2D),
        ];
        assert_eq!(ask, want.into_iter().collect());
        // None is: nothing special to do.
        assert_eq!(to_ask(&paths(&[CORSAIR_KEYBOARD, G915]), |_| None), None);
    }

    #[test]
    fn ids_that_mean_any_are_never_asked_for() {
        let all = paths(&[COMMANDER, LAPTOP_KEYBOARD]);
        for odd in [(0, 0), (CORSAIR, 0), (0, 0x0C2A)] {
            assert!(to_ask(&all, |_| Some(odd)).unwrap().is_empty());
        }
    }
}
