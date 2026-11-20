// @ts-check
// Talks to the Rust side through Tauri. When the UI is opened in a normal
// browser (for quick UI work, see README), it falls back to localStorage and
// the same pretend devices the Rust MockBackend reports.

import { clone, defaultStore } from './model.js';

/** @typedef {import('./model.js').Store} Store */
/** @typedef {import('./model.js').Device} Device */
/** @typedef {{version: string, backend: string, configPath: string, portable: boolean}} AppInfo */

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
    if (saved) return JSON.parse(saved);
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

/** @returns {Promise<Device[]>} */
export async function listDevices() {
  if (isDesktop) return invoke('list_devices');
  return clone(BROWSER_DEVICES);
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

/** @returns {Promise<AppInfo>} */
export async function appInfo() {
  if (isDesktop) return invoke('app_info');
  return { version: '0.1.0', backend: 'Demo devices (browser preview)', configPath: '', portable: false };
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

/** Same pretend devices as MockBackend in src-tauri/src/devices.rs. */
/** @type {Device[]} */
const BROWSER_DEVICES = [
  {
    id: 'mock-mouse',
    kind: 'mouse',
    name: 'Demo Mouse',
    vendor: 'Simulated',
    connection: 'usb',
    maxDpi: 26000,
    buttons: [
      { id: 'left', label: 'Left button' },
      { id: 'right', label: 'Right button' },
      { id: 'middle', label: 'Wheel click' },
      { id: 'side_front', label: 'Side button – front' },
      { id: 'side_back', label: 'Side button – back' },
      { id: 'dpi', label: 'DPI button' },
    ],
    supportsLighting: true,
    supportsMacros: true,
    simulated: true,
  },
  {
    id: 'mock-keyboard',
    kind: 'keyboard',
    name: 'Demo Keyboard',
    vendor: 'Simulated',
    connection: 'usb',
    maxDpi: null,
    buttons: [],
    supportsLighting: true,
    supportsMacros: true,
    simulated: true,
  },
];
