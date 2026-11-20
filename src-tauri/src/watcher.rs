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

use std::collections::BTreeSet;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::logitech;
use crate::openrgb::{self, packet};
use crate::store::AppState;

pub const EVENT: &str = "devices-changed";
const TICK: Duration = Duration::from_secs(3);
const RECONNECT_EVERY: Duration = Duration::from_secs(5);

pub fn start(app: AppHandle) {
    let _ = thread::Builder::new()
        .name("device-watcher".into())
        .spawn(move || run(app));
}

fn notify(app: &AppHandle) {
    let _ = app.emit(EVENT, ());
}

fn run(app: AppHandle) {
    let mut openrgb: Option<(openrgb::Client, String, u16)> = None;
    let mut next_connect = Instant::now();
    let mut usb: Option<BTreeSet<String>> = None;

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
    }
}
