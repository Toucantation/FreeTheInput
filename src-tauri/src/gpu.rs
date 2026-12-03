//! The graphics card's temperature, for fans that follow it (Fans &
//! Lighting). NVIDIA cards are read through NVML (nvml.dll, which comes
//! with NVIDIA's driver), so nothing extra is installed.

use serde::Serialize;

/// The hottest graphics card.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuTemp {
    pub name: String,
    pub celsius: f32,
}

/// Reads the temperature of every NVIDIA card and returns the hottest.
pub fn read() -> Result<GpuTemp, String> {
    let all = imp::read_all()?;
    hottest(all).ok_or_else(|| "No NVIDIA graphics card found.".to_string())
}

fn hottest(all: Vec<GpuTemp>) -> Option<GpuTemp> {
    all.into_iter()
        .max_by(|a, b| a.celsius.total_cmp(&b.celsius))
}

#[cfg(windows)]
mod imp {
    use super::GpuTemp;
    use std::ffi::c_void;
    use std::sync::OnceLock;

    type Handle = *mut c_void;
    type InitFn = unsafe extern "C" fn() -> i32;
    type CountFn = unsafe extern "C" fn(*mut u32) -> i32;
    type HandleFn = unsafe extern "C" fn(u32, *mut Handle) -> i32;
    type TempFn = unsafe extern "C" fn(Handle, u32, *mut u32) -> i32;
    type NameFn = unsafe extern "C" fn(Handle, *mut u8, u32) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    /// The NVML functions used.
    struct Nvml {
        count: CountFn,
        handle: HandleFn,
        temp: TempFn,
        name: NameFn,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Loads nvml.dll and starts NVML, once.
    fn nvml() -> Result<&'static Nvml, String> {
        static N: OnceLock<Result<Nvml, String>> = OnceLock::new();
        N.get_or_init(|| unsafe { load() })
            .as_ref()
            .map_err(|e| e.clone())
    }

    unsafe fn load() -> Result<Nvml, String> {
        // System32 (newer drivers), then NVIDIA's own folder (older ones).
        let mut module = LoadLibraryW(wide("nvml.dll").as_ptr());
        if module.is_null() {
            module = LoadLibraryW(
                wide("C:\\Program Files\\NVIDIA Corporation\\NVSMI\\nvml.dll").as_ptr(),
            );
        }
        if module.is_null() {
            return Err("No NVIDIA graphics driver found (nvml.dll).".into());
        }
        let get = |name: &[u8]| {
            let p = GetProcAddress(module, name.as_ptr());
            if p.is_null() {
                Err(format!(
                    "The NVIDIA driver is missing {}.",
                    String::from_utf8_lossy(&name[..name.len() - 1])
                ))
            } else {
                Ok(p)
            }
        };
        let init = std::mem::transmute::<*mut c_void, InitFn>(get(b"nvmlInit_v2\0")?);
        let n = Nvml {
            count: std::mem::transmute::<*mut c_void, CountFn>(get(b"nvmlDeviceGetCount_v2\0")?),
            handle: std::mem::transmute::<*mut c_void, HandleFn>(get(
                b"nvmlDeviceGetHandleByIndex_v2\0",
            )?),
            temp: std::mem::transmute::<*mut c_void, TempFn>(get(b"nvmlDeviceGetTemperature\0")?),
            name: std::mem::transmute::<*mut c_void, NameFn>(get(b"nvmlDeviceGetName\0")?),
        };
        let r = init();
        if r != 0 {
            return Err(format!("The NVIDIA driver didn't start NVML (error {r})."));
        }
        Ok(n)
    }

    pub fn read_all() -> Result<Vec<GpuTemp>, String> {
        let n = nvml()?;
        let mut count = 0u32;
        // SAFETY: NVML started; pointers are to locals of the right types.
        unsafe {
            let r = (n.count)(&mut count);
            if r != 0 {
                return Err(format!("Couldn't count the NVIDIA cards (error {r})."));
            }
            let mut out = Vec::new();
            for i in 0..count.min(8) {
                let mut h: Handle = std::ptr::null_mut();
                if (n.handle)(i, &mut h) != 0 {
                    continue;
                }
                let mut t = 0u32;
                // 0: NVML_TEMPERATURE_GPU, the GPU die.
                if (n.temp)(h, 0, &mut t) != 0 {
                    continue;
                }
                let mut buf = [0u8; 96];
                let name = if (n.name)(h, buf.as_mut_ptr(), buf.len() as u32) == 0 {
                    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    String::from_utf8_lossy(&buf[..end]).trim().to_string()
                } else {
                    "NVIDIA graphics card".to_string()
                };
                out.push(GpuTemp {
                    name,
                    celsius: t as f32,
                });
            }
            Ok(out)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::GpuTemp;

    pub fn read_all() -> Result<Vec<GpuTemp>, String> {
        Err("Reading the graphics card's temperature works on Windows only for now.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hottest_card_counts() {
        let t = |name: &str, celsius| GpuTemp {
            name: name.into(),
            celsius,
        };
        assert_eq!(
            hottest(vec![t("A", 55.0), t("B", 71.0), t("C", 40.0)]).map(|g| g.name),
            Some("B".into())
        );
        assert!(hottest(Vec::new()).is_none());
    }
}
