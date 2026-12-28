// @ts-check
// Sketches for mice FreeTheInput has no drawing of, checked by the people
// who have them (the sketch service, tools/lookup-worker). For each such
// mouse, in this order:
//   1. An approved sketch exists: it's used. No prompt.
//   2. A draft exists: the prompt shows that draft (no other one is made).
//   3. A flagged sketch exists: the general picture. No prompt, no new sketch.
//   4. Nothing exists: photos of it found online are scored and the best
//      traced, here, and the prompt
//      shows it to this user ("We made a draft").
//   5. No good photo, or the name is too vague: the general picture.
// The mouse is logged as soon as it's connected, whatever the user answers.
// Nothing reaches everyone without 3 "Looks good" from different users or
// Toucantation's approval. Nothing is sent before the notice about it has
// been shown (sketchprompt.js), or when it's turned off in Settings.

import { cutOut, fetchImage, lookupAnswer, lookupAvailable, lookupDevice, lookupNote, lookupPhotos } from './api.js';
import { DEFAULT_MOUSE_BUTTONS, isBasic } from './model.js';
import { FOUND, drawingFor, drawingSvg, isGeneral, listReady, pickKey } from './mouseart.js';
import { canLayOut, layOut, numbered, plateOn, platesOf } from './plates.js';
import { CUT, TRACER, alike, buildDrawing, findSplit, scorePhoto, standardButtons, trace, traceBest, workingCopy } from './tracer.js';

/** @typedef {import('./main.js').Ctx} Ctx */
/** @typedef {import('./model.js').Device} Device */
/** @typedef {import('./model.js').SketchPrompt} SketchPrompt */
/** @typedef {import('./api.js').SketchState} SketchState */

/** A photo good enough to draw from (scorePhoto: real top-down photos score about 0.9–1). */
export const GOOD_ENOUGH = 0.82;
/** Photos tried for one mouse at most. */
const MAX_PHOTOS = 12;
/** Good photos that are enough to compare. */
const ENOUGH_PHOTOS = 5;
const DAY = 24 * 3600;
/** How often a mouse without an approved sketch is checked again. */
const CHECK_EVERY = DAY;
/** After a check that failed (no internet, a search or download error). */
const RETRY_FAILED = 3600;
/** After "Not now" or closing the prompt, how long before asking again. */
const ASK_AGAIN = 7 * DAY;

/**
 * What the screens say for each mouse (by pickKey) while it's worked on:
 * finding a picture, or the prompt is waiting.
 * @type {Map<string, 'finding' | 'asking'>}
 */
export const status = new Map();

/**
 * A prompt to show: a sketch for one of the user's mice.
 * @typedef {{key: string, device: Device, svg: string, sketch: number | null, votes: number, made: boolean, plateOnly?: boolean}} PromptItem
 * plateOnly: only asks which side plate the mouse has; there's nothing to vote on.
 */
/** @type {PromptItem[]} */
export const queue = [];

/** @type {boolean | null} */
let available = null;
let running = false;
let again = false;

/**
 * An answer, or an error if none comes in time: if the backend ever stopped
 * without answering, this would otherwise wait for ever and no mouse would
 * be checked again.
 * @template T
 * @param {Promise<T>} answer
 * @param {number} [seconds]
 * @returns {Promise<T>}
 */
function inTime(answer, seconds = 45) {
  return new Promise((ok, fail) => {
    const t = setTimeout(() => fail(new Error('No answer in time.')), seconds * 1000);
    answer.then(ok, fail).finally(() => clearTimeout(t));
  });
}

const now = () => Math.round(Date.now() / 1000);

/** Words that don't say which mouse it is. */
const NOISE = new Set(['gaming', 'mouse', 'wireless', 'wired', 'usb', 'receiver', 'with', 'w', 'the', 'edition', 'optical', 'hid', 'device', 'compliant', 'composite', '2', '4g', 'dongle', 'keyboard', 'and',
  // Makers of the chips in no-name mice and their receivers, and what's in
  // company names: many different mice say only this.
  'sino', 'wealth', 'sinowealth', 'mosart', 'semi', 'semiconductor', 'pixart', 'imaging', 'compx', 'holtek', 'telink', 'instant', 'areson', 'yichip', 'beken', 'nordic', 'sigmachip', 'shenzhen', 'technology', 'tech', 'electronics', 'electronic', 'co', 'ltd', 'inc', 'corp', 'corporation', 'company', 'limited', 'micro', 'microelectronics']);

