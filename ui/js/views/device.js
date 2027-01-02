// @ts-check
// A device's own page (clicking its card): its picture and how to change
// it, its buttons or keys, details, and hiding or forgetting it. Nothing
// here changes what buttons do: that's the profile's (shortcuts at the
// top). Add mouse/keyboard/controller ends here, as steps 2 and 3.

import { CONTROLLER_BUTTONS, DEFAULT_MOUSE_BUTTONS, deviceKey, isBasic, recognizedSummary } from '../model.js';
import { bar, batteryBadge, esc, icon } from '../ui.js';
import { OWN, drawingButtons, drawingFor, drawingLabel, drawingSvg, isGeneral, markButtons, modelFor, pickKey, placeLabels, slotId, whenLoaded } from '../mouseart.js';
import { layoutKeys } from '../keyboard-layout.js';
import { deviceArt, deviceStatus, shortcuts } from './devices.js';
import { isFound, promptOf, serviceState, sketchStatus, whyGeneral } from '../autodraw.js';
import { canLayOut, plateOn, plated, platesOf } from '../plates.js';
import { GENERAL, controllerArt, controllerChoices, controllerDrawing, controllerModel } from '../controllers.js';
import { showLookupNotice, showPrompt } from '../sketchprompt.js';

/** @typedef {import('../model.js').Device} Device */
/** @typedef {import('../main.js').Ctx} Ctx */

