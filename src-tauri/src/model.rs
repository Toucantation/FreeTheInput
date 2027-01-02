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
/// Id of the Routinist: the keys you set the same way in every profile.
pub const ROUTINIST_ID: &str = "routinist";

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
    /// "Habits" (called the Routinist at first, hence the name): buttons and
    /// keys you set the same way in every game, kept like a profile but not
    /// in the list and never active.
    /// Only what's set in it is copied into a profile when you apply it
    /// there (on the profile's page); nothing else is changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routinist: Option<Profile>,
    /// The Habits' DPI stages (`routinist.mouse`) are part of them: applying
    /// Habits sets a profile's DPI stages too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub routinist_dpi: bool,
}

/// App-wide settings, edited on the Settings screen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    /// Show the pretend demo mouse and keyboard.
    pub demo_devices: bool,
    /// Talk to Logitech mice and keyboards directly (USB or receiver).
    pub logitech_enabled: bool,
    /// Let FreeTheInput set DPI and polling rate on Logitech mice, switching
    /// them from their built-in profile to computer control. Turned back on
    /// every time the app starts (store.rs).
    pub logitech_dpi_takeover: bool,
    /// Add a profile when a Steam game starts that has none.
    pub auto_add_games: bool,
    /// The profile for when no linked game is in front (its id): the last
    /// one picked that isn't a game's. Empty until one is picked.
    pub desktop_profile: String,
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
    /// Leave F13–F21 alone. Otherwise they're read as G1–G9 while a
    /// Logitech keyboard with G-keys is connected (none has F13–F21 keys).
    pub gkeys_off: bool,
    /// A keyboard whose G-keys were set up in G HUB (they send numbers) may
    /// be switched back to typing F13–F21: the user said so.
    pub gkeys_as_fkeys: bool,
    /// The question about that was answered.
    pub gkeys_asked: bool,
    /// Always use `always_dpi_value` on mice, in every profile: the profiles'
    /// DPI stages and the DPI up/down/cycle buttons are left out (sniper
    /// mode still works while its button is held).
    pub always_dpi: bool,
    pub always_dpi_value: u32,
    /// Look for a newer version when FreeTheInput starts and once a day
    /// (builds that can update; see updater.rs).
    pub check_updates: bool,
    /// Install a newer version as soon as it's found (installed copies, not
    /// the portable one); otherwise Settings offers it.
    pub install_updates: bool,
    /// Unlocked with the tester code (Settings → Updates): shows Test builds.
    pub tester: bool,
    /// The test builds to follow, as their release's tag: "test-<branch>",
    /// or "latest-build" for main. Only while `tester` is on.
    pub test_channel: Option<String>,
    /// The patch notes of the update being installed, kept so the new
    /// version can show them once ("What's new"); cleared when read.
    pub update_notes: Option<UpdateNotes>,
    /// The welcome window (first start) has been closed.
    pub welcome_seen: bool,
    /// How the keyboard is drawn in Map Keybinds; None until its size has
    /// been picked. Now only used for Logitech keyboards without their own
    /// entry in `keyboard_layouts` (it's what earlier versions saved).
    pub keyboard_layout: Option<KeyboardLayout>,
    /// Each keyboard's drawing, by its device id.
    pub keyboard_layouts: std::collections::BTreeMap<String, KeyboardLayout>,
    /// Mice picked by hand in Browse mice, for ones the app doesn't
    /// recognize: a mouse's USB id ("046d:4087") to the model's name, which
    /// picks its drawing. Only used by the UI.
    pub mouse_models: std::collections::BTreeMap<String, String>,
    /// Game controllers' drawings picked by hand: a controller's USB id to
    /// the drawing's id ("xbox-elite"). Only used by the UI (controllers.js).
    pub controller_models: std::collections::BTreeMap<String, String>,
    /// Drawings people made of their own mouse from a photo ("Make a
    /// drawing of your mouse"): the mouse's key (as in mouse_models) to the
    /// drawing's SVG. Only used by the UI.
    pub mouse_drawings: std::collections::BTreeMap<String, String>,
    /// Drawings FreeTheInput made by itself of mice it had none of (photos
    /// found online through the lookup service, lookup.rs): the mouse's key
    /// to the drawing's SVG. Only used by the UI.
    pub found_drawings: std::collections::BTreeMap<String, String>,
    /// Find pictures of new mice online (the lookup service).
    pub lookup_online: bool,
    /// Mice without a drawing, by key, as the sketch service knows them:
    /// their sketch's status, this user's answer and when to ask again
    /// (ui/js/autodraw.js). Only used by the UI.
    pub sketch_prompts: std::collections::BTreeMap<String, SketchPrompt>,
    /// A random ID made by FreeTheInput (not from the PC or the person),
    /// sent to the sketch service only to count each user once. Empty
    /// until it's needed.
    pub install_id: String,
    /// The notice about the sketch service (what's sent, the off switch)
    /// has been shown; nothing is sent before.
    pub lookup_notice_seen: bool,
    /// Mice whose side plate comes off (Razer Naga Pro), by name: how many
    /// buttons the plate that's on has. Only used by the UI (plates.js).
    pub side_plates: std::collections::BTreeMap<String, u8>,
    /// Devices added by hand (Add mouse/keyboard/controller) because they
    /// weren't found: shown with the others. Only used by the UI.
    pub manual_devices: Vec<ManualDevice>,
    /// Devices hidden from the Devices page, by their key (USB id, else
    /// device id). Only used by the UI.
    pub hidden_devices: Vec<String>,
    /// The order of the cards on the Devices page, by the same keys; devices
    /// not in it come after. Only used by the UI.
    pub device_order: Vec<String>,
}

