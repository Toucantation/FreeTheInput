//! Notices when devices come and go, without constant polling.
//!
//! One background thread:
//! - keeps a connection open to OpenRGB and simply waits for its "device
//!   list changed" message (waiting costs nothing), reconnecting every few
//!   seconds if OpenRGB isn't running;
//! - every few seconds compares the list of Logitech USB interfaces (a quick
//!   look at what's plugged in, no talking to the devices).
//!
//! When something changes it tells the window with a "devices-changed"
//! event, and the window looks for devices again.
//!
//! A second, mostly idle thread listens to Logitech wireless receivers. When
//! a wireless mouse or keyboard wakes up it may have dropped its settings,
//! so the active profile is sent to it again. Mice whose buttons
//! FreeTheInput handles also report button presses, which go to the action
//! engine (actions.rs) and to the window as "mouse-button" events.

use std::collections::BTreeSet;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::actions;
use crate::devices;
use crate::inject;
use crate::logitech;
use crate::openrgb::{self, packet};
use crate::store::AppState;

pub const EVENT: &str = "devices-changed";
pub const BUTTON_EVENT: &str = "mouse-button";

#[derive(Clone, Serialize)]
struct ButtonEvent {
    button: String,
    down: bool,
}
const TICK: Duration = Duration::from_secs(3);
const RECONNECT_EVERY: Duration = Duration::from_secs(5);

pub fn start(app: AppHandle) {
    actions::init(
        Box::new(inject::System::default()),
        std::sync::Arc::new(logitech::set_dpi_now),
    );
    let for_buttons = app.clone();
    let for_wake = app.clone();
    logitech::set_hooks(logitech::Hooks {
        button: Box::new(move |device, button, down| {
            actions::button(device, button, down);
            let _ = for_buttons.emit(
                BUTTON_EVENT,
                ButtonEvent {
                    button: button.to_string(),
                    down,
                },
            );
        }),
        wake: Box::new(move || resend_after_wake(&for_wake)),
    });
    let watcher = app.clone();
    let _ = thread::Builder::new()
        .name("device-watcher".into())
        .spawn(move || run(watcher));
    #[cfg(windows)]
    {
        let for_idle = app.clone();
        let _ = thread::Builder::new()
            .name("idle-watcher".into())
            .spawn(move || idle::watch(|| resend_after_wake(&for_idle)));
    }
    let for_battery = app.clone();
    let _ = thread::Builder::new()
        .name("battery-watcher".into())
        .spawn(move || watch_batteries(&for_battery));
    logitech::spawn_wake_listener(move || resend_after_wake(&app));
    logitech::spawn_keep_lights_on();
    logitech::spawn_lighting_refresh();
}

/// Wireless keyboards and mice turn their lights off when they sleep, and
/// not all of them say when they wake. So when you come back after a minute
/// or more away (any key press or mouse move), everything is sent again.
#[cfg(windows)]
mod idle {
    use std::thread;
    use std::time::Duration;

    #[repr(C)]
    struct LastInputInfo {
        size: u32,
        time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }

    /// Milliseconds since the last key press or mouse move.
    fn idle_ms() -> Option<u32> {
        let mut info = LastInputInfo {
            size: std::mem::size_of::<LastInputInfo>() as u32,
            time: 0,
        };
        // SAFETY: a correctly sized LASTINPUTINFO.
        let ok = unsafe { GetLastInputInfo(&mut info) } != 0;
        // SAFETY: no arguments.
        ok.then(|| unsafe { GetTickCount() }.wrapping_sub(info.time))
    }

    pub fn watch(on_return: impl Fn()) {
        const AWAY_MS: u32 = 60_000;
        let mut was_away = false;
        loop {
            thread::sleep(Duration::from_secs(2));
            let Some(idle) = idle_ms() else { continue };
            if idle >= AWAY_MS {
                was_away = true;
            } else if was_away && idle < 5_000 {
                was_away = false;
                // Give the waking device a moment to reconnect.
                thread::sleep(Duration::from_millis(1500));
                on_return();
            }
        }
    }
}

