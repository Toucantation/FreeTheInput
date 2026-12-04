// @ts-check
// Map Keybinds → Keyboard: picking the keyboard's size the first time, and
// "Edit layout": drag keys to where they are on the real keyboard, resize
// them, make them round, add keys (FreeTheInput listens for which key it
// is) and remove keys.

import { defaultLayout, keyStyle, layoutKeys, layoutSize, shortLabel } from '../keyboard-layout.js';
import { toast } from '../ui.js';

/** @typedef {import('../keyboard-layout.js').LayoutKey} LayoutKey */
/** @typedef {import('../main.js').Ctx} Ctx */

/** Keys snap to quarter key widths. */
const SNAP = 0.25;
const MIN_SIZE = 0.5;

/** Ready-made key sizes: [label, w, h, shape]. */
const PRESETS = /** @type {[string, number, number, string][]} */ ([
  ['Square', 1, 1, 'key'],
  ['Wide', 2, 1, 'key'],
  ['Tall', 1, 2, 'key'],
  ['Space bar', 6.25, 1, 'key'],
  ['Round', 1, 1, 'circle'],
]);

const ed = {
  open: false,
  /** "full" or "compact". */
  size: 'full',
  /** @type {LayoutKey[]} */
  keys: [],
  /** Index of the selected key, or -1. */
  sel: -1,
  /** Waiting for a key press for the selected key. */
  listening: false,
  /** "Start over" was pressed once; press again to confirm. */
  confirmReset: false,
  /** How big the grid is drawn: 1 = the width of the card. */
  zoom: 1,
};

const ZOOM_MIN = 0.5;
const ZOOM_MAX = 3;

/**
 * Moves every key by (dx, dy) key widths. Keys can't go past the left or top
 * edge, so the move stops there. Returns whether anything moved.
 * @param {LayoutKey[]} keys
 * @param {number} dx
 * @param {number} dy
 */
export function moveAll(keys, dx, dy) {
  if (!keys.length) return false;
  const minX = Math.min(...keys.map((k) => k.x));
  const minY = Math.min(...keys.map((k) => k.y));
  const mx = snap(Math.max(dx, -minX));
  const my = snap(Math.max(dy, -minY));
  if (!mx && !my) return false;
  for (const k of keys) {
    k.x = snap(k.x + mx);
    k.y = snap(k.y + my);
  }
  return true;
}

/** Sets the zoom and resizes the grid in place (no redraw, so a slider being dragged keeps working). */
function setZoom(/** @type {number} */ z, /** @type {ParentNode} */ root) {
  ed.zoom = Math.round(Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z)) * 100) / 100;
  const map = root.querySelector('.kb-map.editing');
  if (map instanceof HTMLElement) map.style.width = `${ed.zoom * 100}%`;
  const slider = root.querySelector('[data-input="layout-zoom-set"]');
  if (slider instanceof HTMLInputElement && Number(slider.value) !== ed.zoom * 100) slider.value = String(ed.zoom * 100);
  const text = root.querySelector('.kb-zoom-value');
  if (text) text.textContent = `${Math.round(ed.zoom * 100)}%`;
}

const snap = (/** @type {number} */ v) => Math.round(v / SNAP) * SNAP;

/** The keyboard being drawn and edited. */
const kb = { id: '', source: '' };

/**
 * Sets which keyboard the drawing and the editor are for.
 * @param {{id: string, source: string} | undefined} device
 */
export function useKeyboard(device) {
  if (device && device.id !== kb.id && ed.open) closeEditor();
  kb.id = device ? device.id : '';
  kb.source = device ? device.source : '';
}

/**
 * The saved layout of the keyboard in use: its own, or for a Logitech
 * keyboard, the one earlier versions saved for "the keyboard".
 * @param {Ctx} ctx
 */
