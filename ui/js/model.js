// @ts-check
// The saved data, as the UI sees it. This mirrors src-tauri/src/model.rs:
// if you change one, change the other (a Rust test checks the JSON shape).

/**
 * @typedef {Object} Action
 * @property {'default'|'keystroke'|'mouseFunction'|'macro'|'media'|'launch'|'disabled'} type
 * @property {string} [key]
 * @property {boolean} [ctrl]
 * @property {boolean} [shift]
 * @property {boolean} [alt]
 * @property {string} [function]
 * @property {string} [id]
 * @property {string} [path]
 */

/**
 * @typedef {Object} Binding
 * @property {string} input   Mouse button id ("side_front") or keyboard key code ("CapsLock").
 * @property {Action} action
 * @property {string|null} [label]
 */

/**
 * @typedef {Object} MacroStep
 * @property {'keyDown'|'keyUp'|'wait'|'mouse'|'mouseDown'|'mouseUp'} type
 * @property {string} [key]
 * @property {number} [ms]
 * @property {string} [button]
 */

/**
 * @typedef {Object} Macro
 * @property {string} id
 * @property {string} name
 * @property {'recorded'|'fixed'|'none'} delayMode
 * @property {number} fixedDelayMs
 * @property {'once'|'whileHeld'|'toggle'|'hold'} playMode
 * @property {MacroStep[]} steps
 * @property {string[]} [hiddenIn]  For a shared macro: profiles it was deleted from.
 * @property {string[]} [profiles]  Only for a shared macro: the ids of the profiles it's in. Left out means every profile.
 */

/**
 * @typedef {Object} Lighting
 * @property {'static'|'breathing'|'spectrum'|'reactive'|'cycle'|'swirl'|'alternate'|'off'} effect
 * @property {string} color
 * @property {number} brightness
 * @property {number} speed
 * @property {boolean} offWhenSleeping
 * @property {string[]} [colors]  More colors after `color`, for effects that combine them (Swirl, Alternate). At most 3.
 */

/**
 * @typedef {Object} MouseSettings
 * @property {number[]} dpiStages
 * @property {number} activeDpiStage
 * @property {{enabled: boolean, button: string, dpi: number}} sniper
 * @property {number} pollingRateHz
 * @property {'low'|'high'} liftOff
 * @property {boolean} angleSnapping
 * @property {Binding[]} bindings
 * @property {Lighting} lighting
 */

/**
 * @typedef {Object} KeyboardSettings
 * @property {Binding[]} remaps
 * @property {Lighting} lighting
 */

/**
 * @typedef {Object} Profile
 * @property {string} id
 * @property {string} name
 * @property {string|null} linkedGame  The linked game's name, or its program name ("game.exe").
 * @property {boolean} autoSwitch
 * @property {string|null} [gamePath]  The game's folder (Steam) or program path.
 * @property {string|null} [art]  The profile's picture as a data: URL.
 * @property {string} color
 * @property {MouseSettings} mouse
 * @property {KeyboardSettings} keyboard
 * @property {Macro[]} macros
 * @property {Lighting} [fanLighting]  The lighting of the fans on Corsair Commanders (when FreeTheInput runs them).
 * @property {Record<string, number>} [fans]  Fan speed in percent per Corsair Commander (by its key); one not listed keeps its own settings.
 * @property {string[]} [fansFollowGpu]  Commanders (by key) whose fans follow the graphics card's temperature, along gpuCurve.
 * @property {GpuCurve} [gpuCurve]
 * @property {{x: number, y: number} | null} [overlayPosition]  Where the in-game overlay goes for this game; none: the spot in Settings.
 */

/**
 * Fan speed by graphics card temperature: quietPercent up to quietTemp,
 * rising in a straight line to fullPercent at fullTemp and above.
 * @typedef {Object} GpuCurve
 * @property {number} quietTemp     °C
 * @property {number} quietPercent
 * @property {number} fullTemp      °C
 * @property {number} fullPercent
 */

/** @returns {GpuCurve} */
export function defaultGpuCurve() {
  return { quietTemp: 50, quietPercent: 30, fullTemp: 80, fullPercent: 100 };
}

/**
 * The fan speed for a temperature (as FreeTheInput sets it: never below 25 %).
 * @param {GpuCurve} c
 * @param {number} celsius
 */