/// A wireless device woke up, or you came back after a while: send the
/// active profile to everything again (sleeping devices turn their lights
/// off and may come back dark).
fn resend_after_wake(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (settings, profile, shared) = {
        let Ok(store) = state.store.lock() else {
            return;
        };
        let profile = store.profile(&store.active_profile_id).cloned();
        (store.settings.clone(), profile, store.shared_macros.clone())
    };
    devices::forget_all(&state.sources);
    if settings.logitech_enabled {
        let _ = logitech::scan(&state.sources.logitech, true);
    }
    if let Some(profile) = profile {
        let _ = devices::apply(&settings, &profile, &shared, &state.sources);
    }
    notify(app);
}

/// Reads wireless devices' batteries every 10 seconds; the window is told
/// when a reading changes, so the device cards show it.
fn watch_batteries(app: &AppHandle) {
    const EVERY: Duration = Duration::from_secs(10);
    thread::sleep(Duration::from_secs(4));
    loop {
        let enabled = {
            let state = app.state::<AppState>();
            let enabled = state
                .store
                .lock()
                .map(|s| s.settings.logitech_enabled)
                .unwrap_or(false);
            enabled.then(|| {
                state
                    .sources
                    .logitech
                    .lock()
                    .map(|c| c.found())
                    .unwrap_or_default()
            })
        };
        if let Some(found) = enabled {
            if logitech::read_batteries(&found) {
                notify(app);
            }
        }
        thread::sleep(EVERY);
    }
}

fn notify(app: &AppHandle) {
    let _ = app.emit(EVENT, ());
}

fn run(app: AppHandle) {
    let mut openrgb: Option<(openrgb::Client, String, u16)> = None;
    let mut next_connect = Instant::now();
    let mut usb: Option<BTreeSet<String>> = None;
    let mut inputs: Option<BTreeSet<String>> = None;

    loop {
        let settings = {
            let state = app.state::<AppState>();
            let Ok(store) = state.store.lock() else {
                return;
            };
            store.settings.clone()
        };

        // OpenRGB: stay connected and listen.
        if !settings.openrgb_enabled {
            if openrgb.take().is_some() {
                notify(&app);
            }
        } else {
            let wanted = (settings.openrgb_host.clone(), settings.openrgb_port);
            if let Some((_, host, port)) = &openrgb {
                if (host.clone(), *port) != wanted {
                    openrgb = None;
                }
            }
            if openrgb.is_none() && Instant::now() >= next_connect {
                match openrgb::Client::connect_as(&wanted.0, wanted.1, "FreeTheInput (watcher)") {
                    Ok(client) => {
                        openrgb = Some((client, wanted.0, wanted.1));
                        notify(&app);
                    }
                    Err(_) => next_connect = Instant::now() + RECONNECT_EVERY,
                }
            }
        }

        // Wait for the next tick: on the OpenRGB connection if there is one.
        match openrgb.as_mut() {
            Some((client, _, _)) => match client.wait_for_notice(TICK) {
                Ok(Some(packet::DEVICE_LIST_UPDATED)) => notify(&app),
                Ok(_) => {}
                Err(_) => {
                    // OpenRGB closed: its devices are gone.
                    openrgb = None;
                    next_connect = Instant::now() + RECONNECT_EVERY;
                    notify(&app);
                }
            },
            None => thread::sleep(TICK),
        }

        // Logitech: has anything been plugged in or unplugged?
        if settings.logitech_enabled {
            let now = logitech::interface_paths();
            if usb.as_ref().is_some_and(|before| *before != now) {
                notify(&app);
            }
            usb = Some(now);
        } else {
            usb = None;
        }

        // Any keyboard or mouse plugged in or unplugged.
        let now: BTreeSet<String> = logitech::hid_inputs()
            .into_iter()
            .map(|c| {
                format!(
                    "{:04x}:{:04x}:{:?}:{}",
                    c.vendor_id, c.product_id, c.kind, c.product
                )
            })
            .collect();
        if inputs.as_ref().is_some_and(|before| *before != now) {
            notify(&app);
        }
        inputs = Some(now);
    }
}
