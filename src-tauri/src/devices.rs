//! Finding devices and sending profiles to them.
//!
//! Devices come from "sources":
//! - **OpenRGB**: real mice and keyboards, for lighting (see openrgb.rs).
//! - **Demo devices**: a pretend mouse and keyboard, so every screen can be
//!   tried without hardware. They can be turned off in Settings.
//!
//! More sources (libratbag for DPI and buttons, direct USB) will plug in here.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;

use crate::model::{Action, AppSettings, Effect, Lighting, Profile};
use crate::openrgb::{self, LightingRequest, Look};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    Mouse,
    Keyboard,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonInfo {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub kind: DeviceKind,
    pub name: String,
    pub vendor: String,
    /// How it's reached, e.g. "usb" or the OpenRGB location.
    pub connection: String,
    pub max_dpi: Option<u32>,
    /// Remappable buttons (mice only). Empty means "not known".
    pub buttons: Vec<ButtonInfo>,
    /// What FreeTheInput can actually change on this device today.
    pub supports_lighting: bool,
    pub supports_dpi: bool,
    pub supports_buttons: bool,
    pub supports_macros: bool,
    /// True for the pretend demo devices.
    pub simulated: bool,
    /// Which source found it: "openrgb" or "demo".
    pub source: String,
}

/// Whether a source is working, for the Settings screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStatus {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceScan {
    pub devices: Vec<Device>,
    pub sources: Vec<SourceStatus>,
}

/// Looks for devices in every enabled source.
pub fn scan(settings: &AppSettings) -> DeviceScan {
    let mut devices = Vec::new();
    let mut sources = Vec::new();

    if settings.openrgb_enabled {
        match openrgb_devices(settings) {
            Ok((found, other)) => {
                let detail = match (found.len(), other) {
                    (0, 0) => "Connected, but OpenRGB doesn't list any devices.".to_string(),
                    (0, o) => {
                        format!("Connected · no mice or keyboards ({o} other device(s) not shown)")
                    }
                    (n, 0) => format!("Connected · {n} mouse/keyboard device(s)"),
                    (n, o) => format!(
                        "Connected · {n} mouse/keyboard device(s), {o} other device(s) not shown"
                    ),
                };
                sources.push(status("openrgb", "OpenRGB", true, detail));
                devices.extend(found);
            }
            Err(err) => sources.push(status("openrgb", "OpenRGB", false, err)),
        }
    } else {
        sources.push(status(
            "openrgb",
            "OpenRGB",
            false,
            "Turned off in Settings.".into(),
        ));
    }

    if settings.demo_devices {
        devices.push(demo_mouse());
        devices.push(demo_keyboard());
        sources.push(status(
            "demo",
            "Demo devices",
            true,
            "A pretend mouse and keyboard for trying the app.".into(),
        ));
    }

    DeviceScan { devices, sources }
}

/// What was last sent to each real device, so a change to the mouse doesn't
/// re-send (and restart) the keyboard's lighting. Cleared by a device scan.
pub type SentCache = Mutex<HashMap<String, LightingRequest>>;

/// Sends a profile to every enabled source. Problems with one device are
/// reported in the log rather than stopping the others.
pub fn apply(settings: &AppSettings, profile: &Profile, sent: &SentCache) -> Vec<String> {
    let mut log = vec![format!("Applying profile \"{}\"", profile.name)];
    if settings.openrgb_enabled {
        match apply_openrgb(settings, profile, sent) {
            Ok(lines) => log.extend(lines),
            Err(err) => log.push(format!("OpenRGB: {err}")),
        }
    }
    if settings.demo_devices {
        log.extend(demo_apply_log(profile));
    }
    for line in &log {
        println!("[apply] {line}");
    }
    log
}

/// Forgets what was sent, so the next apply sends everything again (after a
/// rescan, devices may have been replugged or OpenRGB restarted).
pub fn clear_sent(sent: &SentCache) {
    if let Ok(mut cache) = sent.lock() {
        cache.clear();
    }
}

fn status(id: &str, name: &str, connected: bool, detail: String) -> SourceStatus {
    SourceStatus {
        id: id.into(),
        name: name.into(),
        connected,
        detail,
    }
}

// ---------------------------------------------------------------------------
// OpenRGB

