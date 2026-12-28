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
 * @property {boolean} [switching]  Macro: switch between [id, ...more] with the combos below.
 * @property {string[]} [more]      Macro: the other macros it switches between.
 * @property {'ctrl'|'shift'|'alt'} [next]  Macro: held while pressing it, picks the next macro.
 * @property {'ctrl'|'shift'|'alt'} [back]  Macro: held while pressing it, picks the previous one.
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
 * @typedef {Object} MouseSettings
 * @property {number[]} dpiStages
 * @property {number} activeDpiStage
 * @property {{enabled: boolean, button: string, dpi: number}} sniper
 * @property {number} pollingRateHz
 * @property {'low'|'high'} liftOff
 * @property {boolean} angleSnapping
 * @property {Binding[]} bindings
 */

/**
 * @typedef {Object} KeyboardSettings
 * @property {Binding[]} remaps
 */

/**
 * @typedef {Object} Profile
 * @property {string} id
 * @property {string} name
 * @property {string|null} linkedGame  The linked game's name, or its program name ("game.exe").
 * @property {boolean} autoSwitch
 * @property {string|null} [gamePath]  The game's folder (Steam) or program path.
 * @property {string|null} [art]  The profile's picture as a data: URL.
 * @property {boolean|null} [artFromGame]  Whether it came from the linked game (unlinking removes it). Null: not known, set by an older version.
 * @property {number|null} [lastActive]  When another profile took over from it (ms).
 * @property {string} color
 * @property {MouseSettings} mouse
 * @property {KeyboardSettings} keyboard
 * @property {{bindings: Binding[]}} [controller]  What game controller buttons do (on top of the game).
 * @property {Macro[]} macros
 * @property {{x: number, y: number} | null} [overlayPosition]  Where the in-game overlay goes for this game; none: the spot in Settings.
 */

/**
 * @typedef {Object} AppSettings
 * @property {boolean} demoDevices
 * @property {boolean} logitechEnabled
 * @property {boolean} logitechDpiTakeover  Let FreeTheInput set DPI and polling rate on Logitech mice.
 * @property {string} [desktopProfile]  The profile for when no linked game is in front (its id); '' until one is picked.
 * @property {boolean} autoAddGames  Add a profile when a Steam game starts that has none.
 * @property {boolean} closeToTray  Closing the window keeps FreeTheInput running in the tray.
 * @property {boolean} startWithComputer  Start in the tray when you log in.
 * @property {boolean} notifyProfileChange  Show a notification when the active profile changes.
 * @property {{x: number, y: number} | null} [overlayPosition]  Where the overlay sits, as a share (0–1) of the room on the screen; null: top-right corner.
 * @property {boolean} [gameOverlay]  While a game is played, show its profile's macro buttons and names in a corner of the screen.
 * @property {boolean} [gkeysOff]  Leave F13–F21 alone. Otherwise they're G1–G9 while a Logitech keyboard with G-keys is connected.
 * @property {boolean} gkeysAsFkeys  A keyboard whose G-keys were set up in G HUB may be switched back to F13–F21 (the user said so).
 * @property {boolean} [gkeysAsked]  The question about that was answered.
 * @property {boolean} [alwaysDpi]  Always use alwaysDpiValue on mice, in every profile (DPI stages and DPI buttons are left out; sniper still works).
 * @property {number} [alwaysDpiValue]  The DPI used while alwaysDpi is on.
 * @property {boolean} [checkUpdates]  Look for a newer version at start and once a day (builds that can update).
 * @property {boolean} [installUpdates]  Install a newer version as soon as it's found (installed copies).
 * @property {boolean} [tester]  Unlocked with the tester code: Settings shows Test builds.
 * @property {string|null} [testChannel]  The test builds followed: "test-<branch>", or "latest-build" for main.
 * @property {boolean} [welcomeSeen]  The welcome window (first start) has been closed.
 * @property {{version: string, notes: string}|null} [updateNotes]  The patch notes of the update just installed, shown once ("What's new") and then cleared.
 * @property {{size: string, keys: import('./keyboard-layout.js').LayoutKey[] | null} | null} [keyboardLayout]  The layout earlier versions saved; still used for Logitech keyboards without their own.
 * @property {Record<string, {size: string, keys: import('./keyboard-layout.js').LayoutKey[] | null}>} [keyboardLayouts]  Each keyboard's drawing in Map Keybinds, by device id.
 * @property {Record<string, string>} [mouseModels]  Mice picked by hand in Browse mice, for ones FreeTheInput doesn't recognize: a mouse's USB id to the model's name.
 * @property {{id: string, kind: 'mouse'|'keyboard'|'controller', name: string}[]} [manualDevices]  Devices added by hand because they weren't found.
 * @property {Record<string, number>} [sidePlates]  Mice whose side plate comes off, by name: how many buttons the one that's on has (plates.js).
 * @property {string[]} [hiddenDevices]  Devices hidden from the Devices page, by deviceKey.
 * @property {string[]} [deviceOrder]  The order of the cards on the Devices page, by deviceKey; others come after.
 * @property {Record<string, string>} [foundDrawings]  Drawings FreeTheInput made by itself from a photo found online, by pickKey.
 * @property {boolean} [lookupOnline]  Find pictures of new mice online (on unless turned off).
 * @property {Record<string, SketchPrompt>} [sketchPrompts]  Mice without a drawing (pickKey), as the sketch service knows them (autodraw.js).
 * @property {string} [installId]  A random ID made by FreeTheInput, sent to the sketch service only to count each user once.
 * @property {boolean} [lookupNoticeSeen]  The notice about the sketch service has been shown (nothing is sent before).
 * @property {Record<string, string>} [mouseDrawings]  Drawings made of people's own mice from a photo: a mouse's key (pickKey) to the drawing's SVG.
 * @property {number[]} gkeyIds  The number each G-key sends (G1 first), learned with "Set up G-keys". Empty: the usual ones.
 */

