// @ts-check
// Mouse drawings for Map Keybinds: a line drawing of the connected mouse
// (assets/mice, most from Piper, GPL-2.0-or-later), with each button's name and
// setting at the end of its leader line. Mice without a drawing of their own
// get a general one (generic.svg, FreeTheInput's own). own.json lists mice
// Piper doesn't have; some of them share a general layout (generic-….svg)
// with the right number of buttons.

/** @typedef {{name: string, file: string, usbIds: string[]}} MouseModel  A mouse in the list: its name, drawing and USB ids. */
/** @typedef {{byUsbId: Record<string, string>, byName: Record<string, string>, mice: MouseModel[]}} MouseIndex */
/** @typedef {Record<string, string>} MousePicks  Models picked by hand (settings.mouseModels): a mouse's key (pickKey) to a model's name. */

/** @type {MouseIndex | null} */
let index = null;
/** @type {Promise<void> | null} */
let indexLoading = null;
/** Drawings loaded so far, by file name. */
const svgs = new Map();
/** Drawings being loaded. */
const pending = new Set();
/** Called when something finishes loading, to draw it. */
let onReady = () => {};

/** Drawings people made of their own mouse (settings.mouseDrawings), by pickKey. */
/** @type {Record<string, string>} */
let own = {};

/** What drawingFor returns for a mouse's own drawing: this, then its key. */
export const OWN = 'own:';

/** Drawings FreeTheInput made by itself from photos found online (settings.foundDrawings), by pickKey. */
/** @type {Record<string, string>} */
let found = {};

/** What drawingFor returns for a drawing found online: this, then its key. */
export const FOUND = 'found:';

/**
 * Drawings FreeTheInput made by itself of mice it had none of; used only
 * when there's no better one (own, picked, in the list).
 * @param {Record<string, string> | undefined} drawings  settings.foundDrawings
 */
export function useFoundDrawings(drawings) {
  found = drawings || {};
}

/**
 * The drawings people made of their own mice; they come before any other.
 * @param {Record<string, string> | undefined} drawings  settings.mouseDrawings
 */
export function useOwnDrawings(drawings) {
  own = drawings || {};
}

/** The drawing used when a mouse has none of its own. */
export const FALLBACK = 'generic.svg';

/**
 * Whether a drawing is a general layout, not the mouse's own.
 * @param {string} file
 */
export function isGeneral(file) {
  return file.startsWith('generic');
}

/** @param {() => void} fn */
export function whenLoaded(fn) {
  onReady = fn;
}

function loadIndex() {
  if (!indexLoading) {
    const own = fetch('assets/mice/own.json').then((r) => r.json()).catch(() => ({ mice: [] }));
    indexLoading = Promise.all([fetch('assets/mice/index.json').then((r) => r.json()), own])
      .then(([piper, ours]) => {
        // A mouse in both gets Piper's drawing.
        /** @type {Record<string, string>} */
        const byUsbId = {};
        for (const m of ours.mice) for (const id of m.usbIds) byUsbId[id] = m.file;
        const names = new Set(piper.mice.map((/** @type {MouseModel} */ m) => m.name.toLowerCase()));
        // FreeTheInput's own mice are matched by name too (Logitech mice show
        // up with their receiver's id, and an id may be missing).
        /** @type {Record<string, string>} */
        const byName = {};
        for (const m of ours.mice) byName[m.name.toLowerCase()] = m.file;
        index = {
          byUsbId: { ...byUsbId, ...piper.byUsbId },
          byName: { ...byName, ...piper.byName },
          mice: [...piper.mice, ...ours.mice.filter((/** @type {MouseModel} */ m) => !names.has(m.name.toLowerCase()))],
        };
        onReady();
      })
      .catch(() => {
        index = { byUsbId: {}, byName: {}, mice: [] };
        onReady();
      });
  }
}

/** Resolves once the list of mice has loaded (or failed to). */
export function listReady() {
  loadIndex();
  return /** @type {Promise<void>} */ (indexLoading);
}