fn kind_of(device_type: i32) -> Option<DeviceKind> {
    match device_type {
        openrgb::DEVICE_TYPE_MOUSE => Some(DeviceKind::Mouse),
        openrgb::DEVICE_TYPE_KEYBOARD => Some(DeviceKind::Keyboard),
        _ => None,
    }
}

/// Mice and keyboards OpenRGB knows about, plus how many other devices it has.
fn openrgb_devices(settings: &AppSettings) -> Result<(Vec<Device>, usize), String> {
    let mut client = openrgb::Client::connect(&settings.openrgb_host, settings.openrgb_port)?;
    let mut devices = Vec::new();
    let mut other = 0;
    for c in client.controllers()? {
        let Some(kind) = kind_of(c.device_type) else {
            other += 1;
            continue;
        };
        devices.push(Device {
            id: format!("openrgb-{}", c.index),
            kind,
            name: c.name.clone(),
            vendor: c.vendor.clone(),
            connection: if c.location.is_empty() {
                "openrgb".into()
            } else {
                c.location.clone()
            },
            max_dpi: None,
            buttons: Vec::new(),
            supports_lighting: !c.modes.is_empty(),
            supports_dpi: false,
            supports_buttons: false,
            supports_macros: false,
            simulated: false,
            source: "openrgb".into(),
        });
    }
    Ok((devices, other))
}

pub fn lighting_request(l: &Lighting) -> LightingRequest {
    LightingRequest {
        look: match l.effect {
            Effect::Off => Look::Off,
            Effect::Static => Look::Static,
            Effect::Breathing => Look::Breathing,
            Effect::Spectrum => Look::Spectrum,
            Effect::Cycle => Look::Cycle,
            Effect::Reactive => Look::Reactive,
        },
        rgb: openrgb::parse_hex(&l.color).unwrap_or([0xC6, 0xF4, 0x32]),
        brightness: l.brightness,
        speed: l.speed,
    }
}

fn apply_openrgb(
    settings: &AppSettings,
    profile: &Profile,
    sent: &SentCache,
) -> Result<Vec<String>, String> {
    let mut client = openrgb::Client::connect(&settings.openrgb_host, settings.openrgb_port)?;
    let mouse = lighting_request(&profile.mouse.lighting);
    let keyboard = lighting_request(&profile.keyboard.lighting);
    let mut lines = Vec::new();
    for c in client.controllers()? {
        let (request, kind) = match kind_of(c.device_type) {
            Some(DeviceKind::Mouse) => (mouse, "mouse"),
            Some(DeviceKind::Keyboard) => (keyboard, "keyboard"),
            None => continue,
        };
        let key = format!("{}:{}", c.index, c.name);
        let unchanged = sent
            .lock()
            .map(|cache| cache.get(&key) == Some(&request))
            .unwrap_or(false);
        if unchanged {
            lines.push(format!("{} ({kind}): unchanged", c.name));
            continue;
        }
        match openrgb::apply(&mut client, &c, &request) {
            Ok(done) => {
                if let Ok(mut cache) = sent.lock() {
                    cache.insert(key, request);
                }
                lines.push(format!("{} ({kind}): {done}", c.name));
            }
            Err(err) => lines.push(format!(
                "{} ({kind}): couldn't set lighting ({err})",
                c.name
            )),
        }
    }
    Ok(lines)
}

// ---------------------------------------------------------------------------
// Demo devices

pub fn demo_mouse() -> Device {
    let buttons = [
        ("left", "Left button"),
        ("right", "Right button"),
        ("middle", "Wheel click"),
        ("side_front", "Side button – front"),
        ("side_back", "Side button – back"),
        ("dpi", "DPI button"),
    ];
    Device {
        id: "demo-mouse".into(),
        kind: DeviceKind::Mouse,
        name: "Demo Mouse".into(),
        vendor: "Simulated".into(),
        connection: "usb".into(),
        max_dpi: Some(26_000),
        buttons: buttons
            .iter()
            .map(|(id, label)| ButtonInfo {
                id: (*id).into(),
                label: (*label).into(),
            })
            .collect(),
        supports_lighting: true,
        supports_dpi: true,
        supports_buttons: true,
        supports_macros: true,
        simulated: true,
        source: "demo".into(),
    }
}

