//! Finding devices and sending profiles to them.
//!
//! Devices come from "sources":
//! - **Logitech (direct)**: Logitech mice and keyboards over USB or their
//!   wireless receiver, for lighting (see logitech.rs and hidpp.rs).
//! - **OpenRGB**: real mice and keyboards, for lighting (see openrgb.rs).
//! - **Demo devices**: a pretend mouse and keyboard, so every screen can be
//!   tried without hardware. They can be turned off in Settings.
//!
//! More sources (libratbag for DPI and buttons, direct USB) will plug in here.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use serde::Serialize;

use crate::actions;
use crate::inputs;
use crate::kbhook;
use crate::logitech;
use crate::model::{Action, AppSettings, Effect, Lighting, Macro, Profile};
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
    pub min_dpi: Option<u32>,
    /// DPI step size, when the sensor works in steps (e.g. 50).
    pub dpi_step: Option<u32>,
    /// Polling rates (Hz) the device supports. Empty means "not known".
    pub polling_rates: Vec<u32>,
    /// Remappable buttons (mice only). Empty means "not known".
    pub buttons: Vec<ButtonInfo>,
    /// What FreeTheInput can actually change on this device today.
    pub supports_lighting: bool,
    pub supports_dpi: bool,
    pub supports_buttons: bool,
    pub supports_macros: bool,
    /// G-keys (keyboards) that FreeTheInput can read, e.g. 9 on a G915 X.
    pub gkeys: u8,
    /// The last battery reading, for wireless devices that report one.
    pub battery: Option<BatteryInfo>,
    /// True for the pretend demo devices.
    pub simulated: bool,
    /// Which source found it: "logitech", "openrgb", "hid" (any other
    /// keyboard or mouse) or "demo".
    pub source: String,
    /// What libratbag's list says about a device FreeTheInput only knows is
    /// there (a "hid" one).
    pub recognized: Option<Recognized>,
    /// Keys beyond the usual ones that type a key of their own, drawn in Map
    /// Keybinds (a Razer BlackWidow's M1–M5 type F13–F17).
    pub extra_keys: Vec<ExtraKey>,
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
    /// Lighting zones.
    pub leds: Option<u8>,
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
    /// What each real device was last sent (see [`SentCache`]).
    pub sent: SentCache,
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
/// wireless device wakes up, or you come back after a while: sleeping
/// devices may have turned their lights off).
pub fn forget_all(state: &SourceState) {
    clear_sent(&state.sent);
    logitech::forget_lights_on();
    logitech::forget_gkeys();
    if let Ok(mut dpi) = state.sent_dpi.lock() {
        dpi.clear();
    }
}

/// What was last sent to each real device, so a change to the mouse doesn't
/// re-send (and restart) the keyboard's lighting.
pub type SentCache = Mutex<HashMap<String, LightingRequest>>;

fn already_sent(sent: &SentCache, key: &str, request: &LightingRequest) -> bool {
    sent.lock()
        .map(|cache| cache.get(key) == Some(request))
        .unwrap_or(false)
}

fn remember_sent(sent: &SentCache, key: String, request: LightingRequest) {
    if let Ok(mut cache) = sent.lock() {
        cache.insert(key, request);
    }
}

/// Forgets what was sent, so the next apply sends everything again (after a
/// manual refresh, devices may have been replugged or OpenRGB restarted).
pub fn clear_sent(sent: &SentCache) {
    if let Ok(mut cache) = sent.lock() {
        cache.clear();
    }
}

