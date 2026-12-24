// @ts-check
// Home screen: connected devices and the profile grid.

import { ROUTINIST_ID, TILE_COLORS, newProfile, profileArt, recognizedSummary, routinistKeys, shortName, uniqueName } from '../model.js';
import { HABITS_TIP, batteryBadge, controllerSvg, esc, hoverTip, icon, keyboardSvg, mouseSvg } from '../ui.js';
import { keyboardPreview, layoutKeys } from '../keyboard-layout.js';
import { FALLBACK, drawingFor, drawingSvg, whenLoaded } from '../mouseart.js';

/**
 * The line at the bottom of a device card: how it's connected and what
 * FreeTheInput can change on it.
 * @param {import('../model.js').Device} d
 */
function deviceStatus(d) {
  if (d.simulated) return 'Simulated device';
  if (d.asleep) return 'Asleep · move it to wake it';
  if (d.source === 'logitech') {
    const can = [d.supportsDpi && 'DPI', d.supportsButtons && 'buttons', d.gkeys && 'G-keys'].filter(Boolean).join(', ') || 'found';
    return `Connected directly${d.connection === 'wireless receiver' ? ' (wireless)' : ''} · ${can}`;
  }
  const how = d.connection === 'bluetooth' ? 'Bluetooth' : d.connection === 'usb' ? 'USB' : '';
  const can = d.kind === 'keyboard' && d.supportsButtons ? 'key changes' : 'recognized';
  return `Connected${how ? ` (${how})` : ''} · ${can}`;
}

/**
 * The picture on a mouse or keyboard card: the same one Map Keybinds shows.
 * A mouse: its drawing (or the general one); until the drawings have loaded,
 * the plain mouse icon. A keyboard: its saved layout, keys changed in the
 * profile highlighted; until a layout is picked, the plain icon. Used on
 * the Devices page and each profile's page.
 * @param {import('../main.js').Ctx} ctx
 * @param {import('../model.js').Device} d
 * @param {import('../model.js').Profile} active
 */
export function deviceArt(ctx, d, active) {
  if (d.kind === 'mouse') {
    const file = drawingFor(d, ctx.store.settings.mouseModels);
    const svg = file ? drawingSvg(file) || (file !== FALLBACK ? drawingSvg(FALLBACK) : '') : '';
    return svg ? `<div class="mouse-mini" aria-hidden="true">${svg}</div>` : mouseSvg();
  }
  const s = ctx.store.settings;
  const layout = (s.keyboardLayouts && s.keyboardLayouts[d.id]) || (d.source === 'logitech' ? s.keyboardLayout : null);
  if (!layout) return keyboardSvg({ led: 'var(--accent)' });
  return keyboardPreview({
    keys: layoutKeys(layout, d.gkeys || 0, d.extraKeys || []),
    changed: new Set(active.keyboard.remaps.filter((b) => b.action.type !== 'default').map((b) => b.input)),
    esc,
  });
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
          <span class="status"><span class="dot${d.asleep ? ' asleep' : ''}"></span>${deviceStatus(d)}</span>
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
          <div class="device-art">${deviceArt(ctx, d, active)}</div>
          <span class="status"><span class="dot${d.asleep ? ' asleep' : ''}"></span>${deviceStatus(d)}</span>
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
          <a class="btn small" href="#/mice">Browse mice</a>
          <span class="muted">${devices.length} ${devices.length === 1 ? 'device' : 'devices'} detected</span>
        </div>
        <div class="device-grid">${cards}</div>
      </section>

      <section class="stack gap-20" aria-labelledby="profiles-h">
        <div class="section-head" style="justify-content:flex-start">
          <h2 id="profiles-h" style="font-size:30px">Profiles</h2>
          <button type="button" class="btn primary" data-action="add-profile">${icon('plus', 18)} Add Profile</button>
          ${hoverTip(`<a class="btn" href="#/profile/${ROUTINIST_ID}/keybinds">Edit ‘Habits’${routinistKeys(store).length + (store.routinistDpi ? 1 : 0) ? ` · ${routinistKeys(store).length + (store.routinistDpi ? 1 : 0)}` : ''}</a>`, 'habits-tip', HABITS_TIP)}
          <span class="muted">Active: ${esc(active.name)}</span>
        </div>
        <div class="profile-grid">${tiles}</div>
      </section>`;
  },

  mount(_root, ctx) {
    // The mouse drawings load in the background: show them once they have.
    whenLoaded(() => ctx.rerender());
    return () => whenLoaded(() => {});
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
