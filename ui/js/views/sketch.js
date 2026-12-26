// @ts-check
// Make a drawing of your mouse: from a photo taken straight above, FreeTheInput
// finds the mouse's outline (tracer.js), cuts the left and right buttons from
// it, and the user shows where the other buttons are by pressing each one and
// clicking where it is. The drawing is kept in settings.mouseDrawings and used
// in place of the general one; it can be saved as a file to send in.

import { fetchImage, onMouseButton, saveMouseDrawing } from '../api.js';
import { shareHandMade } from '../autodraw.js';
import { REPO } from '../dialogs.js';
import { DEFAULT_MOUSE_BUTTONS, isBasic } from '../model.js';
import { FOUND, OWN, drawingFor, isGeneral, pickKey, placeLabels, slotOf } from '../mouseart.js';
import { buildDrawing, buttonLines, scorePhoto, standardButtons, trace, workingCopy } from '../tracer.js';
import { esc, icon, toast } from '../ui.js';

/** @typedef {import('../main.js').Ctx} Ctx */
/** @typedef {import('../model.js').Device} Device */
/** @typedef {[number, number, number, number]} Rect */
/** @typedef {'box' | 'oval' | 'path'} Shape */
/** @typedef {{rect: Rect, shape: Shape, pts?: [number, number][], rot?: number, panel?: boolean}} Placed  A button on the photo: its box, its shape in it, and how far it's turned (radians, round its middle). */
/** @typedef {{img: HTMLImageElement, thumb: string, score: number}} Candidate  A photo to choose from, scored (scorePhoto). */

/** Most photos to choose from at once. */
const MAX_CANDIDATES = 5;

const state = {
  mouseId: '',
  /** @type {Candidate[]} */
  candidates: [],
  /** The candidate in use. */
  chosen: -1,
  /** @type {HTMLImageElement | null} */
  img: null,
  /** @type {ReturnType<typeof workingCopy> | null} */
  photo: null,
  /** @type {import('../tracer.js').Trace | null} */
  trace: null,
  sensitivity: 50,
  /** @type {Rect | null} */
  box: null,
  /** @type {{x: number, y: number, r: number, add: boolean}[]} */
  strokes: [],
  /** @type {'box' | 'add' | 'erase'} */
  tool: 'box',
  brush: 12,
  /** Where the left and right buttons end, in % down the mouse. */
  split: 42,
  /** @type {Record<string, Placed>} Buttons placed on the photo, by button id. */
  placed: {},
  /** @type {'box' | 'oval' | 'draw'} How the next button is drawn on the photo: a box, an oval or a freehand shape. */
  shape: 'oval',
  /** The placed button with handles (move, resize, turn). */
  selected: '',
  /** The button being placed (the next click or drag on the photo puts it there). */
  picking: '',
  /** The file the drawing was saved as, to send in. */
  shared: '',
  loading: false,
};

function reset() {
  Object.assign(state, { candidates: [], chosen: -1, img: null, photo: null, trace: null, sensitivity: 50, box: null, strokes: [], tool: 'box', brush: 12, split: 42, placed: {}, selected: '', picking: '', shared: '', loading: false });
}

/** Whether this screen is open (pressing a mouse button then picks it). */
let open = false;
/** @type {Ctx | null} */
let openCtx = null;
onMouseButton((e) => {
  if (!open || !openCtx || !e.down || !state.trace) return;
  const { buttons } = mouseOf(openCtx);
  if (e.button === 'left' || e.button === 'right' || !buttons.some((b) => b.id === e.button)) return;
  state.picking = e.button;
  openCtx.rerender();
});

/**
 * The mouse this is for and its buttons (as Map Keybinds lists them).
 * @param {Ctx} ctx
 */
function mouseOf(ctx) {
  const mouse = ctx.devices.find((d) => d.id === ctx.query.get('mouse') && d.kind === 'mouse');
  const buttons = mouse && mouse.buttons.length
    ? mouse.buttons
    : mouse && isBasic(mouse) ? DEFAULT_MOUSE_BUTTONS.filter((b) => b.id !== 'dpi') : DEFAULT_MOUSE_BUTTONS;
  return { mouse, buttons };
}


function retrace() {
  if (!state.photo) return;
  state.trace = trace(state.photo, { sensitivity: state.sensitivity, box: state.box, strokes: state.strokes });
}

/**
 * The drawing for what's on screen.
 * @param {Ctx} ctx
 */
function drawing(ctx) {
  const t = state.trace;
  if (!t || t.outline.length < 8) return '';
  const { mouse, buttons } = mouseOf(ctx);
  const ids = buttons.map((b) => b.id);
  const label = (/** @type {string} */ id, /** @type {string} */ fallback) => (buttons.find((b) => b.id === id) || { label: fallback }).label;
  return buildDrawing(t, {
    name: mouse ? mouse.name : 'My mouse',
    split: state.split / 100,
    leftLabel: label('left', 'Left button'),
    rightLabel: label('right', 'Right button'),
    placed: Object.entries(state.placed)
      .filter(([id]) => ids.includes(id))
      .map(([id, p]) => ({ n: slotOf(id, ids), label: label(id, id), rect: p.rect, shape: p.shape, pts: p.pts, rot: p.rot, panel: p.panel })),
  });
}

