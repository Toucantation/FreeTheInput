// @ts-check
// Which drawing a game controller gets: by its USB id, then its name, or
// the one picked on its page (settings.controllerModels). Ones FreeTheInput
// has no drawing of get the general picture. The drawings themselves are in
// controller-drawings.js.

import { CONTROLLER_DRAWINGS } from './controller-drawings.js';
import { deviceKey } from './model.js';
import { controllerSvg, esc } from './ui.js';

/** @typedef {import('./model.js').Device} Device */
/** @typedef {import('./model.js').AppSettings} AppSettings */

/** What's saved when the general picture is picked by hand. */
export const GENERAL = 'general';

/**
 * Controllers with a drawing. `back`: its back, for ones with
 * buttons there, and `backNote`: what to know about those.
 * @type {{id: string, name: string, usb: string[], match: RegExp, back?: string, backNote?: string}[]}
 */
export const CONTROLLERS = [
  { id: 'xbox-series', name: 'Xbox Series X|S', usb: ['045e:0b12', '045e:0b13'], match: /\bxbox series\b/i, back: 'xbox-series-back' },
  { id: 'xbox-elite', name: 'Xbox Elite', usb: ['045e:02e3', '045e:0b00', '045e:0b05', '045e:0b22'], match: /\bxbox\b.*\belite\b/i, back: 'xbox-elite-back',
    backNote: "FreeTheInput can't tell the paddles apart: each one counts as the button it's set to in the Xbox Accessories app." },
  // Windows calls most Xbox controllers since 2013 this, often all with one shared USB id (02ff).
  { id: 'xbox-one', name: 'Xbox One', usb: ['045e:02d1', '045e:02dd', '045e:02e0', '045e:02ea', '045e:02fd', '045e:02ff', '045e:0b20'], match: /\bxbox ?one\b/i, back: 'xbox-one-back' },
  // Many other makes' pads, and programs that make a pretend one, also say they're an Xbox 360 controller.
  { id: 'xbox-360', name: 'Xbox 360', usb: ['045e:028e', '045e:028f', '045e:0291', '045e:02a1', '045e:0719'], match: /\bxbox ?360\b/i, back: 'xbox-360-back' },
  { id: 'dualsense-edge', name: 'PlayStation 5 (DualSense Edge)', usb: ['054c:0df2'], match: /\bdual ?sense edge\b/i, back: 'dualsense-edge-back',
    backNote: "FreeTheInput can't read the back buttons (LB and RB) or the two under the sticks." },
  { id: 'dualsense', name: 'PlayStation 5 (DualSense)', usb: ['054c:0ce6'], match: /\bdual ?sense\b/i, back: 'dualsense-back' },
  { id: 'dualshock-4', name: 'PlayStation 4 (DualShock 4)', usb: ['054c:05c4', '054c:09cc', '054c:0ba0'], match: /\bdual ?shock ?4\b|\bds4\b/i, back: 'dualshock-4-back' },
  { id: 'switch-2-pro', name: 'Switch 2 Pro', usb: ['057e:2069'], match: /\bswitch ?2 pro\b/i, back: 'switch-2-pro-back',
    backNote: "FreeTheInput can't read the back buttons (GL and GR)." },
  // "Pro Controller" is the name it gives itself.
  { id: 'switch-pro', name: 'Switch Pro', usb: ['057e:2009'], match: /\bswitch pro\b|^pro controller$/i, back: 'switch-pro-back' },
  // By cable, Bluetooth and its puck.
  { id: 'steam-controller', name: 'Steam Controller (2026)', usb: ['28de:1302', '28de:1303', '28de:1304'], match: /\bsteam controller (puck|\(?2026)/i, back: 'steam-controller-back',
    backNote: "FreeTheInput can't read the grip buttons (L4, L5, R4 and R5): set those in Steam." },
  // Both are called "Steam Controller": the 2026 one is known by its USB ids, above.
  { id: 'steam-controller-2015', name: 'Steam Controller (2015)', usb: ['28de:1102', '28de:1142'], match: /^(valve )?(wireless |wired )?steam controller( \(?2015\)?)?$/i, back: 'steam-controller-2015-back',
    backNote: "FreeTheInput can't read the grip buttons (LG and RG): set those in Steam." },
];

/**
 * The drawing for a controller, or null for the general picture; `picked`
 * when it was chosen by hand.
 * @param {AppSettings} s
 * @param {Device | null | undefined} d
 * @returns {{model: typeof CONTROLLERS[number] | null, picked: boolean}}
 */
export function controllerModel(s, d) {
  if (!d) return { model: null, picked: false };
  const pick = (s.controllerModels || {})[deviceKey(d)];
  if (pick === GENERAL) return { model: null, picked: true };
  const chosen = CONTROLLERS.find((c) => c.id === pick);
  if (chosen) return { model: chosen, picked: true };
  const usb = (d.usbId || '').toLowerCase();
  const model = CONTROLLERS.find((c) => c.usb.includes(usb)) || CONTROLLERS.find((c) => c.match.test(d.name)) || null;
  return { model, picked: false };
}

/**
 * A drawing by its id, as an SVG.
 * @param {string} id
 * @param {{width?: number, picked?: string, pick?: boolean}} [o]  `picked`:
 *   the button to light up (gamepad.rs' names). `pick`: its buttons can be
 *   clicked to select them (the list beside it does the same by keyboard).
 */
export function controllerDrawing(id, o = {}) {
  const art = CONTROLLER_DRAWINGS[id];
  const w = o.width || 210;
  // From the front a trigger is behind its bumper, so both light the same part.
  const lit = o.picked === 'lt' && !art.parts.includes('data-pad="lt"') ? 'lb'
    : o.picked === 'rt' && !art.parts.includes('data-pad="rt"') ? 'rb' : o.picked;
  const parts = art.parts.replace(/<g data-pad="(\w+)">/g, (_all, pad) =>
    `<g data-pad="${pad}"${pad === lit ? ' class="picked"' : ''}${o.pick ? ` data-action="select" data-input="${pad}"` : ''}>`);
  return `<svg aria-hidden="true" class="pad-svg${o.pick ? ' can-pick' : ''}" width="${w}" height="${Math.round((w * art.h) / art.w)}" viewBox="0 0 ${art.w} ${art.h}"><path class="body" d="${art.body}"/>${parts}</svg>`;
}

/**
 * A connected controller's picture.
 * @param {AppSettings} s
 * @param {Device | null | undefined} d
 * @param {{width?: number, picked?: string, pick?: boolean}} [o]
 */
export function controllerArt(s, d, o = {}) {
  const { model } = controllerModel(s, d);
  return model ? controllerDrawing(model.id, o) : controllerSvg({ width: o.width });
}

/**
 * The drawings to choose from, for a controller's page.
 * @param {AppSettings} s
 * @param {Device} d
 */
export function controllerChoices(s, d) {
  const now = controllerModel(s, d).model;
  const tile = (/** @type {string} */ id, /** @type {string} */ name, /** @type {string} */ svg, /** @type {boolean} */ on) =>
    `<button type="button" class="pad-choice" role="radio" aria-checked="${on}" data-action="pad-model" data-value="${id}" data-device="${esc(d.id)}">${svg}<span>${esc(name)}</span></button>`;
  return `<div class="pad-choices" role="radiogroup" aria-label="Drawing">${CONTROLLERS.map((c) => tile(c.id, c.name, controllerDrawing(c.id, { width: 120 }), now === c)).join('')}${tile(GENERAL, 'General picture', controllerSvg({ width: 110 }), !now)}</div>`;
}
