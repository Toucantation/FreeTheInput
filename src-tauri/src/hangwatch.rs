//! Notices when the window stops answering and writes what every thread of
//! FreeTheInput was doing to `hang.log` in the settings folder, so a hang
//! that has to be ended in Task Manager leaves a trace (crash.log only
//! catches crashes).
//!
//! A watcher thread asks the main thread (the one running the window) to
//! answer every second. If it hasn't answered after a few seconds, each
//! thread is paused just long enough to read where it is, and its stack is
//! written as "module+offset" lines. With the build's symbols
//! (FreeTheInput-symbols-windows-x64.pdb from the same build) those turn
//! into function names.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// The log is started over once it's bigger than this.
const MAX_BYTES: u64 = 256 * 1024;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let too_big = fs::metadata(path)
        .map(|m| m.len() > MAX_BYTES)
        .unwrap_or(false);
    let file = if too_big {
        fs::File::create(path)
    } else {
        OpenOptions::new().create(true).append(true).open(path)
    };
    if let Ok(mut f) = file {
        let _ = f.write_all(text.as_bytes());
    }
}

/// For the diagnostics report: when the window last stopped answering.
pub fn recent() -> Option<String> {
    let text = fs::read_to_string(PATH.get()?).ok()?;
    let count = text.matches("=== Not answering").count();
    let last: u64 = text
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("=== Not answering at "))
        .and_then(|l| l.split_whitespace().next())
        .and_then(|t| t.parse().ok())?;
    let mins = now().saturating_sub(last) / 60;
    let ago = match mins {
        0 => "just now".to_string(),
        m if m < 120 => format!("{m} min ago"),
        m => format!("{} h ago", m / 60),
    };
    Some(format!(
        "The window stopped answering {count} time(s), last {ago} (hang.log in the settings folder)."
    ))
}

