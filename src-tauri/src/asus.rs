//! ASUS ROG Ally / Ally X (and ASUS laptops): fans, temperatures and the
//! performance mode, through the ASUS System Control Interface driver that
//! comes installed on them (the `\\.\ATKACPI` device), the way G-Helper
//! does it (GPL-3.0, like FreeTheInput).
//!
//! The firmware runs the fans; software only reads them and picks a
//! performance mode (or a fan curve). This step only reads.
//!
//! A call is `[method u32][args length u32][args]` sent with
//! DeviceIoControl; the answer is 16 bytes. DSTS reads a value: args are
//! `[device id u32][0 u32]`, and the answer's first u32 minus 0x10000 is
//! the value (0x10000 says "this device id exists").

use serde::Serialize;

/// Read a value ("DSTS").
pub const DSTS: u32 = 0x5354_5344;
/// The performance mode (0 Balanced, 1 Turbo, 2 Silent on the firmware).
pub const PERFORMANCE_MODE: u32 = 0x0012_0075;
pub const CPU_FAN: u32 = 0x0011_0013;
pub const GPU_FAN: u32 = 0x0011_0014;
pub const MID_FAN: u32 = 0x0011_0031;
pub const TEMP_CPU: u32 = 0x0012_0094;
pub const TEMP_GPU: u32 = 0x0012_0097;

/// The bytes of one call.
pub fn call_buffer(method: u32, args: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(8 + args.len());
    b.extend_from_slice(&method.to_le_bytes());
    b.extend_from_slice(&(args.len() as u32).to_le_bytes());
    b.extend_from_slice(args);
    b
}

/// The arguments of a DSTS read.
pub fn dsts_args(device: u32) -> [u8; 8] {
    let mut a = [0u8; 8];
    a[..4].copy_from_slice(&device.to_le_bytes());
    a
}

/// The value in a DSTS answer.
pub fn dsts_value(answer: &[u8]) -> Option<i32> {
    let raw = i32::from_le_bytes(answer.get(..4)?.try_into().ok()?);
    Some(raw.wrapping_sub(0x10000))
}

/// A fan's speed in RPM from its DSTS value (hundreds of RPM in the low
/// 16 bits), or None when there's no such fan.
pub fn fan_rpm(value: i32) -> Option<u32> {
    let fan = (value & 0xFFFF) as u32;
    if fan > 120 || (fan == 0 && value < 0) {
        None
    } else {
        Some(fan * 100)
    }
}

/// A temperature in °C from its DSTS value, or None.
pub fn temp_c(value: i32) -> Option<i32> {
    (1..=120).contains(&value).then_some(value)
}

/// The performance mode's name from its firmware number.
pub fn mode_name(value: i32) -> Option<&'static str> {
    match value {
        0 => Some("Balanced"),
        1 => Some("Turbo"),
        2 => Some("Silent"),
        _ => None,
    }
}

/// What an ASUS device reports.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AsusStatus {
    /// e.g. "ROG Ally X RC72LA".
    pub model: String,
    /// A ROG Ally (model RC7…).
    pub ally: bool,
    pub cpu_fan_rpm: Option<u32>,
    pub gpu_fan_rpm: Option<u32>,
    pub mid_fan_rpm: Option<u32>,
    pub cpu_temp: Option<i32>,
    pub gpu_temp: Option<i32>,
    /// "Balanced", "Turbo" or "Silent", if the firmware says.
    pub mode: Option<String>,
}

/// Reads an ASUS device's fans, temperatures and mode, or None when there's
/// no ASUS System Control Interface (not an ASUS device, or not Windows).
pub fn status() -> Option<AsusStatus> {
    let mut acpi = imp::Acpi::open()?;
    let model = imp::model();
    let mut read = |id: u32| acpi.dsts(id);
    let fans = [read(CPU_FAN), read(GPU_FAN), read(MID_FAN)];
    let temps = [read(TEMP_CPU), read(TEMP_GPU)];
    let mode = read(PERFORMANCE_MODE);
    Some(AsusStatus {
        ally: model.to_ascii_uppercase().contains("RC7"),
        model,
        cpu_fan_rpm: fans[0].and_then(fan_rpm),
        gpu_fan_rpm: fans[1].and_then(fan_rpm),
        mid_fan_rpm: fans[2].and_then(fan_rpm),
        cpu_temp: temps[0].and_then(temp_c),
        gpu_temp: temps[1].and_then(temp_c),
        mode: mode.and_then(mode_name).map(str::to_string),
    })
}

/// Whether this is an ASUS device with the System Control Interface.
pub fn present() -> bool {
    imp::Acpi::open().is_some()
}

