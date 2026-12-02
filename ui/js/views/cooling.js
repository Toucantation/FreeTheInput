// @ts-check
// Cooling: Corsair Commanders (fan and RGB controllers), their fans,
// temperature sensors and lighting ports.
//
// Read once when the page opens, and again with Refresh: reading a
// Commander that's running its own lighting makes the lights blink for a
// moment, so it isn't read on a timer (until FreeTheInput runs the fans
// and lighting itself).

import * as api from '../api.js';
import { esc, toggle } from '../ui.js';

/** The lowest fan speed that can be set (corsair::MIN_PERCENT). */
const MIN_PERCENT = 25;
const PRESETS = [
  { label: 'Quiet', value: 35 },
  { label: 'Balanced', value: 50 },
  { label: 'Performance', value: 75 },
  { label: 'Full', value: 100 },
];

/** The last readings. */
const cooling = {
  /** @type {import('../api.js').Commander[]} */
  list: [],
  /** When they were read (ms), 0 = not yet. */
  readAt: 0,
  reading: false,
  /** Whether the page is open (it's read once each time it's opened). */
  open: false,
};

/**
 * Reads the Commanders and redraws.
 * @param {import('../main.js').Ctx} ctx
 * @param {boolean} force
 */
async function read(ctx, force) {
  if (cooling.reading) return;
  cooling.reading = true;
  ctx.rerender();
  try {
    cooling.list = await api.coolingStatus(force);
  } catch {
    cooling.list = [];
  }
  cooling.readAt = Date.now();
  cooling.reading = false;
  ctx.rerender();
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
 * The fan speed control for one Commander, saved in the active profile.
 * @param {import('../api.js').Commander} c
 * @param {import('../model.js').Profile} profile
 * @param {number} n  card number, for unique ids
 */
function speedControl(c, profile, n) {
  if (!c.key) return '';
  const set = profile.fans ? profile.fans[c.key] : undefined;
  const on = typeof set === 'number';
  const value = on ? set : 50;
  return `
        <div class="stack gap-12 fan-speed">
          <div class="row between gap-12">
            <div class="stack gap-4">
              <span class="label" id="fan-l-${n}">Fan speed in the ${esc(profile.name)} profile</span>
              <span class="muted small">${on ? `All fans on this controller run at ${value} % while this profile is active.` : 'Off: the controller keeps its own fan settings in this profile.'}</span>
            </div>
            ${toggle({ action: 'fan-toggle', checked: on, labelledBy: `fan-l-${n}`, extra: `data-key="${esc(c.key)}"` })}
          </div>
          ${on ? `
          <div class="row wrap gap-8">
            ${PRESETS.map((p) => `<button type="button" class="btn small ${p.value === value ? 'primary' : ''}" data-action="fan-preset" data-key="${esc(c.key)}" data-value="${p.value}">${p.label} ${p.value} %</button>`).join('')}
          </div>
          <div class="slider-row">
            <input id="fan-range-${n}" type="range" min="${MIN_PERCENT}" max="100" step="5" value="${value}" aria-label="Fan speed in percent"
              data-input="fan-live" data-change="fan-percent" data-key="${esc(c.key)}" data-out="fan-out-${n}">
            <b id="fan-out-${n}" class="fan-percent">${value} %</b>
          </div>` : ''}
        </div>`;
}

/**
 * @param {import('../api.js').Commander} c
 * @param {string} title
 * @param {import('../model.js').Profile} profile
 * @param {number} n
 */
function card(c, title, profile, n) {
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
        ${speedControl(c, profile, n)}`}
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
      return card(c, `Corsair ${c.name}${count[c.name] > 1 ? ` ${seen[c.name]}` : ''}`, profile, i);
    }).join('');

    const when = cooling.readAt ? new Date(cooling.readAt).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit' }) : '';
    const empty = cooling.reading && !cooling.readAt
      ? '<div class="empty">Reading your fan controllers…</div>'
      : `<div class="empty">No Corsair Commander found. FreeTheInput reads the Commander Core, Core XT and ST over USB. Close iCUE first if it's running, then press Refresh.</div>`;

    return `
      <section class="stack gap-24" aria-labelledby="cooling-h">
        <div class="row wrap gap-16">
          <h1 id="cooling-h">Cooling</h1>
          <button type="button" class="btn small" data-action="cooling-refresh" ${cooling.reading ? 'disabled' : ''}>${cooling.reading ? 'Reading…' : 'Refresh'}</button>
          ${when ? `<span class="muted">Read at ${esc(when)}</span>` : ''}
        </div>
        <p class="muted" style="max-width:760px;margin:0">Each profile can set a fan speed per controller; it's written into the controller, which keeps it on its own, and a profile without one gives the controller its own settings back. Speeds are read when you open this page and when you press Refresh. Reading or changing a controller makes its lights blink for a moment.</p>
        <div class="stack gap-16">${cards || empty}</div>
      </section>`;
  },

  // Read each time the page is opened (a redraw mounts it again too, so
  // only the first mount after opening reads).
  mount(_root, ctx) {
    if (!cooling.open) {
      cooling.open = true;
      read(ctx, false);
    }
  },

  leave() {
    cooling.open = false;
  },

  actions: {
    'cooling-refresh'(_el, ctx) {
      read(ctx, true);
    },
    async 'fan-toggle'(el, ctx) {
      const key = el.dataset.key;
      const p = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId);
      if (!key || !p) return;
      p.fans = p.fans || {};
      if (typeof p.fans[key] === 'number') delete p.fans[key];
      else p.fans[key] = 50;
      await ctx.commit();
    },
    async 'fan-preset'(el, ctx) {
      await setPercent(ctx, el.dataset.key, Number(el.dataset.value));
    },
    'fan-live'(el) {
      const out = el.dataset.out ? document.getElementById(el.dataset.out) : null;
      if (out) out.textContent = `${/** @type {HTMLInputElement} */ (el).value} %`;
    },
    async 'fan-percent'(el, ctx) {
      await setPercent(ctx, el.dataset.key, Number(/** @type {HTMLInputElement} */ (el).value));
    },
  },
};
