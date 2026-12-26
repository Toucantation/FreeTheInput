// @ts-check
// Plug and play pictures: a mouse FreeTheInput has no drawing of gets one by
// itself. First a drawing another FreeTheInput already made (the lookup
// service, tools/lookup-worker); else photos of it found online, each
// downloaded, scored (a clean top-down shot?) and the best traced, here, the
// same way as "Make a drawing of your mouse". Only the drawing is kept
// (settings.foundDrawings) and shared, so the next person with that mouse
// gets it straight away; the photo is thrown away.

import { fetchImage, lookupAvailable, lookupOutline, lookupPhotos, lookupReport, lookupShare } from './api.js';
import { DEFAULT_MOUSE_BUTTONS, isBasic } from './model.js';
import { FOUND, drawingFor, isGeneral, listReady, pickKey, slotOf } from './mouseart.js';
import { bodyColour, buildDrawing, scorePhoto, standardButtons, trace, workingCopy } from './tracer.js';

/** @typedef {import('./main.js').Ctx} Ctx */
/** @typedef {import('./model.js').Device} Device */

/** A photo good enough to draw from (scorePhoto: real top-down photos score about 0.9–1). */
export const GOOD_ENOUGH = 0.82;
/** Photos tried for one mouse at most. */
const MAX_PHOTOS = 8;
/** How long before a mouse with no good photo is looked up again. */
const RETRY_AFTER = 7 * 24 * 3600;

/**
 * What's happening for each mouse (by pickKey), for the screens to say:
 * finding a picture, found one, or found none.
 * @type {Map<string, 'finding' | 'found' | 'none'>}
 */
export const status = new Map();
/** The photo each drawing found online came from (to report it), by pickKey. */
const from = new Map();
/** Photos reported as not the mouse, not used again this session. */
const rejected = new Set();
/** @type {boolean | null} */
let available = null;
let running = false;

/** Words that don't say which mouse it is. */
const NOISE = new Set(['gaming', 'mouse', 'wireless', 'wired', 'usb', 'receiver', 'with', 'w', 'the', 'edition', 'optical', 'hid', 'device', 'compliant', 'composite', '2', '4g', 'dongle', 'keyboard', 'and']);

/**
 * Whether a name says which mouse it is ("Razer Viper V3 Pro", "G903"),
 * not just that it is one ("USB Optical Mouse", "2.4G Wireless Receiver").
 * The lookup service checks the same.
 * @param {string} name
 */
export function specificName(name) {
  const words = name.toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, ' ').split(' ').filter((x) => x && !NOISE.has(x));
  return words.length >= 2 || words.some((x) => /\d/.test(x) && /[a-z]/.test(x));
}

/**
 * Whether a mouse needs a picture found: it only has the general one, its
 * name says which mouse it is, and it wasn't looked up lately.
 * @param {Ctx} ctx
 * @param {Device} d
 */
function needsPicture(ctx, d) {
  if (d.kind !== 'mouse' || d.simulated) return false;
  const file = drawingFor(d, ctx.store.settings.mouseModels);
  // The general picture, or one found online (looked at again now and
  // then, for a version with more buttons placed).
  if (!file || !(isGeneral(file) || file.startsWith(FOUND))) return false;
  if (!specificName(d.name)) return false;
  const tried = (ctx.store.settings.lookupTried || {})[pickKey(d)];
  return !tried || Date.now() / 1000 - tried > RETRY_AFTER;
}

/**
 * Looks for pictures for the connected mice that need one, one at a time.
 * Called after every scan; does nothing when it's turned off, this build
 * has no lookup service, or it's already busy.
 * @param {Ctx} ctx
 */
export async function autodraw(ctx) {
  if (running || ctx.store.settings.lookupOnline === false) return;
  if (available === null) available = await lookupAvailable().catch(() => false);
  if (!available) return;
  running = true;
  try {
    // Which mice have a drawing is only known once the list has loaded.
    await listReady();
    for (const d of ctx.devices.filter((x) => needsPicture(ctx, x))) await findFor(ctx, d, false);
  } finally {
    running = false;
  }
}

/** @param {Blob} blob @returns {Promise<string>} */
function dataUrl(blob) {
  return new Promise((ok, fail) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result));
    r.onerror = () => fail(r.error);
    r.readAsDataURL(blob);
  });
}

/**
 * The best photo among those found, traced and scored; null if none is
 * good enough.
 * @param {string[][]} photos  each a list of addresses for one photo
 * @returns {Promise<{t: import('./tracer.js').Trace, score: number, photo: string, color: string} | null>}
 */