export function savedLayout(ctx) {
  const s = ctx.store.settings;
  const own = s.keyboardLayouts && kb.id ? s.keyboardLayouts[kb.id] : undefined;
  if (own) return own;
  return kb.source === 'logitech' || !kb.id ? s.keyboardLayout || null : null;
}

/**
 * Saves (or, with null, forgets) the layout of the keyboard in use.
 * @param {Ctx} ctx
 * @param {{size: string, keys: LayoutKey[] | null} | null} layout
 */
function saveLayout(ctx, layout) {
  const s = ctx.store.settings;
  if (!kb.id) {
    s.keyboardLayout = layout;
    return;
  }
  const all = { ...(s.keyboardLayouts || {}) };
  if (layout) all[kb.id] = layout;
  else delete all[kb.id];
  s.keyboardLayouts = all;
  // The old shared layout stood in for Logitech keyboards; once one has its
  // own (or starts over), that's what counts.
  if (kb.source === 'logitech') s.keyboardLayout = null;
}

/**
 * Adds a key that isn't on the drawing (pressed on the keyboard: F13–F24,
 * media keys, a brand's extra keys) to the keyboard's layout, in the row of
 * added keys under it (a new row the first time).
 * @param {Ctx} ctx
 * @param {string} code
 * @param {number} gkeys
 * @param {{code: string, label: string}[]} extra
 */
export function addKeyToLayout(ctx, code, gkeys, extra) {
  const saved = savedLayout(ctx);
  const keys = layoutKeys(saved, gkeys, extra).map((k) => ({ ...k }));
  if (keys.some((k) => k.code === code)) return;
  const lowest = Math.max(...keys.map((k) => k.y));
  const row = keys.filter((k) => k.y === lowest);
  const above = Math.max(-1, ...keys.filter((k) => k.y < lowest).map((k) => k.y + (k.h || 1)));
  // A row of single keys set apart under the keyboard is the added keys'.
  const addedRow = row.length < 16 && row.every((k) => (k.w || 1) === 1 && (k.h || 1) === 1) && lowest - above >= 0.4;
  const y = addedRow ? lowest : Math.max(...keys.map((k) => k.y + (k.h || 1))) + 0.5;
  const x = addedRow ? Math.max(...row.map((k) => k.x + (k.w || 1))) + 0.25 : 0;
  keys.push({ code, label: shortLabel(code), x, y, w: 1, h: 1, shape: 'key' });
  saveLayout(ctx, { size: saved ? saved.size : 'full', keys });
}

/** Whether the layout editor is open. */
export function editing() {
  return ed.open;
}

/**
 * The first time: is it a full-size keyboard or a compact one?
 */
export function sizePrompt() {
  const pad = (/** @type {boolean} */ numpad) => `
    <svg aria-hidden="true" width="${numpad ? 120 : 92}" height="40" viewBox="0 0 ${numpad ? 120 : 92} 40" fill="none">
      <rect x="1" y="1" width="${numpad ? 118 : 90}" height="38" rx="5" stroke="currentColor" stroke-width="2"/>
      ${[8, 17, 26].map((y) => `<path d="M8 ${y}h70" stroke="currentColor" stroke-width="3" stroke-dasharray="5 2"/>`).join('')}
      <path d="M22 33h40" stroke="currentColor" stroke-width="3"/>
      ${numpad ? '<path d="M90 8h22M90 17h22M90 26h22M90 33h22" stroke="currentColor" stroke-width="3" stroke-dasharray="5 2"/>' : ''}
    </svg>`;
  return `
      <section class="card" aria-labelledby="kbsize-h">
        <div class="stack gap-4">
          <span class="eyebrow">Your keyboard</span>
          <h2 id="kbsize-h">Is this a full-size keyboard, or compact?</h2>
          <span class="muted">Full size has a number pad on the right; compact doesn't. FreeTheInput draws your keyboard to match, and you can move and resize keys afterwards with <b>Edit layout</b>.</span>
        </div>
        <div class="row wrap gap-12">
          <button type="button" class="btn" style="min-height:96px;flex-direction:column;gap:10px;padding:14px 24px" data-action="layout-size" data-value="full">${pad(true)}<span>Full size · with number pad</span></button>
          <button type="button" class="btn" style="min-height:96px;flex-direction:column;gap:10px;padding:14px 24px" data-action="layout-size" data-value="compact">${pad(false)}<span>Compact · no number pad</span></button>
        </div>
      </section>`;
}