/**
 * How big a button is when it's placed with a click (not dragged), from
 * the size of the mouse.
 * @param {string} id
 */
function defaultSize(id) {
  const t = /** @type {import('../tracer.js').Trace} */ (state.trace);
  const bw = Math.max(20, t.bounds[2] - t.bounds[0]);
  const bh = Math.max(20, t.bounds[3] - t.bounds[1]);
  if (id === 'middle') return [bw * 0.1, bh * 0.17];
  if (id.startsWith('side')) return [bw * 0.06, bh * 0.12];
  return [bw * 0.08, bh * 0.07];
}

/**
 * Starts work on a photo: clears what was drawn on the last one.
 * @param {number} i  Which candidate.
 */
function useCandidate(i) {
  const c = state.candidates[i];
  if (!c) return;
  Object.assign(state, { chosen: i, img: c.img, photo: workingCopy(c.img), sensitivity: 50, box: null, strokes: [], tool: 'box', placed: {}, selected: '', picking: '', shared: '' });
  retrace();
  preplace();
}

/**
 * Every button already placed where mice almost always have it
 * (standardButtons), to move where this mouse is different.
 */
function preplace() {
  const t = state.trace;
  if (!t || !openCtx || t.outline.length < 8) return;
  const { buttons } = mouseOf(openCtx);
  const ids = buttons.map((b) => b.id);
  /** @type {Record<string, Placed>} */
  const placed = {};
  for (const p of standardButtons(t, buttons.map((b) => ({ id: b.id, n: slotOf(b.id, ids), label: b.label })))) {
    const b = buttons.find((x) => slotOf(x.id, ids) === p.n);
    if (b) placed[b.id] = { rect: p.rect, shape: p.shape || 'box', panel: p.panel };
  }
  state.placed = placed;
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
 * The picture at an address: a data: address as it is, a web one
 * downloaded by FreeTheInput (the window itself may not fetch it).
 * @param {string} url
 */
async function fromUrl(url) {
  if (/^data:image\//i.test(url)) return url;
  const bytes = await fetchImage(url);
  return dataUrl(new Blob([bytes]));
}

/**
 * Where a picture dragged from a browser can be found, best first: the
 * photo a Google result links to, an address that is a picture, the <img>
 * dragged, the link.
 * @param {DataTransfer} dt
 */
export function addressesIn(dt) {
  const uri = (dt.getData('text/uri-list') || '').split(/\r?\n/).find((l) => l && !l.startsWith('#')) || dt.getData('text/plain').trim();
  const html = dt.getData('text/html');
  /** @type {string[]} */
  const out = [];
  try {
    const u = new URL(uri);
    const real = u.searchParams.get('imgurl') || u.searchParams.get('mediaurl');
    if (real) out.push(real);
  } catch {
    // Not an address.
  }
  if (/^https?:\/\/\S+\.(png|jpe?g|webp|gif|bmp|avif)(\?\S*)?$/i.test(uri)) out.push(uri);
  const img = html && /<img[^>]+src="([^"]+)"/i.exec(html);
  if (img) out.push(img[1].replace(/&amp;/g, '&'));
  if (/^(https?:|data:image\/)/i.test(uri)) out.push(uri);
  return [...new Set(out)];
}

/**
 * Adds photos to choose from (scored, the best MAX_CANDIDATES kept) and
 * uses the best one.
 * @param {string[]} srcs  data: addresses
 */
async function addPhotos(srcs) {
  for (const src of srcs) {
    const img = new Image();
    img.src = src;
    try {
      await img.decode();
    } catch {
      continue;
    }
    const score = scorePhoto(trace(workingCopy(img)));
    // A small copy for the list (the photo itself can be megabytes).
    const c = document.createElement('canvas');
    const k = 96 / Math.max(img.naturalWidth, img.naturalHeight);
    c.width = Math.max(1, Math.round(img.naturalWidth * k));
    c.height = Math.max(1, Math.round(img.naturalHeight * k));
    const g = /** @type {CanvasRenderingContext2D} */ (c.getContext('2d'));
    g.fillStyle = '#fff';
    g.fillRect(0, 0, c.width, c.height);
    g.drawImage(img, 0, 0, c.width, c.height);
    state.candidates.push({ img, thumb: c.toDataURL('image/jpeg', 0.8), score });
  }
  state.candidates = state.candidates.sort((a, b) => b.score - a.score).slice(0, MAX_CANDIDATES);
  if (state.candidates.length) useCandidate(0);
}

/**
 * Takes in photos however they came: files, or pictures and addresses
 * from a browser (dropped or pasted).
 * @param {Ctx} ctx
 * @param {File[]} files
 * @param {DataTransfer | null} dt
 */
