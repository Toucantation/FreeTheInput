//! The data FreeTheInput saves: profiles, their per-device settings and macros.
//!
//! Everything here is serialized as camelCase JSON so the UI (ui/js/model.js)
//! can read and write it directly. Keep the two files in step.

use serde::{Deserialize, Serialize};

pub const STORE_VERSION: u32 = 1;
pub const MIN_DPI: u32 = 100;
pub const MAX_DPI: u32 = 26_000;
pub const MAX_DPI_STAGES: usize = 5;
pub const POLLING_RATES: [u32; 4] = [125, 250, 500, 1000];
pub const DEFAULT_PROFILE_ID: &str = "default";

/// Everything that gets written to `profiles.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    #[serde(default = "store_version")]
    pub version: u32,
    #[serde(default)]
    pub active_profile_id: String,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    /// Macros shared between profiles: each is in the profiles it lists, or every profile.
    #[serde(default)]
    pub shared_macros: Vec<Macro>,
    /// App-wide settings (device sources).
    #[serde(default)]
    pub settings: AppSettings,
}

/// App-wide settings, edited on the Settings screen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    /// Use OpenRGB's SDK server to control lighting on real devices.
    pub openrgb_enabled: bool,
    pub openrgb_host: String,
    pub openrgb_port: u16,
    /// Show the pretend demo mouse and keyboard.
    pub demo_devices: bool,
    /// Talk to Logitech mice and keyboards directly (USB or receiver).
    pub logitech_enabled: bool,
    /// Let FreeTheInput set DPI and polling rate on Logitech mice, switching
    /// them from their built-in profile to computer control. Turned back on
    /// every time the app starts (store.rs).
    pub logitech_dpi_takeover: bool,
    /// Stop Logitech mice and keyboards from dimming and turning their
    /// lights off when idle.
    pub keep_lights_on: bool,
    /// Add a profile when a Steam game starts that has none.
    pub auto_add_games: bool,
    /// Closing the window keeps FreeTheInput running in the tray.
    pub close_to_tray: bool,
    /// Start FreeTheInput (in the tray) when you log in.
    pub start_with_computer: bool,
    /// Show a notification when the active profile changes.
    pub notify_profile_change: bool,
    /// While a game is played, show its profile's macro buttons and the
    /// macros' names in a corner of the screen (overlay.rs).
    pub game_overlay: bool,
    /// Where the overlay goes on the screen (moved with "Move overlay" in
    /// Settings), for games without their own spot (Profile::
    /// overlay_position); None: the top-right corner.
    pub overlay_position: Option<OverlayPosition>,
    /// The number each G-key sends on keyboards that report them by number
    /// (G915 X), G1 first, learned with "Set up G-keys" in Map Keybinds.
    /// Empty: the usual numbers.
    pub gkey_ids: Vec<u8>,
    /// Read F13–F21 as G1–G9 while a G915 X is connected (its G-keys type
    /// those until G HUB sets them up).
    pub gkeys_as_fkeys: bool,
    /// Always use `always_dpi_value` on mice, in every profile: the profiles'
    /// DPI stages and the DPI up/down/cycle buttons are left out (sniper
    /// mode still works while its button is held).
    pub always_dpi: bool,
    pub always_dpi_value: u32,
    /// FreeTheInput runs Corsair Commanders itself while it's open: the fan
    /// lighting, the fan speeds and live readings (no blinking).
    pub corsair_control: bool,
    /// Look for a newer version when FreeTheInput starts and once a day
    /// (builds that can update; see updater.rs).
    pub check_updates: bool,
    /// Install a newer version as soon as it's found (installed copies, not
    /// the portable one); otherwise Settings offers it.
    pub install_updates: bool,
    /// How the keyboard is drawn in Map Keybinds; None until its size has
    /// been picked. Now only used for Logitech keyboards without their own
    /// entry in `keyboard_layouts` (it's what earlier versions saved).
    pub keyboard_layout: Option<KeyboardLayout>,
    /// Each keyboard's drawing, by its device id.
    pub keyboard_layouts: std::collections::BTreeMap<String, KeyboardLayout>,
}

/// The keyboard drawing in Map Keybinds: its size, and the keys once the
/// layout has been edited (until then it's drawn from the size).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardLayout {
    /// "full" (with a number pad) or "compact".
    pub size: String,
    #[serde(default)]
    pub keys: Option<Vec<LayoutKey>>,
}

