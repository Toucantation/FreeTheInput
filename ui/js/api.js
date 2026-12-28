// @ts-check
// Talks to the Rust side through Tauri. When the UI is opened in a normal
// browser (for quick UI work, see README), it falls back to localStorage and
// the same pretend devices the Rust MockBackend reports.

import { clone, defaultSettings, defaultStore } from './model.js';

/** @typedef {import('./model.js').Store} Store */
/** @typedef {import('./model.js').Device} Device */
/** @typedef {import('./model.js').AppSettings} AppSettings */
/** @typedef {{devices: Device[], sources: import('./model.js').SourceStatus[]}} DeviceScan */
/** @typedef {{version: string, configPath: string, portable: boolean, build?: string, os?: string, tray?: boolean, carriedFrom?: string|null}} AppInfo */

const tauri = /** @type {any} */ (window).__TAURI__;

/** True inside the desktop app, false in a plain browser. */
export const isDesktop = Boolean(tauri && tauri.core && tauri.core.invoke);

const BROWSER_KEY = 'freetheinput.store.v1';

/**
 * @param {string} cmd
 * @param {Record<string, unknown>} [args]
 * @returns {Promise<any>}
 */
function invoke(cmd, args) {
  return tauri.core.invoke(cmd, args);
}

/** @returns {Promise<Store>} */
export async function loadStore() {
  if (isDesktop) return invoke('load_store');
  try {
    const saved = localStorage.getItem(BROWSER_KEY);
    if (saved) {
      const store = JSON.parse(saved);
      store.settings = { ...defaultSettings(), ...(store.settings || {}) };
      return store;
    }
  } catch (err) {
    console.warn('Ignoring unreadable saved data', err);
  }
  return defaultStore();
}

/**
 * Saves everything. Returns the store as saved (the desktop app may repair
 * out-of-range values), so callers should use the result.
 * @param {Store} store
 * @returns {Promise<Store>}
 */
export async function saveStore(store) {
  if (isDesktop) return invoke('save_store', { store });
  localStorage.setItem(BROWSER_KEY, JSON.stringify(store));
  return clone(store);
}

/**
 * Looks for devices in every enabled source (Logitech, any keyboard or
 * mouse, demo devices).
 * @param {AppSettings} settings  Only used by the browser preview; the desktop
 *   app reads the saved settings itself.
 * @param {boolean} [force]  The Refresh button: ask every device again.
 * @returns {Promise<DeviceScan>}
 */
export async function scanDevices(settings, force = false) {
  if (isDesktop) return invoke('scan_devices', { force });
  const s = settings || defaultSettings();
  return {
    devices: s.demoDevices ? clone(BROWSER_DEVICES) : [],
    sources: [
      {
        id: 'logitech',
        name: 'Logitech (direct)',
        connected: false,
        detail: s.logitechEnabled ? 'Only available in the desktop app.' : 'Turned off in Settings.',
      },
      ...(s.demoDevices
        ? [{ id: 'demo', name: 'Demo devices', connected: true, detail: 'A pretend mouse and keyboard for trying the app.' }]
        : []),
    ],
  };
}

/**
 * Sends a profile to the connected devices.
 * @param {string} profileId
 * @returns {Promise<string[]>}
 */
export async function applyProfile(profileId) {
  if (isDesktop) return invoke('apply_profile', { profileId });
  return [`(browser preview) would apply profile ${profileId}`];
}

/** Shows a test notification; rejects with the reason it couldn't. */
export async function notifyTest() {
  if (isDesktop) await invoke('notify_test');
  else throw new Error('Notifications are only available in the desktop app.');
}

/**
 * A read-only report of every Logitech receiver and device, for support.
 * @returns {Promise<string>}
 */
export async function logitechDiagnostics() {
  if (isDesktop) return invoke('logitech_diagnostics');
  return 'Logitech diagnostics are only available in the desktop app.';
}