/** Words that don't tell mice apart. */
const NOISE = new Set(['logitech', 'wireless', 'gaming', 'mouse', 'lightspeed', 'w', 'with', 'the', 'usb', 'receiver']);

/** @param {string} s */
function words(s) {
  return s.toLowerCase().replace(/[^a-z0-9]+/g, ' ').split(' ').filter((w) => w && !NOISE.has(w));
}

/**
 * What a mouse's picked model is kept under: its USB id (the same however
 * many are plugged in), else its device id.
 * @param {{usbId?: string|null, id: string}} mouse
 */
export function pickKey(mouse) {
  return (mouse.usbId || mouse.id).toLowerCase();
}

/** Every mouse in the list, or undefined while it loads (onReady is called then). */
export function allModels() {
  if (!index) {
    loadIndex();
    return undefined;
  }
  return index.mice;
}

/**
 * Which mouse in the list this is: picked by hand, else by its USB id, else
 * by its name. Null when it isn't in the list (or that's still loading).
 * @param {{id: string, usbId?: string|null, name: string}} mouse
 * @param {MousePicks} [picks]
 * @returns {{model: MouseModel, picked: boolean} | null}
 */
export function modelFor(mouse, picks) {
  const list = allModels();
  if (!list) return null;
  const name = picks && picks[pickKey(mouse)];
  const picked = name && list.find((m) => m.name === name);
  if (picked) return { model: picked, picked: true };
  const id = mouse.usbId && mouse.usbId.toLowerCase();
  const byId = id && list.find((m) => m.usbIds.includes(id));
  if (byId) return { model: byId, picked: false };
  const known = nameMatch(mouse.name);
  const byName = known && list.find((m) => m.name.toLowerCase() === known);
  return byName ? { model: byName, picked: false } : null;
}

/**
 * The known model a mouse's name stands for: the longest one whose every
 * word is in it. Empty when there's none.
 * @param {string} name
 */
function nameMatch(name) {
  const have = new Set(words(name));
  let best = '';
  let bestLen = 0;
  for (const known of Object.keys(index ? index.byName : {})) {
    const w = words(known);
    if (w.length > bestLen && w.every((x) => have.has(x))) {
      best = known;
      bestLen = w.length;
    }
  }
  return best;
}

/**
 * The drawing for a mouse: the model picked by hand, else by its USB id, else by its name (every word of a
 * known model's name in the mouse's name, the longest such model), else the
 * generic one. Undefined while the list is loading.
 * @param {{id?: string, usbId?: string|null, name: string}} mouse
 * @param {MousePicks} [picks]
 * @returns {string | undefined}
 */
export function drawingFor(mouse, picks) {
  const key = pickKey({ id: '', ...mouse });
  if (key && own[key]) return OWN + key;
  if (!index) {
    loadIndex();
    return undefined;
  }
  const name = picks && picks[key];
  const picked = name && index.mice.find((m) => m.name === name);
  if (picked) return picked.file;
  const byId = mouse.usbId && index.byUsbId[mouse.usbId.toLowerCase()];
  if (byId) return byId;
  const known = nameMatch(mouse.name);
  if (known && index.byName[known]) return index.byName[known];
  return key && found[key] ? FOUND + key : FALLBACK;
}

/** @param {string} hex @param {string} to @param {number} k */
function mix(hex, to, k) {
  const a = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  const b = [1, 3, 5].map((i) => parseInt(to.slice(i, i + 2), 16));
  return `#${a.map((v, i) => Math.round(v + (b[i] - v) * k).toString(16).padStart(2, '0')).join('')}`;
}

/**
 * A drawing ready to be shown rendered (styles.css, index.html's
 * #art-defs): in its mouse's colour (data-color, from the photo it was made
 * from) if it has one, else dark. A shading for that colour is added to the
 * page once.
 * @param {string} svg
 */