/// One key on an edited keyboard drawing, in key units (1 = a letter key).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LayoutKey {
    /// KeyboardEvent.code, or G1–G9.
    pub code: String,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// "key" (rounded) or "circle".
    #[serde(default)]
    pub shape: String,
}

/// Most keyboards whose layouts are kept.
pub const MAX_KEYBOARD_LAYOUTS: usize = 32;

/// Most keys an edited layout may have.
pub const MAX_LAYOUT_KEYS: usize = 300;

impl KeyboardLayout {
    /// Keeps sizes, positions and labels sensible.
    fn normalize(&mut self) {
        if self.size != "compact" {
            self.size = "full".into();
        }
        if let Some(keys) = &mut self.keys {
            keys.truncate(MAX_LAYOUT_KEYS);
            for k in keys.iter_mut() {
                let fix =
                    |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { lo };
                k.x = fix(k.x, 0.0, 60.0);
                k.y = fix(k.y, 0.0, 30.0);
                k.w = fix(k.w, 0.5, 12.0);
                k.h = fix(k.h, 0.5, 6.0);
                if k.shape != "circle" {
                    k.shape = "key".into();
                }
                k.label = k.label.chars().take(12).collect();
                k.code = k.code.chars().take(40).collect();
            }
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            openrgb_enabled: true,
            openrgb_host: crate::openrgb::DEFAULT_HOST.to_string(),
            openrgb_port: crate::openrgb::DEFAULT_PORT,
            demo_devices: true,
            logitech_enabled: true,
            logitech_dpi_takeover: true,
            keep_lights_on: true,
            auto_add_games: true,
            // Many Linux desktops have no tray, so there it's opt-in.
            close_to_tray: cfg!(windows),
            start_with_computer: false,
            notify_profile_change: true,
            game_overlay: false,
            overlay_position: None,
            gkey_ids: Vec::new(),
            // Off unless asked for: F13–F21 are left alone.
            gkeys_as_fkeys: false,
            always_dpi: false,
            always_dpi_value: 800,
            corsair_control: false,
            check_updates: true,
            install_updates: false,
            keyboard_layout: None,
            keyboard_layouts: std::collections::BTreeMap::new(),
        }
    }
}

impl AppSettings {
    fn normalize(&mut self) {
        self.openrgb_host = self.openrgb_host.trim().to_string();
        if self.openrgb_host.is_empty() {
            self.openrgb_host = crate::openrgb::DEFAULT_HOST.to_string();
        }
        if self.openrgb_port == 0 {
            self.openrgb_port = crate::openrgb::DEFAULT_PORT;
        }
        self.always_dpi_value = clamp_dpi(self.always_dpi_value);
        self.overlay_position = self.overlay_position.and_then(OverlayPosition::checked);
    }

    /// The DPI every profile uses, if "Always use one DPI" is on.
    pub fn fixed_dpi(&self) -> Option<u32> {
        self.always_dpi.then_some(self.always_dpi_value)
    }
}

/// Where the overlay sits: how far across the room the screen leaves it,
/// from 0 (left, top) to 1 (right, bottom). So it keeps its place on any
/// screen size, and at the bottom it grows upwards.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct OverlayPosition {
    pub x: f64,
    pub y: f64,
}

impl OverlayPosition {
    /// Clamped to 0–1; None if it isn't a number.
    pub fn checked(self) -> Option<Self> {
        (self.x.is_finite() && self.y.is_finite()).then(|| OverlayPosition {
            x: self.x.clamp(0.0, 1.0),
            y: self.y.clamp(0.0, 1.0),
        })
    }
}

fn store_version() -> u32 {
    STORE_VERSION
}

impl Store {
    /// The store a brand-new install starts with: a single "Default" profile.
    pub fn new_default() -> Self {
        Store {
            version: STORE_VERSION,
            active_profile_id: DEFAULT_PROFILE_ID.to_string(),
            profiles: vec![Profile::new(DEFAULT_PROFILE_ID, "Default")],
            shared_macros: Vec::new(),
            settings: AppSettings::default(),
        }
    }