/**
 * Runs a Logitech test recipe and returns the report.
 * @param {string} recipe
 * @returns {Promise<string>}
 */
export async function logitechRecipe(recipe) {
  if (isDesktop) return invoke('logitech_recipe', { recipe });
  return 'Test recipes only run in the desktop app.';
}

/**
 * Records what Logitech devices send for a number of seconds. Only listens.
 * @param {number} seconds
 * @returns {Promise<string>}
 */
export async function logitechListen(seconds) {
  if (isDesktop) return invoke('logitech_listen', { seconds });
  return 'Listening is only available in the desktop app.';
}

let picking = false;

/**
 * While on (Map Keybinds → Mouse) and FreeTheInput is the window in front,
 * mouse buttons other than the left one only pick themselves: they don't do
 * what they're set to, or what Windows does with them.
 * @param {boolean} on
 */
export function pickButtons(on) {
  if (on === picking) return;
  picking = on;
  if (isDesktop) invoke('pick_buttons', { on }).catch(() => {});
}

/** Starts setting up G-keys: each G-key pressed from now on is recorded. */
export async function gkeyLearnStart() {
  if (isDesktop) await invoke('gkey_learn_start');
}

/**
 * The G-key numbers recorded so far, in the order pressed; null when not
 * setting up G-keys.
 * @returns {Promise<number[]|null>}
 */
export async function gkeyLearnHeard() {
  if (isDesktop) return invoke('gkey_learn_heard');
  return null;
}

/** Stops setting up G-keys. @returns {Promise<number[]>} */
export async function gkeyLearnStop() {
  if (isDesktop) return invoke('gkey_learn_stop');
  return [];
}

/**
 * Calls `callback` whenever the app notices devices being plugged in,
 * or unplugged.
 * @param {() => void} callback
 */
export function onDevicesChanged(callback) {
  if (isDesktop && tauri.event && tauri.event.listen) {
    tauri.event.listen('devices-changed', () => callback());
  }
}

/**
 * @typedef {Object} Game
 * @property {string} name
 * @property {string|null} exe
 * @property {string} path
 * @property {string|null} appId
 * @property {'steam'|'program'} source
 */

/** Installed Steam games. @returns {Promise<Game[]>} */
export async function listSteamGames() {
  if (isDesktop) return invoke('list_steam_games');
  return [];
}

/** Programs open right now. @returns {Promise<Game[]>} */
export async function listOpenPrograms() {
  if (isDesktop) return invoke('list_open_programs');
  return [];
}

/**
 * A picture for a game (Steam art or program icon) as a data: URL.
 * @param {string|null} appId
 * @param {string|null} path
 * @returns {Promise<string|null>}
 */
export async function gameArt(appId, path) {
  if (isDesktop) return invoke('game_art', { appId, path });
  return null;
}

/**
 * Calls back when the saved data changed outside the window (e.g. a game's
 * profile was switched to automatically).
 * @param {() => void} callback
 */
export function onStoreChanged(callback) {
  if (isDesktop && tauri.event && tauri.event.listen) {
    tauri.event.listen('store-changed', () => callback());
  }
}

/**
 * Calls back when a button is pressed or released on a mouse whose buttons
 * FreeTheInput handles, or a G-key or changed key on a keyboard ("kbd:KeyA")
 * (desktop app only).
 * @param {(e: {button: string, down: boolean}) => void} callback
 */
export function onMouseButton(callback) {
  if (isDesktop && tauri.event && tauri.event.listen) {
    tauri.event.listen('mouse-button', (/** @type {any} */ e) => callback(e.payload));
  }
}

/** @returns {Promise<AppInfo>} */
export async function appInfo() {
  if (isDesktop) return invoke('app_info');
  return { version: '0.1.2', configPath: '', portable: false, os: '' };
}

/**
 * The licenses of the libraries and data FreeTheInput is built with
 * (THIRD-PARTY-NOTICES.md), for the About page.
 * @returns {Promise<string>}
 */
