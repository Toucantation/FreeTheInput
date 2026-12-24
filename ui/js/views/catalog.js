// @ts-check
// Browse mice: every mouse FreeTheInput has a drawing for, what can be
// changed on it, and which ones are connected. A mouse FreeTheInput doesn't
// recognize can be told which model it is.

import { REPO } from '../dialogs.js';
import { esc, icon } from '../ui.js';
import { allModels, drawingButtons, drawingLabel, drawingSvg, isGeneral, markButtons, modelFor, pickKey, placeLabels, slotId, whenLoaded } from '../mouseart.js';

/** @typedef {import('../mouseart.js').MouseModel} MouseModel */
/** @typedef {import('../model.js').Device} Device */
/** @typedef {import('../main.js').Ctx} Ctx */

const state = { search: '' };

/** Room for a (short) label on each side of the drawing, in pixels. */
const LABELS = 146;

/** Drawings in the list that are keyboards. */
const KEYBOARDS = new Set(['logitech-g-pro-keyboard.svg', 'logitech-g513.svg', 'logitech-g815.svg']);

/**
 * Logitech mice with built-in profiles FreeTheInput can take over (HID++
 * 2.0), so every button can be changed. The connected mouse itself says for
 * sure (supportsButtons).
 */
const EVERY_BUTTON = /^logitech g ?(102|203|302|303|305|402|403|502|603|604|703|705|900|903|pro)\b/i;

/** The buttons any mouse sends Windows the same way. */
const STANDARD = /** @type {Record<string, string>} */ ({
  left: 'Left button',
  right: 'Right button',
  middle: 'Wheel click',
  side_back: 'Side button – back',
  side_front: 'Side button – front',
});

/** @param {string} name */
function brand(name) {
  return /^mars gaming/i.test(name) ? 'Mars Gaming' : /^sn tech/i.test(name) ? 'SN Tech' : name.split(' ')[0];
}

/**
 * The mice to list, by brand and name.
 * @returns {MouseModel[] | undefined}
 */
function models() {
  const all = allModels();
  return all && all
    .filter((m) => !KEYBOARDS.has(m.file))
    .sort((a, b) => brand(a.name).localeCompare(brand(b.name)) || a.name.localeCompare(b.name, 'en', { numeric: true }));
}

/**
 * The connected mice, each with the model it is (if known).
 * @param {Ctx} ctx
 */
function connected(ctx) {
  return ctx.devices
    .filter((d) => d.kind === 'mouse' && !d.simulated)
    .map((device) => ({ device, found: modelFor(device, ctx.store.settings.mouseModels) }));
}

/**
 * Whether every button of a mouse can be changed: what the connected mouse
 * says, else what's known of the model.
 * @param {MouseModel} m
 * @param {Device | undefined} device
 */
function everyButton(m, device) {
  return device ? device.supportsButtons : EVERY_BUTTON.test(m.name);
}

/**
 * @param {MouseModel} m
 * @param {Device | undefined} device
 */
function supportBadge(m, device) {
  return everyButton(m, device) ? '<span class="badge soft">Every button</span>' : '<span class="badge grey">Basic buttons</span>';
}

/**
 * @param {MouseModel} m
 * @param {string} search
 */
function matches(m, search) {
  const flat = (/** @type {string} */ s) => s.toLowerCase().replace(/[^a-z0-9:]+/g, ' ').trim();
  // The drawing's file name too: "G102/G103" is drawn as the G102 and G203.
  const name = `${flat(m.name)}${isGeneral(m.file) ? '' : ` ${flat(m.file.replace('.svg', ''))}`}`;
  return flat(search).split(' ').every((w) => name.includes(w) || name.replace(/ /g, '').includes(w) || m.usbIds.some((id) => id.startsWith(w) && w.length >= 4));
}

/**
 * The picked mouse: its drawing, each button named with whether it can be
 * changed.
 * @param {Ctx} ctx
 * @param {MouseModel} m
 * @param {ReturnType<typeof connected>} mice
 */