/**
 * The layout editor card.
 * @param {(s: string) => string} esc
 * @param {(code: string) => string} labelOf  Long name of a key code.
 */
export function editorCard(esc, labelOf) {
  const bounds = layoutSize(ed.keys);
  // Room to drag keys into.
  const W = Math.max(bounds.w + 2, 12);
  const H = bounds.h + 1.5;
  const keys = ed.keys
    .map((k, i) => {
      const sel = i === ed.sel;
      const cls = ['kb-key', 'edit', k.shape === 'circle' ? 'circle' : '', sel ? 'selected' : '', k.code ? '' : 'unassigned'].filter(Boolean).join(' ');
      const name = k.code ? labelOf(k.code) : 'Not set yet';
      return `<div class="${cls}" style="${keyStyle(k, W, H)}" data-edit-key="${i}" role="button" tabindex="-1" aria-label="${esc(name)}" aria-pressed="${sel}"><span>${esc(k.code ? k.label : '?')}</span>${sel ? '<i class="kb-resize" aria-hidden="true" title="Drag to resize"></i>' : ''}</div>`;
    })
    .join('');
  const k = ed.sel >= 0 ? ed.keys[ed.sel] : null;
  const panel = k
    ? `
        <div class="stack gap-12" style="padding:14px;border-radius:var(--radius-sm);background:var(--inset);border:1px solid var(--line)">
          <div class="row wrap between gap-12">
            <b style="color:#fff">${k.code ? esc(labelOf(k.code)) : 'New key: not set yet'}</b>
            <span class="row wrap gap-8">
              <button type="button" class="btn small ${ed.listening ? 'primary' : ''}" data-action="layout-listen">${ed.listening ? 'Press the key on your keyboard… (Esc to stop)' : k.code ? 'Listen: press a different key' : 'Listen: press the key'}</button>
              <button type="button" class="btn small danger" data-action="layout-remove">Remove key</button>
            </span>
          </div>
          <div class="row wrap gap-16" style="align-items:flex-end">
            <label class="field" style="width:120px"><span class="label">Label</span><input class="input" maxlength="12" value="${esc(k.label)}" data-change="layout-label" autocomplete="off"></label>
            <label class="field" style="width:96px"><span class="label">Width</span><input class="input" type="number" min="${MIN_SIZE}" max="12" step="${SNAP}" value="${k.w}" data-change="layout-w"></label>
            <label class="field" style="width:96px"><span class="label">Height</span><input class="input" type="number" min="${MIN_SIZE}" max="6" step="${SNAP}" value="${k.h}" data-change="layout-h"></label>
            <div class="field"><span class="label">Shape</span>
              <div class="seg" role="radiogroup" aria-label="Shape">
                <button type="button" role="radio" aria-checked="${k.shape !== 'circle'}" data-action="layout-shape" data-value="key">Key</button>
                <button type="button" role="radio" aria-checked="${k.shape === 'circle'}" data-action="layout-shape" data-value="circle">Circle</button>
              </div>
            </div>
          </div>
          <div class="row wrap gap-8"><span class="muted small" style="align-self:center">Quick sizes:</span>${PRESETS.map(([name, w, h, shape]) => `<button type="button" class="btn small" data-action="layout-preset" data-value="${w},${h},${shape}">${name}</button>`).join('')}</div>
        </div>`
    : '<p class="muted small" style="margin:0">Click a key to change its size, shape or label. Drag a key to move it; drag its corner to resize it. Arrow keys nudge the selected key. To move the whole layout, drag an empty spot on the grid, use the Move layout arrows, or press the arrow keys with no key selected.</p>';
  return `
      <section class="card" aria-labelledby="kbedit-h">
        <div class="card-head"><h2 id="kbedit-h">Edit layout</h2><span class="muted small">Drag keys to where they are on your keyboard</span></div>
        <div class="row wrap between gap-12">
          <span class="row wrap gap-8">
            <button type="button" class="btn small" data-action="layout-add">${'+'} Add key</button>
            <button type="button" class="btn small ${ed.confirmReset ? 'danger confirm' : ''}" data-action="layout-reset">${ed.confirmReset ? 'Sure? This throws away the changes' : 'Start over'}</button>
          </span>
          <span class="row wrap gap-8">
            <button type="button" class="btn small" data-action="layout-cancel">Cancel</button>
            <button type="button" class="btn small primary" data-action="layout-save">Save layout</button>
          </span>
        </div>
        ${panel}
        <div class="row wrap gap-8" style="align-items:center">
          <span class="muted small">Zoom</span>
          <button type="button" class="btn small" data-action="layout-zoom" data-value="out" aria-label="Zoom out">−</button>
          <input type="range" min="${ZOOM_MIN * 100}" max="${ZOOM_MAX * 100}" step="10" value="${ed.zoom * 100}" data-input="layout-zoom-set" aria-label="Zoom" style="width:160px;accent-color:var(--accent)">
          <button type="button" class="btn small" data-action="layout-zoom" data-value="in" aria-label="Zoom in">+</button>
          <span class="kb-zoom-value muted small" style="min-width:40px">${Math.round(ed.zoom * 100)}%</span>
          <button type="button" class="btn small" data-action="layout-zoom" data-value="fit">Fit</button>
          <span class="muted small">or Ctrl + scroll over the keyboard</span>
        </div>
        <div class="row wrap gap-8" style="align-items:center">
          <span class="muted small">Move layout</span>
          <button type="button" class="btn small" data-action="layout-move-all" data-value="left" aria-label="Move the whole layout left">←</button>
          <button type="button" class="btn small" data-action="layout-move-all" data-value="up" aria-label="Move the whole layout up">↑</button>
          <button type="button" class="btn small" data-action="layout-move-all" data-value="down" aria-label="Move the whole layout down">↓</button>
          <button type="button" class="btn small" data-action="layout-move-all" data-value="right" aria-label="Move the whole layout right">→</button>
          <span class="muted small">or drag an empty spot on the grid</span>
        </div>
        <div class="kb-zoom">
          <div class="kb-map editing" style="width:${ed.zoom * 100}%;aspect-ratio:${W} / ${H};--grid-w:${W};--grid-h:${H}" data-w="${W}" data-h="${H}">${keys}</div>
        </div>
      </section>`;
}

