// @ts-check
// Mice whose side plate comes off: a Razer Naga Pro has 2, 6 or 12 buttons
// on its left side, depending on the plate. The mouse doesn't say which one
// is on, so the user picks it once (settings.sidePlates, on this PC only)
// and the drawing's side is laid out to match. Its outline stays the same,
// so everyone with the mouse still shares one sketch.

import { DEFAULT_MOUSE_BUTTONS, isBasic } from './model.js';
import { slotOf } from './mouseart.js';
import { withSideButtons } from './tracer.js';

/** @typedef {import('./model.js').Device} Device */
/** @typedef {import('./model.js').AppSettings} AppSettings */

/** Mice with plates to swap, by name, and how many buttons each plate has. @type {[RegExp, number[]][]} */
const PLATES = [
  [/\bnaga trinity\b/i, [2, 7, 12]],
  [/\bnaga (v2 )?pro\b/i, [2, 6, 12]],
];

/** The plates a mouse comes with, or none. @param {{name: string}} d @returns {number[]} */
export function platesOf(d) {
  const hit = PLATES.find(([name]) => name.test(d.name));
  return hit ? hit[1] : [];
}

/** What a mouse's plate is remembered by: its name, the same by cable and wireless (their USB ids differ). @param {{name: string}} d */
function plateKey(d) {
  return d.name.toLowerCase().replace(/\((wired|wireless|receiver)\)/g, ' ').replace(/[^a-z0-9]+/g, ' ').trim().slice(0, 100);
}

/** The plate the user said is on, or null. @param {AppSettings} s @param {{name: string}} d @returns {number | null} */
export function plateOn(s, d) {
  const n = (s.sidePlates || {})[plateKey(d)];
  return platesOf(d).includes(n) ? n : null;
}

/** @param {AppSettings} s @param {{name: string}} d @param {number} n */
export function setPlate(s, d, n) {
  if (platesOf(d).includes(n)) s.sidePlates = { ...(s.sidePlates || {}), [plateKey(d)]: n };
}

/**
 * A mouse's buttons with their numbers in a drawing.
 * @param {Device} d
 */
export function numbered(d) {
  const buttons = d.buttons.length ? d.buttons : isBasic(d) ? DEFAULT_MOUSE_BUTTONS.filter((b) => b.id !== 'dpi') : DEFAULT_MOUSE_BUTTONS;
  const ids = buttons.map((b) => b.id);
  return buttons.map((b) => ({ id: b.id, n: slotOf(b.id, ids), label: b.label }));
}

/**
 * A drawing with `side` buttons on its left side.
 * @param {string} svg
 * @param {Device} d
 * @param {number} side
 */
export function layOut(svg, d, side) {
  let buttons = numbered(d);
  // A plate of thumb keys has no back and forward: its keys are numbered.
  if (side > 3 && platesOf(d).length) buttons = buttons.filter((b) => b.id !== 'side_front' && b.id !== 'side_back');
  return withSideButtons(svg, d.name, buttons, side);
}

/** Whether a drawing's side can be laid out again (made by FreeTheInput). @param {string} svg */
export const canLayOut = (svg) => /data-line="/.test(svg);

/** The last few laid out, as drawings are asked for on every redraw. @type {Map<string, string>} */
const made = new Map();

/**
 * A mouse's drawing with the plate the user has on.
 * @template {string | undefined} T
 * @param {T} svg
 * @param {Device | undefined} d
 * @param {AppSettings} s
 * @returns {T | string}
 */
export function plated(svg, d, s) {
  const n = svg && d ? plateOn(s, d) : null;
  if (!svg || !d || n === null || !canLayOut(svg)) return svg;
  // Drawn with this plate already.
  if (svg.includes(`data-side="${n}"`)) return svg;
  const key = `${n}|${numbered(d).map((b) => b.id)}|${svg}`;
  let out = made.get(key);
  if (!out) {
    out = layOut(svg, d, n);
    if (made.size > 8) made.clear();
    made.set(key, out);
  }
  return out;
}
