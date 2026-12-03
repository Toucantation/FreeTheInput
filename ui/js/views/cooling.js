// @ts-check
// Fans & Lighting (route #/cooling): Corsair Commanders (fan and RGB controllers), their fans,
// temperature sensors and lighting ports.
//
// Read the first time the page opens, then only with Refresh: reading a
// Commander that's running its own lighting makes the lights blink for a
// moment, so it isn't read on a timer (until FreeTheInput runs the fan
// lighting itself).

import * as api from '../api.js';
import { EFFECTS, MAX_COLORS, SWATCHES, defaultGpuCurve, defaultLighting, gpuCurvePercent, normalizeGpuCurve } from '../model.js';
import { esc, toggle } from '../ui.js';

/** The lowest fan speed that can be set (corsair::MIN_PERCENT). */
const MIN_PERCENT = 25;
const PRESETS = [
  { label: 'Quiet', value: 35 },
  { label: 'Balanced', value: 50 },
  { label: 'Performance', value: 75 },
  { label: 'Full', value: 100 },
];

/** Effects for fans (no Reactive: fans have no keys). */
const FAN_EFFECTS = EFFECTS.filter((e) => !e.keys);

/** Effects that combine several colors. */
const MULTI = ['swirl', 'alternate'];

/** Ready-made color combinations. */
const COMBOS = [
  { name: 'Police', effect: 'swirl', colors: ['#FF0000', '#0000FF'] },
  { name: 'Fire', effect: 'swirl', colors: ['#FF2000', '#FF8C00', '#FFD000'] },
  { name: 'Ocean', effect: 'swirl', colors: ['#0040FF', '#00C8FF', '#00FFA0'] },
  { name: 'Candy', effect: 'swirl', colors: ['#FF3BC8', '#A78BFA', '#2EE6D6'] },
];

/**
 * Every color of a lighting, the main one first.
 * @param {import('../model.js').Lighting} l
 */
function allColors(l) {
  return [l.color, ...(l.colors || [])];
}

/**
 * The active profile's fan lighting (added if missing).
 * @param {import('../main.js').Ctx} ctx
 */
function fanLighting(ctx) {
  const p = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId) || ctx.store.profiles[0];
  if (!p.fanLighting) p.fanLighting = defaultLighting();
  return { profile: p, l: p.fanLighting };
}

/**
 * Whether FreeTheInput runs the Commanders (live readings, its lighting).
 * @param {import('../main.js').Ctx} ctx
 */
function running(ctx) {
  return ctx.store.settings.corsairControl === true;
}

/**
 * The "run the fans from FreeTheInput" card, and the fan lighting while on.
 * @param {import('../main.js').Ctx} ctx
 */
