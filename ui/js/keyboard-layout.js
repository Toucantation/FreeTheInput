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

// Logitech G-keys down the left side (G915 and similar), the rest moved right.
const G_COLUMN = 1.25;
for (const k of KEYS) k[2] += G_COLUMN;
for (let n = 1; n <= 5; n++) KEYS.push([`G${n}`, `G${n}`, 0, 0.5 + n, 1, 1]);

const WIDTH = 22.5 + G_COLUMN;

/** Every key code on the drawing. */
export const KEY_CODES = KEYS.map((k) => k[0]);

/**
 * The keyboard drawing. Each key is a button with data-action="select" and
 * data-input set to its code. With more than 5 G-keys (the G915 X has 9),
 * G6 and up are drawn in a strip along the top, as on the keyboard.
 * @param {{selected: string, changed: Set<string>, describe: (code: string) => string, esc: (s: string) => string, gkeys?: number}} o
 */
export function keyboardMap(o) {
  const extra = Math.max(0, Math.min((o.gkeys || 5) - 5, 8));
  const top = extra ? 1.25 : 0;
  /** @type {[string, string, number, number, number?, number?][]} */
  const all = KEYS.map(([code, label, x, y, w, h]) => [code, label, x, y + top, w, h]);
  for (let n = 0; n < extra; n++) all.push([`G${n + 6}`, `G${n + 6}`, G_COLUMN + n, 0, 1, 1]);
  const HEIGHT = 6.5 + top;
  const keys = all.map(([code, label, x, y, w = 1, h = 1]) => {
    const changed = o.changed.has(code);
    const cls = ['kb-key', changed ? 'changed' : '', code === o.selected ? 'selected' : ''].join(' ').trim();
    const style = `left:${(x / WIDTH) * 100}%;top:${(y / HEIGHT) * 100}%;width:${(w / WIDTH) * 100}%;height:${(h / HEIGHT) * 100}%`;
    const name = label || 'Space';
    const title = changed ? `${name}: ${o.describe(code)}` : name;
    return `<button type="button" class="${cls}" style="${style}" data-action="select" data-input="${o.esc(code)}" title="${o.esc(title)}" aria-label="${o.esc(title)}" aria-pressed="${code === o.selected}"><span>${o.esc(label)}</span></button>`;
  }).join('');
  return `<div class="kb-map" style="aspect-ratio:${WIDTH} / ${HEIGHT}" role="group" aria-label="Keyboard: click a key to change it">${keys}</div>`;
}