/// A mouse without a drawing, as the sketch service knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SketchPrompt {
    /// The service's number for the device (0 until it's been asked).
    pub device: u64,
    /// The sketch shown to the user, if any.
    pub sketch: u64,
    /// "none", "draft", "flagged" or "approved".
    pub status: String,
    /// "Looks good" votes the draft has, of the 3 it needs.
    pub votes: u32,
    /// This user's answer: "", "shown", "good", "wrong" or "not_now".
    pub answer: String,
    /// When they answered, and when the service was last asked (seconds
    /// since 1970).
    pub answered: u64,
    pub checked: u64,
    /// A sketch this user's FreeTheInput made and they haven't answered
    /// about ("Not now"): kept, so it isn't searched for and traced again.
    pub svg: String,
    /// Why there's no sketch, for the device page: "" (there is one, or not
    /// known), "vague", "no_photo", "rejected", "limit" or "failed".
    pub why: String,
}

impl SketchPrompt {
    fn check(&mut self) -> bool {
        let known = |v: &str, list: &[&str]| list.contains(&v);
        if !known(&self.status, &["", "none", "draft", "flagged", "approved"])
            || !known(&self.answer, &["", "shown", "good", "wrong", "not_now"])
        {
            return false;
        }
        if !self.svg.is_empty() && !is_safe_drawing(&self.svg) {
            self.svg.clear();
        }
        if !known(
            &self.why,
            &["", "vague", "no_photo", "rejected", "limit", "failed"],
        ) {
            self.why.clear();
        }
        self.votes = self.votes.min(99);
        true
    }
}

/// A device added by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualDevice {
    /// "manual-…", made up when it's added.
    pub id: String,
    /// "mouse", "keyboard" or "controller".
    pub kind: String,
    pub name: String,
}

impl ManualDevice {
    fn checked(mut self) -> Option<Self> {
        self.name = self.name.trim().chars().take(80).collect();
        let id_ok = self.id.starts_with("manual-")
            && self.id.len() <= 64
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-');
        (id_ok
            && matches!(self.kind.as_str(), "mouse" | "keyboard" | "controller")
            && !self.name.is_empty())
        .then_some(self)
    }
}