/**
 * Opens the editor with the keyboard as it's drawn now.
 * @param {Ctx} ctx
 * @param {number} gkeys
 * @param {{code: string, label: string}[]} [extra]  keys beyond the usual ones (Razer M1–M5)
 */
export function openEditor(ctx, gkeys, extra = []) {
  const saved = savedLayout(ctx);
  ed.size = saved ? saved.size : 'full';
  ed.keys = layoutKeys(saved, gkeys, extra).map((k) => ({ ...k, shape: k.shape || 'key' }));
  ed.sel = -1;
  ed.listening = false;
  ed.confirmReset = false;
  ed.open = true;
}

/** Closes the editor without saving. */
export function closeEditor() {
  ed.open = false;
  ed.listening = false;
  ed.confirmReset = false;
}

/** Gives the selected key the key code pressed. @param {string} code @param {Ctx} ctx */
function assign(code, ctx) {
  ed.listening = false;
  const k = ed.keys[ed.sel];
  if (!k) return;
  const other = ed.keys.findIndex((o, i) => i !== ed.sel && o.code === code);
  if (other >= 0) {
    toast(`${ed.keys[other].label || code} is already on the keyboard: selected it.`);
    // A new key that never got a code isn't kept.
    if (!k.code) ed.keys.splice(ed.sel, 1);
    ed.sel = other > ed.sel && !k.code ? other - 1 : other;
  } else {
    k.code = code;
    k.label = shortLabel(code);
  }
  ctx.rerender();
}

