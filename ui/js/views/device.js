// @ts-check
// A device's own page (clicking its card): its picture and how to change
// it, its buttons or keys, details, and hiding or forgetting it. Nothing
// here changes what buttons do: that's the profile's (shortcuts at the
// top). Add mouse/keyboard/controller ends here, as steps 2 and 3.

import { CONTROLLER_BUTTONS, DEFAULT_MOUSE_BUTTONS, deviceKey, isBasic, recognizedSummary } from '../model.js';
import { batteryBadge, controllerSvg, esc, icon } from '../ui.js';
import { OWN, drawingButtons, drawingFor, drawingLabel, drawingSvg, isGeneral, markButtons, modelFor, pickKey, placeLabels, slotId, whenLoaded } from '../mouseart.js';
import { layoutKeys } from '../keyboard-layout.js';
import { deviceArt, deviceStatus, shortcuts } from './devices.js';
import { isFound, notMyMouse, status as lookupStatus } from '../autodraw.js';

/** @typedef {import('../model.js').Device} Device */
/** @typedef {import('../main.js').Ctx} Ctx */

/**
 * The steps of adding a device, the one being done marked.
 * @param {number} at  1, 2 or 3
 */
export function addSteps(at) {
  const steps = ['Find it', 'Its picture', 'Its buttons'];
  return `<ol class="add-steps" aria-label="Steps">${steps
    .map((s, i) => `<li${i + 1 === at ? ' aria-current="step"' : i + 1 < at ? ' class="done"' : ''}><span>${i + 1 < at ? icon('check', 14) : i + 1}</span>${s}</li>`)
    .join('')}</ol>`;
}

/**
 * The buttons FreeTheInput knows on a mouse (as Map Keybinds lists them).
 * @param {Device} d
 */
function mouseButtons(d) {
  return d.buttons.length ? d.buttons : isBasic(d) ? DEFAULT_MOUSE_BUTTONS.filter((b) => b.id !== 'dpi') : DEFAULT_MOUSE_BUTTONS;
}

/**
 * Where a mouse's drawing comes from, for people.
 * @param {Ctx} ctx
 * @param {Device} d
 * @param {string} file
 */
function drawingSource(ctx, d, file) {
  if (file.startsWith(OWN)) return 'The drawing you made of this mouse.';
  if (isFound(file)) return 'FreeTheInput found a photo of this mouse online and drew it.';
  if (lookupStatus.get(pickKey(d)) === 'finding') return `Finding a picture of your ${esc(d.name)}…`;
  const found = modelFor(d, ctx.store.settings.mouseModels);
  if (found && found.picked) return `The drawing of the <b>${esc(found.model.name)}</b>, which you chose.`;
  if (found && !isGeneral(file)) return `The drawing of the <b>${esc(found.model.name)}</b>.`;
  return "There's no drawing of this mouse yet, so this is a general one.";
}

/**
 * The picture card: the drawing and the ways to change it.
 * @param {Ctx} ctx
 * @param {Device} d
 * @param {string} back  This page's address, to come back to.
 * @param {boolean} setup
 */
