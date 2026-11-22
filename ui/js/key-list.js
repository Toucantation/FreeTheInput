// @ts-check
// Every key FreeTheInput can send, for picking a keystroke from a list
// (Map Keybinds → Assign → Keystroke). The names are the ones the app's
// key table (src-tauri/src/keys.rs, `lookup`) understands.

/**
 * @typedef {{key: string, label: string, group: string, words?: string}} KeyChoice
 * `key` is what's saved, `label` what's shown, `words` more search terms.
 */

/** @type {KeyChoice[]} */
export const KEY_LIST = [
  ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split('').map((c) => ({ key: c, label: c, group: 'Letters' })),
  ...'1234567890'.split('').map((c) => ({ key: c, label: c, group: 'Numbers', words: `digit ${c} numpad ${c}` })),
  ...Array.from({ length: 24 }, (_, i) => ({ key: `F${i + 1}`, label: `F${i + 1}`, group: 'Function keys', words: `function ${i + 1}` })),
  { key: 'Esc', label: 'Esc', group: 'Common', words: 'escape' },
  { key: 'Enter', label: 'Enter', group: 'Common', words: 'return' },
  { key: 'Space', label: 'Space', group: 'Common', words: 'spacebar' },
  { key: 'Tab', label: 'Tab', group: 'Common' },
  { key: 'Backspace', label: 'Backspace', group: 'Common', words: 'back space' },
  { key: 'Delete', label: 'Delete', group: 'Common', words: 'del' },
  { key: 'Insert', label: 'Insert', group: 'Common', words: 'ins' },
  { key: 'ArrowUp', label: 'Up arrow ↑', group: 'Navigation', words: 'arrow up' },
  { key: 'ArrowDown', label: 'Down arrow ↓', group: 'Navigation', words: 'arrow down' },
  { key: 'ArrowLeft', label: 'Left arrow ←', group: 'Navigation', words: 'arrow left' },
  { key: 'ArrowRight', label: 'Right arrow →', group: 'Navigation', words: 'arrow right' },
  { key: 'Home', label: 'Home', group: 'Navigation' },
  { key: 'End', label: 'End', group: 'Navigation' },
  { key: 'PageUp', label: 'Page Up', group: 'Navigation', words: 'pgup' },
  { key: 'PageDown', label: 'Page Down', group: 'Navigation', words: 'pgdn' },
  { key: 'Ctrl', label: 'Ctrl', group: 'Modifiers', words: 'control' },
  { key: 'Shift', label: 'Shift', group: 'Modifiers' },
  { key: 'Alt', label: 'Alt', group: 'Modifiers' },
  { key: 'AltGraph', label: 'Right Alt (AltGr)', group: 'Modifiers', words: 'altgr' },
  { key: 'ControlRight', label: 'Right Ctrl', group: 'Modifiers', words: 'control' },
  { key: 'ShiftRight', label: 'Right Shift', group: 'Modifiers' },
  { key: 'Win', label: 'Windows / Super', group: 'Modifiers', words: 'meta super command os' },
  { key: 'CapsLock', label: 'Caps Lock', group: 'Locks & system' },
  { key: 'NumLock', label: 'Num Lock', group: 'Locks & system' },
  { key: 'ScrollLock', label: 'Scroll Lock', group: 'Locks & system' },
  { key: 'PrintScreen', label: 'Print Screen', group: 'Locks & system', words: 'prtsc screenshot' },
  { key: 'Pause', label: 'Pause / Break', group: 'Locks & system', words: 'break' },
  { key: 'ContextMenu', label: 'Menu', group: 'Locks & system', words: 'context menu apps' },
  { key: '`', label: '` (backtick)', group: 'Symbols', words: 'grave tilde backquote' },
  { key: '-', label: '- (minus)', group: 'Symbols', words: 'dash hyphen' },
  { key: '=', label: '= (equals)', group: 'Symbols' },
  { key: '[', label: '[ (left bracket)', group: 'Symbols' },
  { key: ']', label: '] (right bracket)', group: 'Symbols' },
  { key: '\\', label: '\\ (backslash)', group: 'Symbols' },
  { key: ';', label: '; (semicolon)', group: 'Symbols' },
  { key: "'", label: "' (quote)", group: 'Symbols', words: 'apostrophe' },
  { key: ',', label: ', (comma)', group: 'Symbols' },
  { key: '.', label: '. (period)', group: 'Symbols', words: 'dot full stop' },
  { key: '/', label: '/ (slash)', group: 'Symbols', words: 'forward slash' },
  { key: 'AudioVolumeUp', label: 'Volume up', group: 'Media', words: 'louder' },
  { key: 'AudioVolumeDown', label: 'Volume down', group: 'Media', words: 'quieter' },
  { key: 'AudioVolumeMute', label: 'Mute', group: 'Media', words: 'volume' },
  { key: 'MediaPlayPause', label: 'Play / Pause', group: 'Media' },
  { key: 'MediaTrackNext', label: 'Next track', group: 'Media', words: 'skip' },
  { key: 'MediaTrackPrevious', label: 'Previous track', group: 'Media', words: 'back' },
  { key: 'MediaStop', label: 'Stop', group: 'Media' },
];

/**
 * How well a key matches a search: 0 = exactly, 1 = starts with it,
 * 2 = contains it, -1 = not at all.
 * @param {KeyChoice} k
 * @param {string} query
 */
export function matchRank(k, query) {
  const q = query.trim().toLowerCase();
  if (!q) return 2;
  const names = [k.key, k.label, ...(k.words || '').split(' ')].map((w) => w.toLowerCase());
  if (names.some((n) => n === q)) return 0;
  if (names.some((n) => n.startsWith(q))) return 1;
  if ([k.key, k.label, k.words || ''].some((n) => n.toLowerCase().includes(q))) return 2;
  return -1;
}

/**
 * The key a search lands on: the best match, earliest in the list.
 * @param {string} query
 * @returns {KeyChoice | undefined}
 */
export function bestKey(query) {
  let best;
  let bestRank = 3;
  for (const k of KEY_LIST) {
    const r = matchRank(k, query);
    if (r >= 0 && r < bestRank) {
      best = k;
      bestRank = r;
    }
  }
  return query.trim() ? best : undefined;
}

/** The list entry for a saved key name (any case), if it's on the list. */
export function keyChoice(/** @type {string} */ key) {
  const lower = key.toLowerCase();
  return KEY_LIST.find((k) => k.key.toLowerCase() === lower);
}