export function withColour(svg) {
  const m = /^<svg\b[^>]*\sdata-color="(#[0-9a-fA-F]{6})"/.exec(svg);
  if (!m) return svg;
  const hex = m[1].toLowerCase();
  const lum = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).reduce((t, v, i) => t + v * [0.299, 0.587, 0.114][i], 0) / 255;
  // Near black: the usual dark shading looks better than a flat one.
  if (lum < 0.14) return svg;
  const id = `fti-fill-${hex.slice(1)}`;
  const defs = document.querySelector('#art-defs defs');
  if (defs && !document.getElementById(id)) {
    const ns = 'http://www.w3.org/2000/svg';
    const g = document.createElementNS(ns, 'radialGradient');
    g.id = id;
    g.setAttribute('cx', '38%');
    g.setAttribute('cy', '28%');
    g.setAttribute('r', '80%');
    for (const [o, c] of [['0', mix(hex, '#ffffff', 0.45)], ['.5', hex], ['1', mix(hex, '#000000', lum > 0.7 ? 0.32 : 0.55)]]) {
      const s = document.createElementNS(ns, 'stop');
      s.setAttribute('offset', o);
      s.setAttribute('stop-color', c);
      g.appendChild(s);
    }
    defs.appendChild(g);
  }
  const seam = lum > 0.7 ? '#6b727d' : '#05070a';
  return svg.replace(/^<svg\b/, `<svg style="--fti-fill: url(#${id}); --fti-seam: ${seam}"`);
}

/**
 * A drawing's SVG text, or undefined while it loads (onReady is called then).
 * @param {string} file
 * @returns {string | undefined}
 */
export function drawingSvg(file) {
  if (file.startsWith(OWN)) return withColour(own[file.slice(OWN.length)] || '');
  if (file.startsWith(FOUND)) return withColour(found[file.slice(FOUND.length)] || '');
  const have = svgs.get(file);
  if (have !== undefined) return have;
  if (!pending.has(file)) {
    pending.add(file);
    fetch(`assets/mice/${encodeURIComponent(file)}`)
      .then((r) => (r.ok ? r.text() : ''))
      .catch(() => '')
      .then((text) => {
        // Only the <svg> element: no XML prolog, no editor metadata.
        const at = text.indexOf('<svg');
        svgs.set(file, at >= 0 ? text.slice(at).replace(/<sodipodi:namedview[\s\S]*?(\/>|<\/sodipodi:namedview>)/, '').replace(/<metadata[\s\S]*?<\/metadata>/, '') : '');
        pending.delete(file);
        onReady();
      });
  }
  return undefined;
}

/**
 * The buttons a drawing labels: their numbers (buttonN), in order.
 * @param {string} svg
 */
export function drawingButtons(svg) {
  const found = new Set();
  for (const m of svg.matchAll(/id="button(\d+)-leader"/g)) found.add(Number(m[1]));
  return [...found].sort((a, b) => a - b);
}

/**
 * What a drawing calls its buttonN (data-label on its leader), for buttons
 * FreeTheInput can't change yet; "Button N" when it doesn't say.
 * @param {string} svg
 * @param {number} n
 */
export function drawingLabel(svg, n) {
  const m = svg.match(new RegExp(`<rect[^>]*id="button${n}-leader"[^>]*data-label="([^"<>]*)"`));
  return m ? m[1] : `Button ${n + 1}`;
}

/**
 * Which FreeTheInput button a drawing's buttonN is: libratbag numbers a
 * mouse's buttons like FreeTheInput numbers a Logitech mouse's (left,
 * right, wheel, back, forward, then G6…).
 * @param {number} n
 * @param {string[]} [ids]  The mouse's button ids.
 */
export function slotId(n, ids = []) {
  // A mouse whose sixth button is its DPI button (not a G-key).
  if (n === 5 && ids.includes('dpi') && !ids.includes('g6')) return 'dpi';
  return ['left', 'right', 'middle', 'side_back', 'side_front'][n] || `g${n + 1}`;
}