/**
 * @typedef {Object} Store
 * @property {number} version
 * @property {string} activeProfileId
 * @property {Profile[]} profiles
 * @property {Macro[]} sharedMacros
 * @property {AppSettings} settings
 * @property {Profile|null} [routinist]  Keys set the same way in most profiles: kept like a profile, never in the list or active. Applying it to a profile copies only what's set in it.
 * @property {boolean} [routinistDpi]  The Habits' DPI stages (routinist.mouse) are part of them: applying Habits sets a profile's DPI stages too.
 */

/**
 * @typedef {Object} Device
 * @property {string} id
 * @property {'mouse'|'keyboard'|'controller'} kind  A controller is only shown; nothing on it can be changed yet.
 * @property {string} name
 * @property {string} vendor
 * @property {string} connection
 * @property {number|null} maxDpi
 * @property {number|null} minDpi
 * @property {number|null} dpiStep         DPI steps the sensor works in (e.g. 50).
 * @property {number[]} pollingRates       Supported polling rates in Hz; empty if not known.
 * @property {{id: string, label: string}[]} buttons
 * @property {boolean} supportsDpi
 * @property {boolean} supportsButtons
 * @property {boolean} supportsMacros
 * @property {number} [gkeys]  G-keys FreeTheInput can read (keyboards), e.g. 9 on a G915 X.
 * @property {boolean} [gkeysNumbered]  Its G-keys send numbers (set up in G HUB) instead of F13–F21.
 * @property {{code: string, label: string}[]} [extraKeys]  Keys beyond the usual ones that type a key of their own (a Razer BlackWidow's M1–M5 type F13–F17), drawn in Map Keybinds.
 * @property {{percent: number|null, charging: boolean, full: boolean, powered?: boolean} | null} [battery]  Last battery reading (wireless devices).
 * @property {boolean} simulated
 * @property {'logitech'|'hid'|'demo'|'manual'} source  Where it was found: "hid" is any other keyboard or mouse; "manual" was added by hand (Add mouse…).
 * @property {string|null} [usbId]  USB vendor and product id, e.g. "046d:4087" (picks the mouse's drawing).
 * @property {string} [receiverId]  The id of the wireless receiver it's behind (Logitech).
 * @property {boolean} [asleep]  A wireless device that's asleep: shown as it was; moving it wakes it.
 * @property {Recognized|null} [recognized]  What libratbag's list says about a "hid" device.
 */

/**
 * A mouse without a drawing, as the sketch service knows it.
 * @typedef {{device: number, sketch: number, status: string, votes: number, answer: string, answered: number, checked: number, svg: string, why?: string}} SketchPrompt
 */