function controlCards(ctx) {
  const on = running(ctx);
  const head = `
      <section class="card stack gap-12" aria-labelledby="run-h">
        <div class="row between gap-16">
          <div class="stack gap-4">
            <h2 id="run-h" style="font-size:20px">Run the fans from FreeTheInput</h2>
            <span class="muted small" style="max-width:720px">While FreeTheInput is open it runs your Commander Core XTs: their fan lighting (below, per profile), their fan speeds (a profile's fixed speed, following the graphics card's temperature, or the controller's own settings) and live readings, with no blinking. When FreeTheInput closes, they go back to their own lighting and fan settings. Switching this on or off makes the lights blink once.</span>
          </div>
          ${toggle({ action: 'run-fans', checked: on, labelledBy: 'run-h' })}
        </div>
      </section>`;
  if (!on) return head;
  const { profile, l } = fanLighting(ctx);
  const moving = l.effect !== 'static' && l.effect !== 'off';
  const custom = !SWATCHES.some((sw) => sw.hex.toLowerCase() === l.color.toLowerCase());
  const multi = MULTI.includes(l.effect);
  const colors = allColors(l);
  const colorsRow = multi ? `
        <div class="stack gap-8">
          <span class="label" id="fan-colors-l">Colors</span>
          <div class="row wrap gap-8" aria-labelledby="fan-colors-l">
            ${colors.map((c, i) => `
            <span class="color-chip">
              <input type="color" value="${esc(c)}" aria-label="Color ${i + 1}" data-change="fan-multi-color" data-index="${i}">
              ${colors.length > 1 ? `<button type="button" class="btn small" aria-label="Remove color ${i + 1}" data-action="fan-remove-color" data-index="${i}">×</button>` : ''}
            </span>`).join('')}
            ${colors.length < MAX_COLORS ? '<button type="button" class="btn small" data-action="fan-add-color">+ Add color</button>' : ''}
          </div>
          <div class="row wrap gap-8">
            <span class="muted small" style="align-self:center">Ready-made:</span>
            ${COMBOS.map((c, i) => `<button type="button" class="btn small" data-action="fan-combo" data-index="${i}"><span class="combo-dots">${c.colors.map((x) => `<i style="background:${x}"></i>`).join('')}</span>${esc(c.name)}</button>`).join('')}
          </div>
          <span class="muted small">${l.effect === 'swirl' ? 'Swirl: the colors go round each fan, blending into each other.' : 'Alternate: each fan switches between the colors, its neighbours out of step.'}</span>
        </div>` : '';
  const effects = FAN_EFFECTS.map((e) => `
          <button type="button" class="btn small ${e.id === l.effect ? 'primary' : ''}" role="radio" aria-checked="${e.id === l.effect}" data-action="fan-effect" data-value="${e.id}">${esc(e.label)}</button>`).join('');
  const swatches = SWATCHES.map((sw) => `
          <button type="button" class="swatch" role="radio" aria-checked="${sw.hex.toLowerCase() === l.color.toLowerCase()}" aria-label="${sw.name}" data-action="fan-color" data-value="${sw.hex}"><span style="background:${sw.hex}"></span></button>`).join('');
  return `${head}
      <section class="card stack gap-16" aria-labelledby="fanlight-h">
        <div class="stack gap-4">
          <h2 id="fanlight-h" style="font-size:20px">Fan lighting in the ${esc(profile.name)} profile</h2>
          <span class="muted small">Every fan on your Commanders. Each profile has its own.</span>
        </div>
        <div class="row wrap gap-8" role="radiogroup" aria-labelledby="fanlight-h">${effects}</div>
        ${colorsRow}
        <div class="swatches" role="radiogroup" aria-label="Fan color" style="${multi ? 'display:none;' : ''}opacity:${l.effect === 'spectrum' || l.effect === 'cycle' || l.effect === 'off' ? 0.45 : 1}">
          ${swatches}
          <label class="swatch" title="Pick any color" style="position:relative;${custom ? 'border-color:#fff' : ''}">
            <span class="sr-only">Custom color</span>
            <input type="color" value="${esc(l.color)}" data-change="fan-custom-color" style="width:34px;height:34px;border-style:${custom ? 'solid' : 'dashed'}">
          </label>
        </div>
        <div class="slider-row" style="max-width:520px">
          <label class="label" for="fan-bright">Brightness</label>
          <input id="fan-bright" type="range" min="0" max="100" value="${l.brightness}" data-input="fan-live" data-change="fan-brightness" data-out="fan-bright-out" data-unit="%">
          <output id="fan-bright-out">${l.brightness}%</output>
        </div>
        <div class="slider-row" style="max-width:520px;opacity:${moving ? 1 : 0.45}">
          <label class="label" for="fan-speed-fx">Speed</label>
          <input id="fan-speed-fx" type="range" min="0" max="100" value="${l.speed}" data-input="fan-live" data-change="fan-fx-speed" data-out="fan-fx-out" data-unit="%" ${moving ? '' : 'disabled'}>
          <output id="fan-fx-out">${l.speed}%</output>
        </div>
      </section>`;
}

/** The last readings. */
const cooling = {
  /** @type {import('../api.js').Commander[]} */
  list: [],
  /** The graphics card's temperature, or why it can't be read. */
  /** @type {{name: string, celsius: number} | null} */
  gpu: null,
  gpuError: '',
  /** When they were read (ms), 0 = not yet. */
  readAt: 0,
  reading: false,
};