    /// Repairs anything out of range so the rest of the app can trust the data.
    pub fn normalize(&mut self) {
        self.version = STORE_VERSION;
        if self.profiles.is_empty() {
            self.profiles
                .push(Profile::new(DEFAULT_PROFILE_ID, "Default"));
        }
        for profile in &mut self.profiles {
            profile.normalize();
        }
        if let Some(layout) = &mut self.settings.keyboard_layout {
            layout.normalize();
        }
        // A few keyboards at most; drop the rest (oldest ids last is fine).
        while self.settings.keyboard_layouts.len() > MAX_KEYBOARD_LAYOUTS {
            self.settings.keyboard_layouts.pop_last();
        }
        for layout in self.settings.keyboard_layouts.values_mut() {
            layout.normalize();
        }
        let active_exists = self.profiles.iter().any(|p| p.id == self.active_profile_id);
        if !active_exists {
            self.active_profile_id = self.profiles[0].id.clone();
        }
        let known: Vec<String> = self.profiles.iter().map(|p| p.id.clone()).collect();
        for m in &mut self.shared_macros {
            m.normalize();
            // Forget profiles that no longer exist.
            if let Some(ids) = &mut m.profiles {
                ids.retain(|id| known.contains(id));
                ids.dedup();
            }
        }
        // A macro shared with no profile that still exists can't be used.
        self.shared_macros
            .retain(|m| m.profiles.as_ref().map_or(true, |ids| !ids.is_empty()));
        self.settings.normalize();
    }

    /// Gives a new profile the macros shared with some profiles that
    /// `from` has, so a copy of a profile keeps its macros.
    pub fn share_like(&mut self, from: &str, to: &str) {
        for m in &mut self.shared_macros {
            if let Some(ids) = &mut m.profiles {
                if ids.iter().any(|id| id == from) && !ids.iter().any(|id| id == to) {
                    ids.push(to.to_string());
                }
            }
        }
    }

    /// Checks for problems that can't be repaired automatically.
    pub fn validate(&self) -> Result<(), String> {
        let mut ids: Vec<&str> = Vec::new();
        for profile in &self.profiles {
            if profile.id.trim().is_empty() {
                return Err("Every profile needs an id.".into());
            }
            if profile.name.trim().is_empty() {
                return Err("Profile names can't be empty.".into());
            }
            if ids.contains(&profile.id.as_str()) {
                return Err(format!("Two profiles share the id \"{}\".", profile.id));
            }
            ids.push(profile.id.as_str());
        }
        Ok(())
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Executable name of the game this profile belongs to, e.g. "game.exe".
    #[serde(default)]
    pub linked_game: Option<String>,
    /// Switch to this profile automatically when the linked game starts.
    #[serde(default)]
    pub auto_switch: bool,
    /// The linked game's folder (Steam) or program path. A program running
    /// from here counts as the game.
    #[serde(default)]
    pub game_path: Option<String>,
    /// The profile's picture, as a data: URL (game cover art or icon).
    #[serde(default)]
    pub art: Option<String>,
    /// Tile color shown on the Profiles screen.
    #[serde(default = "default_tile_color")]
    pub color: String,
    #[serde(default)]
    pub mouse: MouseSettings,
    #[serde(default)]
    pub keyboard: KeyboardSettings,
    /// Macros that only exist in this profile.
    #[serde(default)]
    pub macros: Vec<Macro>,
    /// Fan speed in percent for each Corsair Commander (by its key, see
    /// corsair::Commander). A Commander not listed keeps its own settings.
    #[serde(default)]
    pub fans: std::collections::BTreeMap<String, u8>,
    /// The lighting of the fans on Corsair Commanders (when FreeTheInput
    /// runs them, Settings: corsair_control).
    #[serde(default)]
    pub fan_lighting: Lighting,
    /// Commanders (by key) whose fans follow the graphics card's
    /// temperature (while FreeTheInput runs them), along `gpu_curve`. Their
    /// entry in `fans` is kept for when they're set back to a fixed speed.
    #[serde(default)]
    pub fans_follow_gpu: std::collections::BTreeSet<String>,
    #[serde(default)]
    pub gpu_curve: GpuCurve,
    /// Where the in-game overlay goes while this game is played (moved on
    /// the profile's page); None: the spot in Settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_position: Option<OverlayPosition>,
}

/// Fan speed by graphics card temperature: `quiet_percent` up to
/// `quiet_temp`, rising in a straight line to `full_percent` at `full_temp`
/// and above.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct GpuCurve {
    pub quiet_temp: u8,
    pub quiet_percent: u8,
    pub full_temp: u8,
    pub full_percent: u8,
}