/**
 * The drawing's number for a button (buttonN), the other way round from
 * slotId: left 0, right 1, wheel 2, back 3, forward 4, G6 5…
 * @param {string} id
 * @param {string[]} ids  All the mouse's button ids.
 */
export function slotOf(id, ids) {
  const fixed = ['left', 'right', 'middle', 'side_back', 'side_front'].indexOf(id);
  if (fixed >= 0) return fixed;
  if (id === 'dpi' && !ids.includes('g6')) return 5;
  const g = /^g(\d+)$/.exec(id);
  if (g && Number(g[1]) >= 6) return Number(g[1]) - 1;
  // Anything else gets a number no G-key uses.
  return 40 + Math.max(0, ids.indexOf(id));
}

/** Room for a label beside the drawing, in pixels. */
const LABEL_ROOM = 196;

/**
 * Sizes the drawing to its box and puts each label at the end of its
 * leader line (left or right of the mouse, as the drawing says). Call after
 * the drawing is on the page.
 * @param {HTMLElement} root
 * @param {number} [labelRoom]  Room for a label on each side, in pixels.
 */
export function placeLabels(root, labelRoom = LABEL_ROOM) {
  const art = root.querySelector('.mouse-art');
  if (!(art instanceof HTMLElement)) return;
  const svg = art.querySelector('svg');
  if (!svg) return;
  const vb = svg.viewBox && svg.viewBox.baseVal && svg.viewBox.baseVal.width
    ? svg.viewBox.baseVal
    : { width: Number(svg.getAttribute('width')) || 450, height: Number(svg.getAttribute('height')) || 450 };
  // Big enough that labels 40 drawing units apart don't touch, small enough
  // to leave room for labels on both sides.
  const room = art.clientWidth - 2 * labelRoom;
  const w = Math.max(240, Math.min(vb.width * 1.15, room, 560));
  const h = (w * vb.height) / vb.width;
  svg.setAttribute('width', String(Math.round(w)));
  svg.setAttribute('height', String(Math.round(h)));
  svg.setAttribute('preserveAspectRatio', 'xMidYMid meet');
  svg.style.left = `${Math.round((art.clientWidth - w) / 2)}px`;
  art.style.height = `${Math.round(h) + 8}px`;
  const box = art.getBoundingClientRect();
  for (const label of art.querySelectorAll('.mouse-label')) {
    if (!(label instanceof HTMLElement)) continue;
    const leader = svg.querySelector(`#button${label.dataset.n}-leader`);
    if (!leader) {
      label.hidden = true;
      continue;
    }
    const r = leader.getBoundingClientRect();
    const end = (leader.getAttribute('style') || '').includes('text-align:end');
    label.hidden = false;
    label.style.top = `${Math.round(r.top - box.top + r.height / 2)}px`;
    label.classList.toggle('to-left', end);
    if (end) {
      label.style.left = '';
      label.style.right = `${Math.round(box.right - r.left + 6)}px`;
    } else {
      label.style.right = '';
      label.style.left = `${Math.round(r.right - box.left + 6)}px`;
    }
  }
}

/**
 * Marks the picked button (and its leader) on the drawing, and the ones
 * that do something, so they stand out.
 * @param {HTMLElement} root
 * @param {number|null} picked
 * @param {number[]} set
 * @param {number[]} missing  Buttons on the drawing this mouse doesn't report.
 */
export function markButtons(root, picked, set, missing) {
  const svg = root.querySelector('.mouse-art svg');
  if (!svg) return;
  for (const el of svg.querySelectorAll('.is-picked, .is-set, .is-missing')) el.classList.remove('is-picked', 'is-set', 'is-missing');
  const mark = (/** @type {number} */ n, /** @type {string} */ cls) => {
    for (const id of [`button${n}`, `button${n}-path`]) {
      const el = svg.querySelector(`#${id}`);
      if (el) el.classList.add(cls);
    }
  };
  for (const n of set) mark(n, 'is-set');
  for (const n of missing) mark(n, 'is-missing');
  if (picked !== null) mark(picked, 'is-picked');
}