/**
 * Reads the Commanders and redraws.
 * @param {import('../main.js').Ctx} ctx
 * @param {boolean} force
 * @param {boolean} [quiet]  a regular update: no "Reading…" in between
 */
async function read(ctx, force, quiet = false) {
  if (cooling.reading) return;
  cooling.reading = true;
  if (!quiet) ctx.rerender();
  try {
    cooling.list = await api.coolingStatus(force);
  } catch {
    cooling.list = [];
  }
  // The graphics card only matters when a controller follows it.
  if (followsGpu(ctx)) {
    try {
      cooling.gpu = await api.gpuStatus();
      cooling.gpuError = '';
    } catch (e) {
      cooling.gpu = null;
      cooling.gpuError = String(e);
    }
  }
  cooling.readAt = Date.now();
  cooling.reading = false;
  // Redrawing the page while a color picker or slider is in use would close
  // it: the new readings are shown with the next redraw instead.
  if (!busy()) ctx.rerender();
}

/** Whether a color picker, slider or number box on the page is in use. */
function busy() {
  const a = document.activeElement;
  return a instanceof HTMLInputElement && ['color', 'range', 'number'].includes(a.type);
}

/**
 * What an RGB port is for: on a Commander with a pump, port 0 is the
 * pump's; without one (Core XT), port 0 is the separate LED port. The
 * others are the fans' lighting, fan n on port n.
 * @param {import('../api.js').Commander} c
 * @param {number} port
 */
function rgbPortName(c, port) {
  if (port === 0) return c.pumpRpm !== null ? 'Pump lighting' : 'LED port';
  return `Fan ${port} lighting`;
}

/**
 * The active profile.
 * @param {import('../main.js').Ctx} ctx
 */
function activeProfile(ctx) {
  return ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId) || ctx.store.profiles[0];
}

/**
 * Whether any controller in the active profile follows the graphics card.
 * @param {import('../main.js').Ctx} ctx
 */
function followsGpu(ctx) {
  const p = activeProfile(ctx);
  return Boolean(p && p.fansFollowGpu && p.fansFollowGpu.length);
}

/**
 * The active profile's graphics card fan curve (added if missing).
 * @param {import('../model.js').Profile} p
 */
function gpuCurve(p) {
  if (!p.gpuCurve) p.gpuCurve = defaultGpuCurve();
  return p.gpuCurve;
}

/**
 * How a Commander's fan speed is set in a profile.
 * @param {import('../model.js').Profile} profile
 * @param {string} key
 * @returns {'own'|'fixed'|'gpu'}
 */
function fanMode(profile, key) {
  if (profile.fansFollowGpu && profile.fansFollowGpu.includes(key)) return 'gpu';
  return profile.fans && typeof profile.fans[key] === 'number' ? 'fixed' : 'own';
}

/**
 * What the graphics card is at now, and the speed it gives.
 * @param {import('../model.js').Profile} profile
 */
function gpuNow(profile) {
  if (cooling.gpu) {
    return `${esc(cooling.gpu.name)} at <b>${Math.round(cooling.gpu.celsius)}&nbsp;°C</b> → fans at <b>${gpuCurvePercent(gpuCurve(profile), cooling.gpu.celsius)}&nbsp;%</b>`;
  }
  if (cooling.gpuError) return `Can't read the graphics card: ${esc(cooling.gpuError)} Until it can be read, these fans keep the controller's own settings.`;
  return 'Reading the graphics card…';
}

/**
 * The fan speed control for one Commander, saved in the active profile.
 * @param {import('../api.js').Commander} c
 * @param {import('../model.js').Profile} profile
 * @param {number} n  card number, for unique ids
 * @param {boolean} live  FreeTheInput runs the fans
 */