export function gpuCurvePercent(c, celsius) {
  const f = Math.min(1, Math.max(0, (celsius - c.quietTemp) / Math.max(1, c.fullTemp - c.quietTemp)));
  return Math.min(100, Math.max(25, Math.round(c.quietPercent + (c.fullPercent - c.quietPercent) * f)));
}

/**
 * Keeps a curve sensible, as the app does: 30–95 °C with the full point at
 * least 5 °C above the quiet one, 25–100 %, full speed at least the quiet one.
 * @param {GpuCurve} c
 */
export function normalizeGpuCurve(c) {
  const clamp = (/** @type {number} */ v, /** @type {number} */ lo, /** @type {number} */ hi) => Math.min(hi, Math.max(lo, Math.round(v)));
  c.quietTemp = clamp(c.quietTemp, 30, 90);
  c.fullTemp = clamp(c.fullTemp, c.quietTemp + 5, 95);
  c.quietPercent = clamp(c.quietPercent, 25, 100);
  c.fullPercent = clamp(c.fullPercent, c.quietPercent, 100);
  return c;
}

/**
 * @typedef {Object} AppSettings
 * @property {boolean} openrgbEnabled
 * @property {string} openrgbHost
 * @property {number} openrgbPort
 * @property {boolean} demoDevices
 * @property {boolean} logitechEnabled
 * @property {boolean} logitechDpiTakeover  Let FreeTheInput set DPI and polling rate on Logitech mice.
 * @property {boolean} keepLightsOn  Stop Logitech devices dimming and turning their lights off when idle.
 * @property {boolean} autoAddGames  Add a profile when a Steam game starts that has none.
 * @property {boolean} closeToTray  Closing the window keeps FreeTheInput running in the tray.
 * @property {boolean} startWithComputer  Start in the tray when you log in.
 * @property {boolean} notifyProfileChange  Show a notification when the active profile changes.
 * @property {{x: number, y: number} | null} [overlayPosition]  Where the overlay sits, as a share (0–1) of the room on the screen; null: top-right corner.
 * @property {boolean} [gameOverlay]  While a game is played, show its profile's macro buttons and names in a corner of the screen.
 * @property {boolean} gkeysAsFkeys  Read F13–F21 as G1–G9 while a G915 X is connected.
 * @property {boolean} [alwaysDpi]  Always use alwaysDpiValue on mice, in every profile (DPI stages and DPI buttons are left out; sniper still works).
 * @property {number} [alwaysDpiValue]  The DPI used while alwaysDpi is on.
 * @property {boolean} [corsairControl]  FreeTheInput runs Corsair Commanders while open: fan lighting, fan speeds, live readings.
 * @property {boolean} [checkUpdates]  Look for a newer version at start and once a day (builds that can update).
 * @property {boolean} [installUpdates]  Install a newer version as soon as it's found (installed copies).
 * @property {{size: string, keys: import('./keyboard-layout.js').LayoutKey[] | null} | null} [keyboardLayout]  The layout earlier versions saved; still used for Logitech keyboards without their own.
 * @property {Record<string, {size: string, keys: import('./keyboard-layout.js').LayoutKey[] | null}>} [keyboardLayouts]  Each keyboard's drawing in Map Keybinds, by device id.
 * @property {number[]} gkeyIds  The number each G-key sends (G1 first), learned with "Set up G-keys". Empty: the usual ones.
 */

/**
 * @typedef {Object} Store
 * @property {number} version
 * @property {string} activeProfileId
 * @property {Profile[]} profiles
 * @property {Macro[]} sharedMacros
 * @property {AppSettings} settings
 */