/// The keyboard drawing in Map Keybinds: its size, and the keys once the
/// layout has been edited (until then it's drawn from the size).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardLayout {
    /// "full" (with a number pad), "compact" (without), "75", "65" or "60".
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
/// Mice picked by hand (Browse mice) that are remembered.
const MAX_MOUSE_MODELS: usize = 50;
/// Drawings of people's own mice that are kept.
const MAX_MOUSE_DRAWINGS: usize = 16;
/// Drawings found online that are kept.
const MAX_FOUND_DRAWINGS: usize = 32;
/// Mice the sketch service is asked about that are remembered.
const MAX_SKETCH_PROMPTS: usize = 64;
/// Devices added by hand that are kept.
const MAX_MANUAL_DEVICES: usize = 16;
/// Hidden devices that are remembered.
const MAX_HIDDEN_DEVICES: usize = 32;
const MAX_DEVICE_ORDER: usize = 64;
/// Largest drawing kept, in bytes (they're about 5–15 KB).
const MAX_MOUSE_DRAWING_LEN: usize = 64 * 1024;

/// Most keys an edited layout may have.
pub const MAX_LAYOUT_KEYS: usize = 300;

impl KeyboardLayout {
    /// Keeps sizes, positions and labels sensible.
    fn normalize(&mut self) {
        if !["compact", "75", "65", "60"].contains(&self.size.as_str()) {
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
            demo_devices: true,
            logitech_enabled: true,
            logitech_dpi_takeover: true,
            auto_add_games: true,
            desktop_profile: String::new(),
            // Many Linux desktops have no tray, so there it's opt-in.
            close_to_tray: cfg!(windows),
            start_with_computer: false,
            notify_profile_change: true,
            game_overlay: false,
            overlay_position: None,
            gkey_ids: Vec::new(),
            gkeys_off: false,
            gkeys_as_fkeys: false,
            gkeys_asked: false,
            always_dpi: false,
            always_dpi_value: 800,
            check_updates: true,
            install_updates: false,
            tester: false,
            test_channel: None,
            update_notes: None,
            welcome_seen: false,
            keyboard_layout: None,
            keyboard_layouts: std::collections::BTreeMap::new(),
            mouse_models: std::collections::BTreeMap::new(),
            controller_models: std::collections::BTreeMap::new(),
            mouse_drawings: std::collections::BTreeMap::new(),
            found_drawings: std::collections::BTreeMap::new(),
            lookup_online: true,
            sketch_prompts: std::collections::BTreeMap::new(),
            install_id: String::new(),
            lookup_notice_seen: false,
            side_plates: std::collections::BTreeMap::new(),
            manual_devices: Vec::new(),
            hidden_devices: Vec::new(),
            device_order: Vec::new(),
        }
    }
}

