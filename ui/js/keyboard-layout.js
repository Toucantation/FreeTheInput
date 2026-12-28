// @ts-check
// A full-size keyboard drawing for Map Keybinds → Keyboard. Keys are named
// by KeyboardEvent.code, the names the keyboard tab saves.

/** [code, label, x, y, width, height] in key units (1 = one letter key). */
/** @type {[string, string, number, number, number?, number?][]} */
const KEYS = [];

/**
 * @param {number} y
 * @param {[string, string, number, number?][]} keys  [code, label, x, width]
 */
function row(y, keys) {
  for (const [code, label, x, w] of keys) KEYS.push([code, label, x, y, w || 1, 1]);
}

// Function row.
row(0, [
  ['Escape', 'Esc', 0],
  ['F1', 'F1', 2], ['F2', 'F2', 3], ['F3', 'F3', 4], ['F4', 'F4', 5],
  ['F5', 'F5', 6.5], ['F6', 'F6', 7.5], ['F7', 'F7', 8.5], ['F8', 'F8', 9.5],
  ['F9', 'F9', 11], ['F10', 'F10', 12], ['F11', 'F11', 13], ['F12', 'F12', 14],
  ['PrintScreen', 'PrtSc', 15.25], ['ScrollLock', 'ScrLk', 16.25], ['Pause', 'Pause', 17.25],
]);
// Number row.
row(1.5, [
  ['Backquote', '`', 0],
  ...'1234567890'.split('').map((d, i) => /** @type {[string, string, number]} */ ([`Digit${d}`, d, 1 + i])),
  ['Minus', '-', 11], ['Equal', '=', 12], ['Backspace', 'Backspace', 13, 2],
  ['Insert', 'Ins', 15.25], ['Home', 'Home', 16.25], ['PageUp', 'PgUp', 17.25],
  ['NumLock', 'Num', 18.5], ['NumpadDivide', '/', 19.5], ['NumpadMultiply', '*', 20.5], ['NumpadSubtract', '−', 21.5],
]);
row(2.5, [
  ['Tab', 'Tab', 0, 1.5],
  ...'QWERTYUIOP'.split('').map((k, i) => /** @type {[string, string, number]} */ ([`Key${k}`, k, 1.5 + i])),
  ['BracketLeft', '[', 11.5], ['BracketRight', ']', 12.5], ['Backslash', '\\', 13.5, 1.5],
  ['Delete', 'Del', 15.25], ['End', 'End', 16.25], ['PageDown', 'PgDn', 17.25],
  ['Numpad7', '7', 18.5], ['Numpad8', '8', 19.5], ['Numpad9', '9', 20.5],
]);
row(3.5, [
  ['CapsLock', 'Caps', 0, 1.75],
  ...'ASDFGHJKL'.split('').map((k, i) => /** @type {[string, string, number]} */ ([`Key${k}`, k, 1.75 + i])),
  ['Semicolon', ';', 10.75], ['Quote', "'", 11.75], ['Enter', 'Enter', 12.75, 2.25],
  ['Numpad4', '4', 18.5], ['Numpad5', '5', 19.5], ['Numpad6', '6', 20.5],
]);
row(4.5, [
  ['ShiftLeft', 'Shift', 0, 2.25],
  ...'ZXCVBNM'.split('').map((k, i) => /** @type {[string, string, number]} */ ([`Key${k}`, k, 2.25 + i])),
  ['Comma', ',', 9.25], ['Period', '.', 10.25], ['Slash', '/', 11.25], ['ShiftRight', 'Shift', 12.25, 2.75],
  ['ArrowUp', '↑', 16.25],
  ['Numpad1', '1', 18.5], ['Numpad2', '2', 19.5], ['Numpad3', '3', 20.5],
]);
row(5.5, [
  ['ControlLeft', 'Ctrl', 0, 1.25], ['MetaLeft', 'Win', 1.25, 1.25], ['AltLeft', 'Alt', 2.5, 1.25],
  ['Space', '', 3.75, 6.25],
  ['AltRight', 'Alt', 10, 1.25], ['MetaRight', 'Win', 11.25, 1.25], ['ContextMenu', 'Menu', 12.5, 1.25], ['ControlRight', 'Ctrl', 13.75, 1.25],
  ['ArrowLeft', '←', 15.25], ['ArrowDown', '↓', 16.25], ['ArrowRight', '→', 17.25],
  ['Numpad0', '0', 18.5, 2], ['NumpadDecimal', '.', 20.5],
]);
// The two tall numpad keys.
KEYS.push(['NumpadAdd', '+', 21.5, 2.5, 1, 2], ['NumpadEnter', 'Enter', 21.5, 4.5, 1, 2]);

/**
 * A key on the drawing, in key units (1 = one letter key).
 * @typedef {{code: string, label: string, x: number, y: number, w: number, h: number, shape?: string}} LayoutKey
 */

/** Short labels for the keys of the standard layout, by code. */
const LABELS = new Map(KEYS.map((k) => [k[0], k[1]]));