/**
 * Whether FreeTheInput only has a device's standard buttons (found as any
 * mouse, or added by hand): what Windows sends for any mouse can be
 * changed, the left button always clicks.
 * @param {Device} d
 */
export function isBasic(d) {
  return d.source === 'hid' || d.source === 'manual';
}

/**
 * What a device is remembered by (hidden, picked model): its USB id, the
 * same however many are plugged in; behind a receiver that doesn't say which
 * device it is, the receiver's and its name; else its device id.
 * @param {{usbId?: string|null, id: string, receiverId?: string, name?: string}} d
 */
export function deviceKey(d) {
  return (d.usbId || (d.receiverId ? `${d.receiverId} ${d.name || ''}`.trim().slice(0, 200) : d.id)).toLowerCase();
}

/**
 * `items` in a saved order; ones it doesn't mention come last, as they were.
 * @template T
 * @param {T[]} items
 * @param {string[]} order
 * @param {(item: T) => string} keyOf
 */
export function inOrder(items, order, keyOf) {
  const at = (/** @type {T} */ x) => {
    const i = order.indexOf(keyOf(x));
    return i < 0 ? order.length : i;
  };
  return [...items].sort((a, b) => at(a) - at(b));
}

/**
 * The saved order after the cards shown were moved to `keys`. Devices that
 * aren't there now (unplugged, hidden) keep their places.
 * @param {string[]} order
 * @param {string[]} keys
 */
export function newOrder(order, keys) {
  const now = [...new Set(keys)];
  const all = [...order, ...now.filter((k) => !order.includes(k))];
  let i = 0;
  return all.map((k) => (now.includes(k) ? now[i++] : k));
}

/** What a connected keyboard calls keys of its own, by code (a Razer BlackWidow's M1 types F13). @type {Map<string, string>} */
const ownLabels = new Map();

/** Learns the names of the connected keyboards' own keys, for codeLabel(). @param {Device[]} devices */
export function nameOwnKeys(devices) {
  ownLabels.clear();
  for (const d of devices) for (const k of d.extraKeys || []) ownLabels.set(k.code, k.label);
}

/**
 * Devices added by hand, as devices.
 * @param {AppSettings} s
 * @returns {Device[]}
 */
export function manualDevices(s) {
  return (s.manualDevices || []).map((m) => ({
    id: m.id,
    kind: m.kind,
    name: m.name,
    vendor: '',
    connection: '',
    maxDpi: null,
    minDpi: null,
    dpiStep: null,
    pollingRates: [],
    buttons: [],
    supportsDpi: false,
    supportsButtons: false,
    supportsMacros: false,
    simulated: false,
    source: /** @type {'manual'} */ ('manual'),
    usbId: null,
  }));
}

/**
 * A device in libratbag's list, which FreeTheInput can't control yet.
 * @typedef {Object} Recognized
 * @property {string} protocol      Whose protocol it speaks: "ASUS", "SteelSeries", …
 * @property {number|null} buttons
 * @property {boolean} wireless
 */

/**
 * What a recognized device has, for people: "ASUS protocol · 5 buttons ·
 * 100–16,000 DPI". Empty when it isn't recognized.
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
    dpi,
    r.wireless ? 'wireless' : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

/**
 * @typedef {Object} SourceStatus
 * @property {string} id   'logitech', 'inputs' or 'demo'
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

/** Game controller buttons (Xbox layout), as gamepad.rs names them. */
export const CONTROLLER_BUTTONS = [
  { id: 'a', label: 'A' },
  { id: 'b', label: 'B' },
  { id: 'x', label: 'X' },
  { id: 'y', label: 'Y' },
  { id: 'lb', label: 'LB (left bumper)' },
  { id: 'rb', label: 'RB (right bumper)' },
  { id: 'lt', label: 'LT (left trigger)' },
  { id: 'rt', label: 'RT (right trigger)' },
  { id: 'back', label: 'View' },
  { id: 'start', label: 'Menu' },
  { id: 'ls', label: 'Left stick click' },
  { id: 'rs', label: 'Right stick click' },
  { id: 'up', label: 'D-pad up' },
  { id: 'down', label: 'D-pad down' },
  { id: 'left', label: 'D-pad left' },
  { id: 'right', label: 'D-pad right' },
];