/// Whether this is a random install ID as the UI makes them.
pub fn is_install_id(id: &str) -> bool {
    (16..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Whether a drawing someone made is a plain line drawing the UI can show:
/// an <svg> of a sensible size with nothing that runs or loads anything.
pub fn is_safe_drawing(svg: &str) -> bool {
    let lower = svg.to_ascii_lowercase();
    lower.starts_with("<svg")
        && lower.trim_end().ends_with("</svg>")
        && svg.len() <= MAX_MOUSE_DRAWING_LEN
        && ![
            "<script",
            "<image",
            "<foreignobject",
            "href",
            "url(",
            "<!",
            "javascript:",
        ]
        .iter()
        .any(|bad| lower.contains(bad))
        && !lower
            .split(|c: char| c.is_whitespace())
            .any(|w| w.starts_with("on") && w.contains('='))
}

/// A file name for a mouse's drawing: its name in lower case, letters and
/// digits joined by dashes ("Razer Naga V2 Pro" → "razer-naga-v2-pro.svg").
pub fn drawing_file_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let stem: String = out.trim_end_matches('-').chars().take(60).collect();
    format!(
        "{}.svg",
        if stem.is_empty() {
            "my-mouse"
        } else {
            stem.trim_end_matches('-')
        }
    )
}

/// Saves a drawing (checked first) into "drawings" beside the settings file.
pub fn save_mouse_drawing(
    settings_file: &std::path::Path,
    name: &str,
    svg: &str,
) -> Result<std::path::PathBuf, String> {
    if !is_safe_drawing(svg) {
        return Err("That isn't a drawing FreeTheInput made.".into());
    }
    let dir = settings_file
        .parent()
        .ok_or("No settings folder.")?
        .join("drawings");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make the drawings folder: {e}"))?;
    let path = dir.join(drawing_file_name(name));
    std::fs::write(&path, svg).map_err(|e| format!("Couldn't save the drawing: {e}"))?;
    Ok(path)
}

impl AppSettings {
    fn normalize(&mut self) {
        if let Some(n) = &mut self.update_notes {
            n.notes = n.notes.chars().take(20_000).collect();
        }
        self.test_channel = self
            .test_channel
            .take()
            .filter(|t| self.tester && is_test_tag(t));
        self.always_dpi_value = clamp_dpi(self.always_dpi_value);
        self.overlay_position = self.overlay_position.and_then(OverlayPosition::checked);
        self.mouse_models
            .retain(|k, v| (1..=200).contains(&k.len()) && (1..=100).contains(&v.len()));
        while self.mouse_models.len() > MAX_MOUSE_MODELS {
            self.mouse_models.pop_last();
        }
        self.controller_models
            .retain(|k, v| (1..=200).contains(&k.len()) && (1..=100).contains(&v.len()));
        while self.controller_models.len() > MAX_MOUSE_MODELS {
            self.controller_models.pop_last();
        }
        self.mouse_drawings
            .retain(|k, v| (1..=200).contains(&k.len()) && is_safe_drawing(v));
        while self.mouse_drawings.len() > MAX_MOUSE_DRAWINGS {
            self.mouse_drawings.pop_last();
        }
        self.found_drawings
            .retain(|k, v| (1..=200).contains(&k.len()) && is_safe_drawing(v));
        while self.found_drawings.len() > MAX_FOUND_DRAWINGS {
            self.found_drawings.pop_last();
        }
        self.sketch_prompts
            .retain(|k, p| (1..=200).contains(&k.len()) && p.check());
        while self.sketch_prompts.len() > MAX_SKETCH_PROMPTS {
            // The longest unchecked go first.
            let oldest = self
                .sketch_prompts
                .iter()
                .min_by_key(|(_, p)| p.checked)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.sketch_prompts.remove(&k);
            }
        }
        if !is_install_id(&self.install_id) {
            // Made again by the UI (a random one) when it's needed.
            self.install_id.clear();
        }
        self.side_plates
            .retain(|k, n| (1..=100).contains(&k.len()) && *n <= 20);
        while self.side_plates.len() > MAX_MOUSE_MODELS {
            self.side_plates.pop_last();
        }
        let mut ids = std::collections::BTreeSet::new();
        self.manual_devices = std::mem::take(&mut self.manual_devices)
            .into_iter()
            .filter_map(ManualDevice::checked)
            .filter(|d| ids.insert(d.id.clone()))
            .take(MAX_MANUAL_DEVICES)
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        self.hidden_devices
            .retain(|k| (1..=200).contains(&k.len()) && seen.insert(k.clone()));
        self.hidden_devices.truncate(MAX_HIDDEN_DEVICES);
        let mut seen = std::collections::BTreeSet::new();
        self.device_order
            .retain(|k| (1..=200).contains(&k.len()) && seen.insert(k.clone()));
        self.device_order.truncate(MAX_DEVICE_ORDER);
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

/// An update's patch notes, kept across its install (AppSettings).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNotes {
    /// The version they're for.
    pub version: String,
    pub notes: String,
}

/// A tag test builds are published under: "latest-build" (main) or
/// "test-<branch>" (letters, digits, `.`, `_`, `-`).
pub fn is_test_tag(tag: &str) -> bool {
    tag == "latest-build"
        || tag.strip_prefix("test-").is_some_and(|b| {
            !b.is_empty()
                && b.len() <= 100
                && b.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        })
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
            routinist: None,
            routinist_dpi: false,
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
        if let Some(r) = &mut self.routinist {
            r.normalize();
            // Always itself: no game, no macros of its own (it uses macros
            // shared with every profile).
            r.id = ROUTINIST_ID.to_string();
            r.name = "Habits".to_string();
            r.linked_game = None;
            r.game_path = None;
            r.auto_switch = false;
            r.art = None;
            r.macros.clear();
            r.overlay_position = None;
        } else {
            self.routinist_dpi = false;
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
    /// What game controller buttons do (gamepad.rs).
    #[serde(default)]
    pub controller: ControllerSettings,
    /// Macros that only exist in this profile.
    #[serde(default)]
    pub macros: Vec<Macro>,
    /// Where the in-game overlay goes while this game is played (moved on
    /// the profile's page); None: the spot in Settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay_position: Option<OverlayPosition>,
    /// When another profile took over from this one, in milliseconds since
    /// 1970; None: not since this was added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_active: Option<u64>,
}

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
            controller: ControllerSettings::default(),
            macros: Vec::new(),
            overlay_position: None,
            last_active: None,
        }
    }

    fn normalize(&mut self) {
        self.overlay_position = self.overlay_position.and_then(OverlayPosition::checked);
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
}