function pictureCard(ctx, d, back, setup) {
  const p = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId) || ctx.store.profiles[0];
  const title = setup ? '2. Its picture' : 'Picture';
  if (d.kind === 'mouse') {
    const file = drawingFor(d, ctx.store.settings.mouseModels);
    const svg = file ? drawingSvg(file) : undefined;
    const ids = mouseButtons(d).map((b) => b.id);
    const labels = svg
      ? drawingButtons(svg)
          .map((n) => {
            const b = mouseButtons(d).find((x) => x.id === slotId(n, ids));
            return `<span class="mouse-label${b ? '' : ' missing'}" data-n="${n}" hidden><span class="n">${esc(b ? b.label : drawingLabel(svg, n))}</span></span>`;
          })
          .join('')
      : '';
    const found = modelFor(d, ctx.store.settings.mouseModels);
    const own = !!file && file.startsWith(OWN);
    const sketch = `#/sketch?mouse=${encodeURIComponent(d.id)}&back=${encodeURIComponent(back)}`;
    return `
      <section class="card" aria-labelledby="pic-h">
        <div class="card-head"><h2 id="pic-h">${title}</h2></div>
        ${svg ? `<div class="mouse-art view-only">${svg}${labels}</div>` : '<div class="empty">Loading…</div>'}
        <p class="muted small" style="margin:0">${file ? drawingSource(ctx, d, file) : ''}</p>
        <div class="row wrap gap-8">
          <a class="btn small ${file && isGeneral(file) ? 'primary' : ''}" href="${sketch}">${own ? 'Make it again' : 'Make your own from a photo'}</a>
          <a class="btn small" href="#/mice">${found && found.picked ? 'Choose another model' : 'Choose its model from the list'}</a>
          ${own ? `<button type="button" class="btn small" data-action="device-forget-drawing" data-value="${esc(pickKey(d))}">Go back to the usual drawing</button>` : ''}
          ${isFound(file) ? `<button type="button" class="btn small" data-action="device-not-mine" data-value="${esc(d.id)}">This isn't my mouse</button>` : ''}
          ${found && found.picked && !own ? `<button type="button" class="btn small" data-action="device-forget-model" data-value="${esc(pickKey(d))}">Forget the chosen model</button>` : ''}
        </div>
      </section>`;
  }
  if (d.kind === 'keyboard') {
    const s = ctx.store.settings;
    const layout = (s.keyboardLayouts && s.keyboardLayouts[d.id]) || (d.source === 'logitech' ? s.keyboardLayout : null);
    return `
      <section class="card" aria-labelledby="pic-h">
        <div class="card-head"><h2 id="pic-h">${title}</h2></div>
        <div class="device-art device-art-big">${deviceArt(ctx, d, p)}</div>
        <p class="muted small" style="margin:0">${layout ? 'Its layout: the keys as they sit on this keyboard.' : "No layout yet: pick its size (full, TKL, 75%…), then move or resize any key that's different."}</p>
        <div class="row wrap gap-8">
          <a class="btn small ${layout ? '' : 'primary'}" href="#/profile/${encodeURIComponent(p.id)}/keybinds?device=keyboard&id=${encodeURIComponent(d.id)}&edit=layout">${layout ? 'Edit its layout' : 'Pick its layout'}</a>
        </div>
      </section>`;
  }
  return `
    <section class="card" aria-labelledby="pic-h">
      <div class="card-head"><h2 id="pic-h">${title}</h2></div>
      <div class="device-art device-art-big">${controllerSvg({ width: 260 })}</div>
      <p class="muted small" style="margin:0">Controllers are shown with the Xbox layout: FreeTheInput reads them as Xbox controllers (XInput), as most games do.</p>
    </section>`;
}

/**
 * The buttons or keys card: what FreeTheInput knows on the device.
 * @param {Ctx} ctx
 * @param {Device} d
 * @param {string} back
 * @param {boolean} setup
 */
function buttonsCard(ctx, d, back, setup) {
  const title = setup ? '3. Its buttons' : d.kind === 'keyboard' ? 'Keys' : 'Buttons';
  const p = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId) || ctx.store.profiles[0];
  if (d.kind === 'mouse') {
    const buttons = mouseButtons(d);
    const file = drawingFor(d, ctx.store.settings.mouseModels);
    const svg = file ? drawingSvg(file) : undefined;
    const ids = buttons.map((b) => b.id);
    const onDrawing = new Set(svg ? drawingButtons(svg).map((n) => slotId(n, ids)) : []);
    const missing = buttons.filter((b) => !onDrawing.has(b.id));
    const rows = buttons
      .map((b) => `<li><span>${esc(b.label)}</span><span class="${onDrawing.has(b.id) ? 'on' : 'muted'}">${onDrawing.has(b.id) ? 'On the picture' : 'Not on the picture'}</span></li>`)
      .join('');
    return `
      <section class="card" aria-labelledby="btn-h">
        <div class="card-head"><h2 id="btn-h">${title}</h2><span class="muted small">${buttons.length} buttons</span></div>
        <p class="muted small" style="margin:0">${isBasic(d)
          ? 'FreeTheInput knows this mouse\'s standard buttons, which work on any mouse (Windows): left, right, wheel click and the two side buttons. More need FreeTheInput to support this mouse.'
          : 'The buttons this mouse tells FreeTheInput about.'}</p>
        <ul class="device-list">${rows}</ul>
        ${missing.length && svg ? `<p class="small" style="margin:0">${missing.length === 1 ? 'One button isn\'t' : `${missing.length} buttons aren't`} on the picture. <a href="#/sketch?mouse=${encodeURIComponent(d.id)}&back=${encodeURIComponent(back)}">Make your own drawing</a> to place ${missing.length === 1 ? 'it' : 'them'}: press each one and click where it is.</p>` : ''}
      </section>`;
  }
  if (d.kind === 'keyboard') {
    const s = ctx.store.settings;
    const layout = (s.keyboardLayouts && s.keyboardLayouts[d.id]) || (d.source === 'logitech' ? s.keyboardLayout : null);
    const keys = layout ? layoutKeys(layout, d.gkeys || 0, d.extraKeys || []) : [];
    const extra = (d.extraKeys || []).map((k) => esc(k.label)).join(', ');
    return `
      <section class="card" aria-labelledby="btn-h">
        <div class="card-head"><h2 id="btn-h">${title}</h2></div>
        <ul class="device-list">
          <li><span>Keys in its layout</span><span>${layout ? keys.length : 'No layout yet'}</span></li>
          ${d.gkeys ? `<li><span>G-keys</span><span>${d.gkeys}</span></li>` : ''}
          ${extra ? `<li><span>Extra keys</span><span>${extra}</span></li>` : ''}
        </ul>
        <p class="muted small" style="margin:0">Any key can be changed in Map Keybinds. A key missing from the picture, or in the wrong place: <b>Edit its layout</b>, then add, move or resize keys.${d.gkeys ? ' G-keys that do nothing need setting up once: <b>Set up G-keys</b> in Map Keybinds.' : ''}</p>
        <div class="row wrap gap-8">
          <a class="btn small" href="#/profile/${encodeURIComponent(p.id)}/keybinds?device=keyboard&id=${encodeURIComponent(d.id)}&edit=layout">${layout ? 'Edit its layout' : 'Pick its layout'}</a>
        </div>
      </section>`;
  }
  return `
    <section class="card" aria-labelledby="btn-h">
      <div class="card-head"><h2 id="btn-h">${title}</h2><span class="muted small">${CONTROLLER_BUTTONS.length} buttons</span></div>
      <div class="row wrap gap-8">${CONTROLLER_BUTTONS.map((b) => `<span class="chip">${esc(b.label)}</span>`).join('')}</div>
      <p class="muted small" style="margin:0">Every Xbox-style controller has these. Each can do something as well as what it does in the game.</p>
    </section>`;
}

/**
 * The details card.
 * @param {Device} d
 */
function detailsCard(d) {
  const how = d.source === 'manual' ? 'Added by hand'
    : d.connection === 'wireless receiver' ? 'Wireless receiver'
      : d.connection === 'bluetooth' ? 'Bluetooth' : d.connection === 'usb' ? 'USB' : d.connection || '—';
  const found = { logitech: 'Directly (Logitech HID++)', hid: 'As any mouse or keyboard', demo: 'Simulated', manual: 'Added by hand' }[d.source] || d.source;
  const can = [d.supportsDpi && 'DPI', d.supportsButtons && 'every button', d.supportsMacros && 'macros on the device', d.gkeys && 'G-keys'].filter(Boolean).join(', ');
  const b = d.battery;
  const row = (/** @type {string} */ k, /** @type {string} */ v) => `<li><span>${k}</span><span>${v}</span></li>`;
  return `
    <section class="card" aria-labelledby="det-h">
      <div class="card-head"><h2 id="det-h">Details</h2></div>
      <ul class="device-list">
        ${row('Name', esc(d.name))}
        ${row('Connection', esc(how))}
        ${b && b.percent !== null ? row('Battery', `${b.percent}%${b.charging ? ' · charging' : b.full ? ' · full' : ''}`) : ''}
        ${d.usbId ? row('USB id', `<code>${esc(d.usbId)}</code>`) : ''}
        ${d.vendor && d.source !== 'manual' ? row('Made by', esc(d.vendor)) : ''}
        ${row('Found', esc(found))}
        ${recognizedSummary(d) ? row('In device lists', esc(recognizedSummary(d))) : ''}
        ${d.maxDpi ? row('DPI', `${(d.minDpi || 100).toLocaleString('en-US')}–${d.maxDpi.toLocaleString('en-US')}`) : ''}
        ${row('FreeTheInput can change', can ? esc(can) : d.kind === 'controller' ? 'what each button does as well' : 'its standard buttons')}
      </ul>
    </section>`;
}

/** @type {import('../main.js').View} */
export const deviceView = {
  nav: 'devices',

  render(ctx) {
    const d = ctx.devices.find((x) => x.id === ctx.params.device);
    const setup = ctx.query.get('setup') === '1';
    const head = (/** @type {string} */ title, /** @type {string} */ more = '') => `
      <div class="row wrap gap-16">
        <a class="btn small" href="#/devices">${icon('back', 18)} Devices</a>
        <h1 id="device-h">${title}</h1>
        ${more}
      </div>`;
    if (!d) {
      return `<section class="stack gap-20" aria-labelledby="device-h">${head('Device')}<div class="empty">This device isn't connected right now. Plug it in (or wake it), then click Refresh on the Devices page.</div></section>`;
    }
    const active = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId) || ctx.store.profiles[0];
    const back = `#/device/${encodeURIComponent(d.id)}${setup ? '?setup=1' : ''}`;
    const hidden = (ctx.store.settings.hiddenDevices || []).includes(deviceKey(d));
    const kind = d.kind === 'mouse' ? 'Mouse' : d.kind === 'keyboard' ? 'Keyboard' : 'Controller';

    return `
      <section class="stack gap-20" aria-labelledby="device-h">
        ${head(esc(d.name), batteryBadge(d.battery))}
        ${setup ? addSteps(2) : ''}
        <div class="row wrap gap-16" style="align-items:center">
          <span class="eyebrow">${kind}</span>
          <span class="status"><span class="dot${d.asleep ? ' asleep' : ''}"></span>${deviceStatus(d)}</span>
        </div>
        ${setup ? '' : `<div class="card" style="padding:16px 20px">${shortcuts(d, active, `#/profile/${encodeURIComponent(active.id)}`, `/device/${encodeURIComponent(d.id)}`).replace('device-shortcuts', 'device-shortcuts flat')}</div>`}
        <div class="device-page">
          ${pictureCard(ctx, d, back, setup)}
          <div class="stack gap-20">
            ${buttonsCard(ctx, d, back, setup)}
            ${setup ? '' : detailsCard(d)}
            ${setup ? '' : `
            <section class="card" aria-labelledby="hide-h">
              <div class="card-head"><h2 id="hide-h">${d.source === 'manual' ? 'Forget' : 'Hide'}</h2></div>
              <p class="muted small" style="margin:0">${d.source === 'manual'
                ? "You added this device by hand. Forgetting it takes it off the Devices page; what its buttons do in your profiles stays."
                : hidden ? 'Hidden from the Devices page. It still works as usual.' : "Hide it from the Devices page if you don't use it. It still works as usual."}</p>
              <div class="row gap-8">${d.source === 'manual'
                ? `<button type="button" class="btn small danger" data-action="device-forget" data-value="${esc(d.id)}">${icon('trash', 16)} Forget this device</button>`
                : `<button type="button" class="btn small" data-action="device-hide" data-value="${esc(deviceKey(d))}">${hidden ? 'Show it on the Devices page' : 'Hide from the Devices page'}</button>`}</div>
            </section>`}
          </div>
        </div>
        ${setup ? `<div class="row gap-12"><a class="btn primary" href="#/devices">Done</a><span class="muted small" style="align-self:center">You can change any of this later on this device's page (click its card).</span></div>` : ''}
      </section>`;
  },

  mount(root, ctx) {
    whenLoaded(() => ctx.rerender());
    const lay = () => {
      placeLabels(root, 150);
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

  actions: {
    async 'device-forget-drawing'(el, ctx) {
      const own = { ...(ctx.store.settings.mouseDrawings || {}) };
      delete own[el.dataset.value || ''];
      ctx.store.settings.mouseDrawings = own;
      await ctx.commit();
    },
    async 'device-not-mine'(el, ctx) {
      const d = ctx.devices.find((x) => x.id === el.dataset.value);
      if (d) await notMyMouse(ctx, d);
    },
    async 'device-forget-model'(el, ctx) {
      const picks = { ...(ctx.store.settings.mouseModels || {}) };
      delete picks[el.dataset.value || ''];
      ctx.store.settings.mouseModels = picks;
      await ctx.commit();
    },
    async 'device-hide'(el, ctx) {
      const key = el.dataset.value || '';
      const list = ctx.store.settings.hiddenDevices || [];
      ctx.store.settings.hiddenDevices = list.includes(key) ? list.filter((k) => k !== key) : [...list, key];
      await ctx.commit();
    },
    async 'device-forget'(el, ctx) {
      const id = el.dataset.value || '';
      ctx.store.settings.manualDevices = (ctx.store.settings.manualDevices || []).filter((m) => m.id !== id);
      const own = { ...(ctx.store.settings.mouseDrawings || {}) };
      delete own[id];
      ctx.store.settings.mouseDrawings = own;
      await ctx.commit();
      await ctx.rescan();
      ctx.go('#/devices');
    },
  },
};