async function takeIn(ctx, files, dt) {
  const pictures = files.filter((f) => f.type.startsWith('image/')).slice(0, MAX_CANDIDATES);
  if (!pictures.length && !dt) return;
  state.loading = true;
  ctx.rerender();
  /** @type {string[]} */
  const srcs = [];
  let problem = '';
  for (const f of pictures) {
    if (f.size > 40 * 1024 * 1024) problem = 'That photo is too big (over 40 MB).';
    else srcs.push(await dataUrl(f));
  }
  if (!pictures.length && dt) {
    const tries = addressesIn(dt);
    for (const url of tries) {
      try {
        srcs.push(await fromUrl(url));
        problem = '';
        break;
      } catch (err) {
        problem = String(err);
      }
    }
    if (!tries.length) problem = "That wasn't a picture. Drag the picture itself, or right-click it, choose Copy image and press Ctrl+V here.";
  }
  const before = state.candidates.length;
  await addPhotos(srcs);
  state.loading = false;
  if (state.candidates.length === before && srcs.length) problem = "Couldn't read that picture. Try another, or a PNG or JPEG file.";
  if (problem) toast(problem, 'error');
  ctx.rerender();
}

/**
 * Draws a placed button's outline on the photo.
 * @param {CanvasRenderingContext2D} g
 * @param {Placed} p
 */
function outlineShape(g, p) {
  const [x0, y0, x1, y1] = p.rect;
  g.save();
  if (p.rot) {
    const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
    g.translate(cx, cy);
    g.rotate(p.rot);
    g.translate(-cx, -cy);
  }
  g.beginPath();
  if (p.shape === 'path' && p.pts) {
    p.pts.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
    g.closePath();
  } else if (p.shape === 'oval') {
    g.ellipse((x0 + x1) / 2, (y0 + y1) / 2, Math.max(0.5, (x1 - x0) / 2), Math.max(0.5, (y1 - y0) / 2), 0, 0, Math.PI * 2);
  } else {
    g.rect(x0, y0, x1 - x0, y1 - y0);
  }
  g.restore();
  g.stroke();
}

/**
 * A point turned round a centre.
 * @param {number} x @param {number} y @param {number} cx @param {number} cy @param {number} a radians
 * @returns {[number, number]}
 */
function turn(x, y, cx, cy, a) {
  const c = Math.cos(a), s = Math.sin(a);
  return [cx + (x - cx) * c - (y - cy) * s, cy + (x - cx) * s + (y - cy) * c];
}

/**
 * The handles of a placed button on the photo: its four corners (resize)
 * and one above it (turn).
 * @param {Placed} p
 * @param {number} scale
 */
function handlesOf(p, scale) {
  const [x0, y0, x1, y1] = p.rect;
  const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2, a = p.rot || 0;
  const corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(([x, y]) => turn(x, y, cx, cy, a));
  return { corners, spin: turn(cx, y0 - 22 * scale, cx, cy, a), top: turn(cx, y0, cx, cy, a), centre: /** @type {[number, number]} */ ([cx, cy]) };
}

/**
 * Whether a point is on a placed button (inside its box, turned with it).
 * @param {Placed} p @param {number} x @param {number} y @param {number} slack
 */
function onShape(p, x, y, slack) {
  const [x0, y0, x1, y1] = p.rect;
  const [lx, ly] = turn(x, y, (x0 + x1) / 2, (y0 + y1) / 2, -(p.rot || 0));
  return lx >= x0 - slack && lx <= x1 + slack && ly >= y0 - slack && ly <= y1 + slack;
}

/**
 * A placed button moved, or its box changed (a drawn shape's points go
 * with it).
 * @param {Placed} p @param {Rect} r
 * @returns {Placed}
 */
function reshape(p, r) {
  const [a0, b0, a1, b1] = p.rect;
  const sx = (r[2] - r[0]) / Math.max(1e-6, a1 - a0), sy = (r[3] - r[1]) / Math.max(1e-6, b1 - b0);
  return { ...p, rect: r, pts: p.pts && p.pts.map(([x, y]) => [r[0] + (x - a0) * sx, r[1] + (y - b0) * sy]) };
}

/** The tips for taking the photo. */
const TIPS = `
  <ul class="muted small" style="margin:0;padding-left:18px;line-height:1.6">
    <li>Seen from straight above, with the whole mouse in the picture.</li>
    <li>On a plain background that's lighter or darker than the mouse.</li>
    <li>Your own photo works too (a sheet of paper behind a dark mouse). A cable can stay: it's cut off.</li>
  </ul>`;