/**
 * @typedef {Object} Device
 * @property {string} id
 * @property {'mouse'|'keyboard'} kind
 * @property {string} name
 * @property {string} vendor
 * @property {string} connection
 * @property {number|null} maxDpi
 * @property {number|null} minDpi
 * @property {number|null} dpiStep         DPI steps the sensor works in (e.g. 50).
 * @property {number[]} pollingRates       Supported polling rates in Hz; empty if not known.
 * @property {{id: string, label: string}[]} buttons
 * @property {boolean} supportsLighting
 * @property {boolean} supportsDpi
 * @property {boolean} supportsButtons
 * @property {boolean} supportsMacros
 * @property {number} [gkeys]  G-keys FreeTheInput can read (keyboards), e.g. 9 on a G915 X.
 * @property {{code: string, label: string}[]} [extraKeys]  Keys beyond the usual ones that type a key of their own (a Razer BlackWidow's M1–M5 type F13–F17), drawn in Map Keybinds.
 * @property {{percent: number|null, charging: boolean, full: boolean, powered?: boolean} | null} [battery]  Last battery reading (wireless devices).
 * @property {boolean} simulated
 * @property {'logitech'|'openrgb'|'hid'|'demo'} source  Where it was found: "hid" is any other keyboard or mouse.
 * @property {Recognized|null} [recognized]  What libratbag's list says about a "hid" device.
 */

/**
 * A device in libratbag's list, which FreeTheInput can't control yet.
 * @typedef {Object} Recognized
 * @property {string} protocol      Whose protocol it speaks: "ASUS", "SteelSeries", …
 * @property {number|null} buttons
 * @property {number|null} leds     Lighting zones.
 * @property {boolean} wireless
 */

/**
 * What a recognized device has, for people: "ASUS protocol · 5 buttons ·
 * 3 lighting zones · 100–16,000 DPI". Empty when it isn't recognized.
 * @param {Device} d
 */