async function bestPhoto(photos) {
  /** @type {{t: import('./tracer.js').Trace, score: number, photo: string, color: string} | null} */
  let best = null;
  for (const urls of photos.slice(0, MAX_PHOTOS)) {
    if (rejected.has(urls[0])) continue;
    for (const url of urls) {
      try {
        const img = new Image();
        img.src = await dataUrl(new Blob([await fetchImage(url)]));
        await img.decode();
        const ph = workingCopy(img);
        const t = trace(ph);
        const score = scorePhoto(t);
        if (!best || score > best.score) best = { t, score, photo: urls[0], color: bodyColour(ph, t) };
        break;
      } catch {
        // This address didn't work: the photo's next one.
      }
    }
    // A clearly good one: no need to look further.
    if (best && best.score >= 0.95) break;
  }
  return best && best.score >= GOOD_ENOUGH ? best : null;
}

/**
 * Finds a picture for one mouse and keeps it.
 * @param {Ctx} ctx
 * @param {Device} d
 * @param {boolean} skipShared  Don't take the shared drawing (it was just reported).
 */
async function findFor(ctx, d, skipShared) {
  const key = pickKey(d);
  const had = (ctx.store.settings.foundDrawings || {})[key];
  // Already has one found online: only a better shared one replaces it.
  if (had) {
    const shared = await lookupOutline(d.name).catch(() => null);
    const count = (/** @type {string} */ s) => (s.match(/id="button\d+-leader"/g) || []).length;
    const s = ctx.store.settings;
    s.lookupTried = { ...(s.lookupTried || {}), [key]: Math.round(Date.now() / 1000) };
    if (shared && count(shared) > count(had)) s.foundDrawings = { ...(s.foundDrawings || {}), [key]: shared };
    await ctx.commit();
    return;
  }
  status.set(key, 'finding');
  ctx.rerender();
  /** @type {string | null} */
  let svg = null;
  let photo = '';
  let shared = false;
  try {
    if (!skipShared) {
      svg = await lookupOutline(d.name);
      shared = !!svg;
    }
    if (!svg) {
      const best = await bestPhoto(await lookupPhotos(d.name));
      if (best) {
        const buttons = d.buttons.length ? d.buttons : isBasic(d) ? DEFAULT_MOUSE_BUTTONS.filter((b) => b.id !== 'dpi') : DEFAULT_MOUSE_BUTTONS;
        const label = (/** @type {string} */ id, /** @type {string} */ or) => (buttons.find((b) => b.id === id) || { label: or }).label;
        // The wheel and side buttons where they almost always are.
        const ids = buttons.map((b) => b.id);
        const placed = standardButtons(best.t, buttons.map((b) => ({ id: b.id, n: slotOf(b.id, ids), label: b.label })));
        svg = buildDrawing(best.t, { name: d.name, split: 0.42, leftLabel: label('left', 'Left button'), rightLabel: label('right', 'Right button'), placed, color: best.color });
        photo = best.photo;
      }
    }
  } catch {
    svg = null;
  }
  const s = ctx.store.settings;
  s.lookupTried = { ...(s.lookupTried || {}), [key]: Math.round(Date.now() / 1000) };
  if (svg) {
    s.foundDrawings = { ...(s.foundDrawings || {}), [key]: svg };
    if (photo) from.set(key, photo);
    status.set(key, 'found');
    // Shared so the next person gets it straight away (not one that came
    // from the shared database already).
    if (!shared && photo) lookupShare(d.name, svg, photo).catch(() => {});
  } else {
    status.set(key, 'none');
  }
  await ctx.commit();
}

/**
 * "This isn't my mouse": the drawing goes, the photo it came from is
 * reported (and not used again), and the next-best photo is tried.
 * @param {Ctx} ctx
 * @param {Device} d
 */
export async function notMyMouse(ctx, d) {
  const key = pickKey(d);
  const photo = from.get(key) || '';
  if (photo) rejected.add(photo);
  lookupReport(d.name, photo).catch(() => {});
  const found = { ...(ctx.store.settings.foundDrawings || {}) };
  delete found[key];
  ctx.store.settings.foundDrawings = found;
  from.delete(key);
  await ctx.commit();
  await findFor(ctx, d, true);
}

/**
 * Whether a mouse's drawing is one FreeTheInput found online.
 * @param {string | undefined} file  drawingFor's answer
 */
export function isFound(file) {
  return !!file && file.startsWith(FOUND);
}
