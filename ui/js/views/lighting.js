// @ts-check
// Manage Lighting: effect, color, brightness and speed for each device.

import { EFFECTS, SWATCHES } from '../model.js';
import { esc, keyboardSvg, mouseSvg, pageHeader, profileNav, rememberDevice, segmented, toggle } from '../ui.js';

/** @typedef {import('../model.js').Lighting} Lighting */

const RAINBOW = ['#FF3B5C', '#FFB020', '#C6F432', '#2EE6D6', '#3B82F6', '#A78BFA'];

/** @param {import('../main.js').Ctx} ctx */
function target(ctx) {
  const q = ctx.query.get('device');
  const t = q === 'mouse' || q === 'keyboard' ? q : 'both';
  rememberDevice(t);
  return t;
}

/**
 * The lighting settings being edited. "Both" shows the mouse's and writes to both.
 * @param {import('../main.js').Ctx} ctx
 * @returns {Lighting[]}
 */
function targets(ctx) {
  const p = /** @type {import('../model.js').Profile} */ (ctx.profile());
  const t = target(ctx);
  if (t === 'mouse') return [p.mouse.lighting];
  if (t === 'keyboard') return [p.keyboard.lighting];
  return [p.mouse.lighting, p.keyboard.lighting];
}

/**
 * @param {Lighting['effect']} effect
 * @param {string} color
 */
function previewSegments(effect, color) {
  /** @type {[string, number][]} */
  let segs;
  if (effect === 'spectrum') segs = RAINBOW.map((c) => [c, 1]);
  else if (effect === 'breathing') segs = [0.25, 0.5, 1, 1, 0.5, 0.25].map((o) => [color, o]);
  else if (effect === 'reactive') segs = [0.15, 0.15, 1, 0.15, 0.15, 0.15].map((o) => [color, o]);
  else if (effect === 'cycle') segs = [color, color, '#2EE6D6', '#2EE6D6', '#A78BFA', '#A78BFA'].map((c) => [c, 1]);
  else if (effect === 'off') segs = Array.from({ length: 6 }, () => ['#2A3140', 1]);
  else segs = Array.from({ length: 6 }, () => [color, 1]);
  return segs.map(([c, o]) => `<span style="background:${c};opacity:${o}"></span>`).join('');
}

/**
 * @param {Lighting} l
 * @param {boolean} on
 */
function ledFor(l, on) {
  if (!on || l.effect === 'off') return { led: '#3A4152', glow: 'transparent' };
  const led = l.effect === 'spectrum' ? '#2EE6D6' : l.color;
  const alpha = Math.round((l.brightness / 100) * 140).toString(16).padStart(2, '0');
  return { led, glow: `${led}${alpha}` };
}

