//! Finding devices and sending profiles to them.
//!
//! Devices come from "sources":
//! - **Logitech (direct)**: Logitech mice and keyboards over USB or their
//!   wireless receiver, for DPI, buttons and G-keys (see logitech.rs and
//!   hidpp.rs).
//! - **Other keyboards and mice**, any make (inputs.rs).
//! - **Demo devices**: a pretend mouse and keyboard, so every screen can be
//!   tried without hardware. They can be turned off in Settings.
//!
//! FreeTheInput doesn't run lighting: other software (or the devices
//! themselves) does.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use serde::Serialize;

use crate::actions;
use crate::inputs;
use crate::kbhook;
use crate::logitech;
use crate::model::{Action, AppSettings, Macro, Profile};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    Mouse,
    Keyboard,
    /// A gamepad or joystick (Xbox, PlayStation, Steam Controller …):
    /// shown with its picture; nothing on it can be changed yet.
    Controller,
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
    /// How it's reached, e.g. "usb" or "wireless receiver".
    pub connection: String,
    pub max_dpi: Option<u32>,
    pub min_dpi: Option<u32>,
    /// DPI step size, when the sensor works in steps (e.g. 50).
    pub dpi_step: Option<u32>,
    /// Polling rates (Hz) the device supports. Empty means "not known".
    pub polling_rates: Vec<u32>,
    /// Remappable buttons (mice only). Empty means "not known".
    pub buttons: Vec<ButtonInfo>,
    /// What FreeTheInput can actually change on this device today.
    pub supports_dpi: bool,
    pub supports_buttons: bool,
    pub supports_macros: bool,
    /// G-keys (keyboards) that FreeTheInput can read, e.g. 9 on a G915 X.
    pub gkeys: u8,
    /// Its G-keys send numbers (set up in G HUB) instead of F13–F21.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gkeys_numbered: bool,
    /// The last battery reading, for wireless devices that report one.
    pub battery: Option<BatteryInfo>,
    /// True for the pretend demo devices.
    pub simulated: bool,
    /// Which source found it: "logitech", "hid" (any other keyboard or
    /// mouse) or "demo".
    pub source: String,
    /// What libratbag's list says about a device FreeTheInput only knows is
    /// there (a "hid" one).
    pub recognized: Option<Recognized>,
    /// Keys beyond the usual ones that type a key of their own, drawn in Map
    /// Keybinds (a Razer BlackWidow's M1–M5 type F13–F17).
    pub extra_keys: Vec<ExtraKey>,
    /// USB vendor and product id, e.g. "046d:4087" (Map Keybinds picks the
    /// mouse's drawing by it).
    pub usb_id: Option<String>,
    /// The id of the wireless receiver it's behind, when that's known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receiver_id: Option<String>,
    /// A wireless device that's asleep: shown as it was, nothing sent to it
    /// until it wakes (moving it wakes it).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asleep: bool,
}

/// A key beyond the usual ones: what it types, and its name on the keyboard.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtraKey {
    pub code: String,
    pub label: String,
}

/// A device that's in libratbag's list: what it has and which protocol it
/// speaks, though FreeTheInput can't control it yet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recognized {
    /// Whose protocol: "ASUS", "SteelSeries", "Logitech", …
    pub protocol: String,
    pub buttons: Option<u8>,
    pub wireless: bool,
}

/// A battery reading, for the device cards.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BatteryInfo {
    /// Charge left, 0–100, when known.
    pub percent: Option<u8>,
    pub charging: bool,
    pub full: bool,
    /// Getting power (cable or POWERPLAY pad), charging or not.
    pub powered: bool,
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

/// What the device sources remember between calls.
#[derive(Default)]
pub struct SourceState {
    /// Logitech devices found by the last USB check.
    pub logitech: Mutex<logitech::Cache>,
    /// Host-mode settings (DPI, polling rate, captured buttons) last sent
    /// to each Logitech mouse.
    pub sent_dpi: Mutex<HashMap<String, logitech::HostRequest>>,
}