/** The controller whose drawings to choose from are shown, by device id. */
let choosing = '';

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
  if (isFound(file)) return `A sketch made from a photo found online. ${esc(sketchStatus(ctx, d))}`;
  if (sketchStatus(ctx, d)) return esc(sketchStatus(ctx, d));
  const found = modelFor(d, ctx.store.settings.mouseModels);
  if (found && found.picked) return `The drawing of the <b>${esc(found.model.name)}</b>, which you chose.`;
  if (found && !isGeneral(file)) return `The drawing of the <b>${esc(found.model.name)}</b>.`;
  return esc(whyGeneral(ctx, d)) || "There's no drawing of this mouse yet, so this is a general one.";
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
    const svg = file ? plated(drawingSvg(file), d, ctx.store.settings) : undefined;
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
    return `
      <section class="card" aria-labelledby="pic-h">
        <div class="card-head"><h2 id="pic-h">${title}</h2></div>
        ${svg ? `<div class="mouse-art view-only">${svg}${labels}</div>` : '<div class="empty">Loading…</div>'}
        <p class="muted small" style="margin:0">${file ? drawingSource(ctx, d, file) : ''}</p>
        <div class="bar-list">
          ${file && isGeneral(file) && !d.simulated && serviceState(ctx) === 'notice' ? bar({ action: 'device-lookup', icon: 'image', kind: 'primary', title: 'Find its picture online', sub: 'Shows what is sent first, and you choose' }) : ''}
          ${bar({ href: '#/mice', icon: 'search', title: found && found.picked ? 'Choose another model' : 'Choose its model from the list', sub: 'Pick this mouse from FreeTheInput\'s list to use its drawing' })}
          ${svg && canLayOut(svg) && platesOf(d).length ? bar({ action: 'device-plate', value: d.id, icon: 'swap', tile: plateOn(ctx.store.settings, d) === null ? '?' : String(plateOn(ctx.store.settings, d)), title: 'Change its side plate', sub: plateOn(ctx.store.settings, d) === null ? "Say which one is on, so the picture matches" : `The ${plateOn(ctx.store.settings, d)}-button plate is on` }) : ''}
          ${own ? bar({ action: 'device-forget-drawing', value: pickKey(d), icon: 'refresh', title: 'Go back to the usual drawing', sub: 'Stop using the drawing you made' }) : ''}
          ${isFound(file) && promptOf(ctx, d) ? bar({ action: 'device-wrong', value: d.id, icon: 'close', title: "Something's wrong", sub: 'Send this sketch to FreeTheInput for review' }) : ''}
          ${found && found.picked && !own ? bar({ action: 'device-forget-model', value: pickKey(d), icon: 'trash', title: 'Forget the chosen model', sub: 'Back to the drawing FreeTheInput picks by itself' }) : ''}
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
        <div class="bar-list">
          ${bar({ href: `#/profile/${encodeURIComponent(p.id)}/keybinds?device=keyboard&id=${encodeURIComponent(d.id)}&edit=layout`, icon: 'edit', kind: layout ? undefined : 'primary', title: layout ? 'Edit its layout' : 'Pick its layout', sub: layout ? 'Move, resize, add or remove keys' : 'Full, TKL, 75%… then fix any keys that are different' })}
        </div>
      </section>`;
  }
  const s = ctx.store.settings;
  const { model, picked } = controllerModel(s, d);
  const open = choosing === d.id;
  return `
    <section class="card" aria-labelledby="pic-h">
      <div class="card-head"><h2 id="pic-h">${title}</h2></div>
      <div class="device-art device-art-big pad-art">${controllerArt(s, d, { width: 320 })}${model && model.back ? `<figure>${controllerDrawing(model.back, { width: 320 })}<figcaption class="muted small">The back</figcaption></figure>` : ''}</div>
      <p class="muted small" style="margin:0">${model
        ? `The drawing of the <b>${esc(model.name)}</b>${/controller/i.test(model.name) ? '' : ' controller'}${picked ? ', which you chose' : ''}.`
        : picked ? 'The general picture, which you chose.' : "There's no drawing of this controller yet, so this is a general one."}${model && model.id === 'xbox-one' && !picked ? ' Windows gives several Xbox controllers this name: if yours is another one, choose it below.' : ''}${model && model.backNote ? ` ${esc(model.backNote)}` : ''}</p>
      <div class="bar-list">
        ${bar({ action: 'pad-choose', value: d.id, icon: 'search', title: open ? 'Close the list' : 'Choose its drawing', sub: open ? 'Keep the picture as it is' : 'If this isn\'t your controller' })}
        ${picked ? bar({ action: 'pad-forget', value: deviceKey(d), icon: 'refresh', title: 'Forget the choice', sub: 'Back to the picture FreeTheInput picks by itself' }) : ''}
      </div>
      ${open ? controllerChoices(s, d) : ''}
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
    const svg = file ? plated(drawingSvg(file), d, ctx.store.settings) : undefined;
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

      </section>`;
  }
  return `
    <section class="card" aria-labelledby="btn-h">
      <div class="card-head"><h2 id="btn-h">${title}</h2><span class="muted small">${CONTROLLER_BUTTONS.length} buttons</span></div>
      <div class="row wrap gap-8">${CONTROLLER_BUTTONS.map((b) => `<span class="chip">${esc(b.label)}</span>`).join('')}</div>
      <p class="muted small" style="margin:0">Every Xbox-style controller has these. Each can do something as well as what it does in the game. FreeTheInput reads controllers as most games do (XInput): a PlayStation or Switch controller needs Steam Input or DS4Windows to act as an Xbox one.</p>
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
              <div class="bar-list">${d.source === 'manual'
                ? bar({ action: 'device-forget', value: d.id, icon: 'trash', kind: 'danger', title: 'Forget this device', sub: 'Take it off the Devices page' })
                : bar({ action: 'device-hide', value: deviceKey(d), icon: 'eye', title: hidden ? 'Show it on the Devices page' : 'Hide from the Devices page', sub: 'It keeps working either way' })}</div>
            </section>`}
          </div>
        </div>
        ${setup ? `<div class="bar-list" style="max-width:420px">${bar({ href: '#/devices', icon: 'check', kind: 'primary', title: 'Done', sub: 'Change any of this later on this device\'s page' })}</div>` : ''}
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
    'device-lookup'(_el, ctx) {
      showLookupNotice(ctx, () => ctx.rescan());
    },
    'device-plate'(el, ctx) {
      const d = ctx.devices.find((x) => x.id === el.dataset.value);
      if (d) showPrompt(ctx, { key: pickKey(d), device: d, svg: '', sketch: null, votes: 0, made: false, plateOnly: true });
    },
    'device-wrong'(el, ctx) {
      const d = ctx.devices.find((x) => x.id === el.dataset.value);
      const item = d && promptOf(ctx, d);
      if (item) showPrompt(ctx, item, true);
    },
    async 'device-forget-model'(el, ctx) {
      const picks = { ...(ctx.store.settings.mouseModels || {}) };
      delete picks[el.dataset.value || ''];
      ctx.store.settings.mouseModels = picks;
      await ctx.commit();
    },
    'pad-choose'(el, ctx) {
      const id = el.dataset.value || '';
      choosing = choosing === id ? '' : id;
      ctx.rerender();
    },
    async 'pad-model'(el, ctx) {
      const d = ctx.devices.find((x) => x.id === el.dataset.device);
      if (!d) return;
      const picks = { ...(ctx.store.settings.controllerModels || {}) };
      picks[deviceKey(d)] = el.dataset.value || GENERAL;
      ctx.store.settings.controllerModels = picks;
      choosing = '';
      await ctx.commit();
    },
    async 'pad-forget'(el, ctx) {
      const picks = { ...(ctx.store.settings.controllerModels || {}) };
      delete picks[el.dataset.value || ''];
      ctx.store.settings.controllerModels = picks;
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
