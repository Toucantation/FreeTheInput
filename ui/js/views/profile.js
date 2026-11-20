// @ts-check
// Edit Profile: name, linked game, and the per-device actions.

import { TILE_COLORS, clone, uid, uniqueName } from '../model.js';
import { esc, icon, keyboardSvg, mouseSvg, toggle } from '../ui.js';

/** Id of the profile whose Delete button was clicked once. */
let confirmDelete = '';
let confirmTimer = 0;

/**
 * @param {string} base
 * @param {{title: string, desc: string, icon: string, href: string, works?: boolean}[]} items
 */
function actionList(base, items) {
  return items
    .map(
      (a) => `
      <a class="option" href="${base}/${a.href}">
        <span class="icon-tile">${icon(a.icon, 22)}</span>
        <span class="grow"><span class="title">${a.title}</span><span class="sub">${a.works === false ? 'Saved in the profile · not sent to this device yet' : a.desc}</span></span>
        ${icon('chevron', 18, 'var(--muted)')}
      </a>`,
    )
    .join('');
}

/** @type {import('../main.js').View} */
export const profileView = {
  nav: 'devices',

  render(ctx) {
    const p = /** @type {import('../model.js').Profile} */ (ctx.profile());
    const isActive = ctx.store.activeProfileId === p.id;
    const base = `#/profile/${encodeURIComponent(p.id)}`;
    const mouse = ctx.devices.find((d) => d.kind === 'mouse');
    const keyboard = ctx.devices.find((d) => d.kind === 'keyboard');
    const onlyOne = ctx.store.profiles.length === 1;
    const confirming = confirmDelete === p.id;

    const swatches = TILE_COLORS.map(
      (c) =>
        `<button type="button" class="swatch square" role="radio" aria-checked="${c === p.color}" aria-label="Tile color ${c}" data-action="color" data-value="${c}"><span style="background:${c}"></span></button>`,
    ).join('');

    const mouseCol = mouse
      ? `<section class="device-column" aria-labelledby="mouse-h">
          <div class="stack gap-4" style="align-items:center;text-align:center">
            <span class="eyebrow">Mouse</span>
            <h2 id="mouse-h" style="font-weight:500">${esc(mouse.name)}</h2>
          </div>
          <div class="device-art">${mouseSvg({ led: p.mouse.lighting.color, width: 110 })}</div>
          <div class="card">
            <h3 style="margin:0 0 8px 4px">Actions</h3>
            ${actionList(base, [
              { title: 'Manage DPI', desc: 'Sensitivity stages and sniper mode', icon: 'dpi', href: 'dpi', works: mouse.supportsDpi },
              { title: 'Map Keybinds', desc: 'Change what each mouse button does', icon: 'keys', href: 'keybinds?device=mouse', works: mouse.supportsButtons },
              { title: 'Manage Macros', desc: 'Record and assign key sequences', icon: 'macros', href: 'macros', works: mouse.supportsMacros },
              { title: 'Manage Lighting', desc: 'Colors, effects and brightness', icon: 'light', href: 'lighting?device=mouse', works: mouse.supportsLighting },
            ])}
          </div>
        </section>`
      : '';

    const keyboardCol = keyboard
      ? `<section class="device-column" aria-labelledby="kb-h">
          <div class="stack gap-4" style="align-items:center;text-align:center">
            <span class="eyebrow">Keyboard</span>
            <h2 id="kb-h" style="font-weight:500">${esc(keyboard.name)}</h2>
          </div>
          <div class="device-art">${keyboardSvg({ led: p.keyboard.lighting.color })}</div>
          <div class="card">
            <h3 style="margin:0 0 8px 4px">Actions</h3>
            ${actionList(base, [
              { title: 'Map Keybinds', desc: 'Remap or disable any key', icon: 'keys', href: 'keybinds?device=keyboard', works: keyboard.supportsButtons },
              { title: 'Manage Macros', desc: 'Record and assign key sequences', icon: 'macros', href: 'macros', works: keyboard.supportsMacros },
              { title: 'Manage Lighting', desc: 'Colors, effects and brightness', icon: 'light', href: 'lighting?device=keyboard', works: keyboard.supportsLighting },
            ])}
          </div>
        </section>`
      : '';

    return `
      <header class="page-header">
        <div class="row gap-20 grow">
          <a class="icon-btn" href="#/devices" aria-label="Back to Devices &amp; Profiles">${icon('back', 22)}</a>
          <div class="avatar" style="background:${esc(p.color)}">${esc(p.name.charAt(0).toUpperCase())}</div>
          <div class="stack gap-4 grow">
            <label class="muted" for="profile-name">Edit Profile</label>
            <input id="profile-name" class="title-input" value="${esc(p.name)}" maxlength="40" data-change="rename" autocomplete="off">
          </div>
        </div>
        <div class="row gap-12 wrap">
          ${isActive ? '<span class="badge">Active</span>' : '<button type="button" class="btn primary" data-action="activate">Set as active</button>'}
          <button type="button" class="btn" data-action="duplicate">${icon('copy', 16)} Duplicate</button>
          <button type="button" class="btn danger ${confirming ? 'confirm' : ''}" data-action="delete" ${onlyOne ? 'disabled title="You need at least one profile"' : ''}>${icon('trash', 16)} ${confirming ? 'Click again to delete' : 'Delete'}</button>
        </div>
      </header>

      <div class="card">
        <div class="grid-2" style="gap:20px">
          <div class="field">
            <label for="linked-game">Linked game (program name)</label>
            <input id="linked-game" class="input" placeholder="e.g. game.exe" value="${esc(p.linkedGame || '')}" data-change="game" autocomplete="off" spellcheck="false">
          </div>
          <div class="field">
            <span class="label" id="tile-l">Tile color</span>
            <div class="swatches" role="radiogroup" aria-labelledby="tile-l">${swatches}</div>
          </div>
        </div>
        <div class="setting-row">
          <div class="stack gap-4">
            <span class="label" id="auto-l">Switch to this profile when the game launches</span>
            <span class="muted small">Saved with the profile. Automatic switching is coming in a later version.</span>
          </div>
          ${toggle({ action: 'auto', checked: p.autoSwitch, labelledBy: 'auto-l' })}
        </div>
      </div>

      ${mouseCol || keyboardCol ? `<div class="grid-2" style="gap:40px">${mouseCol}${keyboardCol}</div>` : '<div class="empty">No devices connected.</div>'}`;
  },

  actions: {
    async rename(el, ctx) {
      const p = ctx.profile();
      const value = /** @type {HTMLInputElement} */ (el).value.trim();
      if (!p) return;
      if (!value) {
        ctx.rerender();
        return;
      }
      p.name = value;
      await ctx.commit();
    },
    async game(el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      const value = /** @type {HTMLInputElement} */ (el).value.trim();
      p.linkedGame = value || null;
      await ctx.commit();
    },
    async color(el, ctx) {
      const p = ctx.profile();
      if (!p || !el.dataset.value) return;
      p.color = el.dataset.value;
      await ctx.commit();
    },
    async auto(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      p.autoSwitch = !p.autoSwitch;
      await ctx.commit();
    },
    async activate(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      ctx.store.activeProfileId = p.id;
      await ctx.commit();
    },
    async duplicate(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      const copy = clone(p);
      copy.id = uid('p');
      copy.name = uniqueName(
        ctx.store.profiles.map((x) => x.name),
        `${p.name} copy`,
      );
      // Profile-only macros get new ids so the two profiles don't share them.
      const idMap = /** @type {Record<string, string>} */ ({});
      for (const m of copy.macros) {
        const fresh = uid('m');
        idMap[m.id] = fresh;
        m.id = fresh;
      }
      for (const b of [...copy.mouse.bindings, ...copy.keyboard.remaps]) {
        if (b.action.type === 'macro' && b.action.id && idMap[b.action.id]) b.action.id = idMap[b.action.id];
      }
      ctx.store.profiles.push(copy);
      await ctx.commit();
      ctx.go(`#/profile/${encodeURIComponent(copy.id)}`);
    },
    async delete(_el, ctx) {
      const p = ctx.profile();
      if (!p || ctx.store.profiles.length === 1) return;
      if (confirmDelete !== p.id) {
        confirmDelete = p.id;
        window.clearTimeout(confirmTimer);
        confirmTimer = window.setTimeout(() => {
          confirmDelete = '';
          ctx.rerender();
        }, 4000);
        ctx.rerender();
        return;
      }
      confirmDelete = '';
      ctx.store.profiles = ctx.store.profiles.filter((x) => x.id !== p.id);
      if (ctx.store.activeProfileId === p.id) ctx.store.activeProfileId = ctx.store.profiles[0].id;
      await ctx.commit();
      ctx.go('#/devices');
    },
  },
};