function speedControl(c, profile, n, live) {
  if (!c.key) return '';
  const mode = fanMode(profile, c.key);
  const set = profile.fans ? profile.fans[c.key] : undefined;
  const value = typeof set === 'number' ? set : 50;
  const modes = [
    { value: 'own', label: "Controller's own" },
    { value: 'fixed', label: 'Fixed speed' },
    { value: 'gpu', label: 'Follow the GPU' },
  ];
  const seg = `<div class="seg" style="align-self:flex-start" role="radiogroup" aria-labelledby="fan-l-${n}">${modes.map((m) => `<button type="button" role="radio" aria-checked="${m.value === mode}" data-action="fan-mode" data-key="${esc(c.key)}" data-value="${m.value}">${m.label}</button>`).join('')}</div>`;
  let body = '';
  if (mode === 'own') {
    body = '<span class="muted small">The controller keeps its own fan settings in this profile.</span>';
  } else if (mode === 'fixed') {
    body = `
          <span class="muted small">All fans on this controller run at ${value} % while this profile is active.</span>
          <div class="row wrap gap-8">
            ${PRESETS.map((p) => `<button type="button" class="btn small ${p.value === value ? 'primary' : ''}" data-action="fan-preset" data-key="${esc(c.key)}" data-value="${p.value}">${p.label} ${p.value} %</button>`).join('')}
          </div>
          <div class="slider-row">
            <input id="fan-range-${n}" type="range" min="${MIN_PERCENT}" max="100" step="5" value="${value}" aria-label="Fan speed in percent"
              data-input="fan-live" data-change="fan-percent" data-key="${esc(c.key)}" data-out="fan-out-${n}">
            <b id="fan-out-${n}" class="fan-percent">${value} %</b>
          </div>`;
  } else {
    body = live
      ? `<span class="muted small">The fans on this controller speed up as the graphics card heats up, along the curve above. ${gpuNow(profile)}</span>`
      : '<div class="notice">Following the GPU needs FreeTheInput running the fans: turn on <b>Run the fans from FreeTheInput</b> above. Until then this controller keeps its own settings.</div>';
  }
  return `
        <div class="stack gap-12 fan-speed">
          <span class="label" id="fan-l-${n}">Fan speed in the ${esc(profile.name)} profile</span>
          ${seg}
          ${body}
        </div>`;
}

/**
 * The graphics card fan curve of the active profile, while a controller
 * follows it: two points (quiet, full) with a straight line between.
 * @param {import('../main.js').Ctx} ctx
 */
function curveCard(ctx) {
  if (!running(ctx) || !followsGpu(ctx)) return '';
  const profile = activeProfile(ctx);
  const c = gpuCurve(profile);
  // A small drawing of the curve, 20–100 °C across, 0–100 % up.
  const W = 360;
  const H = 120;
  const x = (/** @type {number} */ t) => Math.round(((Math.min(100, Math.max(20, t)) - 20) / 80) * W);
  const y = (/** @type {number} */ p) => Math.round(H - (p / 100) * H);
  const line = `0,${y(c.quietPercent)} ${x(c.quietTemp)},${y(c.quietPercent)} ${x(c.fullTemp)},${y(c.fullPercent)} ${W},${y(c.fullPercent)}`;
  const dot = cooling.gpu
    ? `<circle cx="${x(cooling.gpu.celsius)}" cy="${y(gpuCurvePercent(c, cooling.gpu.celsius))}" r="6" fill="var(--accent, #C6F432)"></circle>`
    : '';
  /** @param {string} field @param {string} label @param {number} min @param {number} max @param {string} unit */
  const slider = (field, label, min, max, unit) => `
          <label class="stack gap-4" style="min-width:200px;flex:1">
            <span class="muted small">${label}</span>
            <span class="slider-row">
              <input type="range" min="${min}" max="${max}" step="1" value="${c[/** @type {keyof import('../model.js').GpuCurve} */ (field)]}" aria-label="${label}"
                data-input="fan-live" data-unit="${unit}" data-out="curve-${field}" data-change="gpu-curve" data-field="${field}">
              <b id="curve-${field}" class="fan-percent">${c[/** @type {keyof import('../model.js').GpuCurve} */ (field)]}${unit}</b>
            </span>
          </label>`;
  return `
      <section class="card stack gap-16" aria-labelledby="curve-h">
        <div class="stack gap-4">
          <h2 id="curve-h" style="font-size:20px">Following the GPU in the ${esc(profile.name)} profile</h2>
          <span class="muted small" style="max-width:720px">Fans that follow the GPU run at the quiet speed up to the quiet temperature, then rise in a straight line to the full speed at the full temperature. Small changes of a degree or two don't change them. ${gpuNow(profile)}</span>
        </div>
        <svg viewBox="-8 -8 ${W + 16} ${H + 16}" width="100%" style="max-width:${W + 16}px;height:auto" role="img"
          aria-label="Fan speed ${c.quietPercent} % up to ${c.quietTemp} °C, rising to ${c.fullPercent} % at ${c.fullTemp} °C">
          <rect x="0" y="0" width="${W}" height="${H}" fill="none" stroke="currentColor" stroke-opacity="0.15"></rect>
          <polyline points="${line}" fill="none" stroke="var(--accent, #C6F432)" stroke-width="3" stroke-linejoin="round"></polyline>
          ${dot}
        </svg>
        <div class="row wrap gap-16">
          ${slider('quietTemp', 'Quiet up to', 30, 90, ' °C')}
          ${slider('quietPercent', 'Quiet speed', MIN_PERCENT, 100, ' %')}
        </div>
        <div class="row wrap gap-16">
          ${slider('fullTemp', 'Full from', 35, 95, ' °C')}
          ${slider('fullPercent', 'Full speed', MIN_PERCENT, 100, ' %')}
        </div>
        <div><button type="button" class="btn small" data-action="gpu-curve-reset">Back to 30 % up to 50 °C, 100 % from 80 °C</button></div>
      </section>`;
}