/**
 * Whether a name says which mouse it is ("Razer Viper V3 Pro", "G903"),
 * not just that it is one ("USB Optical Mouse"). The service checks too.
 * @param {string} name
 */
export function specificName(name) {
  const words = name.toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, ' ').split(' ').filter((x) => x && !NOISE.has(x));
  return words.length >= 2 || words.some((x) => /\d/.test(x) && /[a-z]/.test(x));
}

/**
 * Whether a card stands for a wireless receiver or charging pad whose mouse
 * isn't known (it's off, say), not for a mouse: nothing to sketch, and the
 * sketch service isn't told about it.
 * @param {Device} d
 */
export function isReceiver(d) {
  if (!/receiver|dongle|powerplay/i.test(d.name)) return false;
  // Other makes' receivers often carry their mouse's name.
  return /^046d:/i.test(d.usbId || '') || !specificName(d.name);
}

/**
 * Whether the sketch service may be used: this build has one, it's on in
 * Settings, and the notice about it has been shown.
 * @param {Ctx} ctx
 */
export async function serviceOn(ctx) {
  const s = ctx.store.settings;
  if (s.lookupOnline === false || !s.lookupNoticeSeen) return false;
  if (available === null) available = await lookupAvailable().catch(() => false);
  return available;
}

/** Whether this build has a sketch service at all. */
export async function serviceBuiltIn() {
  if (available === null) available = await lookupAvailable().catch(() => false);
  return available;
}

/**
 * FreeTheInput's random install ID (made the first time it's needed: random,
 * not from the PC or the person).
 * @param {Ctx} ctx
 */
export function installId(ctx) {
  const s = ctx.store.settings;
  if (!s.installId) s.installId = crypto.randomUUID();
  return s.installId;
}

/** @param {Ctx} ctx @param {string} key @returns {SketchPrompt} */
function promptFor(ctx, key) {
  return (ctx.store.settings.sketchPrompts || {})[key] || { device: 0, sketch: 0, status: '', votes: 0, answer: '', answered: 0, checked: 0, svg: '' };
}

/** Whether a draft kept on this PC, not sent yet, was made by an older tracer. @param {SketchPrompt} p */
const outdated = (p) => !!p.svg && !p.svg.includes(TRACER);

/** @param {Ctx} ctx @param {string} key @param {Partial<SketchPrompt>} change */
function savePrompt(ctx, key, change) {
  const s = ctx.store.settings;
  s.sketchPrompts = { ...(s.sketchPrompts || {}), [key]: { ...promptFor(ctx, key), ...change } };
}

/** The sketch shown for a mouse (settings.foundDrawings), or none. @param {Ctx} ctx @param {string} key @param {string | null} svg */
function useSketch(ctx, key, svg) {
  const found = { ...(ctx.store.settings.foundDrawings || {}) };
  if (svg) found[key] = svg;
  else delete found[key];
  ctx.store.settings.foundDrawings = found;
}

/**
 * Whether a mouse is one to ask the service about: it has only the general
 * picture or a sketch from the service, and wasn't checked today.
 * @param {Ctx} ctx
 * @param {Device} d
 * @param {boolean} [force]  The Refresh button: even if it was checked today.
 */
function needsCheck(ctx, d, force) {
  if (isReceiver(d)) return false;
  if (d.kind !== 'mouse' || d.simulated) return false;
  const file = drawingFor(d, ctx.store.settings.mouseModels);
  if (!file || !(isGeneral(file) || file.startsWith(FOUND))) return false;
  const key = pickKey(d);
  if (status.has(key)) return false;
  if (force) return true;
  const p = promptFor(ctx, key);
  // Its unanswered draft was made by an older, rougher tracer: made again.
  if (outdated(p)) return true;
  // Checked by a version that didn't note why there's no sketch: once more.
  if (p.status === 'none' && !p.why && !p.svg && !p.answer) return true;
  return now() - p.checked > (p.why === 'failed' ? RETRY_FAILED : CHECK_EVERY);
}

/**
 * Checks the connected mice that need it, one at a time. Called after
 * every scan; does nothing while the service is off or it's already busy.
 * @param {Ctx} ctx
 * @param {(ctx: Ctx) => void} [onPrompt]  Called when a prompt is waiting.
 * @param {boolean} [force]  Check them even if that was done today.
 */