export async function thirdPartyNotices() {
  if (isDesktop) return invoke('third_party_notices');
  const r = await fetch('../THIRD-PARTY-NOTICES.md').catch(() => null);
  return r && r.ok ? r.text() : 'The list of third-party licenses comes with the desktop app.';
}

/**
 * What Settings shows about updates (updater.rs).
 * @typedef {Object} UpdateStatus
 * @property {boolean} supported  This copy can update (release builds made with the signing key).
 * @property {boolean} portable
 * @property {string} current
 * @property {boolean} checked
 * @property {string|null} latest  A newer version, when one was found.
 * @property {string|null} notes
 * @property {string|null} error
 * @property {string} page  Where to download it by hand.
 * @property {string|null} [testChannel]  The test builds followed, if any.
 * @property {boolean} [latestIsTest]  `latest` is a test build.
 * @property {string|null} [testError]  Why the test builds couldn't be checked.
 */

/**
 * The update status; `check` asks GitHub for a newer version first.
 * @param {boolean} check
 * @returns {Promise<UpdateStatus>}
 */
export async function updateStatus(check) {
  if (isDesktop) return invoke('update_status', { check });
  return { supported: false, portable: false, current: '0.1.2', checked: false, latest: null, notes: null, error: null, page: 'https://github.com/Toucantation/FreeTheInput/releases/latest' };
}

/**
 * Saves a bug report file (logs and details, without personal paths) in the
 * settings folder and shows it there. Returns its file name.
 * @param {{category: string, issue: string, description: string, details: string[]}} report
 * @returns {Promise<string>}
 */
export async function saveBugReport(report) {
  if (isDesktop) return invoke('save_bug_report', { report });
  throw new Error('Reports can only be saved in the desktop app.');
}

/**
 * Saves a drawing of the user's mouse as an .svg file and shows it in its
 * folder; returns the file's name.
 * @param {string} name  The mouse's name (for the file name).
 * @param {string} svg
 * @returns {Promise<string>}
 */
export async function saveMouseDrawing(name, svg) {
  if (isDesktop) return invoke('save_mouse_drawing', { name, svg });
  throw new Error('Drawings can only be saved as a file in the desktop app.');
}

/**
 * Downloads a photo found online; its bytes.
 * @param {string} url
 * @returns {Promise<ArrayBuffer>}
 */
export async function fetchImage(url) {
  if (isDesktop) return invoke('fetch_image', { url });
  const r = await fetch(url);
  if (!r.ok) throw new Error(`Couldn't download the picture (${r.status}).`);
  return r.arrayBuffer();
}

/** Whether this build can find pictures of new mice online (the lookup service). @returns {Promise<boolean>} */
export async function lookupAvailable() {
  if (isDesktop) return invoke('lookup_available');
  return false;
}

/** Photos of this mouse to trace: each a list of addresses to try (kept in memory only), and the service's note when it has none. @param {string} name @returns {Promise<{photos: string[][], note: string}>} */
export async function lookupPhotos(name) {
  return isDesktop ? invoke('lookup_photos', { name }) : { photos: [], note: '' };
}

/** Tells the sketch service none of this mouse's photos was good enough, so it isn't searched for again. @param {string} install @param {string} name */
export async function lookupNote(install, name) {
  if (isDesktop) await invoke('lookup_note', { install, name });
}

/**
 * Where the mouse is in a photo squeezed to 320 by 320 (cutout.rs): how sure
 * it is of each pixel, 0–255. Done on this PC. Null in the browser preview.
 * @param {Uint8Array} rgb  Three bytes a pixel.
 * @returns {Promise<Uint8Array | null>}
 */
export async function cutOut(rgb) {
  return isDesktop ? new Uint8Array(await tauri.core.invoke('cut_out', rgb)) : null;
}

