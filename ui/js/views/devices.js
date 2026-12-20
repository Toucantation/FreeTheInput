// @ts-check
// Home screen: connected devices and the profile grid.

import { ROUTINIST_ID, TILE_COLORS, newProfile, profileArt, recognizedSummary, routinistKeys, shortName, uniqueName } from '../model.js';
import { batteryBadge, controllerSvg, esc, icon, infoTip, keyboardSvg, mouseSvg } from '../ui.js';

/**
 * The line at the bottom of a device card: how it's connected and what
 * FreeTheInput can change on it.
 * @param {import('../model.js').Device} d
 */
function deviceStatus(d) {
  if (d.simulated) return 'Simulated device';
  if (d.source === 'logitech') {
    const can = [d.supportsDpi && 'DPI', d.supportsButtons && 'buttons', d.gkeys && 'G-keys'].filter(Boolean).join(', ') || 'found';
    return `Connected directly${d.connection === 'wireless receiver' ? ' (wireless)' : ''} · ${can}`;
  }
  const how = d.connection === 'bluetooth' ? 'Bluetooth' : d.connection === 'usb' ? 'USB' : '';
  const can = d.kind === 'keyboard' && d.supportsButtons ? 'key changes' : 'recognized';
  return `Connected${how ? ` (${how})` : ''} · ${can}`;
}

/** @type {import('../main.js').View} */
export const devicesView = {
  nav: 'devices',

  render(ctx) {
    const { store, devices } = ctx;
    const active = store.profiles.find((p) => p.id === store.activeProfileId) || store.profiles[0];

    /**
     * A game controller's card: its name and picture; it opens its buttons
     * in Map Keybinds.
     * @param {import('../model.js').Device} d
     */
    const controllerCard = (d) => `
        <a class="card device-card" href="#/profile/${encodeURIComponent(active.id)}/keybinds?device=controller&id=${encodeURIComponent(d.id)}" aria-label="${esc(d.name)}: change its buttons">
          <div class="row between gap-12" style="align-items:flex-start">
            <div class="stack gap-4">
              <span class="eyebrow">Controller</span>
              <h3 title="${esc(d.name)}">${esc(shortName(d.name))}</h3>
            </div>
            ${batteryBadge(d.battery)}
          </div>
          <div class="device-art">${controllerSvg({ width: 190 })}</div>
          <span class="status"><span class="dot"></span>${deviceStatus(d)}</span>
        </a>`;

    const cards = devices.length
      ? devices
          .map(
            (d) => d.kind === 'controller' ? controllerCard(d) : `
        <a class="card device-card ${d.kind === 'keyboard' ? 'wide' : ''}" href="#/profile/${encodeURIComponent(active.id)}/keybinds?device=${d.kind}&id=${encodeURIComponent(d.id)}" aria-label="${esc(d.name)}: change its ${d.kind === 'keyboard' ? 'keys' : 'buttons'}">
          <div class="row between gap-12" style="align-items:flex-start">
            <div class="stack gap-4">
              <span class="eyebrow">${d.kind === 'mouse' ? 'Mouse' : 'Keyboard'}</span>
              <h3 title="${esc(d.name)}">${esc(shortName(d.name))}</h3>
              ${recognizedSummary(d) ? `<span class="muted small" title="From open-source device lists (libratbag, OpenRazer). FreeTheInput can't control this device yet.">${recognizedSummary(d).split(' · ').map((part) => `<span style="white-space:nowrap">${esc(part)}</span>`).join(' · ')}</span>` : ''}
            </div>
            ${batteryBadge(d.battery)}
          </div>
          <div class="device-art">${d.kind === 'mouse' ? mouseSvg() : keyboardSvg({ led: 'var(--accent)' })}</div>
          <span class="status"><span class="dot"></span>${deviceStatus(d)}</span>
        </a>`,
          )
          .join('')
      : `<div class="empty grow">${ctx.sources.length ? 'No supported devices found. Plug one in, or check Settings.' : 'Looking for devices…'}</div>`;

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
        <div class="device-grid">${cards}</div>
      </section>

      <section class="stack gap-20" aria-labelledby="profiles-h">
        <div class="section-head" style="justify-content:flex-start">
          <h2 id="profiles-h" style="font-size:30px">Profiles</h2>
          <button type="button" class="btn primary" data-action="add-profile">${icon('plus', 18)} Add Profile</button>
          <a class="btn" href="#/profile/${ROUTINIST_ID}/keybinds">Edit ‘Routinist’${routinistKeys(store).length ? ` · ${routinistKeys(store).length}` : ''}</a>
          ${infoTip('routine-tip', 'Your <b>‘Routinist’</b> is the short list of buttons and keys you set the same way in most profiles. Set it up once, then apply it from any profile\'s page instead of starting that profile from scratch.')}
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