/**
 * @param {import('../api.js').Commander} c
 * @param {string} title
 * @param {import('../model.js').Profile} profile
 * @param {number} n
 * @param {boolean} live  FreeTheInput runs the fans
 */
function card(c, title, profile, n, live) {
  const fans = c.fans.map((f) => {
    const leds = c.rgbPorts[f.fan];
    return `
          <div class="fan-tile ${f.connected ? '' : 'empty'}">
            <span class="eyebrow">Fan ${f.fan}</span>
            <b>${f.connected ? `${f.rpm.toLocaleString()} <small>RPM</small>` : 'Empty'}</b>
            ${leds ? `<span class="muted small">${leds} LEDs</span>` : ''}
          </div>`;
  }).join('');
  const temps = c.temps.map((t, i) => `
          <div class="fan-tile ${t === null ? 'empty' : ''}">
            <span class="eyebrow">Sensor ${i + 1}</span>
            <b>${t === null ? 'Not plugged in' : `${t.toFixed(1)} <small>°C</small>`}</b>
          </div>`).join('');
  // Lighting on ports that aren't a fan's (the LED port, or the pump).
  const fanPorts = new Set(c.fans.map((f) => f.fan));
  const other = c.rgbPorts
    .map((n, i) => (n === null || fanPorts.has(i) ? '' : `${rgbPortName(c, i)}: ${n} LEDs`))
    .filter(Boolean)
    .join(' · ');
  return `
      <article class="card cooling-card" aria-label="${esc(title)}">
        <div class="row between gap-12" style="align-items:flex-start">
          <div class="stack gap-4">
            <span class="eyebrow">Fan & RGB controller</span>
            <h3>${esc(title)}</h3>
          </div>
          ${c.firmware ? `<span class="muted small">Firmware ${esc(c.firmware)}</span>` : ''}
        </div>
        ${c.error ? `<div class="notice">${esc(c.error)}</div>` : `
        ${c.pumpRpm !== null ? `<div class="fan-tiles"><div class="fan-tile"><span class="eyebrow">Pump</span><b>${c.pumpRpm.toLocaleString()} <small>RPM</small></b></div></div>` : ''}
        <div class="fan-tiles">${fans}</div>
        <div class="fan-tiles">${temps}</div>
        ${other ? `<span class="muted small">${esc(other)}</span>` : ''}
        ${speedControl(c, profile, n, live)}`}
      </article>`;
}

/**
 * Saves a fan speed for a Commander in the active profile.
 * @param {import('../main.js').Ctx} ctx
 * @param {string | undefined} key
 * @param {number} percent
 */
