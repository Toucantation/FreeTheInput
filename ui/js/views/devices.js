// @ts-check
// Home screen: connected devices and the profile grid.

import * as api from '../api.js';
import { TILE_COLORS, newProfile, profileArt, uniqueName } from '../model.js';
import { batteryBadge, esc, icon, keyboardSvg, mouseSvg } from '../ui.js';

/**
 * The line at the bottom of a device card: how it's connected and what
 * FreeTheInput can change on it.
 * @param {import('../model.js').Device} d
 */
function deviceStatus(d) {
  if (d.simulated) return 'Simulated device';
  if (d.source === 'logitech') {
    const can = [d.supportsLighting && 'lighting', d.supportsDpi && 'DPI', d.supportsButtons && 'buttons'].filter(Boolean).join(', ') || 'found';
    return `Connected directly${d.connection === 'wireless receiver' ? ' (wireless)' : ''} · ${can}`;
  }
  if (d.source === 'hid') {
    const how = d.connection === 'bluetooth' ? 'Bluetooth' : d.connection === 'usb' ? 'USB' : '';
    const can = d.kind === 'keyboard' && d.supportsButtons ? 'key changes' : 'recognized';
    return `Connected${how ? ` (${how})` : ''} · ${can}`;
  }
  return 'Connected via OpenRGB · lighting';
}

/** The last Commander readings, and the timer that refreshes them. */
const cooling = {
  /** @type {import('../api.js').Commander[]} */
  list: [],
  /** The readings as last drawn, to redraw only when they change. */
  drawn: '',
  timer: 0,
};

/** The Cooling section: a card per Corsair Commander. */
function coolingSection() {
  if (!cooling.list.length) return '';
  const cards = cooling.list.map((c) => {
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
    const leds = c.rgbPorts.map((n, i) => (n === null ? '' : `RGB port ${i + 1}: ${n} LEDs`)).filter(Boolean).join(' · ');
    return `
      <article class="card cooling-card" aria-label="${esc(c.name)}">
        <div class="row between gap-12" style="align-items:flex-start">
          <div class="stack gap-4">
            <span class="eyebrow">Fan & RGB controller</span>
            <h3>Corsair ${esc(c.name)}</h3>
          </div>
          ${c.firmware ? `<span class="muted small">Firmware ${esc(c.firmware)}</span>` : ''}
        </div>
        ${c.error ? `<div class="notice">${esc(c.error)}</div>` : `
        ${c.pumpRpm !== null ? `<div class="fan-tiles"><div class="fan-tile"><span class="eyebrow">Pump</span><b>${c.pumpRpm.toLocaleString()} <small>RPM</small></b></div></div>` : ''}
        <div class="fan-tiles">${fans}</div>
        <div class="fan-tiles">${temps}</div>
        ${leds ? `<span class="muted small">${esc(leds)}</span>` : ''}
        <span class="muted small">${c.woke ? 'Updated every 30 seconds: this controller has to be switched to software control to be read, which makes its lights blink for a moment. ' : ''}Showing speeds and temperatures for now. Fan speed control is coming next.</span>`}
      </article>`;
  }).join('');
  return `
      <section class="stack gap-16" aria-labelledby="cooling-h">
        <h2 id="cooling-h" style="font-size:30px">Cooling</h2>
        <div class="stack gap-16" aria-live="off">${cards}</div>
      </section>`;
}

/** Reads the Commanders again and redraws if anything changed. */
async function refreshCooling(/** @type {import('../main.js').Ctx} */ ctx) {
  try {
    cooling.list = await api.coolingStatus();
  } catch {
    cooling.list = [];
  }
  const now = JSON.stringify(cooling.list);
  if (now !== cooling.drawn) {
    cooling.drawn = now;
    ctx.rerender();
  }
}

