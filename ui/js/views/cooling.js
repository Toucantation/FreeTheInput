// @ts-check
// Fans (route #/cooling): Corsair Commanders (fan controllers), their fans and
// temperature sensors. FreeTheInput doesn't run their lighting.
//
// Read the first time the page opens, then only with Refresh: reading a
// Commander that's running on its own makes its lights blink for a moment,
// so it isn't read on a timer (until FreeTheInput runs the fans itself).

import * as api from '../api.js';
import { defaultGpuCurve, gpuCurvePercent, normalizeGpuCurve } from '../model.js';
import { esc, toggle } from '../ui.js';

/** The lowest fan speed that can be set (corsair::MIN_PERCENT). */
const MIN_PERCENT = 25;
const PRESETS = [
  { label: 'Quiet', value: 35 },
  { label: 'Balanced', value: 50 },
  { label: 'Performance', value: 75 },
  { label: 'Full', value: 100 },
];

/**
 * Whether FreeTheInput runs the Commanders (fan speeds, live readings).
 * @param {import('../main.js').Ctx} ctx
 */
function running(ctx) {
  return ctx.store.settings.corsairControl === true;
}

/**
 * The "run the fans from FreeTheInput" card.
 * @param {import('../main.js').Ctx} ctx
 */
function controlCards(ctx) {
  const on = running(ctx);
  return `
      <section class="card stack gap-12" aria-labelledby="run-h">
        <div class="row between gap-16">
          <div class="stack gap-4">
            <h2 id="run-h" style="font-size:20px">Run the fans from FreeTheInput</h2>
            <span class="muted small" style="max-width:720px">While FreeTheInput is open it runs your Commander Core XTs: their fan speeds (a profile's fixed speed, following the graphics card's temperature, or the controller's own settings) and live readings. When FreeTheInput closes, they go back to their own settings. FreeTheInput sends no lighting, so while it runs them the fans' lights may stay dark or still; leave this off to keep the Commander's own lighting (a profile's fixed fan speed is still written into the Commander).</span>
          </div>
          ${toggle({ action: 'run-fans', checked: on, labelledBy: 'run-h' })}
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
  const fans = c.fans.map((f) => `
          <div class="fan-tile ${f.connected ? '' : 'empty'}">
            <span class="eyebrow">Fan ${f.fan}</span>
            <b>${f.connected ? `${f.rpm.toLocaleString()} <small>RPM</small>` : 'Empty'}</b>
          </div>`).join('');
  const temps = c.temps.map((t, i) => `
          <div class="fan-tile ${t === null ? 'empty' : ''}">
            <span class="eyebrow">Sensor ${i + 1}</span>
            <b>${t === null ? 'Not plugged in' : `${t.toFixed(1)} <small>°C</small>`}</b>
          </div>`).join('');
  return `
      <article class="card cooling-card" aria-label="${esc(title)}">
        <div class="row between gap-12" style="align-items:flex-start">
          <div class="stack gap-4">
            <span class="eyebrow">Fan controller</span>
            <h3>${esc(title)}</h3>
          </div>
          ${c.firmware ? `<span class="muted small">Firmware ${esc(c.firmware)}</span>` : ''}
        </div>
        ${c.error ? `<div class="notice">${esc(c.error)}</div>` : `
        ${c.pumpRpm !== null ? `<div class="fan-tiles"><div class="fan-tile"><span class="eyebrow">Pump</span><b>${c.pumpRpm.toLocaleString()} <small>RPM</small></b></div></div>` : ''}
        <div class="fan-tiles">${fans}</div>
        <div class="fan-tiles">${temps}</div>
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
          <h1 id="cooling-h">Fans</h1>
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
    async 'fan-percent'(el, ctx) {
      await setPercent(ctx, el.dataset.key, Number(/** @type {HTMLInputElement} */ (el).value));
    },
  },
};
