// @ts-check
// Home screen: connected devices and the profile grid.

import { TILE_COLORS, newProfile, uniqueName } from '../model.js';
import { esc, icon, keyboardSvg, mouseSvg } from '../ui.js';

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
          <div class="stack gap-4">
            <span class="eyebrow">${d.kind === 'mouse' ? 'Mouse' : 'Keyboard'}</span>
            <h3>${esc(d.name)}</h3>
          </div>
          <div class="device-art">${d.kind === 'mouse' ? mouseSvg({ led: active.mouse.lighting.color }) : keyboardSvg({ led: active.keyboard.lighting.color })}</div>
          <div class="row between gap-12">
            <span class="status"><span class="dot"></span>${d.simulated ? 'Simulated device' : 'Connected'}</span>
            <a class="btn" href="#/profile/${encodeURIComponent(active.id)}">Configure</a>
          </div>
        </article>`,
          )
          .join('')
      : `<div class="empty grow">No supported devices found. Plug one in, or check Settings.</div>`;

    const tiles = store.profiles
      .map((p) => {
        const isActive = p.id === store.activeProfileId;
        return `
        <a class="profile-tile ${isActive ? 'active' : ''}" href="#/profile/${encodeURIComponent(p.id)}">
          <div class="art" style="background:${esc(p.color)}">
            ${esc(p.name.charAt(0).toUpperCase())}
            ${isActive ? '<span class="badge">Active</span>' : ''}
          </div>
          <div class="meta"><b>${esc(p.name)}</b><span>${p.linkedGame ? esc(p.linkedGame) : 'No linked game'}</span></div>
        </a>`;
      })
      .join('');

    return `
      <section class="stack gap-24" aria-labelledby="devices-h">
        <div class="row between wrap gap-16">
          <h1 id="devices-h">Connected Devices</h1>
          <span class="muted">${devices.length} ${devices.length === 1 ? 'device' : 'devices'} detected</span>
        </div>
        <div class="device-grid">${cards}</div>
      </section>

      <section class="stack gap-20" aria-labelledby="profiles-h">
        <div class="section-head">
          <div class="row gap-12" style="align-items:baseline">
            <h2 id="profiles-h" style="font-size:30px">Profiles</h2>
            <span class="muted">Active: ${esc(active.name)}</span>
          </div>
          <button type="button" class="btn primary" data-action="add-profile">${icon('plus', 18)} Add Profile</button>
        </div>
        <div class="profile-grid">${tiles}</div>
      </section>`;
  },

  actions: {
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