export function recognizedSummary(d) {
  const r = d.recognized;
  if (!r) return '';
  const n = (/** @type {number} */ v) => v.toLocaleString('en-US');
  const dpi = d.maxDpi ? (d.minDpi ? `${n(d.minDpi)}–${n(d.maxDpi)} DPI` : `up to ${n(d.maxDpi)} DPI`) : '';
  return [
    `${r.protocol} protocol`,
    r.buttons ? `${r.buttons} buttons` : '',
    r.leds ? `${r.leds} lighting ${r.leds === 1 ? 'zone' : 'zones'}` : '',
    dpi,
    r.wireless ? 'wireless' : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

/**
 * @typedef {Object} SourceStatus
 * @property {string} id   'logitech', 'openrgb' or 'demo'
 * @property {string} name
 * @property {boolean} connected
 * @property {string} detail
 */

export const MIN_DPI = 100;
export const MAX_DPI = 26000;
export const MAX_DPI_STAGES = 5;
export const POLLING_RATES = [125, 250, 500, 1000];

export const DPI_STAGE_COLORS = ['#FF3B5C', '#FFB020', '#C6F432', '#2EE6D6', '#A78BFA'];
export const TILE_COLORS = ['#2A3550', '#3A2A50', '#24443A', '#4A3A26', '#46283C', '#243F4A', '#3E3E24'];

export const DEFAULT_MOUSE_BUTTONS = [
  { id: 'left', label: 'Left button' },
  { id: 'right', label: 'Right button' },
  { id: 'middle', label: 'Wheel click' },
  { id: 'side_front', label: 'Side button – front' },
  { id: 'side_back', label: 'Side button – back' },
  { id: 'dpi', label: 'DPI button' },
];

export const MOUSE_FUNCTIONS = [
  'Left click', 'Right click', 'Middle click', 'Back', 'Forward',
  'Scroll up', 'Scroll down', 'DPI up', 'DPI down', 'DPI cycle',
];

export const MEDIA_FUNCTIONS = [
  'Play / Pause', 'Next track', 'Previous track', 'Volume up', 'Volume down', 'Mute',
];

/**
 * Lighting effects. `fans`: only for fans (they combine several colors);
 * `keys`: only for keyboards and mice.
 * @type {{id: Lighting['effect'], label: string, fans?: boolean, keys?: boolean}[]}
 */
export const EFFECTS = [
  { id: 'static', label: 'Static' },
  { id: 'breathing', label: 'Breathing' },
  { id: 'spectrum', label: 'Spectrum wave' },
  { id: 'reactive', label: 'Reactive', keys: true },
  { id: 'cycle', label: 'Color cycle' },
  { id: 'swirl', label: 'Swirl', fans: true },
  { id: 'alternate', label: 'Alternate', fans: true },
  { id: 'off', label: 'Off' },
];

/** Most colors an effect combines (model.rs MAX_COLORS). */
export const MAX_COLORS = 4;

export const SWATCHES = [
  { name: 'Lime', hex: '#C6F432' },
  { name: 'Cyan', hex: '#2EE6D6' },
  { name: 'Blue', hex: '#3B82F6' },
  { name: 'Violet', hex: '#A78BFA' },
  { name: 'Pink', hex: '#EC4899' },
  { name: 'Red', hex: '#FF3B5C' },
  { name: 'Amber', hex: '#FFB020' },
  { name: 'White', hex: '#FFFFFF' },
];

/** @param {string} prefix */
export function uid(prefix) {
  const rand = Math.random().toString(36).slice(2, 8);
  return `${prefix}-${Date.now().toString(36)}${rand}`;
}

/** @returns {Lighting} */
export function defaultLighting() {
  return { effect: 'static', color: '#C6F432', brightness: 80, speed: 50, offWhenSleeping: true };
}

/** @returns {MouseSettings} */
export function defaultMouse() {
  return {
    dpiStages: [400, 800, 1600, 3200, 6400],
    activeDpiStage: 1,
    sniper: { enabled: false, button: 'dpi', dpi: 400 },
    pollingRateHz: 1000,
    liftOff: 'low',
    angleSnapping: false,
    bindings: [],
    lighting: defaultLighting(),
  };
}

/** @returns {KeyboardSettings} */
export function defaultKeyboard() {
  return { remaps: [], lighting: defaultLighting() };
}

/**
 * @param {string} name
 * @param {string} [color]
 * @returns {Profile}
 */
export function newProfile(name, color = TILE_COLORS[0]) {
  return {
    id: uid('p'),
    name,
    linkedGame: null,
    autoSwitch: false,
    gamePath: null,
    art: null,
    color,
    mouse: defaultMouse(),
    keyboard: defaultKeyboard(),
    macros: [],
    fans: {},
    fanLighting: defaultLighting(),
    fansFollowGpu: [],
    gpuCurve: defaultGpuCurve(),
  };
}

/**
 * @param {string} name
 * @returns {Macro}
 */
export function newMacro(name) {
  return { id: uid('m'), name, delayMode: 'recorded', fixedDelayMs: 30, playMode: 'once', steps: [] };
}

/** @returns {AppSettings} */
export function defaultSettings() {
  return { openrgbEnabled: true, openrgbHost: '127.0.0.1', openrgbPort: 6742, demoDevices: true, logitechEnabled: true, logitechDpiTakeover: true, keepLightsOn: true, autoAddGames: true, closeToTray: true, startWithComputer: false, notifyProfileChange: true, gameOverlay: false, overlayPosition: null, gkeyIds: [], gkeysAsFkeys: false, alwaysDpi: false, alwaysDpiValue: 800, corsairControl: false, checkUpdates: true, installUpdates: false, keyboardLayout: null, keyboardLayouts: {} };
}

/** @returns {Store} */
export function defaultStore() {
  const profile = newProfile('Default');
  profile.id = 'default';
  return { version: 1, activeProfileId: 'default', profiles: [profile], sharedMacros: [], settings: defaultSettings() };
}

/** @template T @param {T} value @returns {T} */
export function clone(value) {
  return JSON.parse(JSON.stringify(value));
}

/** @param {number} dpi */
export function clampDpi(dpi) {
  const n = Math.min(MAX_DPI, Math.max(MIN_DPI, Math.round(dpi)));
  return Math.floor(n / 50) * 50;
}

/**
 * A name like "New profile 2" that isn't taken yet.
 * @param {string[]} taken
 * @param {string} base
 */
export function uniqueName(taken, base) {
  if (!taken.includes(base)) return base;
  let n = 2;
  while (taken.includes(`${base} ${n}`)) n += 1;
  return `${base} ${n}`;
}

/**
 * @param {Binding[]} list
 * @param {string} input
 */
export function getBinding(list, input) {
  return list.find((b) => b.input === input);
}

/**
 * Sets what an input does. Setting it back to "default" with no label removes
 * the entry, so the saved file only lists real changes.
 * @param {Binding[]} list
 * @param {string} input
 * @param {Action} action
 */
export function setBinding(list, input, action) {
  const existing = getBinding(list, input);
  if (existing) {
    existing.action = action;
    if (action.type === 'default' && !existing.label) list.splice(list.indexOf(existing), 1);
  } else if (action.type !== 'default') {
    list.push({ input, action, label: null });
  }
}

/** @param {Action} a */
export function comboLabel(a) {
  return [a.ctrl && 'Ctrl', a.shift && 'Shift', a.alt && 'Alt', a.key || '?'].filter(Boolean).join(' + ');
}

/**
 * @param {Store} store
 * @param {Profile} profile
 * @returns {{macro: Macro, shared: boolean}[]}
 */
export function allMacros(store, profile) {
  return [
    ...profile.macros.map((macro) => ({ macro, shared: false })),
    ...store.sharedMacros.filter((macro) => sharedWith(macro, profile.id)).map((macro) => ({ macro, shared: true })),
  ];
}

/**
 * Whether a shared macro is available in a profile.
 * @param {Macro} macro
 * @param {string} profileId
 */
export function sharedWith(macro, profileId) {
  if ((macro.hiddenIn || []).includes(profileId)) return false;
  return !macro.profiles || macro.profiles.includes(profileId);
}

/**
 * The ids of the profiles a macro is in.
 * @param {Store} store
 * @param {string} macroId
 * @returns {string[]}
 */
export function macroProfiles(store, macroId) {
  const shared = store.sharedMacros.find((m) => m.id === macroId);
  if (shared) return store.profiles.filter((p) => sharedWith(shared, p.id)).map((p) => p.id);
  const owner = store.profiles.find((p) => p.macros.some((m) => m.id === macroId));
  return owner ? [owner.id] : [];
}

/**
 * After a profile is deleted: takes it out of the macros shared with some
 * profiles. A macro left in one profile moves into it; one left in none goes.
 * @param {Store} store
 * @param {string} profileId
 */
export function forgetProfileInMacros(store, profileId) {
  for (const m of [...store.sharedMacros]) {
    if (!m.profiles || !m.profiles.includes(profileId)) continue;
    const rest = m.profiles.filter((id) => id !== profileId && store.profiles.some((p) => p.id === id));
    if (rest.length) setMacroProfiles(store, m.id, rest);
    else store.sharedMacros = store.sharedMacros.filter((x) => x.id !== m.id);
  }
}

/**
 * Puts a macro in exactly these profiles: 'all' shares it with every
 * profile (new ones too), one profile keeps it in that profile alone, and
 * several share it with just those. Buttons in profiles that lose the
 * macro go back to their default.
 * @param {Store} store
 * @param {string} macroId
 * @param {string[] | 'all'} ids
 * @returns {number} How many buttons were reset.
 */
export function setMacroProfiles(store, macroId, ids) {
  /** @type {Macro | undefined} */
  let macro = store.sharedMacros.find((m) => m.id === macroId);
  for (const p of store.profiles) macro = macro || p.macros.find((m) => m.id === macroId);
  if (!macro) return 0;
  const known = store.profiles.map((p) => p.id);
  const keep = ids === 'all' ? known : known.filter((id) => ids.includes(id));
  if (!keep.length) return 0;

  store.sharedMacros = store.sharedMacros.filter((m) => m.id !== macroId);
  for (const p of store.profiles) p.macros = p.macros.filter((m) => m.id !== macroId);
  // Picking profiles replaces any earlier "Delete for profile".
  delete macro.profiles;
  delete macro.hiddenIn;
  if (ids === 'all') {
    store.sharedMacros.push(macro);
  } else if (keep.length === 1) {
    const home = store.profiles.find((p) => p.id === keep[0]);
    if (home) home.macros.push(macro);
  } else {
    macro.profiles = keep;
    store.sharedMacros.push(macro);
  }

  let reset = 0;
  for (const p of store.profiles) {
    if (keep.includes(p.id)) continue;
    for (const list of [p.mouse.bindings, p.keyboard.remaps]) {
      for (const b of [...list]) {
        if (b.action.type === 'macro' && b.action.id === macroId) {
          setBinding(list, b.input, { type: 'default' });
          reset++;
        }
      }
    }
  }
  return reset;
}

/**
 * @param {Store} store
 * @param {Profile} profile
 * @param {string} id
 */
export function findMacro(store, profile, id) {
  return allMacros(store, profile).find((m) => m.macro.id === id);
}

/**
 * Human-readable description of an action, e.g. "Key: Ctrl + V".
 * @param {Action} action
 * @param {Store} store
 * @param {Profile} profile
 */
export function describeAction(action, store, profile) {
  switch (action.type) {
    case 'keystroke':
      return `Key: ${comboLabel(action)}`;
    case 'mouseFunction':
    case 'media':
      return action.function || '';
    case 'macro': {
      const found = findMacro(store, profile, action.id || '');
      return found ? `Macro: ${found.macro.name}` : 'Macro (deleted)';
    }
    case 'launch': {
      const name = (action.path || '').split(/[\\/]/).pop();
      return `Open: ${name || 'program'}`;
    }
    case 'disabled':
      return 'Disabled';
    default:
      return 'Default';
  }
}

/**
 * Turns a KeyboardEvent.code into a short label: "KeyA" → "A", "Digit2" → "2".
 * @param {string} code
 */
export function codeLabel(code) {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^Numpad\d$/.test(code)) return `Num ${code.slice(6)}`;
  const names = /** @type {Record<string, string>} */ ({
    ControlLeft: 'Left Ctrl', ControlRight: 'Right Ctrl', ShiftLeft: 'Left Shift', ShiftRight: 'Right Shift',
    AltLeft: 'Left Alt', AltRight: 'Right Alt', MetaLeft: 'Win / Super', MetaRight: 'Right Win / Super',
    Space: 'Space', Backquote: '`', Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']',
    Backslash: '\\', Semicolon: ';', Quote: "'", Comma: ',', Period: '.', Slash: '/',
    ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→', Escape: 'Esc', CapsLock: 'Caps Lock',
    NumpadAdd: 'Num +', NumpadSubtract: 'Num −', NumpadMultiply: 'Num *', NumpadDivide: 'Num /',
    NumpadDecimal: 'Num .', NumpadEnter: 'Num Enter', NumLock: 'Num Lock', PrintScreen: 'Print Screen',
    ScrollLock: 'Scroll Lock', PageUp: 'Page Up', PageDown: 'Page Down', ContextMenu: 'Menu', IntlBackslash: '\\ (ISO)',
  });
  return names[code] || code;
}

/**
 * Name of the key pressed, for keystroke actions and macro steps.
 * @param {KeyboardEvent} e
 */
export function keyName(e) {
  if (e.key === ' ') return 'Space';
  if (e.key.length === 1) return e.key.toUpperCase();
  if (e.key === 'Control') return 'Ctrl';
  if (e.key === 'Escape') return 'Esc';
  if (e.key === 'Meta') return 'Win';
  return e.key;
}

/**
 * Where a macro is used, e.g. ["FPS · Side button – front"].
 * @param {Store} store
 * @param {string} macroId
 * @param {{id: string, label: string}[]} mouseButtons
 */
export function macroUsage(store, macroId, mouseButtons) {
  /** @type {string[]} */
  const uses = [];
  for (const p of store.profiles) {
    for (const b of p.mouse.bindings) {
      if (b.action.type === 'macro' && b.action.id === macroId) {
        const btn = mouseButtons.find((m) => m.id === b.input);
        uses.push(`${p.name} · ${btn ? btn.label : b.input}`);
      }
    }
    for (const b of p.keyboard.remaps) {
      if (b.action.type === 'macro' && b.action.id === macroId) {
        uses.push(`${p.name} · Key ${codeLabel(b.input)}`);
      }
    }
  }
  return uses;
}

/**
 * Resets every button that ran this macro back to its default.
 * @param {Store} store
 * @param {string} macroId
 */
export function clearMacroUsage(store, macroId) {
  for (const p of store.profiles) {
    for (const list of [p.mouse.bindings, p.keyboard.remaps]) {
      for (const b of [...list]) {
        if (b.action.type === 'macro' && b.action.id === macroId) setBinding(list, b.input, { type: 'default' });
      }
    }
  }
}

/**
 * Resets the buttons of one profile that ran this macro back to default.
 * @param {Profile} profile
 * @param {string} macroId
 */
export function clearMacroUsageIn(profile, macroId) {
  for (const list of [profile.mouse.bindings, profile.keyboard.remaps]) {
    for (const b of [...list]) {
      if (b.action.type === 'macro' && b.action.id === macroId) setBinding(list, b.input, { type: 'default' });
    }
  }
}

/**
 * Deletes a macro from one profile. A profile's own macro is removed; a
 * shared macro stays shared with the other profiles (and is removed
 * completely once no profile has it any more).
 * @param {Store} store
 * @param {Profile} profile
 * @param {string} macroId
 */
export function deleteMacroFromProfile(store, profile, macroId) {
  clearMacroUsageIn(profile, macroId);
  profile.macros = profile.macros.filter((m) => m.id !== macroId);
  const shared = store.sharedMacros.find((m) => m.id === macroId);
  if (!shared) return;
  // Shared with chosen profiles: take this one off the list.
  if (shared.profiles) {
    const rest = shared.profiles.filter((id) => id !== profile.id && store.profiles.some((p) => p.id === id));
    if (rest.length) setMacroProfiles(store, macroId, rest);
    else store.sharedMacros = store.sharedMacros.filter((m) => m.id !== macroId);
    return;
  }
  const hidden = new Set(shared.hiddenIn || []);
  hidden.add(profile.id);
  // Forget profiles that no longer exist.
  shared.hiddenIn = store.profiles.map((p) => p.id).filter((id) => hidden.has(id));
  if (store.profiles.every((p) => hidden.has(p.id))) {
    store.sharedMacros = store.sharedMacros.filter((m) => m.id !== macroId);
  }
}

/**
 * Deletes a macro everywhere: from every profile and from the shared list.
 * @param {Store} store
 * @param {string} macroId
 */
export function deleteMacroEverywhere(store, macroId) {
  clearMacroUsage(store, macroId);
  for (const p of store.profiles) p.macros = p.macros.filter((m) => m.id !== macroId);
  store.sharedMacros = store.sharedMacros.filter((m) => m.id !== macroId);
}

/**
 * Shrinks a picture to fit a profile tile and returns it as a data: URL.
 * Small pictures (program icons) are kept as they are.
 * @param {string} src  A data: URL.
 * @returns {Promise<string>}
 */
export function shrinkPicture(src, maxW = 460, maxH = 460) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      const w = img.naturalWidth;
      const h = img.naturalHeight;
      if (w <= 128 && h <= 128) return resolve(src);
      const scale = Math.min(1, maxW / w, maxH / h);
      const canvas = document.createElement('canvas');
      canvas.width = Math.round(w * scale);
      canvas.height = Math.round(h * scale);
      const g = canvas.getContext('2d');
      if (!g) return reject(new Error('no canvas'));
      g.drawImage(img, 0, 0, canvas.width, canvas.height);
      resolve(canvas.toDataURL('image/jpeg', 0.85));
    };
    img.onerror = () => reject(new Error("That file isn't a picture this app can show."));
    img.src = src;
  });
}