/** The value of an editor field. @param {HTMLElement} el */
const valueOf = (el) => (el instanceof HTMLInputElement ? el.value : '');

/**
 * The editor's actions (merged into the Map Keybinds view's actions).
 * @type {Record<string, (el: HTMLElement, ctx: Ctx) => void | Promise<void>>}
 */
export const editorActions = {
  async 'layout-size'(el, ctx) {
    saveLayout(ctx, { size: el.dataset.value === 'compact' ? 'compact' : 'full', keys: null });
    await ctx.commit();
  },
  'layout-add'(_el, ctx) {
    const { h } = layoutSize(ed.keys);
    ed.keys.push({ code: '', label: '', x: 0, y: snap(h + 0.25), w: 1, h: 1, shape: 'key' });
    ed.sel = ed.keys.length - 1;
    ed.listening = true;
    ed.confirmReset = false;
    ctx.rerender();
  },
  'layout-listen'(_el, ctx) {
    ed.listening = !ed.listening;
    ctx.rerender();
  },
  'layout-remove'(_el, ctx) {
    if (ed.sel < 0) return;
    ed.keys.splice(ed.sel, 1);
    ed.sel = -1;
    ed.listening = false;
    ctx.rerender();
  },
  'layout-shape'(el, ctx) {
    const k = ed.keys[ed.sel];
    if (!k) return;
    k.shape = el.dataset.value === 'circle' ? 'circle' : 'key';
    ctx.rerender();
  },
  'layout-preset'(el, ctx) {
    const k = ed.keys[ed.sel];
    if (!k) return;
    const [w, h, shape] = (el.dataset.value || '').split(',');
    k.w = Number(w) || 1;
    k.h = Number(h) || 1;
    k.shape = shape === 'circle' ? 'circle' : 'key';
    ctx.rerender();
  },
  async 'layout-reset'(_el, ctx) {
    if (!ed.confirmReset) {
      ed.confirmReset = true;
      ctx.rerender();
      return;
    }
    closeEditor();
    // Asks for the size again.
    saveLayout(ctx, null);
    await ctx.commit();
  },
  'layout-move-all'(el, ctx) {
    const step = /** @type {Record<string, [number, number]>} */ ({ left: [-1, 0], right: [1, 0], up: [0, -1], down: [0, 1] })[el.dataset.value || ''];
    if (step && moveAll(ed.keys, step[0] * SNAP * 2, step[1] * SNAP * 2)) ctx.rerender();
  },
  'layout-zoom'(el) {
    const how = el.dataset.value;
    const root = el.closest('section') || document;
    setZoom(how === 'fit' ? 1 : ed.zoom + (how === 'in' ? 0.25 : -0.25), root);
  },
  'layout-zoom-set'(el) {
    setZoom(Number(valueOf(el)) / 100 || 1, el.closest('section') || document);
  },
  'layout-cancel'(_el, ctx) {
    closeEditor();
    ctx.rerender();
  },
  async 'layout-save'(_el, ctx) {
    const keys = ed.keys.filter((k) => k.code);
    const dropped = ed.keys.length - keys.length;
    saveLayout(ctx, { size: ed.size, keys });
    closeEditor();
    await ctx.commit();
    toast(dropped ? `Layout saved. ${dropped} key${dropped === 1 ? '' : 's'} with no key pressed for ${dropped === 1 ? 'it was' : 'them were'} left out.` : 'Layout saved.');
  },
};