export async function autodraw(ctx, onPrompt, force = false) {
  if (running) {
    // A mouse connected meanwhile: looked at when this is done.
    again = true;
    return;
  }
  running = true;
  try {
    if (!(await serviceOn(ctx))) return;
    // Which mice have a drawing is only known once the list has loaded.
    await listReady();
    for (const d of ctx.devices.filter((x) => needsCheck(ctx, x, force))) {
      try {
        await checkOne(ctx, d);
      } catch {
        // No internet, or the service or the search is down: FreeTheInput
        // carries on as before, and tries again later.
        savePrompt(ctx, pickKey(d), { checked: now(), why: 'failed' });
      }
      // Saved (and shown) after each mouse, not when all are done.
      await ctx.commit();
    }
    if (queue.length && onPrompt) onPrompt(ctx);
  } finally {
    running = false;
  }
  if (again) {
    again = false;
    await autodraw(ctx, onPrompt);
  }
}

/**
 * The buttons Map Keybinds lists for a mouse.
 * @param {Device} d
 */
function buttonsOf(d) {
  return d.buttons.length ? d.buttons : isBasic(d) ? DEFAULT_MOUSE_BUTTONS.filter((b) => b.id !== 'dpi') : DEFAULT_MOUSE_BUTTONS;
}

/**
 * Asks the service about one mouse and acts on its answer (4.2's order).
 * @param {Ctx} ctx
 * @param {Device} d
 */
async function checkOne(ctx, d) {
  const key = pickKey(d);
  if (!ctx.store.settings.installId) {
    // Saved before it's used, so this PC keeps the same one.
    installId(ctx);
    await ctx.commit();
  }
  const st = await inTime(lookupDevice({
    install: installId(ctx),
    name: d.name,
    usb: d.usbId || null,
    kind: 'mouse',
    dpi: !!d.supportsDpi,
    buttons: !!d.supportsButtons,
    macros: !!d.supportsMacros,
  }));
  const before = promptFor(ctx, key);
  const sk = st.sketch;
  // The service's word on what this user answered: it's back to none when
  // Toucantation asks for the mouse to be sketched again.
  const answer = st.answer && st.answer !== 'none' ? st.answer : '';
  savePrompt(ctx, key, { device: st.device, sketch: sk ? sk.id : 0, status: sk ? sk.status : 'none', votes: sk ? sk.votes : 0, answer, checked: now(), why: '' });
  const waited = now() - before.answered >= ASK_AGAIN;
  if (sk && sk.status === 'approved' && sk.svg) {
    // 1. Approved: used, for everyone, whatever they answered.
    useSketch(ctx, key, sk.svg);
    savePrompt(ctx, key, { svg: '' });
  } else if (sk && sk.status === 'draft' && sk.svg) {
    // 2. A draft: asked about it (not a new one).
    if (answer === 'good') useSketch(ctx, key, sk.svg);
    else if (answer !== 'wrong' && ((answer !== 'not_now' && answer !== 'shown') || waited)) ask(ctx, { key, device: d, svg: sk.svg, sketch: sk.id, votes: sk.votes, made: false });
  } else if (sk && sk.status === 'flagged') {
    // 3. Flagged: the general picture, unless they'd already accepted it
    // (kept until a fixed one is approved).
    if (answer !== 'good') useSketch(ctx, key, null);
  } else {
    // 4./5. Nothing: one made here, unless they said it was wrong (no
    // replacement is made) or were asked lately.
    useSketch(ctx, key, null);
    if (st.note === 'rejected') {
      // Turned down in review: a sketch kept here isn't offered again.
      savePrompt(ctx, key, { svg: '', why: 'rejected' });
      return;
    }
    // Asked for again on the review page: not the one kept here, a new one.
    const again = !answer && !!before.answer;
    const remake = again || outdated(before);
    if (answer === 'wrong' || ((answer === 'not_now' || answer === 'shown') && !waited && !remake)) return;
    if (before.svg && !remake) {
      ask(ctx, { key, device: d, svg: before.svg, sketch: null, votes: 0, made: true });
      return;
    }
    if (!st.searchable || !specificName(d.name)) {
      savePrompt(ctx, key, { why: 'vague' });
      return;
    }
    status.set(key, 'finding');
    ctx.rerender();
    try {
      const { svg, why } = await makeSketch(ctx, d);
      savePrompt(ctx, key, { svg, why });
      if (svg) {
        ask(ctx, { key, device: d, svg, sketch: null, votes: 0, made: true });
      }
    } finally {
      if (status.get(key) === 'finding') status.delete(key);
    }
  }
}

