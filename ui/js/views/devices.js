// @ts-check
// Home screen: connected devices and the profile grid.

import { TILE_COLORS, newProfile, profileArt, uniqueName } from '../model.js';
import { batteryBadge, esc, icon, keyboardSvg, mouseSvg } from '../ui.js';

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
        <article class="card device-card ${d.kind === 'keyboard' ? 'wide' : ''}">
          <div class="row between gap-12" style="align-items:flex-start">
            <div class="stack gap-4">
              <span class="eyebrow">${d.kind === 'mouse' ? 'Mouse' : 'Keyboard'}</span>
              <h3>${esc(d.name)}</h3>
            </div>
            ${batteryBadge(d.battery)}
          </div>
          <div class="device-art">${d.kind === 'mouse' ? mouseSvg({ led: active.mouse.lighting.color }) : keyboardSvg({ led: active.keyboard.lighting.color })}</div>
          <span class="status"><span class="dot"></span>${d.simulated ? 'Simulated device' : d.source === 'logitech' ? `Connected directly${d.connection === 'wireless receiver' ? ' (wireless)' : ''} · ${[d.supportsLighting && 'lighting', d.supportsDpi && 'DPI', d.supportsButtons && 'buttons'].filter(Boolean).join(', ') || 'found'}` : 'Connected via OpenRGB · lighting'}</span>
        </article>`,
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

      <section class="stack gap-20" aria-labelledby="profiles-h">
        <div class="section-head" style="justify-content:flex-start">
          <h2 id="profiles-h" style="font-size:30px">Profiles</h2>
          <button type="button" class="btn primary" data-action="add-profile">${icon('plus', 18)} Add Profile</button>
          <span class="muted">Active: ${esc(active.name)}</span>
        </div>
        <div class="profile-grid">${tiles}</div>
      </section>`;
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