/**
 * The editor's text fields (merged into the view's handlers, as data-change).
 * @type {Record<string, (el: HTMLElement, ctx: Ctx) => void>}
 */
export const editorChanges = {
  'layout-label'(el, ctx) {
    const k = ed.keys[ed.sel];
    if (!k) return;
    k.label = valueOf(el).slice(0, 12);
    ctx.rerender();
  },
  'layout-w'(el, ctx) {
    const k = ed.keys[ed.sel];
    if (!k) return;
    k.w = Math.min(12, Math.max(MIN_SIZE, snap(Number(valueOf(el)) || 1)));
    ctx.rerender();
  },
  'layout-h'(el, ctx) {
    const k = ed.keys[ed.sel];
    if (!k) return;
    k.h = Math.min(6, Math.max(MIN_SIZE, snap(Number(valueOf(el)) || 1)));
    ctx.rerender();
  },
};

/**
 * A key press while the editor is open. Returns whether it was used.
 * @param {KeyboardEvent} e
 * @param {Ctx} ctx
 * @param {(code: string) => string} asCode  The key's code (F13–F21 may be G-keys).
 */
export function editorKey(e, ctx, asCode) {
  if (!ed.open) return false;
  if (ed.listening) {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      ed.listening = false;
      // A new key that never got a code isn't kept.
      const k = ed.keys[ed.sel];
      if (k && !k.code) {
        ed.keys.splice(ed.sel, 1);
        ed.sel = -1;
      }
      ctx.rerender();
      return true;
    }
    assign(asCode(e.code || e.key), ctx);
    return true;
  }
  // Nudging the selected key (or, with none selected, the whole layout),
  // unless typing in a field.
  const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement;
  if (typing) return false;
  const moves = /** @type {Record<string, [number, number]>} */ ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] });
  const move = moves[e.key];
  const k = ed.keys[ed.sel];
  if (!k) {
    if (!move) return false;
    e.preventDefault();
    if (moveAll(ed.keys, move[0] * SNAP, move[1] * SNAP)) ctx.rerender();
    return true;
  }
  if (move) {
    e.preventDefault();
    k.x = Math.max(0, k.x + move[0] * SNAP);
    k.y = Math.max(0, k.y + move[1] * SNAP);
    ctx.rerender();
    return true;
  }
  if (e.key === 'Delete') {
    e.preventDefault();
    editorActions['layout-remove'](/** @type {any} */ (null), ctx);
    return true;
  }
  return false;
}

/**
 * A G-key pressed on the keyboard while the editor listens. Returns whether
 * it was used.
 * @param {string} code  e.g. "G1"
 * @param {Ctx} ctx
 */
export function editorGkey(code, ctx) {
  if (!ed.open || !ed.listening) return false;
  assign(code, ctx);
  return true;
}

/**
 * Dragging keys around (and resizing them by their corner).
 * @param {HTMLElement} root
 * @param {Ctx} ctx
 * @returns {() => void}
 */