/// For the diagnostics report: the raw values.
pub fn report() -> String {
    let Some(mut acpi) = imp::Acpi::open() else {
        return "ASUS System Control Interface: not here (not an ASUS device, or its driver isn't installed)".into();
    };
    let mut out = format!("ASUS System Control Interface: {}", imp::model());
    for (name, id) in [
        ("CPU fan", CPU_FAN),
        ("GPU fan", GPU_FAN),
        ("middle fan", MID_FAN),
        ("CPU temperature", TEMP_CPU),
        ("GPU temperature", TEMP_GPU),
        ("performance mode", PERFORMANCE_MODE),
    ] {
        let v = acpi
            .dsts(id)
            .map_or("no answer".to_string(), |v| format!("{v} ({:#x})", v));
        out.push_str(&format!("\n  {name} ({id:#010x}): {v}"));
    }
    out
}

#[cfg(windows)]
mod imp {
    use super::{call_buffer, dsts_args, dsts_value, DSTS};

    const CONTROL_CODE: u32 = 0x0022_240C;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const INVALID: isize = -1;
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const u8,
            disposition: u32,
            flags: u32,
            template: isize,
        ) -> isize;
        fn DeviceIoControl(
            device: isize,
            code: u32,
            input: *const u8,
            input_len: u32,
            output: *mut u8,
            output_len: u32,
            returned: *mut u32,
            overlapped: *mut u8,
        ) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            key: isize,
            subkey: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut u16,
            len: *mut u32,
        ) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub struct Acpi(isize);

    impl Acpi {
        pub fn open() -> Option<Self> {
            let name = wide(r"\\.\ATKACPI");
            // SAFETY: a plain Win32 call with a NUL-terminated name.
            let h = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    0,
                )
            };
            (h != INVALID && h != 0).then_some(Acpi(h))
        }

        fn call(&mut self, method: u32, args: &[u8]) -> Option<[u8; 16]> {
            let input = call_buffer(method, args);
            let mut out = [0u8; 16];
            let mut got = 0u32;
            // SAFETY: buffers of the sizes passed.
            let ok = unsafe {
                DeviceIoControl(
                    self.0,
                    CONTROL_CODE,
                    input.as_ptr(),
                    input.len() as u32,
                    out.as_mut_ptr(),
                    out.len() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                )
            };
            (ok != 0).then_some(out)
        }

        /// Reads a value.
        pub fn dsts(&mut self, device: u32) -> Option<i32> {
            self.call(DSTS, &dsts_args(device))
                .and_then(|a| dsts_value(&a))
        }
    }

    impl Drop for Acpi {
        fn drop(&mut self) {
            // SAFETY: our own handle, closed once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    /// The computer's model, e.g. "ROG Ally X RC72LA" (from the BIOS).
    pub fn model() -> String {
        let key = wide(r"HARDWARE\DESCRIPTION\System\BIOS");
        let value = wide("SystemProductName");
        let mut buf = [0u16; 256];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: a buffer of the size passed.
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        if r != 0 {
            return String::new();
        }
        let n = (len as usize / 2).min(buf.len());
        String::from_utf16_lossy(&buf[..n])
            .trim_end_matches('\0')
            .trim()
            .to_string()
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Acpi;

    impl Acpi {
        pub fn open() -> Option<Self> {
            None
        }
        pub fn dsts(&mut self, _device: u32) -> Option<i32> {
            None
        }
    }

    pub fn model() -> String {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_is_built_as_g_helper_does() {
        let b = call_buffer(DSTS, &dsts_args(CPU_FAN));
        assert_eq!(
            b,
            vec![0x44, 0x53, 0x54, 0x53, 8, 0, 0, 0, 0x13, 0x00, 0x11, 0x00, 0, 0, 0, 0]
        );
    }

    #[test]
    fn answers_are_read() {
        // 0x10000 + 42: present, 42.
        let mut a = [0u8; 16];
        a[..4].copy_from_slice(&(0x10000 + 42i32).to_le_bytes());
        assert_eq!(dsts_value(&a), Some(42));
        assert_eq!(fan_rpm(42), Some(4200));
        assert_eq!(fan_rpm(0), Some(0));
        // Not there: 0 - 0x10000.
        assert_eq!(fan_rpm(-0x10000), None);
        assert_eq!(fan_rpm(500), None);
        assert_eq!(temp_c(55), Some(55));
        assert_eq!(temp_c(-0x10000), None);
        assert_eq!(mode_name(1), Some("Turbo"));
        assert_eq!(mode_name(-0x10000), None);
    }
}