/// Looks for devices in every enabled source. `force` (the Refresh button)
/// re-asks every device and asks OpenRGB to look for hardware again; without
/// it, cheap cached answers are used where nothing has changed.
pub fn scan(settings: &AppSettings, state: &SourceState, force: bool) -> DeviceScan {
    let mut devices = Vec::new();
    let mut sources = Vec::new();

    // Logitech first: a device controlled directly isn't also shown (and
    // controlled) through OpenRGB.
    let mut direct_models = Vec::new();
    // Logitech products found directly, by product id (a receiver's id for
    // the devices behind it).
    let mut direct_ids: Vec<u16> = Vec::new();
    // The ones that got a card of their own here.
    let mut listed_ids: Vec<u16> = Vec::new();
    // Receivers with a paired device that didn't answer (asleep).
    let mut asleep_ids: Vec<u16> = Vec::new();
    if settings.logitech_enabled {
        let (found, detail) = logitech::scan(&state.logitech, force);
        direct_ids.extend(found.iter().map(|f| f.product_id));
        if let Ok(c) = state.logitech.lock() {
            asleep_ids = c.asleep();
        }
        // Devices only found for "keep lights on" aren't listed.
        for f in found
            .iter()
            .filter(|f| f.is_mouse() || f.is_keyboard())
            .filter(|f| f.lighting.is_some() || f.dpi.is_some())
        {
            if f.lighting.is_some() {
                direct_models.extend(logitech::model_token(&f.name));
            }
            listed_ids.push(f.product_id);
            devices.push(logitech_device(f));
        }
        sources.push(status(
            "logitech",
            "Logitech (direct)",
            !found.is_empty(),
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

    if settings.openrgb_enabled {
        if force {
            ask_openrgb_to_rescan(settings);
        }
        match openrgb_devices(settings, &direct_models) {
            Ok((found, other, skipped)) => {
                let mut detail = match (found.len(), other) {
                    (0, 0) => "Connected, but OpenRGB doesn't list any devices.".to_string(),
                    (0, o) => {
                        format!("Connected · no mice or keyboards ({o} other device(s) not shown)")
                    }
                    (n, 0) => format!("Connected · {n} mouse/keyboard device(s)"),
                    (n, o) => format!(
                        "Connected · {n} mouse/keyboard device(s), {o} other device(s) not shown"
                    ),
                };
                if skipped > 0 {
                    detail.push_str(&format!(
                        " · {skipped} controlled directly instead (Logitech)"
                    ));
                }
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

    // Every other keyboard and mouse, any make: shown so you can see it's
    // there (keyboard keys can be changed on any keyboard on Windows).
    // Tests don't look at the machine's own devices.
    let collections = if cfg!(test) {
        Vec::new()
    } else {
        logitech::hid_inputs()
    };
    let mut others = 0usize;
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
        devices.push(input_device(&d));
        others += 1;
    }
    sources.push(status(
        "inputs",
        "Other keyboards and mice",
        others > 0,
        match others {
            0 => "None besides the ones above.".into(),
            1 => "1 more keyboard or mouse. Changed keyboard keys work on any keyboard (Windows).".into(),
            n => format!("{n} more keyboards and mice. Changed keyboard keys work on any keyboard (Windows)."),
        },
    ));

    // Demo devices only fill in while no real mouse or keyboard is connected.
    if settings.demo_devices {
        if devices.is_empty() {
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
    let mouse = lighting_request(&profile.mouse.lighting);
    let keyboard = lighting_request(&profile.keyboard.lighting);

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
    let mut direct_models = Vec::new();
    // G915 X G-keys type F13–F21 until G HUB sets them up.
    let mut gkey_fkeys = false;
    if settings.logitech_enabled {
        let found = state.logitech.lock().map(|c| c.found()).unwrap_or_default();
        for f in found.iter().filter(|f| f.lighting.is_some()) {
            direct_models.extend(logitech::model_token(&f.name));
        }
        // Before the lighting: it decides how the lights are taken.
        log.extend(logitech::keep_lights_on(&found, settings.keep_lights_on));
        let gkeys_changed = keyboard_codes.iter().any(|c| is_gkey(c));
        logitech::set_gkey_table(&settings.gkey_ids);
        gkey_fkeys = settings.gkeys_as_fkeys
            && found.iter().any(|f| {
                f.gkeys
                    .is_some_and(|g| g.kind == logitech::GkeyKind::KeyIds)
            });
        log.extend(logitech::apply_gkeys(&found, gkeys_changed));
        log.extend(logitech::gkeys_type_fkeys(&found, gkey_fkeys));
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
        // Mode first: switching it can clear a mouse's lights, so those mice
        // get their lighting again just below.
        let (lines, switched) = logitech::apply_host(&found, &host, &state.sent_dpi);
        log.extend(lines);
        if let Ok(mut sent) = state.sent.lock() {
            for key in &switched {
                sent.remove(key);
            }
        }
        log.extend(logitech::apply(
            &found,
            mouse,
            keyboard,
            &|key, req| already_sent(&state.sent, key, req),
            &|key, req| remember_sent(&state.sent, key, req),
        ));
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
        .filter(|c| gkey_fkeys || !is_gkey(c))
        .collect();
    if let Some(note) = kbhook::set_remapped(ordinary) {
        log.push(format!("Keyboard: {note}"));
    }
    if let Some(note) = crate::mousehook::set_remapped(mouse_buttons) {
        log.push(format!("Mouse: {note}"));
    }
    if settings.openrgb_enabled {
        match apply_openrgb(settings, mouse, keyboard, &state.sent, &direct_models) {
            Ok(lines) => log.extend(lines),
            Err(err) => log.push(format!("OpenRGB: {err}")),
        }
    }
    // Corsair Commanders: run by FreeTheInput (lighting, speeds, readings),
    // or the profile's fan speeds written into them (only when they change).
    if settings.corsair_control {
        crate::corsair_live::set(Some(crate::corsair_live::Wanted {
            lighting: profile.fan_lighting.clone(),
            fans: profile.fans.clone(),
            follow_gpu: profile.fans_follow_gpu.clone(),
            curve: profile.gpu_curve,
        }));
    } else {
        crate::corsair_live::set(None);
        // Following the graphics card needs FreeTheInput running the fans:
        // without it, those Commanders keep their own settings.
        let fixed: std::collections::BTreeMap<String, u8> = profile
            .fans
            .iter()
            .filter(|(k, _)| !profile.fans_follow_gpu.contains(*k))
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        log.extend(crate::fans::apply(&fixed));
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
/// asleep; otherwise it gets cards of its own, so a mouse or keyboard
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
        listed_ids.contains(&d.product_id) || asleep_ids.contains(&d.product_id)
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
        supports_lighting: false,
        // The DPI page works for SteelSeries mice FreeTheInput sets.
        supports_dpi: steel.is_some_and(|m| !m.dpi.is_empty()),
        // Keyboard keys can be changed on any keyboard (Windows).
        supports_buttons: keyboard && cfg!(windows),
        supports_macros: keyboard && cfg!(windows),
        gkeys: 0,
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
        recognized: d.known.map(|k| Recognized {
            protocol: k.protocol().into(),
            buttons: k.buttons,
            leds: k.leds,
            wireless: k.wireless,
        }),
    }
}

fn logitech_device(f: &logitech::Found) -> Device {
    let dpi = f.dpi.as_ref();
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
        supports_lighting: f.lighting.is_some(),
        supports_dpi: dpi.is_some(),
        supports_buttons: f.buttons.is_some(),
        supports_macros: f.buttons.is_some(),
        gkeys: f.gkeys.map(|g| g.count).unwrap_or(0),
        battery: logitech::battery_of(&f.key()).map(|b| BatteryInfo {
            percent: b.percent,
            charging: b.charging,
            full: b.full,
            powered: b.powered,
        }),
        simulated: false,
        source: "logitech".into(),
        recognized: None,
        extra_keys: Vec::new(),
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

fn controlled_directly(name: &str, direct_models: &[String]) -> bool {
    logitech::model_token(name)
        .map(|t| direct_models.contains(&t))
        .unwrap_or(false)
}

/// Asks OpenRGB to look for hardware again (e.g. a wireless keyboard that
/// woke up). It announces the new list when done, which the watcher hears.
fn ask_openrgb_to_rescan(settings: &AppSettings) {
    if let Ok(mut client) = openrgb::Client::connect(&settings.openrgb_host, settings.openrgb_port)
    {
        let _ = client.request_rescan();
    }
}

/// Mice and keyboards OpenRGB knows about, how many other devices it has,
/// and how many were skipped because FreeTheInput controls them directly.
fn openrgb_devices(
    settings: &AppSettings,
    direct_models: &[String],
) -> Result<(Vec<Device>, usize, usize), String> {
    let mut client = openrgb::Client::connect(&settings.openrgb_host, settings.openrgb_port)?;
    let mut devices = Vec::new();
    let mut other = 0;
    let mut skipped = 0;
    for c in client.controllers()? {
        let Some(kind) = kind_of(c.device_type) else {
            other += 1;
            continue;
        };
        if controlled_directly(&c.name, direct_models) {
            skipped += 1;
            continue;
        }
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
            min_dpi: None,
            dpi_step: None,
            polling_rates: Vec::new(),
            buttons: Vec::new(),
            supports_lighting: !c.modes.is_empty(),
            supports_dpi: false,
            supports_buttons: false,
            supports_macros: false,
            gkeys: 0,
            battery: None,
            simulated: false,
            source: "openrgb".into(),
            recognized: None,
            extra_keys: Vec::new(),
        });
    }
    Ok((devices, other, skipped))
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
            // Fan effects: a color cycle on mice and keyboards.
            Effect::Swirl | Effect::Alternate => Look::Cycle,
        },
        rgb: openrgb::parse_hex(&l.color).unwrap_or([0xC6, 0xF4, 0x32]),
        brightness: l.brightness,
        speed: l.speed,
    }
}

fn apply_openrgb(
    settings: &AppSettings,
    mouse: LightingRequest,
    keyboard: LightingRequest,
    sent: &SentCache,
    direct_models: &[String],
) -> Result<Vec<String>, String> {
    let mut client = openrgb::Client::connect(&settings.openrgb_host, settings.openrgb_port)?;
    let mut lines = Vec::new();
    for c in client.controllers()? {
        let (request, kind) = match kind_of(c.device_type) {
            Some(DeviceKind::Mouse) => (mouse, "mouse"),
            Some(DeviceKind::Keyboard) => (keyboard, "keyboard"),
            None => continue,
        };
        if controlled_directly(&c.name, direct_models) {
            continue;
        }
        let key = format!("openrgb:{}:{}", c.name, c.location);
        if already_sent(sent, &key, &request) {
            lines.push(format!("{} ({kind}): unchanged", c.name));
            continue;
        }
        match openrgb::apply(&mut client, &c, &request) {
            Ok(done) => {
                remember_sent(sent, key, request);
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
        supports_lighting: true,
        supports_dpi: true,
        supports_buttons: true,
        supports_macros: true,
        gkeys: 0,
        battery: None,
        simulated: true,
        source: "demo".into(),
        recognized: None,
        extra_keys: Vec::new(),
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
        supports_lighting: true,
        supports_dpi: false,
        supports_buttons: true,
        supports_macros: true,
        gkeys: 0,
        battery: None,
        simulated: true,
        source: "demo".into(),
        recognized: None,
        extra_keys: Vec::new(),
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
            logitech_enabled: false,
            ..AppSettings::default()
        }
    }

    fn closed_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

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
        // Found directly but given no card (no lighting or DPI): still shown.
        assert!(!shown_as_logitech(&nano, &[0xC534], &[], &[]));
        // A G305 listed through its Lightspeed receiver: shown once, as the G305.
        let lightspeed = logitech_input(0xC53F, "Lightspeed Receiver", "USB Receiver");
        assert!(shown_as_logitech(&lightspeed, &[0xC53F], &[0xC53F], &[]));
        // Its mouse asleep: the receiver waits for it rather than showing.
        assert!(shown_as_logitech(&lightspeed, &[], &[], &[0xC53F]));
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
    fn demo_devices_only_when_openrgb_is_off() {
        let s = AppSettings {
            openrgb_enabled: false,
            logitech_enabled: false,
            ..AppSettings::default()
        };
        let scan = scan(&s, &SourceState::default(), false);
        assert_eq!(scan.devices.len(), 2);
        assert!(scan.devices.iter().all(|d| d.simulated));
        let ids: Vec<&str> = scan.sources.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, vec!["logitech", "openrgb", "inputs", "demo"]);
        assert!(!scan.sources[1].connected);
    }

    #[test]
    fn openrgb_not_running_is_reported_not_fatal() {
        let scan = scan(
            &settings(closed_port(), true),
            &SourceState::default(),
            false,
        );
        let openrgb = scan.sources.iter().find(|x| x.id == "openrgb").unwrap();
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
        let scan = scan(&settings(port, false), &SourceState::default(), false);
        let names: Vec<&str> = scan.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["Real Mouse", "Real Keyboard"]);
        assert_eq!(scan.devices[1].id, "openrgb-2");
        assert!(scan.devices[0].supports_lighting && !scan.devices[0].supports_dpi);
        let openrgb = scan.sources.iter().find(|x| x.id == "openrgb").unwrap();
        assert!(openrgb.connected);
        assert!(openrgb.detail.contains("1 other"), "{}", openrgb.detail);
    }

    #[test]
    fn demo_devices_hide_while_real_ones_are_connected() {
        let (port, _log) = fake_server(
            Some(3),
            vec![encode_controller(
                3,
                DEVICE_TYPE_MOUSE,
                "Real Mouse",
                &keyboard_modes(),
                2,
            )],
        );
        let scan = scan(&settings(port, true), &SourceState::default(), false);
        assert_eq!(scan.devices.len(), 1);
        assert!(!scan.devices[0].simulated);
        let demo = scan.sources.iter().find(|x| x.id == "demo").unwrap();
        assert!(!demo.connected);
        assert!(demo.detail.contains("Hidden"), "{}", demo.detail);
    }

    #[test]
    fn forgetting_everything_clears_lighting_and_host_settings() {
        let state = SourceState::default();
        let req = lighting_request(&Store::new_default().profiles[0].mouse.lighting);
        remember_sent(&state.sent, "logitech:path:1".into(), req);
        remember_sent(&state.sent, "openrgb:Real Keyboard".into(), req);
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
        assert!(state.sent.lock().unwrap().is_empty());
        assert!(state.sent_dpi.lock().unwrap().is_empty());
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

        let state = SourceState::default();
        let lines = apply(&settings(port, false), &profile, &[], &state);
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
        let state = SourceState::default();
        let mut profile = Store::new_default().profiles.remove(0);
        profile.keyboard.lighting.effect = Effect::Spectrum;
        apply(&s, &profile, &[], &state);
        std::thread::sleep(Duration::from_millis(100));
        let before = log.lock().unwrap().len();

        profile.mouse.lighting.color = "#FF0000".into();
        let lines = apply(&s, &profile, &[], &state);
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
    fn devices_controlled_directly_are_not_also_driven_through_openrgb() {
        let (port, _log) = fake_server(
            Some(3),
            vec![
                encode_controller(
                    3,
                    DEVICE_TYPE_MOUSE,
                    "Logitech G903 Wireless Gaming Mouse",
                    &keyboard_modes(),
                    2,
                ),
                encode_controller(
                    3,
                    DEVICE_TYPE_KEYBOARD,
                    "Logitech G915 X",
                    &keyboard_modes(),
                    3,
                ),
            ],
        );
        let (list, other, skipped) =
            openrgb_devices(&settings(port, false), &["g903".to_string()]).unwrap();
        assert_eq!((other, skipped), (0, 1));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Logitech G915 X");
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