export function mountEditor(root, ctx) {
  /** @param {PointerEvent} e */
  const down = (e) => {
    if (!ed.open || !(e.target instanceof Element)) return;
    const el = e.target.closest('[data-edit-key]');
    const map = root.querySelector('.kb-map.editing');
    if (!(map instanceof HTMLElement)) return;
    if (!(el instanceof HTMLElement)) {
      if (e.target.closest('.kb-map.editing')) dragAll(e, map);
      return;
    }
    e.preventDefault();
    const i = Number(el.dataset.editKey);
    const key = ed.keys[i];
    if (!key) return;
    const W = Number(map.dataset.w);
    const H = Number(map.dataset.h);
    const unit = map.getBoundingClientRect().width / W;
    const resizing = !!e.target.closest('.kb-resize');
    const start = { x: e.clientX, y: e.clientY, k: { ...key } };
    let moved = false;
    if (ed.sel !== i) {
      ed.sel = i;
      ed.listening = false;
      root.querySelectorAll('.kb-key.edit.selected').forEach((n) => n.classList.remove('selected'));
      el.classList.add('selected');
    }
    el.setPointerCapture(e.pointerId);
    /** @param {PointerEvent} m */
    const move = (m) => {
      const dx = (m.clientX - start.x) / unit;
      const dy = (m.clientY - start.y) / unit;
      if (!moved && Math.hypot(dx, dy) < 0.1) return;
      moved = true;
      if (resizing) {
        key.w = Math.min(12, Math.max(MIN_SIZE, snap(start.k.w + dx)));
        key.h = Math.min(6, Math.max(MIN_SIZE, snap(start.k.h + dy)));
      } else {
        key.x = Math.min(W - key.w, Math.max(0, snap(start.k.x + dx)));
        key.y = Math.min(H - key.h, Math.max(0, snap(start.k.y + dy)));
      }
      el.setAttribute('style', keyStyle(key, W, H));
    };
    const up = () => {
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
      ctx.rerender();
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  };
  /**
   * Dragging an empty spot moves the whole layout; a click there (no drag)
   * unselects the key, so the arrow keys move the whole layout.
   * @param {PointerEvent} e
   * @param {HTMLElement} map
   */
  const dragAll = (e, map) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const W = Number(map.dataset.w);
    const H = Number(map.dataset.h);
    const unit = map.getBoundingClientRect().width / W;
    const start = { x: e.clientX, y: e.clientY, keys: ed.keys.map((k) => ({ ...k })) };
    const { w: bw, h: bh } = layoutSize(ed.keys);
    let moved = false;
    const target = /** @type {Element} */ (e.target);
    target.setPointerCapture(e.pointerId);
    map.classList.add('moving');
    /** @param {PointerEvent} m */
    const move = (m) => {
      const dx = (m.clientX - start.x) / unit;
      const dy = (m.clientY - start.y) / unit;
      if (!moved && Math.hypot(dx, dy) < 0.1) return;
      moved = true;
      ed.keys = start.keys.map((k) => ({ ...k }));
      // Kept inside the grid while dragging; it grows after.
      moveAll(ed.keys, Math.min(dx, W - bw), Math.min(dy, H - bh));
      map.querySelectorAll('[data-edit-key]').forEach((n) => {
        const k = ed.keys[Number(/** @type {HTMLElement} */ (n).dataset.editKey)];
        if (k) n.setAttribute('style', keyStyle(k, W, H));
      });
    };
    const up = () => {
      target.removeEventListener('pointermove', move);
      target.removeEventListener('pointerup', up);
      target.removeEventListener('pointercancel', up);
      map.classList.remove('moving');
      if (!moved && ed.sel >= 0) {
        ed.sel = -1;
        ed.listening = false;
      }
      ctx.rerender();
    };
    target.addEventListener('pointermove', move);
    target.addEventListener('pointerup', up);
    target.addEventListener('pointercancel', up);
  };
  /** Ctrl + scroll over the grid zooms. @param {WheelEvent} e */
  const wheel = (e) => {
    if (!ed.open || !e.ctrlKey || !(e.target instanceof Element) || !e.target.closest('.kb-zoom')) return;
    e.preventDefault();
    setZoom(ed.zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1), root);
  };
  root.addEventListener('pointerdown', down);
  root.addEventListener('wheel', wheel, { passive: false });
  return () => {
    root.removeEventListener('pointerdown', down);
    root.removeEventListener('wheel', wheel);
  };
}

/** Leaving Map Keybinds closes the editor. */
export function leaveEditor() {
  closeEditor();
}

/** For tests: the keys being edited. */
export function editorKeys() {
  return ed.keys;
}

export { defaultLayout };