impl Default for MouseSettings {
    fn default() -> Self {
        MouseSettings {
            dpi_stages: vec![400, 800, 1600, 3200, 6400],
            // 1600: fast enough to get around a big screen before you've
            // set anything up.
            active_dpi_stage: 2,
            sniper: Sniper::default(),
            polling_rate_hz: 1000,
            lift_off: LiftOff::Low,
            angle_snapping: false,
            bindings: Vec::new(),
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

/// Game controller buttons that do something (gamepad.rs), on top of what
/// they do in the game. `input` is a button id from gamepad::BUTTONS.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ControllerSettings {
    pub bindings: Vec<Binding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct KeyboardSettings {
    /// Keys that do something other than normal. Keys not listed act as usual.
    pub remaps: Vec<Binding>,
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
    /// Runs a macro. With `switching` on and `more`, the button holds a
    /// list of macros ([id, ...more]) and runs the one picked (picks.rs);
    /// holding `next` (or `back`) while pressing it picks the next (or
    /// previous) one instead of running it. With `switching` off it runs
    /// `id`, and the list is kept for turning it back on.
    Macro {
        id: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        switching: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next: Option<Modifier>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        back: Option<Modifier>,
    },
    Media {
        function: String,
    },
    Launch {
        path: String,
    },
    Disabled,
}

/// A key held down while pressing a macro button to switch its macro.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Modifier {
    Ctrl,
    Shift,
    Alt,
}

impl Action {
    /// A macro action for one macro.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn run_macro(id: &str) -> Action {
        Action::Macro {
            id: id.to_string(),
            switching: false,
            more: Vec::new(),
            next: None,
            back: None,
        }
    }

    /// The macros a button switches between now: [id, ...more] with
    /// switching on, [id] with it off; empty for any other action.
    pub fn switch_list(&self) -> Vec<&str> {
        match self {
            Action::Macro {
                id,
                switching: false,
                ..
            } => vec![id.as_str()],
            _ => self.macro_ids(),
        }
    }

    /// Every macro a macro action names ([id, ...more], switching on or
    /// off); empty for any other action.
    pub fn macro_ids(&self) -> Vec<&str> {
        match self {
            Action::Macro { id, more, .. } => std::iter::once(id.as_str())
                .chain(more.iter().map(String::as_str))
                .collect(),
            _ => Vec::new(),
        }
    }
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
        // Every shape the UI offers (keyboard-layout.js SHAPES) is kept.
        for size in ["full", "compact", "75", "65", "60"] {
            let mut l = KeyboardLayout {
                size: size.into(),
                keys: None,
            };
            l.normalize();
            assert_eq!(l.size, size);
        }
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
                { "input": "dpi", "label": null, "action": { "type": "launch", "path": "C:/Games/thing.exe" } },
                { "input": "g7", "label": null, "action": { "type": "macro", "id": "m-1", "switching": true, "more": ["m-2"], "next": "ctrl", "back": "alt" } }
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
        assert!(matches!(p.mouse.bindings[1].action, Action::Macro { .. }));
        assert_eq!(p.mouse.bindings[1].action, Action::run_macro("m-1"));
        let list = &p.mouse.bindings[6].action;
        assert_eq!(list.macro_ids(), vec!["m-1", "m-2"]);
        assert_eq!(list.switch_list(), vec!["m-1", "m-2"]);
        assert_eq!(p.mouse.bindings[1].action.switch_list(), vec!["m-1"]);
        assert!(matches!(
            list,
            Action::Macro {
                next: Some(Modifier::Ctrl),
                back: Some(Modifier::Alt),
                ..
            }
        ));
        // Writing it back out keeps the UI's spelling.
        let out = serde_json::to_string(&store).unwrap();
        assert!(out.contains("\"delayMode\":\"none\""));
        assert!(out.contains("\"type\":\"mouseFunction\""));
    }