/** A short label for a key code, for the drawing. */
export function shortLabel(/** @type {string} */ code) {
  if (LABELS.has(code)) return LABELS.get(code) || '';
  if (/^G\d+$/.test(code)) return code;
  if (/^F\d+$/.test(code)) return code;
  const media = /** @type {Record<string, string>} */ ({
    AudioVolumeUp: 'Vol+', AudioVolumeDown: 'Vol−', AudioVolumeMute: 'Mute', MediaPlayPause: 'Play',
    MediaTrackNext: 'Next', MediaTrackPrevious: 'Prev', MediaStop: 'Stop', IntlBackslash: '\\',
  });
  return media[code] || code.replace(/^(Key|Digit|Numpad)/, '').slice(0, 8);
}

/** Room for the G-key column on the left. */
const G_COLUMN = 1.25;

/**
 * The shapes a keyboard can have (as in tools/lookup-worker/worker.js and
 * model.rs KeyboardLayout).
 * @type {{id: string, name: string, sub: string}[]}
 */
export const SHAPES = [
  { id: 'full', name: 'Full size', sub: 'With a number pad' },
  { id: 'compact', name: 'Tenkeyless (TKL)', sub: 'No number pad; arrows set apart' },
  { id: '75', name: '75%', sub: 'F keys and arrows, all close together' },
  { id: '65', name: '65%', sub: 'Arrows, but no F keys' },
  { id: '60', name: '60%', sub: 'No arrows and no F keys' },
];

/** The keys of a shape, before any G-keys. @param {string} size @returns {typeof KEYS} */
function shapeKeys(size) {
  if (size === 'compact') return KEYS.filter(([code]) => !/^Num/.test(code));
  if (!['75', '65', '60'].includes(size)) return KEYS;
  // The letters' block, from the number row down; Esc in the corner unless
  // there's a row of F keys.
  const y0 = size === '75' ? 1.25 : 0;
  /** @type {typeof KEYS} */
  const keys = KEYS.filter(([, , x, y]) => y >= 1.5 && x < 15).map(([code, label, x, y, w, h]) => [code, label, x, y - 1.5 + y0, w, h]);
  if (size !== '75') keys[0] = ['Escape', 'Esc', 0, 0, 1, 1];
  if (size === '60') return keys;
  // Arrows tucked in at the bottom right, and a column beside Enter.
  const right = /** @type {[string, string][]} */ (size === '75' ? [['Home', 'Home'], ['PageUp', 'PgUp'], ['PageDown', 'PgDn'], ['End', 'End']] : [['Delete', 'Del'], ['PageUp', 'PgUp'], ['PageDown', 'PgDn'], ['End', 'End']]);
  /** @type {typeof KEYS} */
  const out = keys.filter(([code]) => !['ShiftRight', 'AltRight', 'MetaRight', 'ContextMenu', 'ControlRight'].includes(code));
  right.forEach(([code, label], n) => out.push([code, label, 15, y0 + n, 1, 1]));
  out.push(
    ['ShiftRight', 'Shift', 12.25, y0 + 3, 1.75, 1], ['ArrowUp', '↑', 14, y0 + 3, 1, 1],
    ['AltRight', 'Alt', 10, y0 + 4, 1, 1], ['MetaRight', 'Win', 11, y0 + 4, 1, 1], ['ControlRight', 'Ctrl', 12, y0 + 4, 1, 1],
    ['ArrowLeft', '←', 13, y0 + 4, 1, 1], ['ArrowDown', '↓', 14, y0 + 4, 1, 1], ['ArrowRight', '→', 15, y0 + 4, 1, 1],
  );
  if (size === '75') {
    out.push(['Escape', 'Esc', 0, 0, 1, 1]);
    for (let n = 1; n <= 12; n++) out.push([`F${n}`, `F${n}`, n, 0, 1, 1]);
    out.push(['PrintScreen', 'PrtSc', 13, 0, 1, 1], ['Insert', 'Ins', 14, 0, 1, 1], ['Delete', 'Del', 15, 0, 1, 1]);
  }
  return out;
}

/**
 * The keyboard drawn for a size (one of SHAPES). `gkeys` G-keys go down the
 * left (G1–G5) and, past five, along
 * the top (G6 and up), as on the G915 X. Without G-keys, `extra` keys (a
 * Razer BlackWidow's M1–M5) go down the left instead.
 * @param {string} size
 * @param {number} gkeys
 * @param {{code: string, label: string}[]} [others]
 * @returns {LayoutKey[]}
 */