async function setPercent(ctx, key, percent) {
  const p = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId);
  if (!key || !p || !Number.isFinite(percent)) return;
  p.fans = p.fans || {};
  p.fans[key] = Math.min(100, Math.max(MIN_PERCENT, Math.round(percent)));
  await ctx.commit();
}

/** @type {import('../main.js').View} */
export const coolingView = {
  nav: 'cooling',

  render(ctx) {
    const profile = ctx.store.profiles.find((p) => p.id === ctx.store.activeProfileId) || ctx.store.profiles[0];
    // Several of the same model are numbered: "Commander Core XT 1", "… 2".
    const count = /** @type {Record<string, number>} */ ({});
    cooling.list.forEach((c) => { count[c.name] = (count[c.name] || 0) + 1; });
    const seen = /** @type {Record<string, number>} */ ({});
    const cards = cooling.list.map((c, i) => {
      seen[c.name] = (seen[c.name] || 0) + 1;
      return card(c, `Corsair ${c.name}${count[c.name] > 1 ? ` ${seen[c.name]}` : ''}`, profile, i, running(ctx));
    }).join('');

    const when = cooling.readAt ? new Date(cooling.readAt).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit' }) : '';
    const empty = cooling.reading && !cooling.readAt
      ? '<div class="empty">Reading your fan controllers…</div>'
      : `<div class="empty">No Corsair Commander found. FreeTheInput reads the Commander Core, Core XT and ST over USB. Close iCUE first if it's running, then press Refresh.</div>`;

    return `
      <section class="stack gap-24" aria-labelledby="cooling-h">
        <div class="row wrap gap-16">
          <h1 id="cooling-h">Fans &amp; Lighting</h1>
          <button type="button" class="btn small" data-action="cooling-refresh" ${cooling.reading ? 'disabled' : ''}>${cooling.reading ? 'Reading…' : 'Refresh'}</button>
          ${when ? `<span class="muted">Read at ${esc(when)}</span>` : ''}
        </div>
        ${controlCards(ctx)}
        ${curveCard(ctx)}
        <p class="muted" style="max-width:760px;margin:0">${running(ctx)
          ? 'Fan speeds update every few seconds. Each profile sets the fan speed per controller: the controller\'s own settings, a fixed speed, or following the graphics card\'s temperature.'
          : "Each profile can set a fan speed per controller; it's written into the controller, which keeps it on its own, and a profile without one gives the controller its own settings back. Speeds are read the first time you open this page and when you press Refresh. Reading or changing a controller makes its lights blink for a moment, unless FreeTheInput runs the fans (above)."}</p>
        <div class="stack gap-16">${cards || empty}</div>
      </section>`;
  },

  // Read once, the first time the page is opened (so the controllers and
  // their switches show); after that only with Refresh, as each reading
  // makes the lights blink.
  mount(_root, ctx) {
    if (!cooling.readAt && !cooling.reading) read(ctx, false);
    // While FreeTheInput runs the Commanders, readings are live (nothing
    // blinks): shown every 2 seconds.
    if (!running(ctx)) return undefined;
    const timer = window.setInterval(() => {
      if (!cooling.reading && !busy()) read(ctx, false, true);
    }, 2000);
    return () => window.clearInterval(timer);
  },

  actions: {
    'cooling-refresh'(_el, ctx) {
      read(ctx, true);
    },
    async 'fan-mode'(el, ctx) {
      const key = el.dataset.key;
      const mode = el.dataset.value;
      const p = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId);
      if (!key || !p || !['own', 'fixed', 'gpu'].includes(mode || '')) return;
      p.fans = p.fans || {};
      p.fansFollowGpu = (p.fansFollowGpu || []).filter((k) => k !== key);
      if (mode === 'own') delete p.fans[key];
      if (mode === 'fixed' && typeof p.fans[key] !== 'number') p.fans[key] = 50;
      if (mode === 'gpu') {
        p.fansFollowGpu.push(key);
        gpuCurve(p);
      }
      await ctx.commit();
      if (mode === 'gpu') read(ctx, false, true);
    },
    async 'gpu-curve'(el, ctx) {
      const p = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId);
      const field = /** @type {keyof import('../model.js').GpuCurve} */ (el.dataset.field);
      if (!p || !['quietTemp', 'quietPercent', 'fullTemp', 'fullPercent'].includes(field)) return;
      const c = gpuCurve(p);
      c[field] = Number(/** @type {HTMLInputElement} */ (el).value);
      normalizeGpuCurve(c);
      await ctx.commit();
    },
    async 'gpu-curve-reset'(_el, ctx) {
      const p = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId);
      if (!p) return;
      p.gpuCurve = defaultGpuCurve();
      await ctx.commit();
    },
    async 'fan-preset'(el, ctx) {
      await setPercent(ctx, el.dataset.key, Number(el.dataset.value));
    },
    'fan-live'(el) {
      const out = el.dataset.out ? document.getElementById(el.dataset.out) : null;
      if (out) out.textContent = `${/** @type {HTMLInputElement} */ (el).value}${el.dataset.unit || ' %'}`;
    },
    async 'run-fans'(_el, ctx) {
      ctx.store.settings.corsairControl = !running(ctx);
      await ctx.commit();
      // The readings change source (live, or read on request).
      setTimeout(() => read(ctx, true), 1500);
    },
    async 'fan-effect'(el, ctx) {
      const v = /** @type {import('../model.js').Lighting['effect']} */ (el.dataset.value);
      if (!FAN_EFFECTS.some((e) => e.id === v)) return;
      const { l } = fanLighting(ctx);
      l.effect = v;
      // Combining effects start with two colors (red and blue the first time).
      if (MULTI.includes(v) && !(l.colors && l.colors.length)) {
        l.color = '#FF0000';
        l.colors = ['#0000FF'];
      }
      await ctx.commit();
    },
    async 'fan-color'(el, ctx) {
      fanLighting(ctx).l.color = el.dataset.value || '#C6F432';
      await ctx.commit();
    },
    async 'fan-custom-color'(el, ctx) {
      fanLighting(ctx).l.color = /** @type {HTMLInputElement} */ (el).value.toUpperCase();
      await ctx.commit();
    },
    async 'fan-multi-color'(el, ctx) {
      const { l } = fanLighting(ctx);
      const i = Number(el.dataset.index);
      const v = /** @type {HTMLInputElement} */ (el).value.toUpperCase();
      if (i === 0) l.color = v;
      else {
        l.colors = l.colors || [];
        l.colors[i - 1] = v;
      }
      await ctx.commit();
    },
    async 'fan-add-color'(_el, ctx) {
      const { l } = fanLighting(ctx);
      l.colors = l.colors || [];
      if (l.colors.length + 1 >= MAX_COLORS) return;
      const next = SWATCHES.find((sw) => !allColors(l).some((c) => c.toLowerCase() === sw.hex.toLowerCase()));
      l.colors.push(next ? next.hex : '#FFFFFF');
      await ctx.commit();
    },
    async 'fan-remove-color'(el, ctx) {
      const { l } = fanLighting(ctx);
      const all = allColors(l);
      const i = Number(el.dataset.index);
      if (all.length < 2 || !(i >= 0 && i < all.length)) return;
      all.splice(i, 1);
      l.color = all[0];
      l.colors = all.slice(1);
      await ctx.commit();
    },
    async 'fan-combo'(el, ctx) {
      const combo = COMBOS[Number(el.dataset.index)];
      if (!combo) return;
      const { l } = fanLighting(ctx);
      l.effect = /** @type {import('../model.js').Lighting['effect']} */ (combo.effect);
      l.color = combo.colors[0];
      l.colors = combo.colors.slice(1);
      await ctx.commit();
    },
    async 'fan-brightness'(el, ctx) {
      fanLighting(ctx).l.brightness = Number(/** @type {HTMLInputElement} */ (el).value);
      await ctx.commit();
    },
    async 'fan-fx-speed'(el, ctx) {
      fanLighting(ctx).l.speed = Number(/** @type {HTMLInputElement} */ (el).value);
      await ctx.commit();
    },
    async 'fan-percent'(el, ctx) {
      await setPercent(ctx, el.dataset.key, Number(/** @type {HTMLInputElement} */ (el).value));
    },
  },
};