function details(ctx, m, mice) {
  const here = mice.filter((x) => x.found && x.found.model === m);
  const device = here.length ? here[0].device : undefined;
  const all = everyButton(m, device);
  const svg = drawingSvg(m.file);
  const labels = svg
    ? drawingButtons(svg)
      .map((n) => {
        const id = slotId(n);
        const label = STANDARD[id] || (all && device && (device.buttons.find((b) => b.id === id) || { label: '' }).label) || (all ? id.toUpperCase() : drawingLabel(svg, n));
        const can = id === 'left' ? "Can't be reassigned" : all || STANDARD[id] ? 'Can be changed' : 'Not supported yet';
        return `<span class="mouse-label${can === 'Not supported yet' ? ' missing' : ''}" data-n="${n}" title="${esc(label)}: ${can}" hidden><span class="n">${esc(label)}</span><span class="sr-only">: ${can}</span></span>`;
      })
      .join('')
    : '';
  const active = encodeURIComponent(ctx.store.activeProfileId);
  const notes = [
    all
      ? 'Every button can be changed while this mouse is connected by cable or its receiver, along with its DPI.'
      : 'The right button, wheel click and standard side buttons can be changed (Windows), like on any mouse. Buttons shown faded need FreeTheInput to support this mouse.',
    isGeneral(m.file) ? "This is a general drawing with matching buttons, not this mouse's exact shape." : '',
    svg && !labels ? "This drawing doesn't name the buttons yet." : '',
  ].filter(Boolean);
  // Mice nobody knows the model of can be told it's this one.
  const unknown = mice.filter((x) => !x.found || (x.found.picked && x.found.model !== m));
  const actions = [
    ...here.map((x) => `<a class="btn small primary" href="#/profile/${active}/keybinds?device=mouse&id=${encodeURIComponent(x.device.id)}">Change its buttons</a>`),
    ...here.filter((x) => x.found && x.found.picked).map((x) => `<button type="button" class="btn small" data-action="forget" data-value="${esc(pickKey(x.device))}">This isn't my mouse</button>`),
    ...unknown.map((x) => `<button type="button" class="btn small" data-action="pick" data-value="${esc(pickKey(x.device))}">${unknown.length > 1 || here.length ? `“${esc(x.device.name)}” is this mouse` : 'This is my mouse'}</button>`),
  ].join('');
  return `
    <section class="card" aria-labelledby="model-h">
      <div class="card-head">
        <h2 id="model-h">${esc(m.name)}</h2>
        <span class="row wrap gap-8">${here.length ? '<span class="badge">Connected</span>' : ''}${supportBadge(m, device)}</span>
      </div>
      ${svg ? `<div class="mouse-art view-only">${svg}${labels}</div>` : `<div class="empty">${svg === '' ? "Couldn't load this drawing." : 'Loading…'}</div>`}
      ${notes.map((n) => `<p class="muted small" style="margin:0">${n}</p>`).join('')}
      ${actions ? `<div class="row wrap gap-8">${actions}</div>` : ''}
    </section>`;
}

/**
 * Moves labels apart where a drawing shown this small has their lines closer
 * together than a label is high.
 * @param {HTMLElement} root
 */
function spaceLabels(root) {
  const all = /** @type {HTMLElement[]} */ ([...root.querySelectorAll('.mouse-label:not([hidden])')]);
  for (const left of [true, false]) {
    const side = all
      .filter((e) => e.classList.contains('to-left') === left)
      .map((e) => ({ e, y: parseFloat(e.style.top), h: e.offsetHeight + 2 }))
      .sort((a, b) => a.y - b.y);
    // A few passes of pushing neighbours apart, each half the way.
    for (let pass = 0; pass < 60; pass += 1) {
      let moved = false;
      for (let i = 1; i < side.length; i += 1) {
        const gap = side[i].y - side[i - 1].y;
        if (gap < side[i].h - 0.1) {
          const by = (side[i].h - gap) / 2;
          side[i - 1].y -= by;
          side[i].y += by;
          moved = true;
        }
      }
      if (!moved) break;
    }
    for (const s of side) s.e.style.top = `${Math.round(s.y)}px`;
  }
}

