// @ts-check
// Talks to the Rust side through Tauri. When the UI is opened in a normal
// browser (for quick UI work, see README), it falls back to localStorage and
// the same pretend devices the Rust MockBackend reports.

import { clone, defaultSettings, defaultStore } from './model.js';

/** @typedef {import('./model.js').Store} Store */
/** @typedef {import('./model.js').Device} Device */
/** @typedef {import('./model.js').AppSettings} AppSettings */
/** @typedef {{devices: Device[], sources: import('./model.js').SourceStatus[]}} DeviceScan */
/** @typedef {{version: string, configPath: string, portable: boolean, os?: string, tray?: boolean, carriedFrom?: string|null}} AppInfo */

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
 * Looks for devices in every enabled source (Logitech, OpenRGB, demo devices).
 * @param {AppSettings} settings  Only used by the browser preview; the desktop
 *   app reads the saved settings itself.
 * @param {boolean} [force]  The Refresh button: ask every device again, and
 *   ask OpenRGB to look for hardware again.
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
      {
        id: 'openrgb',
        name: 'OpenRGB',
        connected: false,
        detail: s.openrgbEnabled ? 'Only available in the desktop app.' : 'Turned off in Settings.',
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
 * A Corsair Commander and what it reports (corsair.rs).
 * @typedef {{name: string, key?: string, productId: number, firmware: string, fans: {fan: number, connected: boolean, rpm: number}[], pumpRpm: number|null, temps: (number|null)[], rgbPorts: (number|null)[], error: string|null, woke?: boolean}} Commander
 */

/**
 * Whether a Corsair Commander is plugged in (the Fans & Lighting page is
 * only listed then). The browser preview has its pretend one.
 * @returns {Promise<boolean>}
 */
export async function coolingPresent() {
  if (isDesktop) return invoke('cooling_present');
  return true;
}

/**
 * The hottest graphics card's temperature (NVIDIA), for fans that follow it.
 * Throws why it can't be read. The browser preview shows a pretend card.
 * @returns {Promise<{name: string, celsius: number}>}
 */
export async function gpuStatus() {
  if (isDesktop) return invoke('gpu_status');
  return { name: 'NVIDIA GeForce RTX 4080', celsius: Math.round(62 + Math.sin(Date.now() / 20000) * 12) };
}

/**
 * Every Corsair Commander plugged in and its fan speeds and temperatures.
 * The browser preview shows a pretend Commander Core XT.
 * @param {boolean} [force] read again even if read a moment ago
 * @returns {Promise<Commander[]>}
 */
export async function coolingStatus(force = false) {
  if (isDesktop) return invoke('cooling_status', { force });
  const t = Date.now() / 1000;
  const wobble = (/** @type {number} */ base, /** @type {number} */ n) => Math.round(base + Math.sin(t / 3 + n) * 40);
  return [{
    name: 'Commander Core XT', key: '0c2a:PREVIEW', productId: 0x0c2a, firmware: '2.10.219',
    fans: [1, 2, 3, 4, 5, 6].map((fan) => ({ fan, connected: fan <= 3, rpm: fan <= 3 ? wobble(1150, fan) : 0 })),
    pumpRpm: null, temps: [31.5 + Math.sin(t / 10), null], rgbPorts: [24, null], error: null,
  }];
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
 * unplugged, or OpenRGB's device list changing.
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
 * FreeTheInput handles (desktop app only).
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
  return { version: '0.1.0', configPath: '', portable: false, os: '' };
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
 */

/**
 * The update status; `check` asks GitHub for a newer version first.
 * @param {boolean} check
 * @returns {Promise<UpdateStatus>}
 */
export async function updateStatus(check) {
  if (isDesktop) return invoke('update_status', { check });
  return { supported: false, portable: false, current: '0.1.0', checked: false, latest: null, notes: null, error: null, page: 'https://github.com/jwolf1199/FreeTheInput/releases/latest' };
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
    supportsLighting: true,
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
    supportsLighting: true,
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