/// Starts watching. Must be called on the main thread (Tauri's setup).
pub fn start(app: tauri::AppHandle, dir: &Path) {
    let _ = PATH.set(dir.join("hang.log"));
    #[cfg(windows)]
    win::start(app);
    #[cfg(not(windows))]
    let _ = app;
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::fmt::Write as _;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{now, write, PATH};

    /// How long the window may take to answer before it counts as stuck.
    const STUCK: Duration = Duration::from_secs(8);
    /// A second look, to see whether anything moved.
    const STILL_STUCK: Duration = Duration::from_secs(30);
    const MAX_FRAMES: usize = 40;

    static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);
    /// The last ping the main thread answered.
    static ANSWERED: AtomicU64 = AtomicU64::new(0);

    const TH32CS_SNAPTHREAD: u32 = 0x4;
    const THREAD_SUSPEND_RESUME: u32 = 0x2;
    const THREAD_GET_CONTEXT: u32 = 0x8;
    const THREAD_QUERY_LIMITED_INFORMATION: u32 = 0x800;
    const CONTEXT_FULL: u32 = 0x0010_000B;
    const GET_MODULE_FROM_ADDRESS: u32 = 0x4;
    const GET_MODULE_UNCHANGED_REFCOUNT: u32 = 0x2;
    const MEM_COMMIT: u32 = 0x1000;

    #[repr(C)]
    struct ThreadEntry {
        size: u32,
        usage: u32,
        thread_id: u32,
        owner_pid: u32,
        base_pri: i32,
        delta_pri: i32,
        flags: u32,
    }

    #[repr(C)]
    #[allow(dead_code)]
    struct MemoryInfo {
        base: usize,
        allocation_base: usize,
        allocation_protect: u32,
        partition: u16,
        region_size: usize,
        state: u32,
        protect: u32,
        kind: u32,
    }

    /// The x64 CONTEXT: 1232 bytes, 16-byte aligned. Only a few fields are
    /// read, at their documented offsets.
    #[repr(C, align(16))]
    struct Context([u8; 1232]);

    impl Context {
        const FLAGS: usize = 0x30;
        const RSP: usize = 0x98;
        const RIP: usize = 0xF8;

        fn new() -> Box<Context> {
            let mut c = Box::new(Context([0; 1232]));
            c.0[Self::FLAGS..Self::FLAGS + 4].copy_from_slice(&CONTEXT_FULL.to_le_bytes());
            c
        }
        fn get(&self, at: usize) -> u64 {
            u64::from_le_bytes(self.0[at..at + 8].try_into().unwrap_or([0; 8]))
        }
        fn set(&mut self, at: usize, v: u64) {
            self.0[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetCurrentProcessId() -> u32;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Thread32First(snap: isize, entry: *mut ThreadEntry) -> i32;
        fn Thread32Next(snap: isize, entry: *mut ThreadEntry) -> i32;
        fn OpenThread(access: u32, inherit: i32, id: u32) -> isize;
        fn SuspendThread(thread: isize) -> u32;
        fn ResumeThread(thread: isize) -> u32;
        fn GetThreadContext(thread: isize, context: *mut Context) -> i32;
        fn CloseHandle(handle: isize) -> i32;
        fn VirtualQuery(address: *const c_void, info: *mut MemoryInfo, len: usize) -> usize;
        fn RtlLookupFunctionEntry(
            pc: u64,
            image_base: *mut u64,
            history: *mut c_void,
        ) -> *mut c_void;
        fn RtlVirtualUnwind(
            handler_type: u32,
            image_base: u64,
            pc: u64,
            function: *mut c_void,
            context: *mut Context,
            handler_data: *mut *mut c_void,
            establisher: *mut u64,
            pointers: *mut c_void,
        ) -> *mut c_void;
        fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut isize) -> i32;
        fn GetModuleHandleW(name: *const u16) -> isize;
        fn GetModuleFileNameW(module: isize, name: *mut u16, size: u32) -> u32;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn LocalFree(mem: *mut c_void) -> *mut c_void;
    }

    pub fn start(app: tauri::AppHandle) {
        // SAFETY: no arguments.
        MAIN_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
        let _ = thread::Builder::new()
            .name("hang-watch".into())
            .spawn(move || watch(app));
    }

    fn watch(app: tauri::AppHandle) {
        let mut ping: u64 = 0;
        let mut sent = Instant::now();
        let mut reported = 0u8;
        let mut last_look = Instant::now();
        loop {
            thread::sleep(Duration::from_secs(1));
            // Back from sleep (the computer's): the window had no chance to
            // answer, so start the wait over.
            if last_look.elapsed() > Duration::from_secs(5) {
                sent = Instant::now();
            }
            last_look = Instant::now();
            if ANSWERED.load(Ordering::SeqCst) == ping {
                if reported > 0 {
                    if let Some(path) = PATH.get() {
                        write(
                            path,
                            &format!(
                                "=== Answering again after {} s\n\n",
                                sent.elapsed().as_secs()
                            ),
                        );
                    }
                    reported = 0;
                }
                ping += 1;
                sent = Instant::now();
                let n = ping;
                if app
                    .run_on_main_thread(move || ANSWERED.store(n, Ordering::SeqCst))
                    .is_err()
                {
                    // The app is closing.
                    return;
                }
                continue;
            }
            let waited = sent.elapsed();
            let due = match reported {
                0 => waited >= STUCK,
                1 => waited >= STILL_STUCK,
                _ => false,
            };
            if due {
                reported += 1;
                if let Some(path) = PATH.get() {
                    write(path, &report(waited));
                }
            }
        }
    }

    fn report(waited: Duration) -> String {
        let mut out = format!(
            "=== Not answering at {} for {} s (FreeTheInput {})\n",
            now(),
            waited.as_secs(),
            env!("CARGO_PKG_VERSION")
        );
        let me = unsafe { GetCurrentThreadId() };
        let main = MAIN_THREAD.load(Ordering::SeqCst);
        let mut ids = threads();
        // The main thread first: it's the one not answering.
        ids.sort_by_key(|id| *id != main);
        for id in ids.into_iter().filter(|id| *id != me) {
            let name = thread_name(id).unwrap_or_default();
            let label = match (id == main, name.is_empty()) {
                (true, _) => format!("main {name}").trim().to_string(),
                (false, true) => "unnamed".to_string(),
                (false, false) => name,
            };
            let _ = writeln!(out, "-- thread {id} ({label})");
            match stack(id) {
                Ok(frames) => {
                    for pc in frames {
                        let _ = writeln!(out, "   {}", describe(pc));
                    }
                }
                Err(e) => {
                    let _ = writeln!(out, "   ({e})");
                }
            }
        }
        out.push('\n');
        out
    }

    /// Every thread of this process.
    fn threads() -> Vec<u32> {
        let mut ids = Vec::new();
        // SAFETY: plain Win32 calls; the entry is sized as Windows expects.
        unsafe {
            let pid = GetCurrentProcessId();
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == -1 {
                return ids;
            }
            let mut e = ThreadEntry {
                size: std::mem::size_of::<ThreadEntry>() as u32,
                usage: 0,
                thread_id: 0,
                owner_pid: 0,
                base_pri: 0,
                delta_pri: 0,
                flags: 0,
            };
            let mut ok = Thread32First(snap, &mut e);
            while ok != 0 {
                if e.owner_pid == pid {
                    ids.push(e.thread_id);
                }
                ok = Thread32Next(snap, &mut e);
            }
            CloseHandle(snap);
        }
        ids
    }

    /// The name a thread was given (Rust names its threads this way too).
    fn thread_name(id: u32) -> Option<String> {
        type GetDescription = unsafe extern "system" fn(isize, *mut *mut u16) -> i32;
        // SAFETY: GetThreadDescription is looked up (Windows 10 1607 and
        // later) and called with a thread handle; the string it returns is
        // freed with LocalFree as documented.
        unsafe {
            let kernel = GetModuleHandleW(wide("kernel32.dll").as_ptr());
            let f = GetProcAddress(
                kernel as *mut c_void,
                c"GetThreadDescription".as_ptr().cast(),
            );
            if f.is_null() {
                return None;
            }
            let get = std::mem::transmute::<*mut c_void, GetDescription>(f);
            let h = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, id);
            if h == 0 {
                return None;
            }
            let mut text: *mut u16 = std::ptr::null_mut();
            let hr = get(h, &mut text);
            CloseHandle(h);
            if hr < 0 || text.is_null() {
                return None;
            }
            let mut len = 0;
            while *text.add(len) != 0 && len < 256 {
                len += 1;
            }
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            Some(name)
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Where a thread is: paused only to read its registers. Its stack is
    /// then followed while it runs on; that's only done for a thread that
    /// didn't move between two looks (waiting, so its stack holds still).
    fn stack(id: u32) -> Result<Vec<u64>, String> {
        let first = registers(id)?;
        thread::sleep(Duration::from_millis(30));
        let mut ctx = registers(id)?;
        let pc = ctx.get(Context::RIP);
        let still =
            pc == first.get(Context::RIP) && ctx.get(Context::RSP) == first.get(Context::RSP);
        if !still {
            return Ok(vec![pc]);
        }
        Ok(unwind(&mut ctx))
    }

    fn registers(id: u32) -> Result<Box<Context>, String> {
        let mut ctx = Context::new();
        // SAFETY: the thread is paused only between SuspendThread and
        // ResumeThread, and nothing else runs on this thread in between.
        unsafe {
            let h = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, 0, id);
            if h == 0 {
                return Err("couldn't open the thread".into());
            }
            if SuspendThread(h) == u32::MAX {
                CloseHandle(h);
                return Err("couldn't pause the thread".into());
            }
            let ok = GetThreadContext(h, &mut *ctx);
            ResumeThread(h);
            CloseHandle(h);
            if ok == 0 {
                return Err("couldn't read the thread's registers".into());
            }
        }
        Ok(ctx)
    }

    /// The return addresses on a waiting thread's stack, innermost first.
    fn unwind(ctx: &mut Context) -> Vec<u64> {
        let mut frames = Vec::new();
        let low = ctx.get(Context::RSP);
        // The committed stack the thread is using: reads stay inside it.
        let mut info = std::mem::MaybeUninit::<MemoryInfo>::zeroed();
        // SAFETY: VirtualQuery fills `info`.
        let got = unsafe {
            VirtualQuery(
                low as *const c_void,
                info.as_mut_ptr(),
                std::mem::size_of::<MemoryInfo>(),
            )
        };
        if got == 0 {
            return vec![ctx.get(Context::RIP)];
        }
        // SAFETY: zeroed then filled by VirtualQuery.
        let info = unsafe { info.assume_init() };
        if info.state != MEM_COMMIT {
            return vec![ctx.get(Context::RIP)];
        }
        let high = (info.base + info.region_size) as u64;
        let inside = |sp: u64| sp >= low && sp + 8 <= high && sp % 8 == 0;
        for _ in 0..MAX_FRAMES {
            let pc = ctx.get(Context::RIP);
            let sp = ctx.get(Context::RSP);
            if pc < 0x10000 || !inside(sp) {
                break;
            }
            frames.push(pc);
            let mut base = 0u64;
            // SAFETY: looks up unwind data for an address; no memory is
            // written but the out values.
            let function = unsafe { RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut()) };
            if function.is_null() {
                // A leaf function: the return address is on top.
                // SAFETY: `sp` is inside the thread's committed stack.
                let ret = unsafe { *(sp as *const u64) };
                ctx.set(Context::RIP, ret);
                ctx.set(Context::RSP, sp + 8);
            } else {
                let mut data: *mut c_void = std::ptr::null_mut();
                let mut frame = 0u64;
                // SAFETY: the thread is waiting, so its stack holds still;
                // `ctx` holds its registers at this frame.
                unsafe {
                    RtlVirtualUnwind(
                        0,
                        base,
                        pc,
                        function,
                        ctx,
                        &mut data,
                        &mut frame,
                        std::ptr::null_mut(),
                    );
                }
            }
            if ctx.get(Context::RSP) <= sp {
                break;
            }
        }
        frames
    }

    /// "module+0xoffset" for an address.
    fn describe(pc: u64) -> String {
        let mut module = 0isize;
        // SAFETY: looks up the module holding an address, without keeping it
        // loaded; the name buffer is the size passed.
        unsafe {
            if GetModuleHandleExW(
                GET_MODULE_FROM_ADDRESS | GET_MODULE_UNCHANGED_REFCOUNT,
                pc as *const u16,
                &mut module,
            ) == 0
            {
                return format!("0x{pc:x}");
            }
            let mut buf = [0u16; 260];
            let n = GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) as usize;
            let path = String::from_utf16_lossy(&buf[..n]);
            let name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
            format!("{name}+0x{:x}", pc - module as u64)
        }
    }
}