impl Default for GpuCurve {
    fn default() -> Self {
        GpuCurve {
            quiet_temp: 50,
            quiet_percent: 30,
            full_temp: 80,
            full_percent: 100,
        }
    }
}

impl GpuCurve {
    /// The fan speed for a temperature.
    pub fn percent(&self, celsius: f32) -> u8 {
        let (t0, t1) = (f32::from(self.quiet_temp), f32::from(self.full_temp));
        let (p0, p1) = (f32::from(self.quiet_percent), f32::from(self.full_percent));
        let f = ((celsius - t0) / (t1 - t0).max(1.0)).clamp(0.0, 1.0);
        let pct = (p0 + (p1 - p0) * f).round() as u8;
        pct.clamp(crate::corsair::MIN_PERCENT, 100)
    }

    /// Sensible values: 30–95 °C with the full point at least 5 °C above
    /// the quiet one, speeds from the minimum to 100 %, full ≥ quiet.
    pub fn normalize(&mut self) {
        self.quiet_temp = self.quiet_temp.clamp(30, 90);
        self.full_temp = self.full_temp.clamp(self.quiet_temp + 5, 95);
        self.quiet_percent = self.quiet_percent.clamp(crate::corsair::MIN_PERCENT, 100);
        self.full_percent = self.full_percent.clamp(self.quiet_percent, 100);
    }
}

/// Most Commanders a profile keeps a fan speed for.
pub const MAX_FAN_CONTROLLERS: usize = 16;

/// Largest profile picture kept, in characters of its data: URL.
pub const MAX_ART_LEN: usize = 1_500_000;

fn default_tile_color() -> String {
    "#2A3550".to_string()
}

impl Profile {
    pub fn new(id: &str, name: &str) -> Self {
        Profile {
            id: id.to_string(),
            name: name.to_string(),
            linked_game: None,
            auto_switch: false,
            game_path: None,
            art: None,
            color: default_tile_color(),
            mouse: MouseSettings::default(),
            keyboard: KeyboardSettings::default(),
            macros: Vec::new(),
            fans: std::collections::BTreeMap::new(),
            fan_lighting: Lighting::default(),
            fans_follow_gpu: std::collections::BTreeSet::new(),
            gpu_curve: GpuCurve::default(),
            overlay_position: None,
        }
    }

