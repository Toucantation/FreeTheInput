// @ts-check
// Mouse drawings for Map Keybinds: a line drawing of the connected mouse
// (assets/mice, most from Piper, GPL-2.0-or-later), with each button's name and
// setting at the end of its leader line. Mice without a drawing of their own
// get a general one (generic.svg, FreeTheInput's own). own.json lists mice
// Piper doesn't have; some of them share a general layout (generic-….svg)
// with the right number of buttons.

/** @typedef {{byUsbId: Record<string, string>, byName: Record<string, string>}} MouseIndex */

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
    const own = fetch('assets/mice/own.json').then((r) => r.json()).catch(() => ({ byUsbId: {} }));
    indexLoading = Promise.all([fetch('assets/mice/index.json').then((r) => r.json()), own])
      .then(([piper, ours]) => {
        // A mouse in both gets Piper's drawing.
        index = { byUsbId: { ...ours.byUsbId, ...piper.byUsbId }, byName: piper.byName };
        onReady();
      })
      .catch(() => {
        index = { byUsbId: {}, byName: {} };
        onReady();
      });
  }
}

/** Words that don't tell mice apart. */
const NOISE = new Set(['logitech', 'wireless', 'gaming', 'mouse', 'lightspeed', 'w', 'with', 'the', 'usb', 'receiver']);

/** @param {string} s */
function words(s) {
  return s.toLowerCase().replace(/[^a-z0-9]+/g, ' ').split(' ').filter((w) => w && !NOISE.has(w));
}

/**
 * The drawing for a mouse: by its USB id, else by its name (every word of a
 * known model's name in the mouse's name, the longest such model), else the
 * generic one. Undefined while the list is loading.
 * @param {{usbId?: string|null, name: string}} mouse
 * @returns {string | undefined}
 */
export function drawingFor(mouse) {
  if (!index) {
    loadIndex();
    return undefined;
  }
  const byId = mouse.usbId && index.byUsbId[mouse.usbId.toLowerCase()];
  if (byId) return byId;
  const have = new Set(words(mouse.name));
  let best = '';
  let bestLen = 0;
  for (const [name, file] of Object.entries(index.byName)) {
    const w = words(name);
    if (w.length > bestLen && w.every((x) => have.has(x))) {
      best = file;
      bestLen = w.length;
    }
  }
  return best || FALLBACK;
}

/**
 * A drawing's SVG text, or undefined while it loads (onReady is called then).
 * @param {string} file
 * @returns {string | undefined}
 */
export function drawingSvg(file) {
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

/** Room for a label beside the drawing, in pixels. */
const LABEL_ROOM = 196;

/**
 * Sizes the drawing to its box and puts each label at the end of its
 * leader line (left or right of the mouse, as the drawing says). Call after
 * the drawing is on the page.
 * @param {HTMLElement} root
 */
export function placeLabels(root) {
  const art = root.querySelector('.mouse-art');
  if (!(art instanceof HTMLElement)) return;
  const svg = art.querySelector('svg');
  if (!svg) return;
  const vb = svg.viewBox && svg.viewBox.baseVal && svg.viewBox.baseVal.width
    ? svg.viewBox.baseVal
    : { width: Number(svg.getAttribute('width')) || 450, height: Number(svg.getAttribute('height')) || 450 };
  // Big enough that labels 40 drawing units apart don't touch, small enough
  // to leave room for labels on both sides.
  const room = art.clientWidth - 2 * LABEL_ROOM;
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