/** @type {import('../main.js').View} */
export const lightingView = {
  nav: 'devices',

  render(ctx) {
    const p = /** @type {import('../model.js').Profile} */ (ctx.profile());
    const base = `#/profile/${encodeURIComponent(p.id)}`;
    const t = target(ctx);
    const l = targets(ctx)[0];
    const mouseOn = t !== 'keyboard';
    const kbOn = t !== 'mouse';
    const m = ledFor(mouseOn ? l : p.mouse.lighting, true);
    const k = ledFor(kbOn ? l : p.keyboard.lighting, true);
    const dimMouse = !mouseOn;
    const dimKb = !kbOn;
    const moving = l.effect !== 'static' && l.effect !== 'off';
    const custom = !SWATCHES.some((s) => s.hex.toLowerCase() === l.color.toLowerCase());

    const effects = EFFECTS.filter((e) => !e.fans).map(
      (e) => `
      <button type="button" class="fx" role="radio" aria-checked="${e.id === l.effect}" data-action="effect" data-value="${e.id}">
        <span class="fx-bar" aria-hidden="true">${previewSegments(e.id, l.color)}</span>${e.label}
      </button>`,
    ).join('');

    const swatches = SWATCHES.map(
      (s) =>
        `<button type="button" class="swatch" role="radio" aria-checked="${s.hex.toLowerCase() === l.color.toLowerCase()}" aria-label="${s.name}" data-action="color" data-value="${s.hex}"><span style="background:${s.hex}"></span></button>`,
    ).join('');

    return `
      ${pageHeader({
        back: base,
        backLabel: 'Back to Edit Profile',
        eyebrow: `Edit Profile (${p.name})`,
        title: 'Manage Lighting',
        nav: profileNav(base, 'lighting'),
        right: segmented({
          action: 'target',
          value: t,
          label: 'Apply to',
          options: [{ value: 'mouse', label: 'Mouse' }, { value: 'keyboard', label: 'Keyboard' }, { value: 'both', label: 'Both' }],
        }),
      })}

      ${ctx.store.activeProfileId === p.id ? '' : `<div class="notice row wrap gap-12 between"><span>“${esc(p.name)}” isn't the active profile, so these changes won't show on your devices until you make it active.</span><button type="button" class="btn small" data-action="activate">Make active</button></div>`}

      <section class="preview" aria-label="Preview">
        <span style="filter:drop-shadow(0 0 22px ${m.glow});opacity:${dimMouse ? 0.45 : 1}">${mouseSvg({ led: m.led, width: 110, stroke: dimMouse ? '#3A4152' : m.led })}</span>
        <span style="filter:drop-shadow(0 0 22px ${k.glow});opacity:${dimKb ? 0.45 : 1}">${keyboardSvg({ width: 420, keyFill: k.led, frame: dimKb ? '#3A4152' : k.led, keyOpacity: Math.max(0.3, (kbOn ? l : p.keyboard.lighting).brightness / 100) })}</span>
      </section>

      <div class="grid-2">
        <section class="card" aria-labelledby="fx-h">
          <h2 id="fx-h">Effect</h2>
          <div class="fx-grid" role="radiogroup" aria-labelledby="fx-h">${effects}</div>
        </section>

        <section class="card" aria-labelledby="col-h">
          <div class="row between">
            <h2 id="col-h">Color</h2>
            <span class="chip row gap-8"><span style="width:14px;height:14px;border-radius:4px;background:${esc(l.color)}"></span>${esc(l.color.toUpperCase())}</span>
          </div>
          <div class="swatches" role="radiogroup" aria-labelledby="col-h">
            ${swatches}
            <label class="swatch" title="Pick any color" style="position:relative;${custom ? 'border-color:#fff' : ''}">
              <span class="sr-only">Custom color</span>
              <input type="color" value="${esc(l.color)}" data-change="custom-color" style="width:34px;height:34px;border-style:${custom ? 'solid' : 'dashed'}">
            </label>
          </div>
          <div class="slider-row">
            <label class="label" for="bright">Brightness</label>
            <input id="bright" type="range" min="0" max="100" value="${l.brightness}" data-input="preview" data-change="brightness" data-out="bright-out">
            <output id="bright-out">${l.brightness}%</output>
          </div>
          <div class="slider-row" style="opacity:${moving ? 1 : 0.45}">
            <label class="label" for="speed">Speed</label>
            <input id="speed" type="range" min="0" max="100" value="${l.speed}" data-input="preview" data-change="speed" data-out="speed-out" ${moving ? '' : 'disabled'}>
            <output id="speed-out">${l.speed}%</output>
          </div>
          ${l.effect === 'reactive'
            ? '<p class="muted small">Reactive: every key glows softly, and each key you press lights up and sends a ripple across the keyboard; Speed sets how fast the ripple spreads and fades. Works on keyboards with per-key lighting such as the G915 X (Windows). Other devices show a steady color.</p>'
            : ''}
          <div class="setting-row" style="padding-top:14px;border-top:1px solid var(--line)">
            <span class="label" id="sleep-l">Turn lights off when the computer sleeps</span>
            ${toggle({ action: 'sleep', checked: l.offWhenSleeping, labelledBy: 'sleep-l' })}
          </div>
        </section>
      </div>

      <div class="footer-bar">
        <span class="status"><span class="dot"></span>${t === 'both' ? 'Editing mouse and keyboard together' : `Editing the ${t} only`}</span>
      </div>`;
  },

  actions: {
    async activate(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      ctx.store.activeProfileId = p.id;
      await ctx.commit();
    },
    target(el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      ctx.go(`#/profile/${encodeURIComponent(p.id)}/lighting?device=${el.dataset.value}`);
    },
    preview(el) {
      const out = el.dataset.out ? document.getElementById(el.dataset.out) : null;
      if (out) out.textContent = `${/** @type {HTMLInputElement} */ (el).value}%`;
    },
    async effect(el, ctx) {
      const v = /** @type {Lighting['effect']} */ (el.dataset.value);
      if (!EFFECTS.some((e) => e.id === v)) return;
      targets(ctx).forEach((l) => {
        l.effect = v;
      });
      await ctx.commit();
    },
    async color(el, ctx) {
      const v = el.dataset.value || '#C6F432';
      targets(ctx).forEach((l) => {
        l.color = v;
      });
      await ctx.commit();
    },
    async 'custom-color'(el, ctx) {
      const v = /** @type {HTMLInputElement} */ (el).value.toUpperCase();
      targets(ctx).forEach((l) => {
        l.color = v;
      });
      await ctx.commit();
    },
    async brightness(el, ctx) {
      const v = Number(/** @type {HTMLInputElement} */ (el).value);
      targets(ctx).forEach((l) => {
        l.brightness = v;
      });
      await ctx.commit();
    },
    async speed(el, ctx) {
      const v = Number(/** @type {HTMLInputElement} */ (el).value);
      targets(ctx).forEach((l) => {
        l.speed = v;
      });
      await ctx.commit();
    },
    async sleep(_el, ctx) {
      const next = !targets(ctx)[0].offWhenSleeping;
      targets(ctx).forEach((l) => {
        l.offWhenSleeping = next;
      });
      await ctx.commit();
    },
  },
};
