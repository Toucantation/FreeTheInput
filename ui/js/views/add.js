// @ts-check
// Add mouse / keyboard / controller, step 1: find the device among the
// connected ones, or add it by hand when it isn't found. Steps 2 (its
// picture) and 3 (its buttons) are on the device's page.

import { esc, icon, toast } from '../ui.js';
import { addSteps } from './device.js';
import { deviceStatus } from './devices.js';
import { shortName } from '../model.js';

/** @typedef {'mouse' | 'keyboard' | 'controller'} Kind */

/** What's typed in the "add it by hand" box. */
const state = { name: '', looking: false };

const WORDS = /** @type {Record<Kind, {one: string, plug: string, hand: string}>} */ ({
  mouse: {
    one: 'mouse',
    plug: 'Plug it in, or turn it on (a wireless mouse: plug in its receiver and move the mouse).',
    hand: "Its standard buttons can still be changed: right, wheel click and the two side buttons work like on any mouse. Next you can give it a picture from a photo and place its buttons.",
  },
  keyboard: {
    one: 'keyboard',
    plug: 'Plug it in, or turn it on (a wireless keyboard: plug in its receiver and press a key).',
    hand: 'Any key can still be changed, like on any keyboard. Next you pick its layout (full, TKL, 75%…) and fix any keys that are different.',
  },
  controller: {
    one: 'controller',
    plug: 'Plug it in, or connect it (Bluetooth or its receiver), and press a button on it.',
    hand: "FreeTheInput reads Xbox-style controllers (XInput), as most games do. If yours isn't found, it may need Steam Input or DS4Windows to act as one (PlayStation and Switch controllers).",
  },
});

/** @type {import('../main.js').View} */
export const addView = {
  nav: 'devices',

  render(ctx) {
    const kind = /** @type {Kind} */ (['mouse', 'keyboard', 'controller'].includes(ctx.params.kind) ? ctx.params.kind : 'mouse');
    const w = WORDS[kind];
    const found = ctx.devices.filter((d) => d.kind === kind && !d.simulated);
    const rows = found
      .map((d) => `
        <div class="option">
          <span class="grow"><span class="title">${esc(shortName(d.name))}</span><span class="sub">${esc(deviceStatus(d))}</span></span>
          <a class="btn small primary" href="#/device/${encodeURIComponent(d.id)}?setup=1">This one</a>
        </div>`)
      .join('');
    return `
      <section class="stack gap-20" aria-labelledby="add-h" style="max-width:760px">
        <div class="row wrap gap-16">
          <a class="btn small" href="#/devices">${icon('back', 18)} Devices</a>
          <h1 id="add-h">Add a ${w.one}</h1>
        </div>
        ${addSteps(1)}
        <section class="card stack gap-12" aria-labelledby="find-h">
          <div class="card-head"><h2 id="find-h">1. Find it</h2><button type="button" class="btn small" data-action="add-look" ${state.looking ? 'disabled' : ''}>${state.looking ? 'Looking…' : 'Look again'}</button></div>
          <p class="muted small" style="margin:0">${esc(w.plug)} FreeTheInput finds it by itself.</p>
          ${found.length
            ? `<span class="eyebrow">Found</span><div class="stack gap-8">${rows}</div>`
            : `<div class="empty">No ${w.one} found yet.</div>`}
        </section>
        <section class="card stack gap-12" aria-labelledby="hand-h">
          <div class="card-head"><h2 id="hand-h">Not found? Add it by hand</h2></div>
          <p class="muted small" style="margin:0">${esc(w.hand)}</p>
          <div class="row wrap gap-8" style="align-items:flex-end">
            <label class="field" style="flex:1;min-width:220px"><span class="label">Its name</span>
              <input id="add-name" class="input" maxlength="80" value="${esc(state.name)}" data-input="add-name" placeholder="e.g. ${kind === 'mouse' ? 'Razer Viper V3 Pro' : kind === 'keyboard' ? 'Keychron K8' : '8BitDo Ultimate'}" autocomplete="off" spellcheck="false">
            </label>
            <button type="button" class="btn" data-action="add-hand" data-value="${kind}">Add</button>
          </div>
        </section>
      </section>`;
  },

  leave() {
    state.name = '';
    state.looking = false;
  },

  actions: {
    'add-name'(el) {
      state.name = /** @type {HTMLInputElement} */ (el).value;
    },
    async 'add-look'(_el, ctx) {
      state.looking = true;
      ctx.rerender();
      await ctx.rescan(true);
      state.looking = false;
      ctx.rerender();
    },
    async 'add-hand'(el, ctx) {
      const name = state.name.trim();
      if (!name) {
        toast('Type its name first.', 'error');
        document.getElementById('add-name')?.focus();
        return;
      }
      const kind = /** @type {Kind} */ (el.dataset.value);
      const id = `manual-${Date.now().toString(36)}`;
      ctx.store.settings.manualDevices = [...(ctx.store.settings.manualDevices || []), { id, kind, name }];
      state.name = '';
      await ctx.commit();
      await ctx.rescan();
      ctx.go(`#/device/${encodeURIComponent(id)}?setup=1`);
    },
  },
};