/** @type {import('../main.js').View} */
export const devicesView = {
  nav: 'devices',

  render(ctx) {
    const { store, devices } = ctx;
    const active = store.profiles.find((p) => p.id === store.activeProfileId) || store.profiles[0];

    const cards = devices.length
      ? devices
          .map(
            (d) => `
        <a class="card device-card ${d.kind === 'keyboard' ? 'wide' : ''}" href="#/profile/${encodeURIComponent(active.id)}/keybinds?device=${d.kind}&id=${encodeURIComponent(d.id)}" aria-label="${esc(d.name)}: change its ${d.kind === 'keyboard' ? 'keys' : 'buttons'}">
          <div class="row between gap-12" style="align-items:flex-start">
            <div class="stack gap-4">
              <span class="eyebrow">${d.kind === 'mouse' ? 'Mouse' : 'Keyboard'}</span>
              <h3>${esc(d.name)}</h3>
            </div>
            ${batteryBadge(d.battery)}
          </div>
          <div class="device-art">${d.kind === 'mouse' ? mouseSvg({ led: active.mouse.lighting.color }) : keyboardSvg({ led: active.keyboard.lighting.color })}</div>
          <span class="status"><span class="dot"></span>${deviceStatus(d)}</span>
        </a>`,
          )
          .join('')
      : `<div class="empty grow">${ctx.sources.length ? 'No supported devices found. Plug one in, or check Settings.' : 'Looking for devices…'}</div>`;

    // Tell people why real devices are missing.
    const openrgb = ctx.sources.find((s) => s.id === 'openrgb');
    const anyReal = devices.some((d) => !d.simulated);
    const banner =
      openrgb && store.settings.openrgbEnabled && !openrgb.connected && !anyReal && ctx.sources.length
        ? `<div class="notice row wrap gap-12 between">
            <span><b style="color:#fff">Real devices:</b> ${esc(openrgb.detail)}</span>
            <a class="btn small" href="#/settings">How to connect</a>
          </div>`
        : '';

    const tiles = store.profiles
      .map((p) => {
        const isActive = p.id === store.activeProfileId;
        return `
        <a class="profile-tile ${isActive ? 'active' : ''}" href="#/profile/${encodeURIComponent(p.id)}">
          <div class="art" style="background:${esc(p.color)}">
            ${profileArt(p, esc)}
            ${isActive ? '<span class="badge">Active</span>' : ''}
          </div>
          <div class="meta"><b>${esc(p.name)}</b><span>${p.linkedGame ? esc(p.linkedGame) : 'No linked game'}</span></div>
        </a>`;
      })
      .join('');

    return `
      <section class="stack gap-24" aria-labelledby="devices-h">
        <div class="row wrap gap-16">
          <h1 id="devices-h">Connected Devices</h1>
          <button type="button" class="btn small" data-action="rescan">Refresh</button>
          <span class="muted">${devices.length} ${devices.length === 1 ? 'device' : 'devices'} detected</span>
        </div>
        ${banner}
        <div class="device-grid">${cards}</div>
      </section>
      ${coolingSection()}

      <section class="stack gap-20" aria-labelledby="profiles-h">
        <div class="section-head" style="justify-content:flex-start">
          <h2 id="profiles-h" style="font-size:30px">Profiles</h2>
          <button type="button" class="btn primary" data-action="add-profile">${icon('plus', 18)} Add Profile</button>
          <span class="muted">Active: ${esc(active.name)}</span>
        </div>
        <div class="profile-grid">${tiles}</div>
      </section>`;
  },

  // Fan speeds and temperatures refresh every 2 seconds while this screen
  // is open.
  mount(_root, ctx) {
    if (!cooling.drawn) refreshCooling(ctx);
    const timer = window.setInterval(() => refreshCooling(ctx), 2000);
    return () => window.clearInterval(timer);
  },

  actions: {
    async rescan(el, ctx) {
      el.setAttribute('disabled', '');
      el.textContent = 'Looking…';
      await ctx.rescan(true);
    },
    async 'add-profile'(_el, ctx) {
      const names = ctx.store.profiles.map((p) => p.name);
      const color = TILE_COLORS[ctx.store.profiles.length % TILE_COLORS.length];
      const profile = newProfile(uniqueName(names, 'New profile'), color);
      ctx.store.profiles.push(profile);
      await ctx.commit();
      ctx.go(`#/profile/${encodeURIComponent(profile.id)}`);
    },
  },
};
