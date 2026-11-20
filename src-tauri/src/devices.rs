//! Device backends: the code that finds mice and keyboards and talks to them.
//!
//! Every way of reaching hardware (a vendor's USB protocol, OpenRGB for
//! lighting, libratbag on Linux, ...) implements [`Backend`]. For now the app
//! ships with [`MockBackend`], which pretends a mouse and a keyboard are
//! plugged in so the whole UI can be built and tested without hardware.

use serde::Serialize;

use crate::model::{Action, Effect, Profile};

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
    /// "usb", "wireless" or "bluetooth".
    pub connection: String,
    pub max_dpi: Option<u32>,
    /// Remappable buttons (mice only).
    pub buttons: Vec<ButtonInfo>,
    pub supports_lighting: bool,
    pub supports_macros: bool,
    /// True for the pretend devices from [`MockBackend`].
    pub simulated: bool,
}

pub trait Backend: Send + Sync {
    /// Short name shown in Settings.
    fn name(&self) -> &'static str;

    /// Devices that are connected right now.
    fn list_devices(&self) -> Vec<Device>;

    /// Sends a profile's settings to the connected devices. Returns a
    /// human-readable line per change, for logging and the UI.
    fn apply_profile(&self, profile: &Profile) -> Result<Vec<String>, String>;
}

/// Pretend hardware for development and demos.
pub struct MockBackend;

impl MockBackend {
    pub fn mouse() -> Device {
        let buttons = [
            ("left", "Left button"),
            ("right", "Right button"),
            ("middle", "Wheel click"),
            ("side_front", "Side button – front"),
            ("side_back", "Side button – back"),
            ("dpi", "DPI button"),
        ];
        Device {
            id: "mock-mouse".into(),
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
            supports_macros: true,
            simulated: true,
        }
    }

    pub fn keyboard() -> Device {
        Device {
            id: "mock-keyboard".into(),
            kind: DeviceKind::Keyboard,
            name: "Demo Keyboard".into(),
            vendor: "Simulated".into(),
            connection: "usb".into(),
            max_dpi: None,
            buttons: Vec::new(),
            supports_lighting: true,
            supports_macros: true,
            simulated: true,
        }
    }
}

impl Backend for MockBackend {
    fn name(&self) -> &'static str {
        "Demo devices (simulated)"
    }

    fn list_devices(&self) -> Vec<Device> {
        vec![MockBackend::mouse(), MockBackend::keyboard()]
    }

    fn apply_profile(&self, profile: &Profile) -> Result<Vec<String>, String> {
        let mouse = &profile.mouse;
        let stages: Vec<String> = mouse.dpi_stages.iter().map(|d| d.to_string()).collect();
        let remapped = mouse
            .bindings
            .iter()
            .filter(|b| b.action != Action::Default)
            .count();
        let mut log = vec![
            format!("Applying profile \"{}\"", profile.name),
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
        for line in &log {
            println!("[mock] {line}");
        }
        Ok(log)
    }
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

    #[test]
    fn mock_lists_a_mouse_and_a_keyboard() {
        let devices = MockBackend.list_devices();
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].kind, DeviceKind::Mouse);
        assert_eq!(devices[0].buttons.len(), 6);
        assert_eq!(devices[1].kind, DeviceKind::Keyboard);
    }

    #[test]
    fn mock_applies_the_default_profile() {
        let store = Store::new_default();
        let log = MockBackend.apply_profile(&store.profiles[0]).unwrap();
        assert!(log[0].contains("Default"));
    }

    #[test]
    fn devices_serialize_in_camel_case() {
        let json = serde_json::to_string(&MockBackend::mouse()).unwrap();
        assert!(json.contains("\"maxDpi\":26000"));
        assert!(json.contains("\"kind\":\"mouse\""));
    }
}