/**
 * A profile's controller buttons, made if it has none yet (older stores).
 * @param {Profile} p
 */
export function controllerBindings(p) {
  if (!p.controller) p.controller = { bindings: [] };
  return p.controller.bindings;
}

export const MOUSE_FUNCTIONS = [
  'Left click', 'Right click', 'Middle click', 'Back', 'Forward',
  'Scroll up', 'Scroll down', 'DPI up', 'DPI down', 'DPI cycle',
];

export const MEDIA_FUNCTIONS = [
  'Play / Pause', 'Next track', 'Previous track', 'Volume up', 'Volume down', 'Mute',
];

/** @param {string} prefix */
export function uid(prefix) {
  const rand = Math.random().toString(36).slice(2, 8);
  return `${prefix}-${Date.now().toString(36)}${rand}`;
}

/** @returns {MouseSettings} */
export function defaultMouse() {
  return {
    dpiStages: [400, 800, 1600, 3200, 6400],
    // 1600: fast enough to get around a big screen before you've set anything up.
    activeDpiStage: 2,
    sniper: { enabled: false, button: 'dpi', dpi: 400 },
    pollingRateHz: 1000,
    liftOff: 'low',
    angleSnapping: false,
    bindings: [],
  };
}

/** @returns {KeyboardSettings} */
export function defaultKeyboard() {
  return { remaps: [] };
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
    artFromGame: null,
    color,
    mouse: defaultMouse(),
    keyboard: defaultKeyboard(),
    controller: { bindings: [] },
    macros: [],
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
  return { demoDevices: true, logitechEnabled: true, logitechDpiTakeover: true, autoAddGames: true, closeToTray: true, startWithComputer: false, notifyProfileChange: true, gameOverlay: false, overlayPosition: null, gkeyIds: [], gkeysAsFkeys: false, gkeysOff: false, gkeysAsked: false, alwaysDpi: false, alwaysDpiValue: 800, checkUpdates: true, installUpdates: false, tester: false, testChannel: null, welcomeSeen: false, keyboardLayout: null, keyboardLayouts: {}, mouseModels: {}, mouseDrawings: {}, foundDrawings: {}, lookupOnline: true, sketchPrompts: {}, installId: '', lookupNoticeSeen: false, sidePlates: {}, manualDevices: [], hiddenDevices: [], deviceOrder: [], desktopProfile: '' };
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

/**
 * Every macro a macro action names: [id, ...more] (switching on or off).
 * @param {Action} action
 * @returns {string[]}
 */
export function macroIds(action) {
  return action.type === 'macro' ? [action.id || '', ...(action.more || [])].filter(Boolean) : [];
}

/**
 * Whether an action uses this macro, as its macro or in its list.
 * @param {Action} action
 * @param {string} macroId
 */
export function usesMacro(action, macroId) {
  return macroIds(action).includes(macroId);
}

/**
 * Takes a macro out of a binding: out of its list, or the binding goes back
 * to its default if that was its only macro.
 * @param {Binding[]} list
 * @param {Binding} b
 * @param {string} macroId
 * @returns {boolean} Whether the binding went back to its default.
 */
export function dropMacro(list, b, macroId) {
  const ids = macroIds(b.action).filter((id) => id !== macroId);
  if (!ids.length) {
    setBinding(list, b.input, { type: 'default' });
    return true;
  }
  b.action.id = ids[0];
  if (ids.length > 1) b.action.more = ids.slice(1);
  else delete b.action.more;
  return false;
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
  // The Routinist only uses macros shared with every profile.
  if (ids !== 'all' && store.routinist) clearMacroUsageIn(store.routinist, macroId);
  for (const p of store.profiles) {
    if (keep.includes(p.id)) continue;
    for (const list of [p.mouse.bindings, p.keyboard.remaps, controllerBindings(p)]) {
      for (const b of [...list]) {
        if (usesMacro(b.action, macroId) && dropMacro(list, b, macroId)) reset++;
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
      if (action.switching && (action.more || []).length) {
        const names = macroIds(action).map((id) => findMacro(store, profile, id)?.macro.name || '(deleted)');
        return `Switches between: ${names.join(', ')}`;
      }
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
  const own = ownLabels.get(code);
  if (own) return own;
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
  for (const p of [...store.profiles, ...(store.routinist ? [store.routinist] : [])]) {
    for (const b of p.mouse.bindings) {
      if (usesMacro(b.action, macroId)) {
        const btn = mouseButtons.find((m) => m.id === b.input);
        uses.push(`${p.name} · ${btn ? btn.label : b.input}`);
      }
    }
    for (const b of p.keyboard.remaps) {
      if (usesMacro(b.action, macroId)) {
        uses.push(`${p.name} · Key ${codeLabel(b.input)}`);
      }
    }
    for (const b of controllerBindings(p)) {
      if (usesMacro(b.action, macroId)) {
        const btn = CONTROLLER_BUTTONS.find((c) => c.id === b.input);
        uses.push(`${p.name} · Controller ${btn ? btn.label : b.input}`);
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
  for (const p of [...store.profiles, ...(store.routinist ? [store.routinist] : [])]) {
    for (const list of [p.mouse.bindings, p.keyboard.remaps, controllerBindings(p)]) {
      for (const b of [...list]) {
        if (usesMacro(b.action, macroId)) dropMacro(list, b, macroId);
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
  for (const list of [profile.mouse.bindings, profile.keyboard.remaps, controllerBindings(profile)]) {
    for (const b of [...list]) {
      if (usesMacro(b.action, macroId)) dropMacro(list, b, macroId);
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
 * Whether two pictures look the same (small copies of them compared).
 * @param {string} a
 * @param {string} b
 * @returns {Promise<boolean>}
 */
export async function samePicture(a, b) {
  if (a === b) return true;
  const small = (/** @type {string} */ src) => new Promise((/** @type {(v: Uint8ClampedArray | null) => void} */ resolve) => {
    const img = new Image();
    img.onload = () => {
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 16;
      const g = canvas.getContext('2d');
      if (!g) return resolve(null);
      g.drawImage(img, 0, 0, 16, 16);
      resolve(g.getImageData(0, 0, 16, 16).data);
    };
    img.onerror = () => resolve(null);
    img.src = src;
  });
  const [x, y] = await Promise.all([small(a), small(b)]);
  if (!x || !y) return false;
  let off = 0;
  for (let i = 0; i < x.length; i++) off += Math.abs(x[i] - y[i]);
  return off / x.length < 6;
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

/** Id of the Routinist (store.routinist), used in its address too. */
export const ROUTINIST_ID = 'routinist';

/** @typedef {'mouse'|'keyboard'|'controller'} BindKind */
/** @type {BindKind[]} */
export const BIND_KINDS = ['mouse', 'keyboard', 'controller'];

/**
 * The Routinist, made (empty) the first time it's needed. It isn't saved
 * until something is changed in it.
 * @param {Store} store
 * @returns {Profile}
 */
export function ensureRoutinist(store) {
  if (!store.routinist) {
    const r = newProfile('Habits');
    r.id = ROUTINIST_ID;
    store.routinist = r;
  }
  return store.routinist;
}

/**
 * A profile's list of what one kind of input does.
 * @param {Profile} p
 * @param {BindKind} kind
 */
export function bindingsOf(p, kind) {
  if (kind === 'mouse') return p.mouse.bindings;
  if (kind === 'keyboard') return p.keyboard.remaps;
  return controllerBindings(p);
}

/**
 * What's set in the Routinist: the buttons and keys it changes, by kind.
 * @param {Store} store
 * @returns {{kind: BindKind, binding: Binding}[]}
 */
export function routinistKeys(store) {
  const r = store.routinist;
  if (!r) return [];
  return BIND_KINDS.flatMap((kind) => bindingsOf(r, kind).map((binding) => ({ kind, binding })));
}

/**
 * What's changed in a profile: how many buttons and keys on each kind of
 * device, and how many different macros they play.
 * @param {Store} store
 * @param {Profile} p
 */
export function profileCounts(store, p) {
  const changed = { mouse: 0, keyboard: 0, controller: 0 };
  const macros = new Set();
  for (const kind of BIND_KINDS) {
    for (const b of bindingsOf(p, kind)) {
      if (b.action.type === 'default') continue;
      changed[kind]++;
      for (const id of macroIds(b.action)) if (findMacro(store, p, id)) macros.add(id);
    }
  }
  return { ...changed, macros: macros.size };
}

/**
 * Switches to a profile, and notes when the one before was last in use.
 * @param {Store} store
 * @param {string} id
 */
export function setActive(store, id) {
  const was = store.profiles.find((x) => x.id === store.activeProfileId);
  if (was && was.id !== id) was.lastActive = Date.now();
  store.activeProfileId = id;
  const p = store.profiles.find((x) => x.id === id);
  if (p && !isGameProfile(p)) store.settings.desktopProfile = id;
}

/** Whether a profile is switched to by itself (as switcher.rs is_game). @param {Profile} p */
const isGameProfile = (p) => p.autoSwitch && !!(p.linkedGame || p.gamePath);

/**
 * The profile used while no linked game is in front: the last one picked
 * that isn't a game's, or the first (as switcher.rs decides).
 * @param {Store} store
 * @returns {string} Its id, or ''.
 */
export function desktopProfile(store) {
  const plain = store.profiles.filter((p) => !isGameProfile(p));
  const p = plain.find((x) => x.id === store.settings.desktopProfile) || plain.find((x) => x.id === store.activeProfileId) || plain[0];
  return p ? p.id : '';
}

/**
 * When something was, in a few words: "Just now", "5 minutes ago",
 * "Yesterday", "Dec 3".
 * @param {number} at  Milliseconds.
 * @param {number} [now]
 */
export function agoText(at, now = Date.now()) {
  const min = Math.floor((now - at) / 60000);
  const some = (/** @type {number} */ n, /** @type {string} */ unit) => `${n} ${unit}${n === 1 ? '' : 's'} ago`;
  if (min < 1) return 'Just now';
  if (min < 60) return some(min, 'minute');
  if (min < 24 * 60) return some(Math.floor(min / 60), 'hour');
  const day = (/** @type {number} */ t) => new Date(t).setHours(0, 0, 0, 0);
  const days = Math.round((day(now) - day(at)) / 86400000);
  if (days <= 1) return 'Yesterday';
  if (days < 7) return some(days, 'day');
  const d = new Date(at);
  return d.toLocaleDateString('en-US', { month: 'short', day: 'numeric', ...(d.getFullYear() === new Date(now).getFullYear() ? {} : { year: 'numeric' }) });
}

/**
 * A button's or key's name, e.g. "Side button (forward)", "Key Caps Lock",
 * "Controller A".
 * @param {BindKind} kind
 * @param {string} input
 * @param {{id: string, label: string}[]} [mouseButtons]  The mouse's own names, if known.
 */
export function inputName(kind, input, mouseButtons = []) {
  if (kind === 'keyboard') return `Key ${codeLabel(input)}`;
  if (kind === 'controller') {
    const c = CONTROLLER_BUTTONS.find((x) => x.id === input);
    return `Controller ${c ? c.label : input}`;
  }
  const b = mouseButtons.find((x) => x.id === input) || DEFAULT_MOUSE_BUTTONS.find((x) => x.id === input);
  return b ? b.label : input;
}

/**
 * Whether `to` can be given a button that runs this macro: a shared macro
 * can be added to any profile; a profile's own macro is copied with it.
 * The Routinist only uses macros shared with every profile, since it goes
 * into any profile.
 * @param {Store} store
 * @param {Profile} from
 * @param {Profile} to
 * @param {Action} action
 */
export function canCopyAction(store, from, to, action) {
  if (action.type !== 'macro') return true;
  return macroIds(action).every((id) => {
    const shared = store.sharedMacros.find((m) => m.id === id);
    if (to.id === ROUTINIST_ID) return !!shared && !shared.profiles;
    return !!shared || from.macros.some((m) => m.id === id);
  });
}

/**
 * Puts a copy of `binding` (one of `from`'s) into `to`, in place of what
 * that button or key did there. A macro comes along: a shared one is shared
 * with `to` too, a profile's own one is copied into `to` (once: a copy
 * already there with the same name and steps is reused).
 * @param {Store} store
 * @param {Profile} from
 * @param {Profile} to
 * @param {BindKind} kind
 * @param {Binding} binding
 * @returns {boolean} Whether it was copied (false: its macro can't go there).
 */
export function copyBinding(store, from, to, kind, binding) {
  const action = clone(binding.action);
  if (!canCopyAction(store, from, to, action)) return false;
  if (action.type === 'macro') {
    // Each macro it runs (or switches between) comes along.
    /** @type {string[]} */
    const ids = [];
    for (const id of macroIds(action)) {
      const shared = store.sharedMacros.find((m) => m.id === id);
      if (shared) {
        if (shared.profiles && !shared.profiles.includes(to.id)) shared.profiles.push(to.id);
        if (shared.hiddenIn) shared.hiddenIn = shared.hiddenIn.filter((h) => h !== to.id);
        ids.push(id);
        continue;
      }
      const own = from.macros.find((m) => m.id === id);
      if (!own) return false;
      const same = (/** @type {Macro} */ m) => m.name === own.name && JSON.stringify(m.steps) === JSON.stringify(own.steps);
      let there = to.macros.find(same);
      if (!there) {
        there = { ...clone(own), id: uid('m') };
        to.macros.push(there);
      }
      ids.push(there.id);
    }
    action.id = ids[0];
    if (ids.length > 1) action.more = ids.slice(1);
  }
  const list = bindingsOf(to, kind);
  const at = list.findIndex((b) => b.input === binding.input);
  const copy = { input: binding.input, action, label: binding.label || null };
  if (at >= 0) list[at] = copy;
  else list.push(copy);
  return true;
}

/**
 * Applies the Routinist to a profile: each button and key set in it
 * replaces what it does in the profile. Everything else in the profile
 * stays as it is.
 * @param {Store} store
 * @param {Profile} profile
 * @param {BindKind} [only]  Just this kind of device's.
 * @returns {{copied: number, skipped: number}}
 */
export function applyRoutinist(store, profile, only) {
  const r = store.routinist;
  let copied = 0;
  let skipped = 0;
  if (!r) return { copied, skipped };
  if (store.routinistDpi && (!only || only === 'mouse')) {
    profile.mouse.dpiStages = [...r.mouse.dpiStages];
    profile.mouse.activeDpiStage = Math.min(r.mouse.activeDpiStage, r.mouse.dpiStages.length - 1);
    copied++;
  }
  for (const { kind, binding } of routinistKeys(store)) {
    if (only && kind !== only) continue;
    if (copyBinding(store, r, profile, kind, binding)) copied++;
    else skipped++;
  }
  return { copied, skipped };
}

/**
 * DPI stages in a few words: "400 · 800 · 1600 · 3200 · 6400 (starts at 1600)".
 * @param {MouseSettings} m
 */
export function dpiStagesText(m) {
  const at = m.dpiStages[m.activeDpiStage];
  return `${m.dpiStages.join(' · ')}${at ? ` (starts at ${at})` : ''}`;
}

/**
 * Puts a profile's DPI stages in Habits, so applying Habits sets them too.
 * @param {Store} store
 * @param {Profile} p
 */
export function dpiToHabits(store, p) {
  const r = ensureRoutinist(store);
  r.mouse.dpiStages = [...p.mouse.dpiStages];
  r.mouse.activeDpiStage = p.mouse.activeDpiStage;
  store.routinistDpi = true;
}

/**
 * What was remembered for a Logitech wireless device used to be under its
 * receiver's id, which other mice share. Moves it to the device's own key;
 * the first one seen gets it. Returns whether anything moved.
 * @param {AppSettings} s
 * @param {Device[]} devices
 */
export function moveReceiverKeys(s, devices) {
  let moved = false;
  for (const d of devices) {
    const old = d.receiverId, key = deviceKey(d);
    if (!old || old === key) continue;
    for (const map of /** @type {Record<string, any>[]} */ ([s.mouseModels, s.mouseDrawings, s.foundDrawings, s.sketchPrompts])) {
      if (!map || !(old in map)) continue;
      if (d.kind !== 'mouse') continue;
      if (!(key in map)) map[key] = map[old];
      delete map[old];
      moved = true;
    }
    const i = (s.hiddenDevices || []).indexOf(old);
    if (i >= 0 && s.hiddenDevices) {
      s.hiddenDevices.splice(i, 1);
      if (!s.hiddenDevices.includes(key)) s.hiddenDevices.push(key);
      moved = true;
    }
    const at = (s.deviceOrder || []).indexOf(old);
    if (at >= 0 && s.deviceOrder) {
      if (s.deviceOrder.includes(key)) s.deviceOrder.splice(at, 1);
      else s.deviceOrder[at] = key;
      moved = true;
    }
  }
  return moved;
}