/**
 * @typedef {{id: number, status: 'draft'|'flagged'|'approved', votes: number, needed: number, approvedBy: string|null, myVote: string|null, svg: string|null}} ServerSketch
 * @typedef {{device: number, answer: string, sketch: ServerSketch|null, layout?: string, searchable?: boolean, note?: string, conflict?: boolean}} SketchState
 */

/**
 * Logs a mouse without a drawing with the sketch service; its sketch and this user's answer.
 * @param {{install: string, name: string, usb: string|null, kind: string, dpi: boolean, buttons: boolean, macros: boolean}} device
 * @returns {Promise<SketchState>}
 */
export async function lookupDevice(device) {
  if (isDesktop) return invoke('lookup_device', { device });
  throw new Error('No sketch service here.');
}

/**
 * Sends the user's answer to the prompt.
 * @param {{install: string, device: number, answer: 'shown'|'good'|'wrong'|'not_now', sketch?: number|null, svg?: string, reason?: string}} answer
 * @returns {Promise<SketchState>}
 */
export async function lookupAnswer(answer) {
  if (isDesktop) return invoke('lookup_answer', { answer });
  throw new Error('No sketch service here.');
}

/**
 * Sends the shape the user says their keyboard has (keyboard-layout.js SHAPES).
 * @param {string} install @param {number} device @param {string} shape
 */
export async function lookupLayout(install, device, shape) {
  if (isDesktop) await invoke('lookup_layout', { install, device, shape });
}

/** Installs the newer version and restarts FreeTheInput (throws on failure). */
export async function updateInstall() {
  if (isDesktop) await invoke('update_install');
  else throw new Error('Updates are only available in the desktop app.');
}

/**
 * Calls back when a check (at start or once a day) finds a newer version.
 * @param {() => void} callback
 */
export function onUpdateAvailable(callback) {
  if (isDesktop && tauri.event && tauri.event.listen) {
    tauri.event.listen('update-available', () => callback());
  }
}

/**
 * Opens a link in the user's normal browser.
 * @param {string} url
 */
export async function openExternal(url) {
  if (isDesktop) {
    await invoke('plugin:opener|open_url', { url });
  } else {
    window.open(url, '_blank', 'noopener');
  }
}

/** Same pretend devices as demo_mouse/demo_keyboard in src-tauri/src/devices.rs. */
/** @type {Device[]} */
const BROWSER_DEVICES = [
  {
    id: 'demo-mouse',
    kind: 'mouse',
    name: 'Demo Mouse',
    vendor: 'Simulated',
    connection: 'usb',
    maxDpi: 26000,
    minDpi: 100,
    dpiStep: 50,
    pollingRates: [125, 250, 500, 1000],
    buttons: [
      { id: 'left', label: 'Left button' },
      { id: 'right', label: 'Right button' },
      { id: 'middle', label: 'Wheel click' },
      { id: 'side_front', label: 'Side button – front' },
      { id: 'side_back', label: 'Side button – back' },
      { id: 'dpi', label: 'DPI button' },
    ],
    supportsDpi: true,
    supportsButtons: true,
    supportsMacros: true,
    simulated: true,
    source: 'demo',
  },
  {
    id: 'demo-keyboard',
    kind: 'keyboard',
    name: 'Demo Keyboard',
    vendor: 'Simulated',
    connection: 'usb',
    maxDpi: null,
    minDpi: null,
    dpiStep: null,
    pollingRates: [],
    buttons: [],
    supportsDpi: false,
    supportsButtons: true,
    supportsMacros: true,
    simulated: true,
    source: 'demo',
  },
];

/**
 * Shows the in-game overlay to be moved (`on`), or saves where it was put
 * and hides it again (desktop app only). With `profileId`, it's that game's
 * own spot; without, the spot in Settings for games without one.
 * @param {boolean} on
 * @param {string} [profileId]
 */
export async function overlayEdit(on, profileId) {
  if (!isDesktop) return;
  await invoke('overlay_edit', { on, profile: profileId || null });
}