/** Puts a prompt in the queue (once per mouse). @param {Ctx} _ctx @param {PromptItem} item */
function ask(_ctx, item) {
  if (queue.some((q) => q.key === item.key)) return;
  queue.push(item);
  status.set(item.key, 'asking');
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
 * A picture squeezed to the size cutout.rs takes, three bytes a pixel.
 * @param {HTMLImageElement} img
 */
function squeezed(img) {
  const c = document.createElement('canvas');
  c.width = c.height = CUT;
  const g = /** @type {CanvasRenderingContext2D} */ (c.getContext('2d', { willReadFrequently: true }));
  g.fillStyle = '#fff';
  g.fillRect(0, 0, CUT, CUT);
  g.imageSmoothingQuality = 'high';
  g.drawImage(img, 0, 0, CUT, CUT);
  const px = g.getImageData(0, 0, CUT, CUT).data;
  return Uint8Array.from({ length: CUT * CUT * 3 }, (_, i) => px[Math.floor(i / 3) * 4 + (i % 3)]);
}

/**
 * A sketch from the best photo of a mouse found online, or why there's
 * none (SketchPrompt.why). Every button it has is placed where mice usually have it.
 * The photos and their addresses are only kept in memory while tracing
 * (Brave's terms: search results aren't stored), never saved or sent.
 * @param {Ctx} ctx
 * @param {Device} d
 * @returns {Promise<{svg: string, why: string}>}
 */
async function makeSketch(ctx, d) {
  const load = async (/** @type {string} */ url) => {
    const img = new Image();
    img.src = await dataUrl(new Blob([await inTime(fetchImage(url), 30)]));
    await img.decode();
    const photo = workingCopy(img);
    const found = await inTime(cutOut(squeezed(img)));
    const t = found ? trace(photo, { found }) : traceBest(photo);
    return { t, photo, score: scorePhoto(t), size: Math.max(img.naturalWidth, img.naturalHeight) };
  };
  const { photos, note } = await inTime(lookupPhotos(d.name));
  if (!photos.length) {
    const why = { no_good_photo: 'no_photo', rejected: 'rejected', limit_reached: 'limit', 'name too general': 'vague', 'no search key': 'failed' }[note];
    return { svg: '', why: why || 'no_photo' };
  }
  /** @type {{got: Awaited<ReturnType<typeof load>>, full: string[]}[]} */
  const good = [];
  let loaded = 0;
  for (const urls of photos.slice(0, MAX_PHOTOS)) {
    for (const [i, url] of urls.entries()) {
      try {
        const got = await load(url);
        loaded++;
        if (got.score >= GOOD_ENOUGH) good.push({ got, full: urls.slice(i + 1) });
        break;
      } catch {
        // This address didn't work: the photo's next one.
      }
    }
    if (good.length >= ENOUGH_PHOTOS) break;
  }
  // Photos were found, but none could be downloaded: tried again later.
  if (!loaded) return { svg: '', why: 'failed' };
  if (!good.length) {
    // Photos, but none good enough: noted, so nobody's FreeTheInput searches
    // for this mouse again (Toucantation can draw it instead).
    lookupNote(installId(ctx), d.name).catch(() => {});
    return { svg: '', why: 'no_photo' };
  }
  // The shape the photos agree on most: one taken at an angle, of another
  // mouse, or traced wrong is unlike the rest.
  const agrees = good.map((a) => good.reduce((sum, b) => sum + (a === b ? 0 : alike(a.got.t, b.got.t)), 0) + a.got.score * 0.1);
  const pick = good[agrees.indexOf(Math.max(...agrees))];
  let best = pick.got;
  // The search's own copies are small. The chosen photo in full size gives a
  // closer outline, if it can be had and is the same picture.
  for (const url of pick.full) {
    try {
      const got = await load(url);
      if (got.size > best.size && got.score >= GOOD_ENOUGH && alike(got.t, best.t) > 0.95) best = got;
      break;
    } catch {
      // The small copy will do.
    }
  }
  const buttons = buttonsOf(d);
  const label = (/** @type {string} */ id, /** @type {string} */ or) => (buttons.find((b) => b.id === id) || { label: or }).label;
  const placed = standardButtons(best.t, numbered(d));
  const line = findSplit(best.photo, best.t) || { split: 0.42, slope: 0 };
  return { svg: buildDrawing(best.t, { name: d.name, ...line, leftLabel: label('left', 'Left button'), rightLabel: label('right', 'Right button'), placed }), why: '' };
}

/**
 * Sends the user's answer to a prompt and acts on it.
 *   good: one vote, and the sketch is used on their PC right away (the
 *     first one uploads it as the shared draft).
 *   wrong: stops the draft for review; the general picture; no replacement.
 *   not_now / closed: no vote; asked again in a week (the sketch is kept
 *     on the PC, so it isn't searched for and traced again).
 * Returns another prompt when someone else's draft was saved first: the
 * user is asked about that one instead.
 * @param {Ctx} ctx
 * @param {PromptItem} item
 * @param {'shown' | 'good' | 'wrong' | 'not_now'} kind
 * @param {string} [reason]
 * @returns {Promise<PromptItem | null>}
 */
export async function sendAnswer(ctx, item, kind, reason) {
  const key = item.key;
  const p = promptFor(ctx, key);
  /** @type {SketchState} */
  const st = await lookupAnswer({
    install: installId(ctx),
    device: p.device,
    answer: kind,
    sketch: item.made ? null : item.sketch,
    ...(item.made && kind !== 'shown' && kind !== 'not_now' ? { svg: item.svg } : {}),
    ...(reason ? { reason } : {}),
  });
  const sk = st.sketch;
  if (st.conflict && sk && sk.svg && kind !== 'shown' && kind !== 'not_now') {
    // Someone else's was saved first: ask about that one.
    savePrompt(ctx, key, { svg: '', sketch: sk.id, status: sk.status, votes: sk.votes });
    await ctx.commit();
    return { key, device: item.device, svg: sk.svg, sketch: sk.id, votes: sk.votes, made: false };
  }
  const change = /** @type {Partial<SketchPrompt>} */ ({ sketch: sk ? sk.id : 0, status: sk ? sk.status : 'none', votes: sk ? sk.votes : 0 });
  if (kind === 'shown') {
    savePrompt(ctx, key, { ...change, answer: p.answer || 'shown', answered: now() });
  } else {
    savePrompt(ctx, key, { ...change, answer: kind, answered: now(), ...(kind === 'not_now' ? {} : { svg: '' }) });
    if (kind === 'good') useSketch(ctx, key, sk && sk.status === 'approved' && sk.svg ? sk.svg : item.svg);
    if (kind === 'wrong') useSketch(ctx, key, null);
  }
  await ctx.commit();
  return null;
}

/**
 * Whether to ask how many buttons the mouse has on its left side: for a
 * sketch made here. Nothing tells FreeTheInput where buttons are, and for a
 * mouse Windows only calls a mouse, not even how many there are.
 * @param {PromptItem} item
 */
export function asksSideButtons(item) {
  // Everyone with a mouse with side plates says which one theirs has.
  if (platesOf(item.device).length) return canLayOut(item.svg);
  return item.made && buttonsOf(item.device).some((b) => !['left', 'right', 'middle'].includes(b.id));
}

/** The prompt's sketch for a mouse with `side` buttons on its left side. @param {PromptItem} item @param {number} side */
export function laidOut(item, side) {
  return { ...item, svg: layOut(item.svg, item.device, side) };
}

/** Mice asked about their side plate since FreeTheInput started. @type {Set<string>} */
const askedPlate = new Set();

/**
 * Asks which side plate a mouse has, once its drawing can show it (a draft's
 * own prompt asks by itself). Nothing is sent.
 * @param {Ctx} ctx
 * @param {(ctx: Ctx) => void} onPrompt  Called when there's one to ask.
 */
export async function askPlates(ctx, onPrompt) {
  if (!ctx.devices.some((d) => platesOf(d).length)) return;
  await listReady();
  for (const d of ctx.devices) {
    if (d.kind !== 'mouse' || d.simulated || !platesOf(d).length || plateOn(ctx.store.settings, d) !== null) continue;
    const key = pickKey(d), file = drawingFor(d, ctx.store.settings.mouseModels);
    let svg = file && drawingSvg(file);
    // The drawing may still be loading.
    for (let i = 0; file && svg === undefined && i < 20; i++) {
      await new Promise((r) => setTimeout(r, 150));
      svg = drawingSvg(file);
    }
    if (askedPlate.has(key) || !svg || isGeneral(file) || !canLayOut(svg) || queue.some((q) => q.key === key)) continue;
    askedPlate.add(key);
    queue.push({ key, device: d, svg, sketch: null, votes: 0, made: false, plateOnly: true });
    onPrompt(ctx);
  }
}

/** Takes a mouse's prompt off the queue. @param {string} key */
export function done(key) {
  const i = queue.findIndex((q) => q.key === key);
  if (i >= 0) queue.splice(i, 1);
  if (status.get(key) === 'asking') status.delete(key);
}

/**
 * The prompt for a mouse whose sketch the user has (device page:
 * "Something's wrong"), or null.
 * @param {Ctx} ctx
 * @param {Device} d
 * @returns {PromptItem | null}
 */
export function promptOf(ctx, d) {
  const key = pickKey(d);
  const p = promptFor(ctx, key);
  const svg = (ctx.store.settings.foundDrawings || {})[key];
  if (!p.device || !svg) return null;
  return { key, device: d, svg, sketch: p.sketch || null, votes: p.votes, made: !p.sketch };
}

/** Why a mouse has the general picture. @type {Record<string, string>} */
const WHY = {
  vague: "This is a general picture. The name Windows gives this mouse doesn't say which model it is, so FreeTheInput can't look for a photo of it.",
  no_photo: "This is a general picture. FreeTheInput looked for a photo of this mouse, but found none clear enough to sketch. It's on FreeTheInput's list to draw.",
  rejected: "This is a general picture. A sketch of this mouse was turned down in review. It's on FreeTheInput's list to draw.",
  limit: "This is a general picture. Today's photo searches have run out, so FreeTheInput will look for this mouse another day.",
  failed: "This is a general picture. FreeTheInput couldn't reach its sketch service or download a photo. It will try again in about an hour.",
};

/**
 * What the device page says about a mouse's sketch.
 * @param {Ctx} ctx
 * @param {Device} d
 */
export function sketchStatus(ctx, d) {
  const key = pickKey(d);
  if (status.get(key) === 'finding') return `Making a sketch of your ${d.name}…`;
  if (status.get(key) === 'asking') return 'A draft sketch is ready: open the Devices page to see it and vote.';
  const p = promptFor(ctx, key);
  if (!p.device) return '';
  if (p.status === 'approved') return 'Sketch checked and approved.';
  if (p.status === 'draft') return `Draft sketch: ${p.votes} of 3 votes${p.answer === 'good' ? ' (yours included)' : ''}.`;
  if (p.status === 'flagged') return 'This sketch is waiting for FreeTheInput\'s review.';
  return '';
}

/**
 * Whether this user's FreeTheInput asks the sketch service: "none" (this
 * build has none), "off" (in Settings), "notice" (the notice about it
 * hasn't been answered, so nothing is sent yet) or "on".
 * @param {Ctx} ctx
 */
export function serviceState(ctx) {
  if (!available) return 'none';
  if (ctx.store.settings.lookupOnline === false) return 'off';
  return ctx.store.settings.lookupNoticeSeen ? 'on' : 'notice';
}

/**
 * Why a mouse has the general picture, or '' if that's not known.
 * @param {Ctx} ctx
 * @param {Device} d
 */
export function whyGeneral(ctx, d) {
  if (isReceiver(d)) return 'This is a general picture. This card is for a wireless receiver: the mouse gets its own card when FreeTheInput can tell which one it is.';
  const state = serviceState(ctx);
  if (state === 'off') return 'This is a general picture. Finding pictures of new mice online is turned off in Settings.';
  if (state === 'notice') return "This is a general picture. FreeTheInput hasn't looked for this mouse online yet: it asks you first.";
  if (state === 'on' && !promptFor(ctx, pickKey(d)).checked) return 'This is a general picture. FreeTheInput is about to look for this mouse online.';
  return WHY[promptFor(ctx, pickKey(d)).why || ''] || '';
}

/**
 * Whether a mouse's drawing is a sketch from the service.
 * @param {string | undefined} file  drawingFor's answer
 */
export function isFound(file) {
  return !!file && file.startsWith(FOUND);
}