/**
 * The picture for a profile tile or avatar: a cover picture fills it, a
 * small icon sits in the middle; no picture shows the first letter.
 * @param {Profile} p
 * @param {(s: string) => string} esc
 */
export function profileArt(p, esc) {
  if (!p.art) return esc(p.name.charAt(0).toUpperCase());
  const icon = p.art.startsWith('data:image/png') || p.art.startsWith('data:image/x-icon');
  return `<img class="${icon ? 'art-icon' : 'art-cover'}" src="${esc(p.art)}" alt="">`;
}

/** Words that describe a device rather than name it. */
const DESCRIBING = new Set([
  'lightspeed', 'lightsync', 'wireless', 'wired', 'gaming', 'mouse', 'keyboard', 'mechanical',
  'optical', 'rgb', 'w/', 'with', 'bluetooth', 'usb',
]);

/**
 * A device's name without the words that only describe it, for cards:
 * "G903 LIGHTSPEED Wireless Gaming Mouse w/ HERO" → "G903". Kept whole when
 * what's left wouldn't say which model it is ("BlackWidow Keyboard", say).
 * @param {string} name
 */
export function shortName(name) {
  const words = name.trim().split(/\s+/);
  const cut = words.findIndex((w) => DESCRIBING.has(w.toLowerCase()));
  if (cut <= 0) return name.trim();
  const kept = words.slice(0, cut);
  // "G903" or "G PRO" names a model; "Maker" or "BlackWidow" alone may not.
  if (kept.length < 2 && !/\d/.test(kept[0])) return name.trim();
  return kept.join(' ');
}