/// A Logitech G-key ("G1" ... "G32"), as the keyboard tab names them.
fn is_gkey(code: &str) -> bool {
    code.strip_prefix('G')
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Forgets everything sent to devices, so it's all sent again (used when a
/// wireless device wakes up, or you come back after a while: a device that
/// slept may have lost its settings).
pub fn forget_all(state: &SourceState) {
    logitech::forget_gkeys();
    if let Ok(mut dpi) = state.sent_dpi.lock() {
        dpi.clear();
    }
}

pub fn scan(settings: &AppSettings, state: &SourceState, force: bool) -> DeviceScan {
    let mut devices = Vec::new();
    let mut sources = Vec::new();

    // Logitech products found directly, by product id (a receiver's id for
    // the devices behind it).
    let mut direct_ids: Vec<u16> = Vec::new();
    // The ones that got a card of their own here.
    let mut listed_ids: Vec<u16> = Vec::new();
    // Receivers with a paired device that didn't answer (asleep).
    let mut asleep_ids: Vec<u16> = Vec::new();
    if settings.logitech_enabled {
        let (found, detail) = logitech::scan(&state.logitech, force);
        logitech::check_gkey_mode(&found);
        direct_ids.extend(found.iter().map(|f| f.product_id));
        let mut sleeping = Vec::new();
        if let Ok(c) = state.logitech.lock() {
            asleep_ids = c.asleep();
            sleeping = c.sleeping();
        }
        // One with nothing to change on it here (an M325) is listed as an
        // ordinary mouse or keyboard, under its own name.
        for f in found.iter().filter(|f| f.is_mouse() || f.is_keyboard()) {
            listed_ids.push(f.product_id);
            devices.push(logitech_device(f));
        }
        // A wireless mouse or keyboard that fell asleep keeps its card.
        for f in sleeping.iter().filter(|f| f.is_mouse() || f.is_keyboard()) {
            listed_ids.push(f.product_id);
            devices.push(Device {
                asleep: true,
                ..logitech_device(f)
            });
        }
        sources.push(status(
            "logitech",
            "Logitech (direct)",
            !found.is_empty() || !sleeping.is_empty(),
            detail,
        ));
    } else {
        sources.push(status(
            "logitech",
            "Logitech (direct)",
            false,
            "Turned off in Settings.".into(),
        ));
    }

    // Every other keyboard and mouse, any make: shown so you can see it's
    // there (keyboard keys can be changed on any keyboard on Windows).
    // Tests don't look at the machine's own devices.
    let collections = if cfg!(test) {
        Vec::new()
    } else {
        logitech::hid_inputs()
    };
    let mut others = 0usize;
    let mut controllers = 0usize;
    for d in inputs::group(&collections) {
        let logitech_direct = settings.logitech_enabled
            && shown_as_logitech(&d, &direct_ids, &listed_ids, &asleep_ids);
        let lower = d.name.to_lowercase();
        let shown_already = devices.iter().any(|x: &Device| {
            let other = x.name.to_lowercase();
            x.kind == d.kind
                && !lower.is_empty()
                && (other.contains(&lower) || lower.contains(&other))
        });
        if logitech_direct || shown_already || inputs::hidden_because(&d).is_some() {
            continue;
        }
        if d.kind == DeviceKind::Controller {
            controllers += 1;
        } else {
            others += 1;
        }
        devices.push(input_device(&d));
    }
    let pads = match controllers {
        0 => String::new(),
        1 => " 1 game controller.".into(),
        n => format!(" {n} game controllers."),
    };
    sources.push(status(
        "inputs",
        "Other keyboards, mice and controllers",
        others + controllers > 0,
        match others {
            0 if controllers == 0 => "None besides the ones above.".into(),
            0 => pads.trim_start().to_string(),
            1 => format!("1 more keyboard or mouse. Changed keyboard keys work on any keyboard (Windows).{pads}"),
            n => format!("{n} more keyboards and mice. Changed keyboard keys work on any keyboard (Windows).{pads}"),
        },
    ));

    // Two receivers of the same kind: their devices would have the same ids.
    let mut ids: HashMap<String, usize> = HashMap::new();
    for d in &mut devices {
        let n = ids.entry(d.id.clone()).or_default();
        *n += 1;
        if *n > 1 {
            d.id = format!("{}-{n}", d.id);
        }
    }

    // Demo devices only fill in while no real mouse or keyboard is connected.
    if settings.demo_devices {
        if devices.iter().all(|d| d.kind == DeviceKind::Controller) {
            devices.push(demo_mouse());
            devices.push(demo_keyboard());
            sources.push(status(
                "demo",
                "Demo devices",
                true,
                "A pretend mouse and keyboard for trying the app.".into(),
            ));
        } else {
            sources.push(status(
                "demo",
                "Demo devices",
                false,
                "Hidden while real devices are connected.".into(),
            ));
        }
    }

    DeviceScan { devices, sources }
}

/// Sends a profile to every enabled source. Problems with one device are
/// reported in the log rather than stopping the others.
/// `shared_macros` are the macros shared across profiles (button actions
/// can use them).
pub fn apply(
    settings: &AppSettings,
    profile: &Profile,
    shared_macros: &[Macro],
    state: &SourceState,
) -> Vec<String> {
    let mut log = vec![format!("Applying profile \"{}\"", profile.name)];

    let mut setup = actions::Setup::from_profile(profile, shared_macros);
    // "Always use one DPI": that DPI is the only stage, so the DPI buttons
    // keep it.
    if let Some(dpi) = settings.fixed_dpi() {
        setup.dpi_stages = vec![dpi];
        setup.active_stage = 0;
    }
    let keyboard_codes = setup.keyboard_codes();
    // Mouse buttons changed in the profile: the ones every mouse has are
    // changed on any mouse too (mousehook.rs).
    let mouse_buttons: HashSet<String> = setup
        .bindings
        .keys()
        .filter(|id| !id.starts_with("kbd:"))
        .cloned()
        .collect();
    let mut capturing = false;
    // Logitech G-keys type F13–F21 (a G915 X's until G HUB sets them up).
    // How many G-keys may (0: none are read as G-keys).
    let mut gkey_fkeys = 0;
    if settings.logitech_enabled {
        let found = state.logitech.lock().map(|c| c.found()).unwrap_or_default();
        let gkeys_changed = keyboard_codes.iter().any(|c| is_gkey(c));
        logitech::set_gkey_table(&settings.gkey_ids);
        if !settings.gkeys_off {
            let most = found.iter().filter_map(|f| f.gkeys).map(|g| g.count).max();
            gkey_fkeys = most.unwrap_or(0);
        }
        log.extend(logitech::apply_gkeys(&found, gkeys_changed));
        log.extend(logitech::gkeys_type_fkeys(
            &found,
            settings.gkeys_as_fkeys && !settings.gkeys_off,
        ));
        let m = &profile.mouse;
        let host = logitech::HostRequest {
            takeover: settings.logitech_dpi_takeover,
            dpi: settings
                .fixed_dpi()
                .unwrap_or_else(|| m.dpi_stages.get(m.active_dpi_stage).copied().unwrap_or(800)),
            profile: profile.id.clone(),
            // "Always use one DPI" is always that DPI; otherwise coming back
            // to a profile (clicking back into its game) picks up the DPI
            // the mouse was at when it was left.
            resume: settings.fixed_dpi().is_none(),
            rate_hz: m.polling_rate_hz,
            captured: if settings.logitech_dpi_takeover {
                setup.captured()
            } else {
                Vec::new()
            },
        };
        log.extend(logitech::apply_host(&found, &host, &state.sent_dpi));
        capturing = !host.captured.is_empty() && found.iter().any(|f| f.buttons.is_some());
    } else if logitech::hand_back_all() {
        // Logitech devices turned off in Settings: mice get their own
        // settings back, and are taken again (from scratch) if it's turned on.
        if let Ok(mut dpi) = state.sent_dpi.lock() {
            dpi.clear();
        }
        log.push("Logitech: mice are back on their built-in profiles".to_string());
    }
    // SteelSeries mice: the profile's DPI stages and polling rate
    // (steelseries.rs; only when they change).
    {
        let m = &profile.mouse;
        let (stages, active) = match settings.fixed_dpi() {
            Some(d) => (vec![d], 0),
            None => (m.dpi_stages.clone(), m.active_dpi_stage),
        };
        log.extend(logitech::steelseries_apply(
            &stages,
            active,
            m.polling_rate_hz,
        ));
    }
    // What changed buttons and keys do (actions.rs), and which keyboard keys
    // are changed (kbhook.rs).
    let remapping = !keyboard_codes.is_empty();
    if let Some(problem) = actions::configure(setup) {
        if capturing || remapping {
            log.push(format!("Buttons and keys: {problem}"));
        }
    }
    // G-keys are handled above; the keyboard hook takes the ordinary keys,
    // and the G-keys too on keyboards where they may type F13–F21.
    kbhook::set_gkey_fkeys(gkey_fkeys);
    let ordinary: HashSet<String> = keyboard_codes
        .into_iter()
        .filter(|c| gkey_fkeys > 0 || !is_gkey(c))
        .collect();
    if let Some(note) = kbhook::set_remapped(ordinary) {
        log.push(format!("Keyboard: {note}"));
    }
    if let Some(note) = crate::mousehook::set_remapped(mouse_buttons) {
        log.push(format!("Mouse: {note}"));
    }
    if settings.demo_devices {
        log.extend(demo_apply_log(profile));
    }
    for line in &log {
        println!("[apply] {line}");
    }
    log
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
// Logitech (direct)

/// Whether a Logitech keyboard or mouse the system lists is shown through
/// the Logitech (direct) side instead. A receiver is shown as the device
/// behind it once that got a card, and waits while a device paired to it is
/// asleep (gaming receivers only: an office one can have old devices paired
/// that never answer); otherwise it gets cards of its own, so a mouse or keyboard
/// FreeTheInput can't control yet (an M330 on its Nano receiver, say) still
/// shows up. A device plugged in directly is left out when it was found
/// directly.
fn shown_as_logitech(
    d: &inputs::InputDevice,
    direct_ids: &[u16],
    listed_ids: &[u16],
    asleep_ids: &[u16],
) -> bool {
    if d.vendor_id != logitech::VENDOR_ID {
        return false;
    }
    if logitech::is_receiver(d.product_id, &d.name)
        || logitech::is_receiver(d.product_id, &d.reported)
    {
        listed_ids.contains(&d.product_id)
            || (asleep_ids.contains(&d.product_id) && !logitech::is_office_receiver(d.product_id))
    } else {
        direct_ids.contains(&d.product_id)
    }
}

/// A card for a keyboard or mouse FreeTheInput only knows is there.
fn input_device(d: &inputs::InputDevice) -> Device {
    let keyboard = d.kind == DeviceKind::Keyboard;
    // A SteelSeries mouse FreeTheInput sets the DPI of (steelseries.rs).
    let steel = (d.kind == DeviceKind::Mouse && d.bus == inputs::Bus::Usb)
        .then(|| crate::steelseries::model(d.vendor_id, d.product_id))
        .flatten();
    let steel_dpi = steel.and_then(|m| m.dpi_range());
    Device {
        id: d.id(),
        kind: d.kind,
        name: d.name.clone(),
        vendor: d.manufacturer.clone(),
        connection: match d.bus {
            inputs::Bus::Usb => "usb".into(),
            inputs::Bus::Bluetooth => "bluetooth".into(),
            inputs::Bus::Other => "other".into(),
        },
        max_dpi: steel_dpi.map(|r| r.1).or(d.known.and_then(|k| k.dpi_max)),
        min_dpi: steel_dpi.map(|r| r.0).or(d.known.and_then(|k| k.dpi_min)),
        dpi_step: steel_dpi.map(|r| r.2).or(d.known.and_then(|k| k.dpi_step)),
        polling_rates: Vec::new(),
        buttons: Vec::new(),
        // The DPI page works for SteelSeries mice FreeTheInput sets.
        supports_dpi: steel.is_some_and(|m| !m.dpi.is_empty()),
        // Keyboard keys can be changed on any keyboard (Windows).
        supports_buttons: keyboard && cfg!(windows),
        supports_macros: keyboard && cfg!(windows),
        gkeys: 0,
        gkeys_numbered: false,
        battery: None,
        simulated: false,
        source: "hid".into(),
        extra_keys: if crate::razer::has_macro_keys(d.vendor_id, d.product_id)
            && d.kind == DeviceKind::Keyboard
        {
            crate::razer::MACRO_KEYS
                .iter()
                .map(|(code, label)| ExtraKey {
                    code: (*code).into(),
                    label: (*label).into(),
                })
                .collect()
        } else {
            Vec::new()
        },
        usb_id: Some(format!("{:04x}:{:04x}", d.vendor_id, d.product_id)),
        receiver_id: None,
        asleep: false,
        recognized: d.known.map(|k| Recognized {
            protocol: k.protocol().into(),
            buttons: k.buttons,
            wireless: k.wireless,
        }),
    }
}

fn logitech_device(f: &logitech::Found) -> Device {
    let dpi = f.dpi.as_ref();
    let simple = !f.controlled();
    // Keyboard keys can be changed on any keyboard (Windows), one with
    // G-keys too.
    let any_keyboard = f.is_keyboard() && cfg!(windows);
    Device {
        id: format!("logitech-{:04x}-{}", f.product_id, f.slot),
        kind: if f.is_keyboard() {
            DeviceKind::Keyboard
        } else {
            DeviceKind::Mouse
        },
        name: f.name.clone(),
        vendor: "Logitech".into(),
        connection: if f.via_receiver {
            "wireless receiver".into()
        } else {
            "usb".into()
        },
        max_dpi: dpi.map(|d| d.range.max),
        min_dpi: dpi.map(|d| d.range.min),
        dpi_step: dpi.map(|d| d.range.step).filter(|s| *s > 0),
        polling_rates: dpi
            .and_then(|d| d.rate.as_ref())
            .map(|(_, rates)| rates.clone())
            .unwrap_or_default(),
        buttons: f
            .buttons
            .map(|b| {
                (0..b.count)
                    .map(|slot| ButtonInfo {
                        id: logitech::button_id(slot),
                        label: logitech::button_label(slot),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        supports_dpi: dpi.is_some(),
        supports_buttons: f.buttons.is_some() || any_keyboard,
        supports_macros: f.buttons.is_some() || any_keyboard,
        gkeys: f.gkeys.map(|g| g.count).unwrap_or(0),
        gkeys_numbered: logitech::gkeys_numbered(&f.key()),
        battery: logitech::battery_of(&f.key()).map(|b| BatteryInfo {
            percent: b.percent,
            charging: b.charging,
            full: b.full,
            powered: b.powered,
        }),
        simulated: false,
        source: if simple { "hid" } else { "logitech" }.into(),
        recognized: None,
        extra_keys: Vec::new(),
        // Its own id, not its receiver's: many different mice use the same
        // receiver.
        usb_id: if f.via_receiver {
            f.own_id
        } else {
            Some(f.product_id)
        }
        .map(|id| format!("{:04x}:{id:04x}", logitech::VENDOR_ID)),
        receiver_id: f
            .via_receiver
            .then(|| format!("{:04x}:{:04x}", logitech::VENDOR_ID, f.product_id)),
        asleep: false,
    }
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
        min_dpi: Some(100),
        dpi_step: Some(50),
        polling_rates: vec![125, 250, 500, 1000],
        buttons: buttons
            .iter()
            .map(|(id, label)| ButtonInfo {
                id: (*id).into(),
                label: (*label).into(),
            })
            .collect(),
        supports_dpi: true,
        supports_buttons: true,
        supports_macros: true,
        gkeys: 0,
        gkeys_numbered: false,
        battery: None,
        simulated: true,
        source: "demo".into(),
        recognized: None,
        extra_keys: Vec::new(),
        usb_id: None,
        receiver_id: None,
        asleep: false,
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
        min_dpi: None,
        dpi_step: None,
        polling_rates: Vec::new(),
        buttons: Vec::new(),
        supports_dpi: false,
        supports_buttons: true,
        supports_macros: true,
        gkeys: 0,
        gkeys_numbered: false,
        battery: None,
        simulated: true,
        source: "demo".into(),
        recognized: None,
        extra_keys: Vec::new(),
        usb_id: None,
        receiver_id: None,
        asleep: false,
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
            "Demo Keyboard: {} remapped key(s)",
            profile.keyboard.remaps.len()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Store;

    fn logitech_input(product_id: u16, name: &str, reported: &str) -> inputs::InputDevice {
        inputs::InputDevice {
            vendor_id: logitech::VENDOR_ID,
            product_id,
            kind: DeviceKind::Mouse,
            name: name.into(),
            manufacturer: "Logitech".into(),
            bus: inputs::Bus::Usb,
            reported: reported.into(),
            known: None,
        }
    }

    #[test]
    fn logitech_receivers_keep_a_card_until_their_device_gets_one() {
        // An M330 on its Nano receiver: nothing FreeTheInput controls, so
        // the receiver keeps its own card.
        let nano = logitech_input(0xC534, "Nano Receiver", "USB Receiver");
        assert!(!shown_as_logitech(&nano, &[], &[], &[]));
        // Found directly but given no card (nothing to change): still shown.
        assert!(!shown_as_logitech(&nano, &[0xC534], &[], &[]));
        // A G305 listed through its Lightspeed receiver: shown once, as the G305.
        let lightspeed = logitech_input(0xC53F, "Lightspeed Receiver", "USB Receiver");
        assert!(shown_as_logitech(&lightspeed, &[0xC53F], &[0xC53F], &[]));
        // A paired device that doesn't answer never hides an office receiver.
        assert!(!shown_as_logitech(&nano, &[], &[], &[0xC534]));
        // An M325 that got its own card: not shown twice.
        assert!(shown_as_logitech(&nano, &[0xC534], &[0xC534], &[]));
        // Its mouse asleep: the receiver waits for it rather than showing.
        assert!(shown_as_logitech(&lightspeed, &[], &[], &[0xC53F]));
    }

    #[test]
    fn a_simple_logitech_mouse_gets_an_ordinary_card() {
        let f = logitech::Found {
            path: c"rx".to_owned(),
            product_id: 0xC52B,
            slot: 1,
            name: "Wireless Mouse M325".into(),
            kind: 3,
            via_receiver: true,
            dpi: None,
            buttons: None,
            status_index: None,
            gkeys: None,
            battery: None,
            own_id: Some(0x400A),
        };
        let d = logitech_device(&f);
        assert_eq!(d.kind, DeviceKind::Mouse);
        assert_eq!(
            (d.name.as_str(), d.source.as_str()),
            ("Wireless Mouse M325", "hid")
        );
        assert_eq!(d.usb_id.as_deref(), Some("046d:400a"));
        assert_eq!(d.receiver_id.as_deref(), Some("046d:c52b"));
        // A receiver that doesn't say: never taken for the receiver itself.
        let unsaid = logitech_device(&logitech::Found { own_id: None, ..f });
        assert_eq!(unsaid.usb_id, None);
        assert!(!d.supports_dpi && !d.supports_buttons);
    }

    #[test]
    fn logitech_devices_found_directly_are_shown_once() {
        let g502 = logitech_input(0xC08B, "G502 HERO", "G502 HERO Gaming Mouse");
        assert!(shown_as_logitech(&g502, &[0xC08B], &[], &[]));
        assert!(!shown_as_logitech(&g502, &[], &[], &[]));
        // Another maker's device with the same product id is never hidden.
        let mut razer = logitech_input(0xC08B, "DeathAdder", "DeathAdder");
        razer.vendor_id = 0x1532;
        assert!(!shown_as_logitech(&razer, &[0xC08B], &[0xC08B], &[0xC08B]));
    }

    #[test]
    fn demo_devices_fill_in_without_real_ones() {
        let s = AppSettings {
            logitech_enabled: false,
            ..AppSettings::default()
        };
        let scan = scan(&s, &SourceState::default(), false);
        assert_eq!(scan.devices.len(), 2);
        assert!(scan.devices.iter().all(|d| d.simulated));
        let ids: Vec<&str> = scan.sources.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, vec!["logitech", "inputs", "demo"]);
    }

    #[test]
    fn forgetting_everything_clears_host_settings() {
        let state = SourceState::default();
        state.sent_dpi.lock().unwrap().insert(
            "logitech:path:1:host".into(),
            logitech::HostRequest {
                takeover: true,
                dpi: 800,
                profile: "a".into(),
                resume: true,
                rate_hz: 1000,
                captured: Vec::new(),
            },
        );
        forget_all(&state);
        assert!(state.sent_dpi.lock().unwrap().is_empty());
    }

    #[test]
    fn demo_apply_describes_the_profile() {
        let s = AppSettings {
            logitech_enabled: false,
            ..AppSettings::default()
        };
        let lines = apply(
            &s,
            &Store::new_default().profiles[0],
            &[],
            &SourceState::default(),
        );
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
