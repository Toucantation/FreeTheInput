// @ts-check
// Home screen: connected devices and the profile grid.

import { ROUTINIST_ID, TILE_COLORS, desktopProfile, deviceKey, inOrder, newOrder, newProfile, profileArt, recognizedSummary, routinistKeys, shortName, uniqueName } from '../model.js';
import { HABITS_TIP, habitsMark, batteryBadge, esc, hoverTip, icon, keyboardSvg, mouseSvg, withFrom } from '../ui.js';
import { controllerArt } from '../controllers.js';
import { keyboardPreview, layoutKeys } from '../keyboard-layout.js';
import { FALLBACK, drawingFor, drawingSvg, pickKey, whenLoaded } from '../mouseart.js';
import { status as lookupStatus } from '../autodraw.js';
import { plated } from '../plates.js';
import { draggedOrder, movableCards, stopDrag } from '../carddrag.js';

/**
 * The line at the bottom of a device card: how it's connected and what
 * FreeTheInput can change on it.
 * @param {import('../model.js').Device} d
 */
export function deviceStatus(d) {
  if (d.simulated) return 'Simulated device';
  if (d.source === 'manual') return 'Added by hand · standard buttons';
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
    return svg ? `<div class="mouse-mini" aria-hidden="true">${plated(svg, d, ctx.store.settings)}</div>` : mouseSvg();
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

/** What this screen remembers while it's open. */
const view = { showHidden: false };

/**
 * Shortcuts under a device's card (and on its page) to the active
 * profile's settings for it, so it's clear which profile is changed. Back
 * on those pages comes back here (`from`).
 * @param {import('../model.js').Device} d
 * @param {import('../model.js').Profile} active
 * @param {string} base  The active profile's address.
 * @param {string} from  This page's address without "#": "/devices" or "/device/<id>".
 */
export function shortcuts(d, active, base, from) {
  const id = `&id=${encodeURIComponent(d.id)}`;
  // In the same order as a profile's Actions: DPI first on a mouse.
  const bars = [
    ...(d.kind === 'mouse' && d.supportsDpi ? [{ title: 'Manage DPI', desc: 'Sensitivity stages and sniper mode', icon: 'dpi', href: `dpi?device=mouse${id}` }] : []),
    { title: 'Map Keybinds', desc: d.kind === 'keyboard' ? 'Remap or disable any key' : 'Change what each button does', icon: 'keys', href: `keybinds?device=${d.kind}${id}` },
    { title: 'Manage Macros', desc: 'Record and assign key sequences', icon: 'macros', href: `macros?device=${d.kind}${id}` },
  ];
  return `
    <div class="device-shortcuts">
      <span class="small muted">For active profile: <b>${esc(active.name)}</b></span>
      <div class="stack gap-8">${bars
        .map((a) => `
        <a class="option bar" href="${withFrom(`${base}/${a.href}`, from)}">
          <span class="icon-tile">${icon(a.icon, 18)}</span>
          <span class="grow"><span class="title">${a.title}</span><span class="sub">${a.desc}</span></span>
          ${icon('chevron', 16, 'var(--muted)')}
        </a>`)
        .join('')}</div>
    </div>`;
}

/** @type {import('../main.js').View} */
export const devicesView = {
  nav: 'devices',

  render(ctx) {
    const { store, devices } = ctx;
    const active = store.profiles.find((p) => p.id === store.activeProfileId) || store.profiles[0];

    const hidden = new Set(store.settings.hiddenDevices || []);
    const moving = draggedOrder();
    const visible = devices.filter((d) => view.showHidden || !hidden.has(deviceKey(d)));
    const shown = moving ? inOrder(visible, moving, (d) => d.id) : inOrder(visible, store.settings.deviceOrder || [], deviceKey);
    const hiddenCount = devices.length - devices.filter((d) => !hidden.has(deviceKey(d))).length;
    const base = `#/profile/${encodeURIComponent(active.id)}`;

    /**
     * A device's card: its picture opens its page (picture, buttons,
     * details); below, shortcuts to the active profile's settings for it.
     * @param {import('../model.js').Device} d
     */
    const card = (d) => {
      const kind = d.kind === 'mouse' ? 'Mouse' : d.kind === 'keyboard' ? 'Keyboard' : 'Controller';
      const art = d.kind === 'controller' ? controllerArt(ctx.store.settings, d, { width: 210 }) : deviceArt(ctx, d, active);
      return `
        <div data-card="${esc(d.id)}" class="card device-card ${d.kind === 'keyboard' ? 'wide' : ''}${hidden.has(deviceKey(d)) ? ' is-hidden' : ''}">
          <a class="device-open" href="#/device/${encodeURIComponent(d.id)}" aria-label="${esc(d.name)}: its picture, buttons and details">
            <div class="row between gap-12" style="align-items:flex-start">
              <div class="stack gap-4">
                <span class="eyebrow">${kind}${hidden.has(deviceKey(d)) ? ' · hidden' : ''}</span>
                <h3 title="${esc(d.name)}">${esc(shortName(d.name))}</h3>
                ${recognizedSummary(d) ? `<span class="muted small" title="From open-source device lists (libratbag, OpenRazer). FreeTheInput can't control this device yet.">${recognizedSummary(d).split(' · ').map((part) => `<span style="white-space:nowrap">${esc(part)}</span>`).join(' · ')}</span>` : ''}
              </div>
              ${batteryBadge(d.battery)}
            </div>
            <div class="device-art">${art}</div>
            <span class="status"><span class="dot${d.asleep ? ' asleep' : ''}"></span>${deviceStatus(d)}</span>
            ${d.kind === 'mouse' && lookupStatus.get(pickKey(d)) === 'finding' ? `<span class="muted small finding">Finding a picture of your ${esc(shortName(d.name))}…</span>` : ''}
          </a>
          ${shortcuts(d, active, base, '/devices')}
        </div>`;
    };

    const cards = shown.length
      ? shown.map(card).join('')
      : `<div class="empty grow">${devices.length ? 'Every device is hidden.' : ctx.sources.length ? 'No supported devices found. Plug one in, or use Add mouse / Add keyboard / Add controller.' : 'Looking for devices…'}</div>`;

    const tiles = store.profiles
      .map((p) => {
        const isActive = p.id === store.activeProfileId;
        return `
        <a class="profile-tile ${isActive ? 'active' : ''}" href="#/profile/${encodeURIComponent(p.id)}">
          <div class="art" style="background:${esc(p.color)}">
            ${profileArt(p, esc)}
            ${isActive ? '<span class="badge">Active</span>' : ''}
          </div>
          <div class="meta"><b>${esc(p.name)}</b><span>${p.linkedGame ? esc(p.linkedGame) : desktopProfile(store) === p.id ? 'Desktop' : 'No linked game'}</span></div>
        </a>`;
      })
      .join('');

    return `
      <section class="stack gap-24" aria-labelledby="devices-h">
        <div class="stack gap-12">
          <div class="row wrap gap-16">
            <h1 id="devices-h">Connected Devices</h1>
            <button type="button" class="btn small" data-action="rescan">Refresh</button>
            <span class="muted">${devices.length} ${devices.length === 1 ? 'device' : 'devices'}${shown.length > 1 ? ' · hold a card to move it' : ''}</span>
            ${hiddenCount ? `<button type="button" class="btn small" data-action="show-hidden">${icon('eye', 16)} ${view.showHidden ? 'Hide' : 'Show'} ${hiddenCount} hidden</button>` : ''}
          </div>
          <div class="row wrap gap-8">
            <a class="btn small" href="#/add/mouse">${icon('plus', 16)} Add mouse</a>
            <a class="btn small" href="#/add/keyboard">${icon('plus', 16)} Add keyboard</a>
            <a class="btn small" href="#/add/controller">${icon('plus', 16)} Add controller</a>
          </div>
        </div>
        <div class="device-grid">${cards}</div>
      </section>

      <section class="stack gap-20" aria-labelledby="profiles-h">
        <div class="section-head" style="justify-content:flex-start">
          <h2 id="profiles-h" style="font-size:30px">Profiles</h2>
          <button type="button" class="btn primary" data-action="add-profile">${icon('plus', 18)} Add Profile</button>
          ${hoverTip(`<a class="btn" href="#/profile/${ROUTINIST_ID}/keybinds" aria-label="Edit Habits"><span>Edit ${habitsMark()}${routinistKeys(store).length + (store.routinistDpi ? 1 : 0) ? ` · ${routinistKeys(store).length + (store.routinistDpi ? 1 : 0)}` : ''}</span></a>`, 'habits-tip', HABITS_TIP)}
          <span class="muted">Active: ${esc(active.name)}</span>
        </div>
        <div class="profile-grid">${tiles}</div>
      </section>`;
  },

  mount(root, ctx) {
    // The mouse drawings load in the background: show them once they have.
    whenLoaded(() => ctx.rerender());
    const stop = movableCards(root, (ids) => {
      const keys = ids.flatMap((id) => ctx.devices.filter((d) => d.id === id).map(deviceKey));
      ctx.store.settings.deviceOrder = newOrder(ctx.store.settings.deviceOrder || [], keys);
      ctx.commit();
    }, () => ctx.rerender());
    return () => {
      stop();
      whenLoaded(() => {});
    };
  },

  leave() {
    stopDrag();
    view.showHidden = false;
  },

  actions: {
    'show-hidden'(_el, ctx) {
      view.showHidden = !view.showHidden;
      ctx.rerender();
    },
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