pub fn demo_keyboard() -> Device {
    Device {
        id: "demo-keyboard".into(),
        kind: DeviceKind::Keyboard,
        name: "Demo Keyboard".into(),
        vendor: "Simulated".into(),
        connection: "usb".into(),
        max_dpi: None,
        buttons: Vec::new(),
        supports_lighting: true,
        supports_dpi: false,
        supports_buttons: true,
        supports_macros: true,
        simulated: true,
        source: "demo".into(),
    }
}

fn demo_apply_log(profile: &Profile) -> Vec<String> {
    let mouse = &profile.mouse;
    let stages: Vec<String> = mouse.dpi_stages.iter().map(|d| d.to_string()).collect();
    let remapped = mouse
        .bindings
        .iter()
        .filter(|b| b.action != Action::Default)
        .count();
    let mut log = vec![
        format!(
            "Demo Mouse: DPI stages {} (active: stage {}), {} Hz",
            stages.join("/"),
            mouse.active_dpi_stage + 1,
            mouse.polling_rate_hz
        ),
        format!("Demo Mouse: {remapped} remapped button(s)"),
        format!(
            "Demo Mouse: lighting {}",
            describe_lighting(mouse.lighting.effect, &mouse.lighting.color)
        ),
        format!(
            "Demo Keyboard: {} remapped key(s), lighting {}",
            profile.keyboard.remaps.len(),
            describe_lighting(
                profile.keyboard.lighting.effect,
                &profile.keyboard.lighting.color
            )
        ),
    ];
    if mouse.sniper.enabled {
        log.push(format!(
            "Demo Mouse: sniper mode on \"{}\" at {} DPI",
            mouse.sniper.button, mouse.sniper.dpi
        ));
    }
    log
}