/** @type {import('../main.js').View} */
export const sketchView = {
  nav: 'devices',

  render(ctx) {
    const { mouse, buttons } = mouseOf(ctx);
    if (ctx.query.get('mouse') !== state.mouseId) {
      reset();
      state.mouseId = ctx.query.get('mouse') || '';
    }
    const back = ctx.query.get('back') || '#/devices';
    const head = `
      <div class="row wrap gap-16">
        <a class="btn small" href="${esc(back)}">${icon('back', 18)} Back</a>
        <h1 id="sketch-h">Make a drawing of your mouse</h1>
      </div>`;
    if (!mouse) {
      return `<section class="stack gap-20" aria-labelledby="sketch-h">${head}<div class="empty">Connect the mouse first, then open this from Map Keybinds.</div></section>`;
    }
    const key = pickKey(mouse);
    const hasOwn = (drawingFor(mouse, ctx.store.settings.mouseModels) || '').startsWith(OWN);
    const ownNote = hasOwn
      ? `<div class="notice row wrap gap-12" style="align-items:center"><span class="grow">Map Keybinds shows the drawing you made of this mouse. A new one replaces it.</span><button type="button" class="btn small" data-action="sketch-forget" data-value="${esc(key)}">Go back to the usual drawing</button></div>`
      : '';
    const search = `https://www.google.com/search?tbm=isch&q=${encodeURIComponent(`${mouse.name} top view`)}`;
    const find = `<a class="btn ${state.photo ? 'small' : 'primary'}" data-external href="${esc(search)}">Find a photo online ${icon('external', 14)}</a>`;
    const picker = `
      <label class="btn ${state.photo ? 'small' : ''}" style="cursor:pointer">
        Choose files
        <input type="file" multiple accept="image/png,image/jpeg,image/webp,image/bmp,image/gif,image/avif" data-change="sketch-photo" style="display:none">
      </label>`;
    const choices = state.candidates.length > 1
      ? `<div class="row wrap gap-8" role="radiogroup" aria-label="Photos">${state.candidates
          .map((c, i) => `<button type="button" class="sketch-cand" role="radio" aria-checked="${i === state.chosen}" data-action="sketch-use" data-index="${i}" title="Fit: ${Math.round(c.score * 100)}%"><img src="${c.thumb}" alt=""><span>${i === 0 ? 'Best fit' : `${Math.round(c.score * 100)}%`}</span></button>`)
          .join('')}</div>`
      : '';

    if (!state.photo) {
      return `
        <section class="stack gap-20" aria-labelledby="sketch-h">
          ${head}
          ${ownNote}
          <section class="card stack gap-16 sketch-drop" style="max-width:680px">
            <p style="margin:0">FreeTheInput can draw your <b>${esc(mouse.name)}</b> from a picture of it, in the same style as the other drawings. Only the drawing is kept, never the picture.</p>
            <ol style="margin:0;padding-left:20px;line-height:1.7">
              <li><b>Find a photo online</b> opens an image search in your browser.</li>
              <li>Drag up to ${MAX_CANDIDATES} pictures you like into this window. Or right-click one, choose <b>Copy image</b> and press <b>Ctrl+V</b> here.</li>
              <li>FreeTheInput picks the one that works best. You can switch to another.</li>
            </ol>
            ${TIPS}
            <div class="row wrap gap-12" style="align-items:center">${find}${picker}${state.loading ? '<span class="muted" role="status">Reading the pictures…</span>' : ''}</div>
          </section>
        </section>`;
    }

    const svg = drawing(ctx);
    const ids = buttons.map((b) => b.id);
    const labels = svg
      ? [...svg.matchAll(/id="button(\d+)-leader"[^>]*data-label="([^"]*)"/g)]
          .map((m) => `<span class="mouse-label" data-n="${m[1]}" hidden><span class="n">${m[2]}</span></span>`)
          .join('')
      : '';
    const rows = buttons
      .map((b) => {
        if (b.id === 'left' || b.id === 'right') {
          return `<div class="option" aria-disabled="true"><span class="grow"><span class="title">${esc(b.label)}</span><span class="sub">Cut from the outline</span></span></div>`;
        }
        const placed = !!state.placed[b.id];
        const picking = state.picking === b.id;
        return `
          <div class="option" ${picking ? 'aria-current="true"' : ''}>
            <span class="grow"><span class="title">${esc(b.label)}</span><span class="sub">${picking ? '<b class="on">Now click or drag where it is on the photo</b>' : placed ? 'Placed' : 'Not placed'}</span></span>
            <button type="button" class="btn small" data-action="sketch-pick" data-value="${esc(b.id)}">${picking ? 'Cancel' : placed ? 'Move' : 'Place'}</button>
            ${placed ? `<button type="button" class="btn small" data-action="sketch-unplace" data-value="${esc(b.id)}" aria-label="Take ${esc(b.label)} off the drawing">${icon('close', 16)}</button>` : ''}
          </div>`;
      })
      .join('');
    const shapeBtn = (/** @type {string} */ id, /** @type {string} */ text) =>
      `<button type="button" role="radio" aria-checked="${state.shape === id}" data-action="sketch-shape" data-value="${id}">${text}</button>`;
    const tool = (/** @type {string} */ id, /** @type {string} */ text) =>
      `<button type="button" role="radio" aria-checked="${state.tool === id && !state.picking}" data-action="sketch-tool" data-value="${id}">${text}</button>`;
    const issue = `${REPO}/issues/new?title=${encodeURIComponent(`Mouse drawing: ${mouse.name}`)}&body=${encodeURIComponent(
      `A drawing of my ${mouse.name}${mouse.usbId ? ` (USB id ${mouse.usbId})` : ''}, made in FreeTheInput from a photo.\n\nThe file is attached: drag ${state.shared || 'the .svg file'} into this box.`,
    )}`;

    return `
      <section class="stack gap-20" aria-labelledby="sketch-h">
        ${head}
        ${ownNote}
        <div class="sketch">
          <section class="card stack gap-12" aria-labelledby="outline-h">
            <div class="card-head"><h2 id="outline-h">1. Outline</h2><span class="row gap-8">${find}${picker}</span></div>
            ${choices}
            ${state.loading ? '<span class="muted small" role="status">Reading the pictures…</span>' : state.candidates.length < MAX_CANDIDATES ? '<p class="muted small" style="margin:0">Drag in more pictures (or paste one) and FreeTheInput picks the best.</p>' : ''}
            <p class="muted small" style="margin:0">${state.picking
              ? state.shape === 'draw' ? 'Draw round the button on the photo, following its edge.'
                : `Drag ${state.shape === 'oval' ? 'an oval' : 'a box'} over the button on the photo (or click its middle).`
              : state.selected ? 'Drag the button to move it, a corner to resize it, or the round handle to turn it.'
              : state.tool === 'box'
                ? 'Not quite right? Drag a box around just the mouse, move the slider, or draw on the photo to add or take away.'
                : state.tool === 'add' ? 'Paint over parts of the mouse the outline missed.' : 'Paint over parts that aren\'t the mouse.'}</p>
            <canvas id="sketch-canvas" class="sketch-canvas" width="${state.photo.w}" height="${state.photo.h}" aria-label="Your photo with the outline found"></canvas>
            <div class="row wrap gap-16" style="align-items:center">
              ${state.picking
                ? `<span class="small muted">Button shape</span><div class="seg" role="radiogroup" aria-label="Button shape">${shapeBtn('box', 'Box')}${shapeBtn('oval', 'Oval')}${shapeBtn('draw', 'Draw')}</div>`
                : `<div class="seg" role="radiogroup" aria-label="Draw on the photo">${tool('box', 'Box')}${tool('add', 'Add')}${tool('erase', 'Erase')}</div>`}
              ${state.tool !== 'box' && !state.picking ? `<label class="row gap-8 small" style="align-items:center">Brush <input type="range" min="4" max="40" value="${state.brush}" data-change="sketch-brush" style="width:100px;accent-color:var(--accent)"></label>` : ''}
              <button type="button" class="btn small" data-action="sketch-undo" ${state.strokes.length || state.box ? '' : 'disabled'}>Undo</button>
            </div>
            <label class="row gap-12 small" style="align-items:center">Sensitivity
              <input type="range" min="0" max="100" value="${state.sensitivity}" data-change="sketch-sensitivity" style="flex:1;accent-color:var(--accent)" aria-label="Sensitivity: higher finds fainter edges">
            </label>
          </section>
          <section class="card stack gap-12" aria-labelledby="drawing-h">
            <div class="card-head"><h2 id="drawing-h">2. Buttons</h2></div>
            <p class="muted small" style="margin:0">Press a button on your mouse, or choose it below, then click where it is on the photo.</p>
            ${svg ? `<div class="mouse-art view-only sketch-art">${svg}${labels}</div>` : '<div class="empty">No outline found. Try the slider, or drag a box around the mouse.</div>'}
            <label class="row gap-12 small" style="align-items:center">Left and right buttons end
              <input type="range" min="15" max="75" value="${state.split}" data-change="sketch-split" style="flex:1;accent-color:var(--accent)">
            </label>
            <div class="stack gap-8">${rows}</div>
            <div class="row wrap gap-12">
              <button type="button" class="btn primary" data-action="sketch-save" data-value="${esc(key)}" ${svg ? '' : 'disabled'}>Use this drawing</button>
              <button type="button" class="btn" data-action="sketch-share" ${svg ? '' : 'disabled'}>Share this drawing</button>
            </div>
            ${state.shared
              ? `<div class="notice">Saved as <b>${esc(state.shared)}</b> (its folder is open). To send it in for everyone with this mouse, <a data-external href="${esc(issue)}">open a GitHub issue</a> and drag the file in. It's checked, then added in an update.</div>`
              : '<p class="muted small" style="margin:0">Sharing sends only the drawing, never the photo, so everyone with this mouse can get it in an update.</p>'}
          </section>
        </div>
      </section>`;
  },

  mount(root, ctx) {
    open = true;
    openCtx = ctx;
    const canvas = root.querySelector('#sketch-canvas');
    const lay = () => placeLabels(root, 110);
    lay();
    window.addEventListener('resize', lay);
    // Pictures dragged in (from a browser or files) or pasted.
    const over = (/** @type {DragEvent} */ e) => {
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
      root.classList.add('dragging');
    };
    const out = () => root.classList.remove('dragging');
    const drop = (/** @type {DragEvent} */ e) => {
      e.preventDefault();
      out();
      if (e.dataTransfer) takeIn(ctx, [...e.dataTransfer.files], e.dataTransfer);
    };
    const paste = (/** @type {ClipboardEvent} */ e) => {
      const t = e.target;
      if (!e.clipboardData || (t instanceof HTMLInputElement && t.type !== 'range' && t.type !== 'file') || t instanceof HTMLTextAreaElement) return;
      e.preventDefault();
      const files = [...e.clipboardData.items].filter((i) => i.kind === 'file').map((i) => i.getAsFile()).filter((f) => !!f);
      takeIn(ctx, /** @type {File[]} */ (files), files.length ? null : e.clipboardData);
    };
    window.addEventListener('dragover', over);
    window.addEventListener('dragleave', out);
    window.addEventListener('drop', drop);
    window.addEventListener('paste', paste);
    const cleanup = () => {
      open = false;
      window.removeEventListener('resize', lay);
      window.removeEventListener('dragover', over);
      window.removeEventListener('dragleave', out);
      window.removeEventListener('drop', drop);
      window.removeEventListener('paste', paste);
      out();
    };
    if (!(canvas instanceof HTMLCanvasElement) || !state.img || !state.photo) return cleanup;
    const g = /** @type {CanvasRenderingContext2D} */ (canvas.getContext('2d'));
    const { w, h } = state.photo;
    const scale = Math.max(w, h) / 560;

    /** @param {(() => void)} [extra] */
    const draw = (extra) => {
      if (!state.img) return;
      g.clearRect(0, 0, w, h);
      g.drawImage(state.img, 0, 0, w, h);
      const t = state.trace;
      if (t && t.outline.length > 2) {
        // Dim what isn't the mouse, so the outline stands out.
        g.save();
        g.fillStyle = 'rgba(8, 10, 16, 0.55)';
        g.beginPath();
        g.rect(0, 0, w, h);
        t.outline.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
        g.closePath();
        g.fill('evenodd');
        g.strokeStyle = '#2ee6d6';
        g.lineWidth = 2.5 * scale;
        g.beginPath();
        t.outline.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
        g.closePath();
        g.stroke();
        // Where the left and right buttons end, and the gap between them.
        const { splitY, gap } = buttonLines(t, { name: '', split: state.split / 100, leftLabel: '', rightLabel: '', placed: state.placed.middle ? [{ n: 2, label: '', rect: state.placed.middle.rect }] : [] });
        g.setLineDash([6 * scale, 5 * scale]);
        g.strokeStyle = 'rgba(255, 176, 32, 0.9)';
        g.lineWidth = 1.5 * scale;
        g.beginPath();
        g.moveTo(t.bounds[0], splitY);
        g.lineTo(t.bounds[2], splitY);
        for (const x of gap) {
          g.moveTo(x, t.bounds[1]);
          g.lineTo(x, splitY);
        }
        g.stroke();
        g.restore();
      }
      g.save();
      for (const [id, p] of Object.entries(state.placed)) {
        g.strokeStyle = id === state.picking || id === state.selected ? '#ffb020' : '#c6f432';
        g.lineWidth = 2 * scale;
        outlineShape(g, p);
      }
      const sel = state.placed[state.selected];
      if (sel && !state.picking) {
        const hd = handlesOf(sel, scale);
        g.strokeStyle = '#ffb020';
        g.lineWidth = 1.5 * scale;
        g.setLineDash([4 * scale, 3 * scale]);
        g.beginPath();
        hd.corners.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
        g.closePath();
        g.moveTo(hd.top[0], hd.top[1]);
        g.lineTo(hd.spin[0], hd.spin[1]);
        g.stroke();
        g.setLineDash([]);
        g.fillStyle = '#ffb020';
        for (const [x, y] of hd.corners) g.fillRect(x - 4.5 * scale, y - 4.5 * scale, 9 * scale, 9 * scale);
        g.beginPath();
        g.arc(hd.spin[0], hd.spin[1], 5.5 * scale, 0, Math.PI * 2);
        g.fill();
      }
      if (state.box) {
        g.setLineDash([8 * scale, 6 * scale]);
        g.strokeStyle = 'rgba(255, 255, 255, 0.8)';
        g.lineWidth = 1.5 * scale;
        g.strokeRect(state.box[0], state.box[1], state.box[2] - state.box[0], state.box[3] - state.box[1]);
      }
      g.restore();
      if (extra) extra();
    };
    draw();
    canvas.style.cursor = state.picking || state.tool === 'box' ? 'crosshair' : 'cell';
    // Over a placed button (or a handle): it can be dragged.
    canvas.addEventListener('pointermove', (e) => {
      if (start || state.picking) return;
      const [px, py] = at(e);
      const sel = state.placed[state.selected];
      const hd = sel && handlesOf(sel, scale);
      const near = (/** @type {number[]} */ q) => Math.hypot(q[0] - px, q[1] - py) < 10 * scale;
      canvas.style.cursor = hd && (near(hd.spin) || hd.corners.some(near)) ? 'grab'
        : Object.values(state.placed).some((p) => onShape(p, px, py, 3 * scale)) ? 'move'
          : state.tool === 'box' ? 'crosshair' : 'cell';
    });

    // Where on the photo the pointer is. The photo is fitted inside the
    // canvas's box (object-fit: contain), so a box shorter or narrower than
    // the photo leaves bands either side: measure from the photo, not the box.
    const at = (/** @type {PointerEvent} */ e) => {
      const r = canvas.getBoundingClientRect();
      const k = Math.min(r.width / w, r.height / h);
      const left = r.left + (r.width - w * k) / 2, top = r.top + (r.height - h * k) / 2;
      return [(e.clientX - left) / k, (e.clientY - top) / k];
    };
    /** @type {number[] | null} */
    let start = null;
    /** @type {{x: number, y: number, r: number, add: boolean}[]} */
    let painting = [];
    /** @type {[number, number][]} The shape being drawn round a button. */
    let lasso = [];
    const brush = () => state.brush * scale;
    /** Changing a placed button with its handles: what, and how it was. */
    /** @type {{id: string, mode: 'move' | 'spin' | number, was: Placed} | null} */
    let editing = null;
    /** @param {PointerEvent} e */
    const down = (e) => {
      if (e.button !== 0) return;
      canvas.setPointerCapture(e.pointerId);
      const [px, py] = at(e);
      if (!state.picking) {
        // A handle of the selected button, else a button: change it.
        const sel = state.placed[state.selected];
        const near = (/** @type {number[]} */ q) => Math.hypot(q[0] - px, q[1] - py) < 10 * scale;
        if (sel) {
          const hd = handlesOf(sel, scale);
          const corner = hd.corners.findIndex(near);
          if (near(hd.spin)) editing = { id: state.selected, mode: 'spin', was: sel };
          else if (corner >= 0) editing = { id: state.selected, mode: corner, was: sel };
        }
        if (!editing) {
          const hit = Object.entries(state.placed).reverse().find(([, p]) => onShape(p, px, py, 3 * scale));
          if (hit) {
            state.selected = hit[0];
            editing = { id: hit[0], mode: 'move', was: hit[1] };
          } else if (state.selected) {
            state.selected = '';
            draw();
          }
        }
        if (editing) {
          start = [px, py];
          draw();
          return;
        }
      }
      start = [px, py];
      painting = [];
      lasso = [[start[0], start[1]]];
      if (!state.picking && state.tool !== 'box') painting.push({ x: start[0], y: start[1], r: brush(), add: state.tool === 'add' });
    };
    /** @param {PointerEvent} e */
    const move = (e) => {
      if (!start) return;
      const [x, y] = at(e);
      const s = /** @type {number[]} */ (start);
      if (editing) {
        const { was, mode } = editing;
        const [x0, y0, x1, y1] = was.rect;
        const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
        /** @type {Placed} */
        let now;
        if (mode === 'move') {
          now = reshape(was, [x0 + x - s[0], y0 + y - s[1], x1 + x - s[0], y1 + y - s[1]]);
        } else if (mode === 'spin') {
          let a = Math.atan2(y - cy, x - cx) + Math.PI / 2;
          // Snaps to upright and every 15°.
          const step = Math.PI / 12;
          if (Math.abs(a - Math.round(a / step) * step) < 0.05) a = Math.round(a / step) * step;
          now = { ...was, rot: a };
        } else {
          // The corner dragged follows the pointer; the opposite one stays.
          const [lx, ly] = turn(x, y, cx, cy, -(was.rot || 0));
          const corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
          const [ox, oy] = corners[(mode + 2) % 4];
          const min = 4 * scale;
          now = reshape(was, [Math.min(ox, lx), Math.min(oy, ly), Math.max(Math.max(ox, lx), Math.min(ox, lx) + min), Math.max(Math.max(oy, ly), Math.min(oy, ly) + min)]);
        }
        state.placed = { ...state.placed, [editing.id]: now };
        draw();
        return;
      }
      if (state.picking && state.shape === 'draw') {
        lasso.push([x, y]);
        draw(() => {
          g.save();
          g.strokeStyle = '#ffb020';
          g.lineWidth = 2 * scale;
          outlineShape(g, { rect: [0, 0, 0, 0], shape: 'path', pts: lasso });
          g.restore();
        });
      } else if (state.picking || state.tool === 'box') {
        /** @type {Rect} */
        const r = [Math.min(s[0], x), Math.min(s[1], y), Math.max(s[0], x), Math.max(s[1], y)];
        draw(() => {
          g.save();
          g.setLineDash([6 * scale, 4 * scale]);
          g.strokeStyle = state.picking ? '#ffb020' : '#ffffff';
          g.lineWidth = 2 * scale;
          outlineShape(g, { rect: r, shape: state.picking && state.shape === 'oval' ? 'oval' : 'box' });
          g.restore();
        });
      } else {
        painting.push({ x, y, r: brush(), add: state.tool === 'add' });
        g.fillStyle = state.tool === 'add' ? 'rgba(46, 230, 214, 0.45)' : 'rgba(255, 59, 92, 0.45)';
        g.beginPath();
        g.arc(x, y, brush(), 0, Math.PI * 2);
        g.fill();
      }
    };
    /** @param {PointerEvent} e */
    const up = (e) => {
      if (!start) return;
      if (editing) {
        editing = null;
        start = null;
        ctx.rerender();
        return;
      }
      const [x, y] = at(e);
      const [sx, sy] = start;
      start = null;
      /** @type {Rect} */
      const rect = [Math.min(sx, x), Math.min(sy, y), Math.max(sx, x), Math.max(sy, y)];
      const dragged = rect[2] - rect[0] > 6 * scale && rect[3] - rect[1] > 6 * scale;
      if (state.picking) {
        if (!state.trace) return;
        const [bw, bh] = defaultSize(state.picking);
        /** @type {Placed} */
        let p;
        /** @type {Rect} */
        const box = dragged ? rect : [x - bw / 2, y - bh / 2, x + bw / 2, y + bh / 2];
        const bounds = (/** @type {[number, number][]} */ pts) => {
          const xs = pts.map((q) => q[0]), ys = pts.map((q) => q[1]);
          return /** @type {Rect} */ ([Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)]);
        };
        if (state.shape === 'draw' && lasso.length > 5) {
          p = { rect: bounds(lasso), shape: 'path', pts: lasso };
        } else {
          p = { rect: box, shape: state.shape === 'box' ? 'box' : 'oval' };
        }
        state.placed = { ...state.placed, [state.picking]: p };
        state.selected = state.picking;
        state.picking = '';
        ctx.rerender();
        return;
      }
      if (state.tool === 'box') {
        if (!dragged) return;
        state.box = rect;
      } else {
        state.strokes = [...state.strokes, ...painting];
      }
      retrace();
      ctx.rerender();
    };
    canvas.addEventListener('pointerdown', down);
    canvas.addEventListener('pointermove', move);
    canvas.addEventListener('pointerup', up);
    canvas.addEventListener('pointercancel', () => {
      start = null;
      draw();
    });
    return cleanup;
  },

  leave() {
    open = false;
    reset();
    state.mouseId = '';
  },

  actions: {
    'sketch-photo'(el, ctx) {
      const input = /** @type {HTMLInputElement} */ (el);
      takeIn(ctx, [...(input.files || [])], null);
      input.value = '';
    },
    'sketch-use'(el, ctx) {
      useCandidate(Number(el.dataset.index));
      ctx.rerender();
    },
    'sketch-shape'(el, ctx) {
      state.shape = /** @type {'box' | 'oval' | 'draw'} */ (el.dataset.value);
      ctx.rerender();
    },
    'sketch-tool'(el, ctx) {
      state.tool = /** @type {'box' | 'add' | 'erase'} */ (el.dataset.value);
      state.picking = '';
      ctx.rerender();
    },
    'sketch-brush'(el, ctx) {
      state.brush = Number(/** @type {HTMLInputElement} */ (el).value);
      ctx.rerender();
    },
    'sketch-sensitivity'(el, ctx) {
      state.sensitivity = Number(/** @type {HTMLInputElement} */ (el).value);
      retrace();
      ctx.rerender();
    },
    'sketch-split'(el, ctx) {
      state.split = Number(/** @type {HTMLInputElement} */ (el).value);
      ctx.rerender();
    },
    'sketch-undo'(_el, ctx) {
      // The last brush stroke goes first (a stroke is many dabs: back to
      // where the tool or the size last changed), then the box.
      if (state.strokes.length) {
        const last = state.strokes[state.strokes.length - 1];
        let i = state.strokes.length - 1;
        while (i > 0 && state.strokes[i - 1].add === last.add && state.strokes[i - 1].r === last.r && Math.hypot(state.strokes[i - 1].x - state.strokes[i].x, state.strokes[i - 1].y - state.strokes[i].y) < last.r * 3) i--;
        state.strokes = state.strokes.slice(0, i);
      } else {
        state.box = null;
      }
      retrace();
      ctx.rerender();
    },
    'sketch-pick'(el, ctx) {
      const id = el.dataset.value || '';
      state.picking = state.picking === id ? '' : id;
      ctx.rerender();
    },
    'sketch-unplace'(el, ctx) {
      const placed = { ...state.placed };
      delete placed[el.dataset.value || ''];
      state.placed = placed;
      if (state.selected === el.dataset.value) state.selected = '';
      ctx.rerender();
    },
    async 'sketch-save'(el, ctx) {
      const svg = drawing(ctx);
      const key = el.dataset.value;
      if (!svg || !key) return;
      // A mouse FreeTheInput has no drawing of: shared, so everyone with it
      // gets this one (the lookup service; it keeps the one with the most
      // buttons placed).
      const { mouse } = mouseOf(ctx);
      const before = mouse ? drawingFor(mouse, ctx.store.settings.mouseModels) || '' : '';
      // Hand-made: stays on this PC, and becomes the shared draft (with
      // this vote) only if the mouse has no draft, flagged or approved one.
      if (mouse && (isGeneral(before) || before.startsWith(FOUND))) shareHandMade(ctx, mouse, svg);
      ctx.store.settings.mouseDrawings = { ...(ctx.store.settings.mouseDrawings || {}), [key]: svg };
      await ctx.commit();
      toast('Saved. Map Keybinds shows your drawing now.');
      ctx.go(ctx.query.get('back') || '#/devices');
    },
    async 'sketch-share'(_el, ctx) {
      const svg = drawing(ctx);
      const { mouse } = mouseOf(ctx);
      if (!svg || !mouse) return;
      try {
        state.shared = await saveMouseDrawing(mouse.name, svg);
        ctx.rerender();
      } catch (err) {
        toast(String(err), 'error');
      }
    },
    async 'sketch-forget'(el, ctx) {
      const own = { ...(ctx.store.settings.mouseDrawings || {}) };
      delete own[el.dataset.value || ''];
      ctx.store.settings.mouseDrawings = own;
      await ctx.commit();
    },
  },
};