    #[test]
    fn the_routinist_is_kept_and_stays_itself() {
        let json = r#"{"profiles":[{"id":"a","name":"A"}],
            "routinist":{"id":"x","name":"Mine","linkedGame":"game.exe","autoSwitch":true,
              "macros":[{"id":"m1","name":"M"}],
              "mouse":{"dpiStages":[800],"activeDpiStage":0,"sniper":{"enabled":false,"button":"dpi","dpi":400},
                "pollingRateHz":1000,"liftOff":"low","angleSnapping":false,
                "bindings":[{"input":"side_front","action":{"type":"keystroke","key":"F24"}}]}}}"#;
        let mut store: Store = serde_json::from_str(json).unwrap();
        store.normalize();
        let r = store.routinist.as_ref().unwrap();
        assert_eq!(r.id, ROUTINIST_ID);
        assert_eq!(r.name, "Habits");
        assert!(r.linked_game.is_none() && !r.auto_switch && r.macros.is_empty());
        assert_eq!(r.mouse.bindings.len(), 1);
        // Not a profile: never in the list.
        assert!(store.profile(ROUTINIST_ID).is_none());
        // Saved again, and left out while there's none.
        let out = serde_json::to_string(&store).unwrap();
        assert!(out.contains("\"routinist\""));
        let none = serde_json::to_string(&Store::new_default()).unwrap();
        assert!(!none.contains("routinist"));
    }

    #[test]
    fn test_builds_need_the_tester_code_and_a_test_tag() {
        let mut s = AppSettings {
            test_channel: Some("test-routinist".into()),
            ..AppSettings::default()
        };
        s.normalize();
        assert_eq!(s.test_channel, None, "not unlocked");
        for (tag, ok) in [
            ("test-routinist", true),
            ("latest-build", true),
            ("test-", false),
            ("v0.1.1", false),
            ("test-../x", false),
            ("test-a/b", false),
        ] {
            let mut s = AppSettings {
                tester: true,
                test_channel: Some(tag.into()),
                ..AppSettings::default()
            };
            s.normalize();
            assert_eq!(s.test_channel.is_some(), ok, "{tag}");
        }
    }

    #[test]
    fn picked_mouse_models_are_kept_sensible() {
        let mut s: AppSettings =
            serde_json::from_str(r#"{"mouseModels":{"1532:0095":"Razer Orochi V2","x":""}}"#)
                .unwrap();
        s.normalize();
        assert_eq!(s.mouse_models.len(), 1);
        assert_eq!(s.mouse_models["1532:0095"], "Razer Orochi V2");
        for i in 0..200 {
            s.mouse_models.insert(format!("{i:04x}"), "Mouse".into());
        }
        s.normalize();
        assert_eq!(s.mouse_models.len(), MAX_MOUSE_MODELS);
        // Settings saved before this was added.
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(old.mouse_models.is_empty());
    }

    #[test]
    fn picked_controller_drawings_are_kept_sensible() {
        let mut s: AppSettings = serde_json::from_str(
            r#"{"controllerModels":{"045e:02ea":"xbox-elite","x":"","":"dualsense"}}"#,
        )
        .unwrap();
        s.normalize();
        assert_eq!(s.controller_models.len(), 1);
        assert_eq!(s.controller_models["045e:02ea"], "xbox-elite");
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(old.controller_models.is_empty());
    }

    #[test]
    fn side_plates_are_kept_sensible() {
        let mut s: AppSettings =
            serde_json::from_str(r#"{"sidePlates":{"razer naga pro":12,"":2,"odd":200}}"#).unwrap();
        s.normalize();
        assert_eq!(s.side_plates.len(), 1);
        assert_eq!(s.side_plates["razer naga pro"], 12);
    }

    #[test]
    fn drawings_found_online_are_kept_sensible() {
        let good = r#"<svg viewBox="0 0 1 1"><g id="Device"><path id="body" d="M0 0Z"/></g></svg>"#;
        let mut s = AppSettings::default();
        assert!(s.lookup_online, "on unless turned off");
        s.found_drawings
            .insert("razer viper v3 pro".into(), good.into());
        s.found_drawings
            .insert("bad".into(), "<svg><script/></svg>".into());
        for i in 0..100u64 {
            s.sketch_prompts.insert(
                format!("mouse {i}"),
                SketchPrompt {
                    checked: i,
                    status: "draft".into(),
                    ..Default::default()
                },
            );
        }
        s.sketch_prompts.insert(
            "odd".into(),
            SketchPrompt {
                checked: 1000,
                answer: "maybe".into(),
                ..Default::default()
            },
        );
        s.sketch_prompts.insert(
            "kept".into(),
            SketchPrompt {
                checked: 1000,
                answer: "not_now".into(),
                svg: "<svg><script/></svg>".into(),
                why: "<b>odd</b>".into(),
                ..Default::default()
            },
        );
        s.install_id = "Not A Valid ID!".into();
        s.normalize();
        assert_eq!(
            s.found_drawings.keys().collect::<Vec<_>>(),
            ["razer viper v3 pro"]
        );
        assert_eq!(s.sketch_prompts.len(), MAX_SKETCH_PROMPTS);
        // The most recently checked are kept; unknown answers dropped; an
        // unsafe kept sketch emptied.
        assert!(
            s.sketch_prompts.contains_key("mouse 99") && !s.sketch_prompts.contains_key("mouse 0")
        );
        assert!(!s.sketch_prompts.contains_key("odd"));
        let kept = &s.sketch_prompts["kept"];
        assert!(kept.svg.is_empty() && kept.why.is_empty());
        // Saved by an earlier test build with a photo's address: loads, and
        // the address isn't kept (search results aren't stored).
        let older: SketchPrompt =
            serde_json::from_str(r#"{"device":3,"photo":"https://imgs.search.brave.com/a"}"#)
                .unwrap();
        assert_eq!(older.device, 3);
        assert!(!serde_json::to_string(&older).unwrap().contains("brave"));
        assert!(s.install_id.is_empty(), "a bad install ID is made again");
        s.install_id = "0f8e2c1a-77b4-4c1e-9a55-2d3f6b7c8e90".into();
        s.normalize();
        assert_eq!(s.install_id, "0f8e2c1a-77b4-4c1e-9a55-2d3f6b7c8e90");
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(old.lookup_online && !old.lookup_notice_seen && old.found_drawings.is_empty());
    }

    #[test]
    fn devices_added_by_hand_and_hidden_are_kept_sensible() {
        let mut s: AppSettings = serde_json::from_str(
            r#"{"manualDevices":[
                {"id":"manual-1","kind":"mouse","name":"  My Mouse  "},
                {"id":"manual-1","kind":"mouse","name":"Same id"},
                {"id":"x","kind":"mouse","name":"Bad id"},
                {"id":"manual-2","kind":"toaster","name":"Bad kind"},
                {"id":"manual-3","kind":"keyboard","name":"   "},
                {"id":"manual-4","kind":"controller","name":"Pad"}],
              "hiddenDevices":["046d:c08b","046d:c08b",""],
              "deviceOrder":["b","a","b",""]}"#,
        )
        .unwrap();
        s.normalize();
        let kept: Vec<_> = s
            .manual_devices
            .iter()
            .map(|d| (d.id.as_str(), d.name.as_str()))
            .collect();
        assert_eq!(kept, [("manual-1", "My Mouse"), ("manual-4", "Pad")]);
        assert_eq!(s.hidden_devices, ["046d:c08b"]);
        assert_eq!(s.device_order, ["b", "a"]);
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(old.manual_devices.is_empty() && old.hidden_devices.is_empty());
    }

    #[test]
    fn drawing_files_get_plain_names() {
        assert_eq!(
            drawing_file_name("Razer Naga V2 Pro"),
            "razer-naga-v2-pro.svg"
        );
        assert_eq!(drawing_file_name("  G502 (HERO) / X  "), "g502-hero-x.svg");
        assert_eq!(drawing_file_name("../.."), "my-mouse.svg");
        assert_eq!(drawing_file_name(""), "my-mouse.svg");
        let dir = std::env::temp_dir().join(format!("fti-drawing-{}", std::process::id()));
        let svg = r#"<svg viewBox="0 0 1 1"></svg>"#;
        let path = save_mouse_drawing(&dir.join("settings.json"), "My Mouse", svg).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), svg);
        assert!(
            save_mouse_drawing(&dir.join("settings.json"), "x", "<svg><script/></svg>").is_err()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn own_mouse_drawings_are_kept_only_when_safe() {
        let good = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><g id="Device"><path id="body" d="M1 1L9 9Z"/></g></svg>"#;
        let mut s = AppSettings::default();
        for (k, v) in [
            ("046d:4087", good.to_string()),
            ("a", r#"<svg><script>alert(1)</script></svg>"#.into()),
            ("b", r#"<svg onload="x()"></svg>"#.into()),
            ("c", r#"<svg><image href="x.png"/></svg>"#.into()),
            ("d", r#"<svg><rect style="fill:url(#x)"/></svg>"#.into()),
            ("e", "not a drawing".into()),
            (
                "f",
                format!("<svg>{}</svg>", " ".repeat(MAX_MOUSE_DRAWING_LEN)),
            ),
            ("", good.into()),
        ] {
            s.mouse_drawings.insert(k.into(), v);
        }
        s.normalize();
        assert_eq!(s.mouse_drawings.keys().collect::<Vec<_>>(), ["046d:4087"]);
        for i in 0..40 {
            s.mouse_drawings.insert(format!("{i:04x}"), good.into());
        }
        s.normalize();
        assert_eq!(s.mouse_drawings.len(), MAX_MOUSE_DRAWINGS);
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(old.mouse_drawings.is_empty());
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
    fn normalize_repairs_bad_values() {
        let mut store = Store {
            version: 0,
            active_profile_id: "missing".into(),
            profiles: vec![Profile::new("a", "  A  ")],
            shared_macros: vec![],
            settings: AppSettings::default(),
            routinist: None,
            routinist_dpi: false,
        };
        store.profiles[0].mouse.dpi_stages = vec![5, 90_000, 801, 1, 2, 3, 4];
        store.profiles[0].mouse.active_dpi_stage = 9;
        store.profiles[0].mouse.polling_rate_hz = 333;
        store.normalize();

        let p = &store.profiles[0];
        assert_eq!(store.active_profile_id, "a");
        assert_eq!(p.name, "A");
        assert_eq!(p.mouse.dpi_stages, vec![100, 26_000, 800, 100, 100]);
        assert_eq!(p.mouse.active_dpi_stage, 0);
        assert_eq!(p.mouse.polling_rate_hz, 1000);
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
}