fn describe_lighting(effect: Effect, color: &str) -> String {
    match effect {
        Effect::Off => "off".to_string(),
        Effect::Spectrum => "spectrum wave".to_string(),
        other => format!("{other:?} {color}").to_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Store;
    use crate::openrgb::testing::{encode_controller, fake_server, keyboard_modes};
    use crate::openrgb::{packet, DEVICE_TYPE_KEYBOARD, DEVICE_TYPE_MOUSE};
    use std::time::Duration;

    fn settings(port: u16, demo: bool) -> AppSettings {
        AppSettings {
            openrgb_enabled: true,
            openrgb_host: "127.0.0.1".into(),
            openrgb_port: port,
            demo_devices: demo,
        }
    }

    fn closed_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    #[test]
    fn demo_devices_only_when_openrgb_is_off() {
        let s = AppSettings {
            openrgb_enabled: false,
            ..AppSettings::default()
        };
        let scan = scan(&s);
        assert_eq!(scan.devices.len(), 2);
        assert!(scan.devices.iter().all(|d| d.simulated));
        assert!(!scan.sources[0].connected);
        assert_eq!(scan.sources[1].id, "demo");
    }

    #[test]
    fn openrgb_not_running_is_reported_not_fatal() {
        let scan = scan(&settings(closed_port(), true));
        let openrgb = &scan.sources[0];
        assert!(!openrgb.connected);
        assert!(openrgb.detail.contains("SDK server"), "{}", openrgb.detail);
        assert_eq!(scan.devices.len(), 2, "demo devices still listed");
    }

    #[test]
    fn lists_only_mice_and_keyboards_from_openrgb() {
        let (port, _log) = fake_server(
            Some(3),
            vec![
                encode_controller(3, DEVICE_TYPE_MOUSE, "Real Mouse", &keyboard_modes(), 2),
                encode_controller(3, 2, "Graphics Card", &keyboard_modes(), 4),
                encode_controller(
                    3,
                    DEVICE_TYPE_KEYBOARD,
                    "Real Keyboard",
                    &keyboard_modes(),
                    104,
                ),
            ],
        );
        let scan = scan(&settings(port, false));
        let names: Vec<&str> = scan.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["Real Mouse", "Real Keyboard"]);
        assert_eq!(scan.devices[1].id, "openrgb-2");
        assert!(scan.devices[0].supports_lighting && !scan.devices[0].supports_dpi);
        assert!(scan.sources[0].connected);
        assert!(
            scan.sources[0].detail.contains("1 other"),
            "{}",
            scan.sources[0].detail
        );
    }

    #[test]
    fn applying_a_profile_lights_mouse_and_keyboard_separately() {
        let (port, log) = fake_server(
            Some(3),
            vec![
                encode_controller(3, DEVICE_TYPE_MOUSE, "Real Mouse", &keyboard_modes(), 2),
                encode_controller(
                    3,
                    DEVICE_TYPE_KEYBOARD,
                    "Real Keyboard",
                    &keyboard_modes(),
                    3,
                ),
            ],
        );
        let mut profile = Store::new_default().profiles.remove(0);
        profile.mouse.lighting.effect = Effect::Breathing;
        profile.keyboard.lighting.effect = Effect::Static;
        profile.keyboard.lighting.color = "#0000FF".into();
        profile.keyboard.lighting.brightness = 100;

        let sent = SentCache::default();
        let lines = apply(&settings(port, false), &profile, &sent);
        assert!(
            lines
                .iter()
                .any(|l| l == "Real Mouse (mouse): mode \"Breathing\""),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l == "Real Keyboard (keyboard): solid color"),
            "{lines:?}"
        );

        std::thread::sleep(Duration::from_millis(100));
        let log = log.lock().unwrap();
        let leds = log
            .iter()
            .find(|p| p.1 == packet::UPDATE_LEDS)
            .expect("keyboard LEDs set");
        assert_eq!(leds.0, 1, "sent to the keyboard (device 1)");
        assert_eq!(
            &leds.2[6..10],
            &0x00FF_0000u32.to_le_bytes(),
            "blue is 0x00BBGGRR"
        );
    }

    #[test]
    fn changing_the_mouse_leaves_the_keyboard_alone() {
        let (port, log) = fake_server(
            Some(3),
            vec![
                encode_controller(3, DEVICE_TYPE_MOUSE, "Real Mouse", &keyboard_modes(), 2),
                encode_controller(
                    3,
                    DEVICE_TYPE_KEYBOARD,
                    "Real Keyboard",
                    &keyboard_modes(),
                    3,
                ),
            ],
        );
        let s = settings(port, false);
        let sent = SentCache::default();
        let mut profile = Store::new_default().profiles.remove(0);
        profile.keyboard.lighting.effect = Effect::Spectrum;
        apply(&s, &profile, &sent);
        std::thread::sleep(Duration::from_millis(100));
        let before = log.lock().unwrap().len();

        profile.mouse.lighting.color = "#FF0000".into();
        let lines = apply(&s, &profile, &sent);
        assert!(
            lines
                .iter()
                .any(|l| l == "Real Keyboard (keyboard): unchanged"),
            "{lines:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
        let log = log.lock().unwrap();
        let changes: Vec<u32> = log[before..]
            .iter()
            .filter(|p| p.1 == packet::UPDATE_MODE || p.1 == packet::UPDATE_LEDS)
            .map(|p| p.0)
            .collect();
        assert!(!changes.is_empty(), "the mouse was updated");
        assert!(
            changes.iter().all(|&dev| dev == 0),
            "only device 0 (the mouse): {changes:?}"
        );
    }

    #[test]
    fn a_new_scan_sends_everything_again() {
        let sent = SentCache::default();
        sent.lock().unwrap().insert(
            "0:Real Mouse".into(),
            lighting_request(&Lighting::default()),
        );
        clear_sent(&sent);
        assert!(sent.lock().unwrap().is_empty());
    }

    #[test]
    fn demo_apply_describes_the_profile() {
        let s = AppSettings {
            openrgb_enabled: false,
            ..AppSettings::default()
        };
        let lines = apply(&s, &Store::new_default().profiles[0], &SentCache::default());
        assert!(lines[0].contains("Default"));
        assert!(lines
            .iter()
            .any(|l| l.starts_with("Demo Mouse: DPI stages")));
    }

    #[test]
    fn devices_serialize_in_camel_case() {
        let json = serde_json::to_string(&demo_mouse()).unwrap();
        assert!(json.contains("\"maxDpi\":26000"));
        assert!(json.contains("\"kind\":\"mouse\""));
        assert!(json.contains("\"supportsDpi\":true"));
    }
}