export function defaultLayout(size, gkeys, others = []) {
  const column = gkeys > 0 ? [] : others.slice(0, 6);
  const left = gkeys > 0 || column.length ? G_COLUMN : 0;
  const extra = Math.max(0, Math.min(gkeys - 5, 8));
  const top = extra ? 1.25 : 0;
  // The number row, where the column on the left starts.
  const first = top + (size === '75' ? 1.25 : size === '65' || size === '60' ? 0 : 1.5);
  /** @type {LayoutKey[]} */
  const keys = shapeKeys(size).map(([code, label, x, y, w = 1, h = 1]) => ({ code, label, x: x + left, y: y + top, w, h, shape: 'key' }));
  for (let n = 1; n <= Math.min(gkeys, 5); n++) keys.push({ code: `G${n}`, label: `G${n}`, x: 0, y: first + n - 1, w: 1, h: 1, shape: 'key' });
  for (let n = 0; n < extra; n++) keys.push({ code: `G${n + 6}`, label: `G${n + 6}`, x: left + n, y: 0, w: 1, h: 1, shape: 'key' });
  column.forEach((k, n) => keys.push({ code: k.code, label: k.label, x: 0, y: first + n, w: 1, h: 1, shape: 'key' }));
  return keys;
}

/**
 * The keys to draw: the edited layout if there is one, else the one for the
 * chosen size. `extra` keys (a Razer BlackWidow's M1–M5) an edited layout
 * doesn't have yet are added in a row under it, to be moved where they are.
 * @param {{size: string, keys?: LayoutKey[] | null} | null | undefined} saved
 * @param {number} gkeys
 * @param {{code: string, label: string}[]} [extra]
 */
export function layoutKeys(saved, gkeys, extra = []) {
  if (!(saved && saved.keys && saved.keys.length)) return defaultLayout(saved ? saved.size : 'full', gkeys, extra);
  const missing = extra.filter((k) => !saved.keys.some((s) => s.code === k.code));
  if (!missing.length) return saved.keys;
  const bottom = Math.max(...saved.keys.map((k) => k.y + (k.h || 1)));
  return [...saved.keys, ...missing.map((k, n) => ({ code: k.code, label: k.label, x: n * 1.25, y: bottom + 0.5, w: 1, h: 1, shape: 'key' }))];
}

/** How wide and tall the keys reach, in key units. @param {LayoutKey[]} keys */
export function layoutSize(keys) {
  let w = 1;
  let h = 1;
  for (const k of keys) {
    w = Math.max(w, k.x + k.w);
    h = Math.max(h, k.y + k.h);
  }
  return { w, h };
}

/** Where a key sits, as percentages of a `w` × `h` drawing. */
export function keyStyle(/** @type {LayoutKey} */ k, /** @type {number} */ w, /** @type {number} */ h) {
  return `left:${(k.x / w) * 100}%;top:${(k.y / h) * 100}%;width:${(k.w / w) * 100}%;height:${(k.h / h) * 100}%`;
}

/**
 * The keyboard drawing. Each key is a button with data-action="select" and
 * data-input set to its code.
 * @param {{keys: LayoutKey[], selected: string, changed: Set<string>, describe: (code: string) => string, esc: (s: string) => string}} o
 */
export function keyboardMap(o) {
  const { w: WIDTH, h: HEIGHT } = layoutSize(o.keys);
  const keys = o.keys.map((k) => {
    const { code, label } = k;
    // Added in Edit layout, but it doesn't say yet which key it is.
    if (!code) return `<span class="kb-key blank" style="${keyStyle(k, WIDTH, HEIGHT)}" title="Not set up yet: Edit layout, then Listen"><span>${o.esc(label || '?')}</span></span>`;
    const changed = o.changed.has(code);
    const cls = ['kb-key', k.shape === 'circle' ? 'circle' : '', changed ? 'changed' : '', code === o.selected ? 'selected' : ''].filter(Boolean).join(' ');
    const name = label || 'Space';
    const title = changed ? `${name}: ${o.describe(code)}` : name;
    return `<button type="button" class="${cls}" style="${keyStyle(k, WIDTH, HEIGHT)}" data-action="select" data-input="${o.esc(code)}" title="${o.esc(title)}" aria-label="${o.esc(title)}" aria-pressed="${code === o.selected}"><span>${o.esc(label)}</span></button>`;
  }).join('');
  return `<div class="kb-map" style="aspect-ratio:${WIDTH} / ${HEIGHT}" role="group" aria-label="Keyboard: click a key to change it">${keys}</div>`;
}

/**
 * A small picture of the keyboard for its card on the Devices page: the
 * same layout as Map Keybinds, keys changed in the active profile
 * highlighted, nothing to click (the whole card opens Map Keybinds).
 * @param {{keys: LayoutKey[], changed: Set<string>, esc: (s: string) => string}} o
 */
export function keyboardPreview(o) {
  const { w: WIDTH, h: HEIGHT } = layoutSize(o.keys);
  const keys = o.keys
    .filter((k) => k.code)
    .map((k) => {
      const cls = ['kb-key', k.shape === 'circle' ? 'circle' : '', o.changed.has(k.code) ? 'changed' : ''].filter(Boolean).join(' ');
      return `<span class="${cls}" style="${keyStyle(k, WIDTH, HEIGHT)}"><span>${o.esc(k.label || '')}</span></span>`;
    })
    .join('');
  return `<div class="kb-map kb-preview" style="aspect-ratio:${WIDTH} / ${HEIGHT}" aria-hidden="true">${keys}</div>`;
}