    fn normalize(&mut self) {
        self.overlay_position = self.overlay_position.and_then(OverlayPosition::checked);
        // Fan speeds: never below the minimum (fans keep turning), at most
        // 100 %, for a sensible number of controllers.
        self.fans
            .retain(|k, _| !k.trim().is_empty() && k.len() <= 200);
        while self.fans.len() > MAX_FAN_CONTROLLERS {
            let last = self.fans.keys().next_back().cloned().unwrap_or_default();
            self.fans.remove(&last);
        }
        for p in self.fans.values_mut() {
            *p = (*p).clamp(crate::corsair::MIN_PERCENT, 100);
        }
        self.fan_lighting.normalize();
        self.fans_follow_gpu
            .retain(|k| !k.trim().is_empty() && k.len() <= 200);
        while self.fans_follow_gpu.len() > MAX_FAN_CONTROLLERS {
            self.fans_follow_gpu.pop_last();
        }
        self.gpu_curve.normalize();
        self.name = self.name.trim().to_string();
        if self.name.is_empty() {
            self.name = "Untitled profile".to_string();
        }
        let blank_game = self
            .linked_game
            .as_deref()
            .map(|game| game.trim().is_empty())
            .unwrap_or(false);
        if blank_game {
            self.linked_game = None;
        }
        if self
            .game_path
            .as_deref()
            .is_some_and(|p| p.trim().is_empty())
        {
            self.game_path = None;
        }
        // Only pictures, and not huge ones (the window shrinks them first).
        let bad_art = self
            .art
            .as_deref()
            .is_some_and(|a| !a.starts_with("data:image/") || a.len() > MAX_ART_LEN);
        if bad_art {
            self.art = None;
        }
        if !is_hex_color(&self.color) {
            self.color = default_tile_color();
        }
        self.mouse.normalize();
        self.keyboard.lighting.normalize();
        for m in &mut self.macros {
            m.normalize();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct MouseSettings {
    pub dpi_stages: Vec<u32>,
    pub active_dpi_stage: usize,
    pub sniper: Sniper,
    pub polling_rate_hz: u32,
    pub lift_off: LiftOff,
    pub angle_snapping: bool,
    pub bindings: Vec<Binding>,
    pub lighting: Lighting,
}

impl Default for MouseSettings {
    fn default() -> Self {
        MouseSettings {
            dpi_stages: vec![400, 800, 1600, 3200, 6400],
            active_dpi_stage: 1,
            sniper: Sniper::default(),
            polling_rate_hz: 1000,
            lift_off: LiftOff::Low,
            angle_snapping: false,
            bindings: Vec::new(),
            lighting: Lighting::default(),
        }
    }
}

impl MouseSettings {
    fn normalize(&mut self) {
        for dpi in &mut self.dpi_stages {
            *dpi = clamp_dpi(*dpi);
        }
        self.dpi_stages.truncate(MAX_DPI_STAGES);
        if self.dpi_stages.is_empty() {
            self.dpi_stages.push(800);
        }
        if self.active_dpi_stage >= self.dpi_stages.len() {
            self.active_dpi_stage = 0;
        }
        self.sniper.dpi = clamp_dpi(self.sniper.dpi);
        if !POLLING_RATES.contains(&self.polling_rate_hz) {
            self.polling_rate_hz = 1000;
        }
        self.lighting.normalize();
    }
}

fn clamp_dpi(dpi: u32) -> u32 {
    let clamped = dpi.clamp(MIN_DPI, MAX_DPI);
    // Most sensors step in 50s.
    (clamped / 50) * 50
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Sniper {
    pub enabled: bool,
    /// Id of the mouse button that is held to activate sniper mode.
    pub button: String,
    pub dpi: u32,
}

impl Default for Sniper {
    fn default() -> Self {
        Sniper {
            enabled: false,
            button: "dpi".to_string(),
            dpi: 400,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum LiftOff {
    #[default]
    Low,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct KeyboardSettings {
    /// Keys that do something other than normal. Keys not listed act as usual.
    pub remaps: Vec<Binding>,
    pub lighting: Lighting,
}

/// What one physical input (a mouse button id, or a key name) does.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub input: String,
    pub action: Action,
    /// Optional label shown in the UI, e.g. "Melee".
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// Whatever the button normally does.
    Default,
    Keystroke {
        key: String,
        #[serde(default)]
        ctrl: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        alt: bool,
    },
    MouseFunction {
        function: String,
    },
    Macro {
        id: String,
    },
    Media {
        function: String,
    },
    Launch {
        path: String,
    },
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Macro {
    pub id: String,
    pub name: String,
    pub delay_mode: DelayMode,
    pub fixed_delay_ms: u32,
    pub play_mode: PlayMode,
    pub steps: Vec<MacroStep>,
    /// For a shared macro: the profiles it was deleted from ("Delete for
    /// this profile"); it stays shared with every other profile.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden_in: Vec<String>,
    /// Only for a shared macro: the ids of the profiles it's in.
    /// `None` means every profile (macros saved by older versions).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profiles: Option<Vec<String>>,
}

impl Default for Macro {
    fn default() -> Self {
        Macro {
            id: String::new(),
            name: "New macro".to_string(),
            delay_mode: DelayMode::Recorded,
            fixed_delay_ms: 30,
            play_mode: PlayMode::Once,
            steps: Vec::new(),
            hidden_in: Vec::new(),
            profiles: None,
        }
    }
}

impl Macro {
    /// Whether this shared macro is available in the profile.
    pub fn shared_with(&self, profile_id: &str) -> bool {
        !self.hidden_in.iter().any(|id| id == profile_id)
            && self
                .profiles
                .as_ref()
                .map_or(true, |ids| ids.iter().any(|id| id == profile_id))
    }

    fn normalize(&mut self) {
        self.name = self.name.trim().to_string();
        if self.name.is_empty() {
            self.name = "Untitled macro".to_string();
        }
        self.fixed_delay_ms = self.fixed_delay_ms.min(10_000);
        for step in &mut self.steps {
            if let MacroStep::Wait { ms } = step {
                *ms = (*ms).min(60_000);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum DelayMode {
    /// Use the waits recorded between steps.
    #[default]
    Recorded,
    /// Ignore recorded waits and use `fixed_delay_ms` between every step.
    Fixed,
    /// Play every step back to back.
    #[serde(rename = "none")]
    NoDelay,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum PlayMode {
    #[default]
    Once,
    WhileHeld,
    /// Repeats until pressed again.
    Toggle,
    /// Holds the keys and mouse buttons it presses down until pressed again
    /// (a "latch": one key held without repeating, e.g. to keep walking).
    Hold,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MacroStep {
    KeyDown {
        key: String,
    },
    KeyUp {
        key: String,
    },
    Wait {
        ms: u32,
    },
    /// A full click (down and up).
    Mouse {
        button: String,
    },
    /// A mouse button held down until a matching MouseUp.
    MouseDown {
        button: String,
    },
    MouseUp {
        button: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Lighting {
    pub effect: Effect,
    pub color: String,
    /// 0–100
    pub brightness: u8,
    /// 0–100, ignored by effects that don't move.
    pub speed: u8,
    pub off_when_sleeping: bool,
    /// More colors after `color`, for the effects that combine colors
    /// (Swirl, Alternate; fans only for now). At most 3.
    #[serde(default)]
    pub colors: Vec<String>,
}

/// Most colors an effect combines (`color` and up to 3 more).
pub const MAX_COLORS: usize = 4;

impl Default for Lighting {
    fn default() -> Self {
        Lighting {
            effect: Effect::Static,
            color: "#C6F432".to_string(),
            brightness: 80,
            speed: 50,
            off_when_sleeping: true,
            colors: Vec::new(),
        }
    }
}

impl Lighting {
    fn normalize(&mut self) {
        self.brightness = self.brightness.min(100);
        self.speed = self.speed.min(100);
        if !is_hex_color(&self.color) {
            self.color = Lighting::default().color;
        }
        self.colors.retain(|c| is_hex_color(c));
        self.colors.truncate(MAX_COLORS - 1);
    }

    /// Every color, `color` first.
    pub fn palette(&self) -> Vec<&str> {
        std::iter::once(self.color.as_str())
            .chain(self.colors.iter().map(String::as_str))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    #[default]
    Static,
    Breathing,
    Spectrum,
    Reactive,
    Cycle,
    /// The colors turning around each fan, blended (e.g. red and blue).
    Swirl,
    /// The colors taking turns, fan by fan.
    Alternate,
    Off,
}

fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_layout_is_kept_sensible() {
        let mut store = Store::new_default();
        store.settings.keyboard_layout = Some(KeyboardLayout {
            size: "weird".into(),
            keys: Some(vec![LayoutKey {
                code: "KeyA".into(),
                label: "A very long label indeed".into(),
                x: -3.0,
                y: f32::NAN,
                w: 0.0,
                h: 99.0,
                shape: "star".into(),
            }]),
        });
        store.normalize();
        let layout = store.settings.keyboard_layout.clone().unwrap();
        assert_eq!(layout.size, "full");
        // Per-keyboard layouts are kept sensible too.
        store.settings.keyboard_layouts.insert(
            "hid-1-2-keyboard".into(),
            KeyboardLayout {
                size: "compact".into(),
                keys: None,
            },
        );
        store.settings.keyboard_layouts.insert(
            "x".into(),
            KeyboardLayout {
                size: "odd".into(),
                keys: None,
            },
        );
        store.normalize();
        assert_eq!(
            store.settings.keyboard_layouts["hid-1-2-keyboard"].size,
            "compact"
        );
        assert_eq!(store.settings.keyboard_layouts["x"].size, "full");
        let k = &layout.keys.unwrap()[0];
        assert_eq!((k.x, k.y, k.w, k.h), (0.0, 0.0, 0.5, 6.0));
        assert_eq!(k.shape, "key");
        assert_eq!(k.label.chars().count(), 12);
    }

    #[test]
    fn default_store_round_trips() {
        let store = Store::new_default();
        let json = serde_json::to_string(&store).unwrap();
        let back: Store = serde_json::from_str(&json).unwrap();
        assert_eq!(store, back);
        assert!(json.contains("\"activeProfileId\":\"default\""));
    }

    #[test]
    fn reads_json_written_by_the_ui() {
        // Shape produced by ui/js/model.js. If this test breaks, the UI and
        // the Rust model have drifted apart.
        let json = r##"{
          "version": 1,
          "activeProfileId": "p-fps",
          "profiles": [{
            "id": "p-fps",
            "name": "FPS",
            "linkedGame": "game.exe",
            "autoSwitch": true,
            "color": "#3A2A50",
            "mouse": {
              "dpiStages": [400, 800, 1600],
              "activeDpiStage": 1,
              "sniper": { "enabled": true, "button": "dpi", "dpi": 400 },
              "pollingRateHz": 1000,
              "liftOff": "high",
              "angleSnapping": false,
              "bindings": [
                { "input": "side_front", "label": "Melee",
                  "action": { "type": "keystroke", "key": "V", "ctrl": false, "shift": false, "alt": false } },
                { "input": "side_back", "label": null, "action": { "type": "macro", "id": "m-1" } },
                { "input": "middle", "label": null, "action": { "type": "mouseFunction", "function": "Back" } },
                { "input": "right", "label": null, "action": { "type": "default" } },
                { "input": "left", "label": null, "action": { "type": "media", "function": "Mute" } },
                { "input": "dpi", "label": null, "action": { "type": "launch", "path": "C:/Games/thing.exe" } }
              ],
              "lighting": { "effect": "breathing", "color": "#2EE6D6", "brightness": 60, "speed": 40, "offWhenSleeping": true }
            },
            "keyboard": {
              "remaps": [ { "input": "CapsLock", "label": null, "action": { "type": "disabled" } } ],
              "lighting": { "effect": "spectrum", "color": "#C6F432", "brightness": 80, "speed": 50, "offWhenSleeping": false }
            },
            "macros": [{
              "id": "m-1", "name": "Quick buy", "delayMode": "none", "fixedDelayMs": 30, "playMode": "whileHeld",
              "steps": [
                { "type": "keyDown", "key": "B" }, { "type": "wait", "ms": 30 },
                { "type": "keyUp", "key": "B" }, { "type": "mouse", "button": "left" }
              ]
            }]
          }],
          "sharedMacros": []
        }"##;
        let mut store: Store = serde_json::from_str(json).unwrap();
        store.normalize();
        store.validate().unwrap();
        let p = store.profile("p-fps").unwrap();
        assert_eq!(p.mouse.lift_off, LiftOff::High);
        assert_eq!(p.macros[0].delay_mode, DelayMode::NoDelay);
        assert_eq!(p.macros[0].play_mode, PlayMode::WhileHeld);
        assert_eq!(p.keyboard.lighting.effect, Effect::Spectrum);
        assert!(matches!(p.mouse.bindings[1].action, Action::Macro { .. }));
        // Writing it back out keeps the UI's spelling.
        let out = serde_json::to_string(&store).unwrap();
        assert!(out.contains("\"delayMode\":\"none\""));
        assert!(out.contains("\"type\":\"mouseFunction\""));
    }

    #[test]
    fn reads_a_store_saved_by_the_real_ui() {
        // Saved by clicking through every screen of the UI in a browser.
        let json = include_str!("../tests/fixtures/ui-store.json");
        let mut store: Store = serde_json::from_str(json).unwrap();
        let before = store.clone();
        store.normalize();
        store.validate().unwrap();
        assert_eq!(
            store, before,
            "the UI saved something the backend had to repair"
        );
        assert_eq!(store.shared_macros.len(), 1);
    }

    #[test]
    fn fan_speeds_are_kept_in_range() {
        let mut p = Profile::new("a", "A");
        p.fans.insert("0c2a:X".into(), 5);
        p.fans.insert("0c2a:Y".into(), 250);
        p.fans.insert(" ".into(), 50);
        p.normalize();
        assert_eq!(p.fans.len(), 2);
        assert_eq!(p.fans["0c2a:X"], crate::corsair::MIN_PERCENT);
        assert_eq!(p.fans["0c2a:Y"], 100);
    }

    #[test]
    fn normalize_repairs_bad_values() {
        let mut store = Store {
            version: 0,
            active_profile_id: "missing".into(),
            profiles: vec![Profile::new("a", "  A  ")],
            shared_macros: vec![],
            settings: AppSettings {
                openrgb_host: "  ".into(),
                openrgb_port: 0,
                ..AppSettings::default()
            },
        };
        store.profiles[0].mouse.dpi_stages = vec![5, 90_000, 801, 1, 2, 3, 4];
        store.profiles[0].mouse.active_dpi_stage = 9;
        store.profiles[0].mouse.polling_rate_hz = 333;
        store.profiles[0].mouse.lighting.brightness = 250;
        store.profiles[0].keyboard.lighting.color = "red".into();
        store.normalize();

        let p = &store.profiles[0];
        assert_eq!(store.active_profile_id, "a");
        assert_eq!(p.name, "A");
        assert_eq!(p.mouse.dpi_stages, vec![100, 26_000, 800, 100, 100]);
        assert_eq!(p.mouse.active_dpi_stage, 0);
        assert_eq!(p.mouse.polling_rate_hz, 1000);
        assert_eq!(p.mouse.lighting.brightness, 100);
        assert_eq!(p.keyboard.lighting.color, "#C6F432");
        assert_eq!(store.settings.openrgb_host, "127.0.0.1");
        assert_eq!(store.settings.openrgb_port, 6742);
    }

    #[test]
    fn empty_store_gets_a_default_profile() {
        let mut store: Store = serde_json::from_str("{}").unwrap();
        store.normalize();
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.active_profile_id, DEFAULT_PROFILE_ID);
    }

    #[test]
    fn always_dpi_is_kept_in_range_and_off_by_default() {
        let mut s = AppSettings::default();
        assert_eq!(s.fixed_dpi(), None);
        s.always_dpi = true;
        s.always_dpi_value = 90_000;
        s.normalize();
        assert_eq!(s.fixed_dpi(), Some(MAX_DPI));
        s.always_dpi_value = 5;
        s.normalize();
        assert_eq!(s.fixed_dpi(), Some(MIN_DPI));
    }

    #[test]
    fn validate_rejects_duplicate_ids() {
        let mut store = Store::new_default();
        store
            .profiles
            .push(Profile::new(DEFAULT_PROFILE_ID, "Copy"));
        assert!(store.validate().is_err());
    }

    #[test]
    fn macro_shared_with_some_profiles() {
        let mut store = Store::new_default();
        store.profiles.push(Profile::new("p2", "Second"));
        store.profiles.push(Profile::new("p3", "Third"));
        store.shared_macros.push(Macro {
            id: "m1".into(),
            profiles: Some(vec!["default".into(), "p3".into(), "gone".into()]),
            ..Macro::default()
        });
        store.shared_macros.push(Macro {
            id: "everywhere".into(),
            ..Macro::default()
        });
        store.normalize();

        let m = &store.shared_macros[0];
        assert_eq!(
            m.profiles.as_deref(),
            Some(&["default".to_string(), "p3".to_string()][..])
        );
        assert!(m.shared_with("default") && m.shared_with("p3") && !m.shared_with("p2"));
        assert!(store.shared_macros[1].shared_with("p2"));

        // Shared with every profile: no "profiles" key in the JSON, as before.
        let json = serde_json::to_value(&store).unwrap();
        assert!(json["sharedMacros"][1].get("profiles").is_none());
        assert_eq!(json["sharedMacros"][0]["profiles"][1], "p3");

        // A copy of a profile keeps its macros.
        store.share_like("p3", "p4");
        assert!(store.shared_macros[0].shared_with("p4"));
        assert!(!store.shared_macros[0].shared_with("p2"));
    }

    #[test]
    fn macro_shared_with_no_existing_profile_is_dropped() {
        let mut store = Store::new_default();
        store.shared_macros.push(Macro {
            id: "m1".into(),
            profiles: Some(vec!["gone".into()]),
            ..Macro::default()
        });
        store.normalize();
        assert!(store.shared_macros.is_empty());
    }

    #[test]
    fn gpu_curve_speeds() {
        let c = GpuCurve::default();
        assert_eq!(c.percent(20.0), 30);
        assert_eq!(c.percent(50.0), 30);
        assert_eq!(c.percent(65.0), 65);
        assert_eq!(c.percent(80.0), 100);
        assert_eq!(c.percent(95.0), 100);
        // Never below the minimum.
        let low = GpuCurve {
            quiet_percent: 0,
            ..c
        };
        assert_eq!(low.percent(20.0), crate::corsair::MIN_PERCENT);
    }

    #[test]
    fn gpu_curve_is_kept_sensible() {
        let mut c = GpuCurve {
            quiet_temp: 70,
            quiet_percent: 90,
            full_temp: 60,
            full_percent: 40,
        };
        c.normalize();
        assert_eq!((c.quiet_temp, c.full_temp), (70, 75));
        assert_eq!((c.quiet_percent, c.full_percent), (90, 90));
        let mut p = Profile::new("a", "A");
        p.fans_follow_gpu.insert(" ".into());
        p.fans_follow_gpu.insert("0c2a:X".into());
        p.normalize();
        assert_eq!(p.fans_follow_gpu.len(), 1);
    }
}