/** @type {import('../main.js').View} */
export const catalogView = {
  nav: 'devices',

  render(ctx) {
    const all = models();
    const mice = connected(ctx);
    const here = new Map(mice.filter((x) => x.found).map((x) => [/** @type {NonNullable<typeof x.found>} */ (x.found).model, x.device]));
    const shown = (all || []).filter((m) => matches(m, state.search));
    // The one asked for, else the connected one, else the first listed.
    const asked = ctx.query.get('mouse');
    const current = shown.find((m) => m.name === asked) || shown.find((m) => here.has(m)) || shown[0];

    const row = (/** @type {MouseModel} */ m) => `
      <a class="option" href="#/mice?mouse=${encodeURIComponent(m.name)}" ${m === current ? 'aria-current="true"' : ''}>
        <span class="grow"><span class="title">${esc(m.name)}</span><span class="sub">${here.has(m) ? '<b class="on">Connected</b> · ' : ''}${everyButton(m, here.get(m)) ? 'Every button' : 'Basic buttons'}</span></span>
      </a>`;
    const groups = new Map();
    for (const m of shown) {
      const g = here.has(m) ? 'Connected now' : brand(m.name);
      groups.set(g, [...(groups.get(g) || []), m]);
    }
    const order = [...groups.keys()].sort((a, b) => Number(b === 'Connected now') - Number(a === 'Connected now'));
    const list = order.map((g) => `<div class="stack gap-8" role="group" aria-label="${esc(g)}"><span class="eyebrow">${esc(g)}</span>${groups.get(g).map(row).join('')}</div>`).join('');
    const ask = `${REPO}/issues/new?template=device-report.yml&title=${encodeURIComponent(`Mouse not in the list${state.search.trim() ? `: ${state.search.trim()}` : ''}`)}`;
    const unknown = mice.filter((x) => !x.found);

    return `
      <section class="stack gap-20" aria-labelledby="mice-h">
        <div class="row wrap gap-16">
          <a class="btn small" href="#/devices">${icon('back', 18)} Devices</a>
          <h1 id="mice-h">Browse mice</h1>
          ${all ? `<span class="muted" role="status">${shown.length === all.length ? `${all.length} mice` : `${shown.length} of ${all.length} mice`}</span>` : ''}
        </div>
        ${unknown.length ? `<div class="notice">${unknown.map((x) => `<b>${esc(x.device.name)}</b>`).join(' and ')} ${unknown.length > 1 ? "are connected but aren't in the list" : "is connected but isn't in the list"}. If you find ${unknown.length > 1 ? 'them' : 'it'} below, choose <b>This is my mouse</b> to use its drawing.</div>` : ''}
        <div class="catalog">
          <div class="stack gap-12 catalog-side">
            <input id="mice-search" class="input" type="search" data-input="search" value="${esc(state.search)}" placeholder="Search, e.g. Naga" aria-label="Search mice" autocomplete="off" spellcheck="false">
            <nav class="catalog-list" data-keep-scroll aria-label="Mice">${all ? list || '<p class="muted" style="margin:0">No mouse matches.</p>' : '<p class="muted">Loading…</p>'}</nav>
            <a class="btn small" data-external href="${esc(ask)}">My mouse isn't here</a>
          </div>
          ${current ? details(ctx, current, mice) : `<div class="empty">${all ? 'Any mouse still works: its right button, wheel click and side buttons can be changed, even if it isn\'t in the list.' : 'Loading…'}</div>`}
        </div>
      </section>`;
  },

  mount(root, ctx) {
    // The list and drawings load in the background: show them once they have.
    whenLoaded(() => ctx.rerender());
    const lay = () => {
      placeLabels(root, LABELS);
      spaceLabels(root);
      const missing = [...root.querySelectorAll('.mouse-label.missing')].map((e) => Number(/** @type {HTMLElement} */ (e).dataset.n));
      markButtons(root, null, [], missing);
    };
    lay();
    window.addEventListener('resize', lay);
    return () => {
      window.removeEventListener('resize', lay);
      whenLoaded(() => {});
    };
  },

  leave() {
    state.search = '';
  },

  actions: {
    search(el, ctx) {
      state.search = /** @type {HTMLInputElement} */ (el).value;
      ctx.rerender();
    },
    async pick(el, ctx) {
      const h = document.getElementById('model-h');
      const key = el.dataset.value;
      if (!h || !h.textContent || !key) return;
      ctx.store.settings.mouseModels = { ...(ctx.store.settings.mouseModels || {}), [key]: h.textContent };
      await ctx.commit();
    },
    async forget(el, ctx) {
      const picks = { ...(ctx.store.settings.mouseModels || {}) };
      delete picks[el.dataset.value || ''];
      ctx.store.settings.mouseModels = picks;
      await ctx.commit();
    },
  },
};
