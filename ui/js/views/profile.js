// @ts-check
// Edit Profile: name, linked game, and the per-device actions.

import * as api from '../api.js';
import {
  ROUTINIST_ID, TILE_COLORS, agoText, applyRoutinist, bindingsOf, desktopProfile, canCopyAction, clone, describeAction, forgetProfileInMacros, getBinding,
  dpiStagesText, inputName, profileArt, profileCounts, routinistKeys, setActive, shortName, samePicture, shrinkPicture, uid, uniqueName,
} from '../model.js';
import { bar, habitsMark, HABITS_TIP, controllerSvg, esc, icon, infoTip, toast, toggle } from '../ui.js';
import { whenLoaded } from '../mouseart.js';
import { deviceArt } from './devices.js';
import { colorWheelHtml, hexToHsv, hsvToHex, mountColorWheel, showColor } from '../colorwheel.js';

/** @typedef {import('../api.js').Game} Game */

/** The "link a game" picker. */
const picker = {
  open: false,
  /** 'steam' | 'programs' | 'type' */
  tab: 'steam',
  filter: '',
  loading: false,
  /** @type {Game[] | null} */
  steam: null,
  /** @type {Game[] | null} */
  programs: null,
};

/** @param {import('../main.js').Ctx} ctx */
async function loadTab(ctx) {
  const tab = picker.tab;
  if (tab === 'type' || (tab === 'steam' && picker.steam) || (tab === 'programs' && picker.programs)) return;
  picker.loading = true;
  ctx.rerender();
  try {
    if (tab === 'steam') picker.steam = await api.listSteamGames();
    else picker.programs = await api.listOpenPrograms();
  } catch (err) {
    toast(`Couldn't list games: ${err}`, 'error');
    if (tab === 'steam') picker.steam = [];
    else picker.programs = [];
  }
  picker.loading = false;
  ctx.rerender();
}

/** @param {Game[]} list */
function gameList(list) {
  const f = picker.filter.trim().toLowerCase();
  const shown = list.filter((g) => !f || g.name.toLowerCase().includes(f) || (g.exe || '').toLowerCase().includes(f));
  if (!shown.length) return '<div class="game-list"><div class="empty">Nothing found.</div></div>';
  return `<div class="game-list" role="list">${shown
    .slice(0, 300)
    .map(
      (g) => `
      <button type="button" class="option" role="listitem" data-action="link-game" data-index="${list.indexOf(g)}" style="min-height:48px">
        <span class="grow"><span class="title">${esc(g.name)}</span><span class="sub">${esc(g.exe && g.exe !== g.name ? g.exe : g.path)}</span></span>
        ${icon('chevron', 16, 'var(--muted)')}
      </button>`,
    )
    .join('')}</div>`;
}

/** @param {import('../main.js').Ctx} ctx */
function pickerHtml(ctx) {
  if (!picker.open) return '';
  const desktop = Boolean(ctx.info && ctx.info.os);
  const tabs = [
    { id: 'steam', label: 'Steam games' },
    { id: 'programs', label: 'Open programs' },
    { id: 'type', label: 'Type a program name' },
  ]
    .map((t) => `<button type="button" role="radio" aria-checked="${picker.tab === t.id}" data-action="game-tab" data-value="${t.id}">${t.label}</button>`)
    .join('');
  let body;
  if (picker.tab === 'type') {
    body = `
      <div class="row wrap gap-8" style="align-items:flex-end">
        <div class="field" style="flex:1 1 240px">
          <label for="game-exe">Program name</label>
          <input id="game-exe" class="input" placeholder="e.g. game.exe" autocomplete="off" spellcheck="false">
        </div>
        <button type="button" class="btn primary" data-action="link-typed">Link</button>
      </div>
      <span class="muted small">The name of the game's program file. Any program with this name counts as the game.</span>`;
  } else if (picker.loading) {
    body = '<div class="empty">Looking…</div>';
  } else {
    const list = (picker.tab === 'steam' ? picker.steam : picker.programs) || [];
    let none;
    if (!desktop) none = 'This list fills in in the desktop app.';
    else if (picker.tab === 'steam') none = 'No Steam games found.';
    else none = 'No open programs found. Start the game, then come back here.';
    body = list.length
      ? `<input class="input" placeholder="Search" value="${esc(picker.filter)}" data-input="game-filter" aria-label="Search games" autocomplete="off">${gameList(list)}`
      : `<div class="empty">${none}</div>`;
  }
  return `
    <div class="stack gap-12" style="padding-top:16px;border-top:1px solid var(--line)">
      <div class="row between wrap gap-8">
        <div class="seg" role="radiogroup" aria-label="Where to find the game">${tabs}</div>
        <button type="button" class="btn" data-action="close-picker">Cancel</button>
      </div>
      ${body}
    </div>`;
}

/** The custom-color wheel. */
const wheel = {
  open: false,
  /** @type {import('../colorwheel.js').Hsv} */
  color: { h: 220, s: 0.5, v: 0.3 },
};

/** Shows a tile color on the profile's pictures while it's being picked. @param {string} hex */
function previewTile(hex) {
  document.querySelectorAll('.avatar').forEach((el) => {
    if (el instanceof HTMLElement) el.style.background = hex;
  });
}

/** Whether the picture's menu (picture and tile color) is open. */
let lookOpen = false;

/**
 * The "Overwrite and apply ${habitsMark()}?" window: which devices' it's about,
 * or '' while it's closed.
 * @type {'' | 'all' | import('../model.js').BindKind}
 */
let askRoutine = '';

/** What the (i) by ‘Habits’ says. */
const ROUTINE_TIP = HABITS_TIP;

/**
 * What applying ‘Habits’ would change in a profile: each of its
 * buttons and keys that does something else there now.
 * @param {import('../main.js').Ctx} ctx
 * @param {import('../model.js').Profile} p
 */
function routineChanges(ctx, p) {
  const r = ctx.store.routinist;
  const mouse = ctx.devices.find((d) => d.kind === 'mouse');
  const names = mouse ? mouse.buttons : [];
  const dpi = [];
  if (r && ctx.store.routinistDpi) {
    const same = JSON.stringify(p.mouse.dpiStages) === JSON.stringify(r.mouse.dpiStages) && p.mouse.activeDpiStage === r.mouse.activeDpiStage;
    dpi.push({ kind: /** @type {'mouse'} */ ('mouse'), name: 'DPI stages', short: 'DPI stages', from: dpiStagesText(p.mouse), to: dpiStagesText(r.mouse), same, ok: true });
  }
  return [...dpi, ...routinistKeys(ctx.store).map(({ kind, binding }) => {
    const there = getBinding(bindingsOf(p, kind), binding.input);
    const same = !!there && JSON.stringify(there.action) === JSON.stringify(binding.action) && (there.label || null) === (binding.label || null);
    return {
      kind,
      name: inputName(kind, binding.input, names),
      // Under its device's heading: "G8", "F24", "A" (no "Key"/"Controller").
      short: inputName(kind, binding.input, names).replace(/^(Key|Controller) /, ''),
      from: there ? describeAction(there.action, ctx.store, p) : 'Default',
      to: r ? describeAction(binding.action, ctx.store, r) : '',
      same,
      ok: !!r && canCopyAction(ctx.store, r, p, binding.action),
    };
  })];
}

/** Headings for each kind of device, in the order they're shown. */
const KIND_NAMES = /** @type {const} */ ({ mouse: 'Mouse', keyboard: 'Keyboard', controller: 'Controller' });

/**
 * Habits in a column per device: "Mouse · G502 HERO" over "G8 → Key: F24"
 * rows. With `withFrom`, each row also says what it does now.
 * @param {import('../main.js').Ctx} ctx
 * @param {ReturnType<typeof routineChanges>} changes
 * @param {boolean} [withFrom]
 */
function habitColumns(ctx, changes, withFrom = false) {
  const cols = /** @type {const} */ (['mouse', 'keyboard', 'controller'])
    .map((kind) => {
      const mine = changes.filter((c) => c.kind === kind);
      if (!mine.length) return '';
      const dev = ctx.devices.find((d) => d.kind === kind && !d.simulated) || ctx.devices.find((d) => d.kind === kind);
      const rows = mine
        .map((c) => `<li class="${c.same ? 'same' : ''}"><b>${esc(c.short)}</b> → ${esc(c.to)}${withFrom ? `<span class="muted small">Now: ${esc(c.from)}</span>` : c.same ? '<span class="muted small">Already set here</span>' : ''}</li>`)
        .join('');
      return `<div class="habit-col"><span class="eyebrow">${KIND_NAMES[kind]}${dev ? ` · ${esc(shortName(dev.name))}` : ''}</span><ul>${rows}</ul></div>`;
    })
    .join('');
  return `<div class="habit-cols">${cols}</div>`;
}

/**
 * The Habits bars under a device: edit them, apply this device's, apply
 * every device's.
 * @param {import('../main.js').Ctx} ctx
 * @param {import('../model.js').Profile} p
 * @param {import('../model.js').BindKind} kind
 * @param {string} id  For the (i).
 */
function habitBars(ctx, p, kind, id) {
  const changes = routineChanges(ctx, p);
  const edit = `#/profile/${ROUTINIST_ID}/keybinds?device=${kind}`;
  const head = `<h3 class="row gap-8" style="margin:0 0 8px 4px;align-items:center">${habitsMark()}${infoTip(`habits-tip-${id}`, ROUTINE_TIP)}</h3>`;
  if (!changes.length) {
    return `<div class="card habit-rows">${head}${bar({ title: `Set up ${habitsMark()}`, label: 'Set up Habits', sub: 'What you use the same way in every game', icon: 'edit', href: edit })}</div>`;
  }
  /**
   * @param {string} title
   * @param {typeof changes} list
   * @param {string} value
   * @param {string} none  When there's nothing to apply.
   */
  const apply = (title, list, value, none) => {
    const n = list.filter((c) => !c.same && c.ok).length;
    const sub = n ? `${n} ${n === 1 ? 'change' : 'changes'}` : list.length ? 'Already in this profile' : none;
    return bar({ title: title.replace('Habits', habitsMark()), label: `${title}: ${sub}`, sub, icon: 'check', action: 'routine-ask', value }).replace('<button ', n ? '<button ' : '<button disabled ');
  };
  const mine = changes.filter((c) => c.kind === kind);
  return `<div class="card habit-rows">
      ${head}
      ${bar({ title: `Edit ${habitsMark()}`, label: 'Edit Habits', sub: mine.length ? `${mine.length} set for your ${KIND_NAMES[kind].toLowerCase()}` : `None set for your ${KIND_NAMES[kind].toLowerCase()} yet`, icon: 'edit', href: edit })}
      ${apply('Apply Habits for this device', mine, kind, `None set for your ${KIND_NAMES[kind].toLowerCase()} yet`)}
      ${apply('Apply Habits for all devices', changes, 'all', '')}
    </div>`;
}

/**
 * What's in the profile, at a glance.
 * @param {import('../main.js').Ctx} ctx
 * @param {import('../model.js').Profile} p
 */
function overview(ctx, p) {
  const n = profileCounts(ctx.store, p);
  const mouse = ctx.devices.find((d) => d.kind === 'mouse');
  const dpi = p.mouse.dpiStages[p.mouse.activeDpiStage] || p.mouse.dpiStages[0];
  const habits = routineChanges(ctx, p);
  const pads = n.controller || ctx.devices.some((d) => d.kind === 'controller');
  const last = ctx.store.activeProfileId === p.id ? 'Now' : p.lastActive ? agoText(p.lastActive) : 'Not yet';
  /** @type {[string, string | number, string?][]} */
  const facts = [
    ['Mouse buttons changed', n.mouse],
    ['Keys changed', n.keyboard],
    ...(pads ? [/** @type {[string, number]} */ (['Controller buttons changed', n.controller])] : []),
    ['Macros in use', n.macros],
    ['Last active', last, p.lastActive ? new Date(p.lastActive).toLocaleString() : ''],
    ...(habits.length ? [/** @type {[string, string]} */ ([`${habitsMark()} in this profile`, `${habits.filter((c) => c.same).length} of ${habits.length}`])] : []),
    ...(mouse || p.mouse.dpiStages.length ? [/** @type {[string, string]} */ (['Starting DPI', dpi ? dpi.toLocaleString('en-US') : '–'])] : []),
  ];
  return `<section class="overview" aria-labelledby="overview-h">
      <h2 class="eyebrow" id="overview-h">At a glance</h2>
      <dl>${facts.map(([k, v, tip]) => `<div${tip ? ` title="${esc(tip)}"` : ''}><dd class="${v === 0 || v === 'Not yet' ? 'none' : ''}">${v}</dd><dt>${k}</dt></div>`).join('')}</dl>
    </section>`;
}

/**
 * "Overwrite and apply ${habitsMark()} for this profile? [Yes] [No]",
 * listing what changes.
 * @param {import('../main.js').Ctx} ctx
 * @param {import('../model.js').Profile} p
 */
function routineConfirm(ctx, p) {
  const changes = routineChanges(ctx, p).filter((c) => askRoutine === 'all' || c.kind === askRoutine);
  const todo = changes.filter((c) => !c.same && c.ok);
  const skipped = changes.filter((c) => !c.ok);

  return `<div class="modal-backdrop" data-action="routine-no">
      <div class="modal card" role="dialog" aria-modal="true" aria-labelledby="routine-ask-h" data-modal data-action="inside-modal">
        <div class="stack gap-4">
          <h2 id="routine-ask-h">Overwrite and apply ${habitsMark()} ${askRoutine === 'all' ? 'for all devices' : `for your ${KIND_NAMES[/** @type {import('../model.js').BindKind} */ (askRoutine)].toLowerCase()}`}?</h2>
          <span class="muted small">${todo.length === 1 ? 'This changes in' : `These ${todo.length} change in`} ${esc(p.name)}. Every other button and key stays as it is.</span>
        </div>
        <div class="modal-scroll" data-keep-scroll>${habitColumns(ctx, todo, true)}</div>
        ${skipped.length ? `<span class="muted small">Left out: ${esc(skipped.map((c) => c.name).join(', '))} (its macro isn't shared with every profile any more).</span>` : ''}
        <div class="row gap-12" style="justify-content:flex-end">
          <button type="button" class="btn" data-action="routine-no">No</button>
          <button type="button" class="btn primary" data-action="routine-yes">Yes</button>
        </div>
      </div>
    </div>`;
}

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
    const onlyOne = ctx.store.profiles.length === 1;
    const onDesktop = desktopProfile(ctx.store) === p.id;
    const confirming = confirmDelete === p.id;

    let autoText = 'While the game is in front. Otherwise your desktop profile is used.';
    if (!p.linkedGame) autoText = 'Link a game first.';
    else if (ctx.info && ctx.info.os === 'linux') autoText = 'While the game is running. Otherwise your desktop profile is used.';

    const custom = !TILE_COLORS.includes(p.color);
    const swatches = [...TILE_COLORS, ...(custom ? [p.color] : [])]
      .map(
        (c) =>
          `<button type="button" class="swatch square" role="radio" aria-checked="${c === p.color}" aria-label="Tile color ${esc(c)}" data-action="color" data-value="${esc(c)}"><span style="background:${esc(c)}"></span></button>`,
      )
      .join('');
    const addColor = `<button type="button" class="swatch square add" aria-label="Custom color" aria-expanded="${wheel.open}" data-action="open-wheel">+</button>`;

    /**
     * A column for one connected mouse or keyboard: its name, picture and
     * what can be changed on it. Its links open that device.
     * @param {import('../model.js').Device} d
     * @param {number} n
     */
    const column = (d, n) => {
      if (d.kind === 'controller') {
        const pid = `&id=${encodeURIComponent(d.id)}`;
        return `<section class="device-column" aria-labelledby="dev-h-${n}">
          <div class="stack gap-4" style="align-items:center;text-align:center">
            <span class="eyebrow">Controller</span>
            <h2 id="dev-h-${n}" style="font-weight:500" title="${esc(d.name)}">${esc(shortName(d.name))}</h2>
          </div>
          <div class="device-art">${controllerSvg({ width: 220 })}</div>
          <div class="card">
            <h3 style="margin:0 0 8px 4px">Actions</h3>
            ${actionList(base, [
              { title: 'Map Buttons', desc: 'Give controller buttons a key, click or macro', icon: 'keys', href: `keybinds?device=controller${pid}` },
              { title: 'Manage Macros', desc: 'Record and assign key sequences', icon: 'macros', href: `macros?device=controller${pid}` },
            ])}
          </div>
          ${habitBars(ctx, p, 'controller', `${n}`)}
        </section>`;
      }
      const id = `&id=${encodeURIComponent(d.id)}`;
      const items = d.kind === 'mouse'
        ? [
            { title: 'Manage DPI', desc: 'Sensitivity stages and sniper mode', icon: 'dpi', href: `dpi?device=mouse${id}`, works: d.supportsDpi },
            { title: 'Map Keybinds', desc: 'Change what each mouse button does', icon: 'keys', href: `keybinds?device=mouse${id}`, works: d.supportsButtons },
            { title: 'Manage Macros', desc: 'Record and assign key sequences', icon: 'macros', href: `macros?device=mouse${id}`, works: d.supportsMacros },
          ]
        : [
            { title: 'Map Keybinds', desc: 'Remap or disable any key', icon: 'keys', href: `keybinds?device=keyboard${id}`, works: d.supportsButtons },
            { title: 'Manage Macros', desc: 'Record and assign key sequences', icon: 'macros', href: `macros?device=keyboard${id}`, works: d.supportsMacros },
          ];
      // The same picture as Map Keybinds, with this profile's changed keys.
      const art = deviceArt(ctx, d, p);
      return `<section class="device-column" aria-labelledby="dev-h-${n}">
          <div class="stack gap-4" style="align-items:center;text-align:center">
            <span class="eyebrow">${d.kind === 'mouse' ? 'Mouse' : 'Keyboard'}</span>
            <h2 id="dev-h-${n}" style="font-weight:500" title="${esc(d.name)}">${esc(shortName(d.name))}</h2>
          </div>
          <div class="device-art">${art}</div>
          <div class="card">
            <h3 style="margin:0 0 8px 4px">Actions</h3>
            ${actionList(base, items)}
          </div>
          ${habitBars(ctx, p, d.kind === 'mouse' ? 'mouse' : 'keyboard', `${n}`)}
        </section>`;
    };
    // Mice first, then keyboards, each in the order they were found.
    // Then controllers.
    const shown = [...ctx.devices.filter((d) => d.kind === 'mouse'), ...ctx.devices.filter((d) => d.kind === 'keyboard'), ...ctx.devices.filter((d) => d.kind === 'controller')];
    const columns = shown.map(column).join('');

    return `
      <header class="page-header" style="justify-content:flex-start">
        <div class="row gap-20" style="min-width:0">
          <a class="icon-btn" href="#/devices" aria-label="Back to Devices &amp; Profiles">${icon('back', 22)}</a>
          <div class="look">
            <button type="button" class="avatar" style="background:${esc(p.color)}" data-action="look" aria-haspopup="dialog" aria-expanded="${lookOpen}" aria-label="Change picture and tile color" title="Change picture and tile color">${profileArt(p, esc)}<span class="pencil">${icon('edit', 24)}</span></button>
            ${lookOpen ? `<div class="look-menu card" role="dialog" aria-label="Picture and tile color">
              <label class="option bar" for="art-file"><span class="icon-tile">${icon('image', 18)}</span><span class="grow"><span class="title">${p.art ? 'Change picture' : 'Add a picture'}</span></span></label>
              <input id="art-file" type="file" accept="image/*" class="sr-only" data-change="art-file">
              ${p.art ? bar({ title: 'Remove picture', icon: 'trash', action: 'remove-art' }) : ''}
              <div class="field">
                <span class="label" id="tile-l">Tile color</span>
                <div class="swatches" role="radiogroup" aria-labelledby="tile-l">${swatches}${addColor}</div>
              </div>
              ${wheel.open ? colorWheelHtml(wheel.color, { apply: 'wheel-apply', cancel: 'wheel-cancel', value: 'wheel-value', hex: 'wheel-hex' }) : ''}
            </div>` : ''}
          </div>
          <div class="stack gap-4 name-slot">
            <label class="muted" for="profile-name">Edit Profile</label>
            <input id="profile-name" class="title-input name-full" value="${esc(p.name)}" maxlength="40" data-change="rename" autocomplete="off">
          </div>
        </div>
        <div class="row gap-12 wrap">
          ${isActive ? '<span class="badge">Active</span>' : '<button type="button" class="btn primary" data-action="activate">Set as active</button>'}
          <button type="button" class="btn" data-action="duplicate">${icon('copy', 16)} Duplicate</button>
          <button type="button" class="btn danger ${confirming ? 'confirm' : ''}" data-action="delete" ${onlyOne ? 'disabled title="You need at least one profile"' : ''}>${icon('trash', 16)} ${confirming ? 'Click again to delete' : 'Delete'}</button>
        </div>
      </header>

      <div class="card">
        <div class="profile-top">
          <section class="game-boxes" aria-labelledby="game-h">
            <div><div class="game-box">
              <span class="eyebrow" id="game-h">${onDesktop ? 'Used for' : 'Game'}</span>
              <b style="font-size:20px;color:#fff;overflow-wrap:anywhere">${p.linkedGame ? esc(p.linkedGame) : onDesktop ? 'Desktop' : 'No game linked'}</b>
              <span class="muted small" style="overflow-wrap:anywhere">${p.gamePath ? esc(p.gamePath) : p.linkedGame ? 'Any program with this name' : onDesktop ? 'Used whenever none of your linked games is in front.' : 'Link a game to switch to this profile while you play it, or use it for the desktop: whenever none of your linked games is in front.'}</span>
              <div class="row wrap gap-8">
                ${p.linkedGame || onDesktop ? '' : '<button type="button" class="btn primary" data-action="use-desktop">Use for desktop</button>'}
                <button type="button" class="btn" data-action="open-picker">${icon(p.linkedGame ? 'edit' : 'link', 16)} ${p.linkedGame ? 'Change game' : 'Link a game'}</button>
                ${p.linkedGame ? '<button type="button" class="btn" data-action="unlink">Unlink game</button>' : ''}
              </div>
            </div></div>
            <div>
              <div class="game-box">
                <div class="split">
                  <div class="stack gap-4">
                    <span class="label" id="auto-l">Switch to this profile automatically</span>
                    <span class="muted small">${autoText}</span>
                  </div>
                  ${toggle({ action: 'auto', checked: p.autoSwitch, labelledBy: 'auto-l' })}
                </div>
              </div>
              ${p.linkedGame ? `<div class="game-box">
                <div class="stack gap-4">
                  <span class="label">Macro overlay spot</span>
                  <span class="muted small">${!ctx.store.settings.gameOverlay
                    ? 'The macro overlay is off: turn it on in Settings → Games.'
                    : p.overlayPosition
                      ? 'This game has its own spot.'
                      : 'Uses the spot set in Settings until you move it for this game.'}</span>
                </div>
                ${api.isDesktop || p.overlayPosition ? `<div class="row wrap gap-8">
                  ${api.isDesktop ? '<button type="button" class="btn small" data-action="overlay-move">Move overlay</button>' : ''}
                  ${p.overlayPosition ? '<button type="button" class="btn small" data-action="overlay-default">Use the default spot</button>' : ''}
                </div>` : ''}
              </div>` : ''}
            </div>
          </section>
          ${overview(ctx, p)}
        </div>
        ${pickerHtml(ctx)}
      </div>

      ${columns ? `<div class="device-columns">${columns}</div>` : '<div class="empty">No devices connected.</div>'}
      ${askRoutine ? routineConfirm(ctx, p) : ''}`;
  },

  // Going to another screen cancels a half-done delete and closes the wheel.
  leave() {
    confirmDelete = '';
    wheel.open = false;
    lookOpen = false;
    askRoutine = '';
    // Only the profile it was opened in shows the game list.
    picker.open = false;
    picker.filter = '';
  },

  // The color wheel can be dragged; Esc closes it.
  mount(root, ctx) {
    // The mouse drawings load in the background: show them once they have.
    whenLoaded(() => ctx.rerender());
    if (askRoutine) {
      const yes = root.querySelector('[data-action="routine-yes"]');
      if (yes instanceof HTMLElement) yes.focus({ preventScroll: true });
      /** @param {KeyboardEvent} e */
      const onKey = (e) => {
        if (e.key !== 'Escape') return;
        e.preventDefault();
        askRoutine = '';
        ctx.rerender();
      };
      window.addEventListener('keydown', onKey, true);
      return () => window.removeEventListener('keydown', onKey, true);
    }
    if (!lookOpen) return;
    const stop = wheel.open ? mountColorWheel(root, wheel.color, (c) => previewTile(hsvToHex(c))) : () => {};
    const close = () => {
      lookOpen = false;
      wheel.open = false;
      ctx.rerender();
    };
    /** @param {KeyboardEvent} e */
    const onEsc = (e) => {
      if (e.key !== 'Escape') return;
      if (wheel.open) {
        wheel.open = false;
        ctx.rerender();
        return;
      }
      close();
      const pic = document.querySelector('[data-action="look"]');
      if (pic instanceof HTMLElement) pic.focus({ preventScroll: true });
    };
    // A click anywhere else closes the menu (and does what it was for).
    /** @param {Event} e */
    const onClick = (e) => {
      if (e.target instanceof Element && e.target.isConnected && !e.target.closest('.look')) close();
    };
    window.addEventListener('keydown', onEsc);
    document.addEventListener('click', onClick);
    return () => {
      stop();
      window.removeEventListener('keydown', onEsc);
      document.removeEventListener('click', onClick);
    };
  },

  actions: {
    look(_el, ctx) {
      lookOpen = !lookOpen;
      wheel.open = false;
      ctx.rerender();
    },
    'routine-ask'(el, ctx) {
      askRoutine = /** @type {typeof askRoutine} */ (el.dataset.value || 'all');
      ctx.rerender();
    },
    'routine-no'(_el, ctx) {
      askRoutine = '';
      ctx.rerender();
    },
    async 'routine-yes'(_el, ctx) {
      const p = ctx.profile();
      const only = askRoutine === 'all' || !askRoutine ? undefined : askRoutine;
      askRoutine = '';
      if (!p) return ctx.rerender();
      const { copied, skipped } = applyRoutinist(ctx.store, p, only);
      await ctx.commit();
      toast(`‘Habits’ applied to ${p.name}${skipped ? ` (${skipped} left out)` : ''}.`);
      return copied;
    },
    'open-wheel'(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      wheel.open = !wheel.open;
      wheel.color = hexToHsv(p.color) || { h: 220, s: 0.5, v: 0.3 };
      ctx.rerender();
    },
    'wheel-value'(el) {
      if (!(el instanceof HTMLInputElement)) return;
      wheel.color.v = Number(el.value) / 100;
      const root = el.closest('.wheel-pop');
      if (root) showColor(root, wheel.color);
      previewTile(hsvToHex(wheel.color));
    },
    'wheel-hex'(el, ctx) {
      const c = hexToHsv(/** @type {HTMLInputElement} */ (el).value);
      if (!c) {
        toast('Type a color like #2A3550.', 'error');
        return ctx.rerender();
      }
      wheel.color = c;
      ctx.rerender();
      previewTile(hsvToHex(c));
    },
    async 'wheel-apply'(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      wheel.open = false;
      p.color = hsvToHex(wheel.color);
      await ctx.commit();
    },
    'wheel-cancel'(_el, ctx) {
      wheel.open = false;
      ctx.rerender();
    },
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
    'open-picker'(_el, ctx) {
      picker.open = true;
      picker.filter = '';
      loadTab(ctx);
      ctx.rerender();
    },
    'close-picker'(_el, ctx) {
      picker.open = false;
      ctx.rerender();
    },
    'game-tab'(el, ctx) {
      picker.tab = el.dataset.value || 'steam';
      picker.filter = '';
      if (picker.tab === 'programs') picker.programs = null; // always fresh
      loadTab(ctx);
      ctx.rerender();
    },
    'game-filter'(el) {
      picker.filter = /** @type {HTMLInputElement} */ (el).value;
      // Redraw only the list, so typing isn't interrupted.
      const list = (picker.tab === 'steam' ? picker.steam : picker.programs) || [];
      const box = document.querySelector('.game-list');
      if (box) box.outerHTML = gameList(list);
    },
    async 'link-game'(el, ctx) {
      const list = (picker.tab === 'steam' ? picker.steam : picker.programs) || [];
      const g = list[Number(el.dataset.index)];
      if (g) await linkGame(ctx, g);
    },
    async 'link-typed'(_el, ctx) {
      const input = /** @type {HTMLInputElement|null} */ (document.getElementById('game-exe'));
      const name = input ? input.value.trim() : '';
      if (!name) return toast('Type the program name, like game.exe.', 'error');
      await linkGame(ctx, { name, exe: name, path: '', appId: null, source: 'program' });
    },
    async 'use-desktop'(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      setActive(ctx.store, p.id);
      await ctx.commit();
      toast(`${p.name} is your desktop profile now.`);
    },
    async unlink(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      const { id, art, gamePath } = p;
      p.linkedGame = null;
      p.gamePath = null;
      p.autoSwitch = false;
      // The game's picture goes with it; one the user picked stays.
      const unsure = !!art && typeof p.artFromGame !== 'boolean';
      if (p.artFromGame) {
        p.art = null;
        p.artFromGame = null;
      }
      await ctx.commit();
      if (!unsure || !art || !(await isGamePicture(art, gamePath || null))) return;
      const fresh = ctx.store.profiles.find((x) => x.id === id);
      if (!fresh || fresh.linkedGame || fresh.art !== art) return;
      fresh.art = null;
      await ctx.commit();
    },
    async 'remove-art'(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      p.art = null;
      p.artFromGame = null;
      await ctx.commit();
    },
    async 'art-file'(el, ctx) {
      const p = ctx.profile();
      const input = /** @type {HTMLInputElement} */ (el);
      const file = input.files && input.files[0];
      if (!p || !file) return;
      try {
        const raw = await new Promise((resolve, reject) => {
          const r = new FileReader();
          r.onload = () => resolve(String(r.result));
          r.onerror = () => reject(r.error);
          r.readAsDataURL(file);
        });
        p.art = await shrinkPicture(/** @type {string} */ (raw));
        p.artFromGame = false;
        await ctx.commit();
      } catch (err) {
        toast(`${err instanceof Error ? err.message : err}`, 'error');
      }
    },
    async color(el, ctx) {
      const p = ctx.profile();
      if (!p || !el.dataset.value) return;
      p.color = el.dataset.value;
      wheel.open = false;
      await ctx.commit();
    },
    async 'overlay-move'(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      try {
        await api.overlayEdit(true, p.id);
      } catch {
        toast("Couldn't show the overlay to move it.", 'error');
      }
    },
    async 'overlay-default'(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      p.overlayPosition = null;
      await ctx.commit();
    },
    async auto(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      if (!p.linkedGame) return toast('Link a game first.', 'error');
      p.autoSwitch = !p.autoSwitch;
      await ctx.commit();
    },
    async activate(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      setActive(ctx.store, p.id);
      await ctx.commit();
    },
    async duplicate(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      const copy = clone(p);
      copy.id = uid('p');
      copy.lastActive = null;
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
        if (b.action.type !== 'macro') continue;
        if (b.action.id && idMap[b.action.id]) b.action.id = idMap[b.action.id];
        if (b.action.more) b.action.more = b.action.more.map((id) => idMap[id] || id);
      }
      // Shared macros deleted from this profile stay deleted in the copy.
      for (const m of ctx.store.sharedMacros) {
        if (m.hiddenIn && m.hiddenIn.includes(p.id)) m.hiddenIn.push(copy.id);
      }
      // Macros shared with some profiles are shared with the copy too.
      for (const m of ctx.store.sharedMacros) {
        if (m.profiles && m.profiles.includes(p.id)) m.profiles.push(copy.id);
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
      for (const m of ctx.store.sharedMacros) {
        if (m.hiddenIn) m.hiddenIn = m.hiddenIn.filter((id) => id !== p.id);
      }
      forgetProfileInMacros(ctx.store, p.id);
      if (ctx.store.activeProfileId === p.id) ctx.store.activeProfileId = ctx.store.profiles[0].id;
      await ctx.commit();
      ctx.go('#/devices');
    },
  },
};

/**
 * Whether a profile's picture is its linked game's, for profiles saved
 * before that was kept: gets the game's picture again and compares.
 * @param {string} art
 * @param {string|null} path
 */
async function isGamePicture(art, path) {
  if (!path) return false;
  try {
    const steam = (await api.listSteamGames()).find((g) => g.path === path);
    const theirs = await api.gameArt(steam ? steam.appId : null, path);
    return !!theirs && (await samePicture(art, theirs));
  } catch {
    return false;
  }
}

/**
 * Links a game to the profile being edited, names the profile after it if it
 * still has a default name, turns on automatic switching, and fetches its
 * picture (Steam art or the program's icon).
 * @param {import('../main.js').Ctx} ctx
 * @param {Game} g
 */
async function linkGame(ctx, g) {
  const p = ctx.profile();
  if (!p) return;
  picker.open = false;
  p.linkedGame = g.source === 'steam' ? g.name : g.exe || g.name;
  p.gamePath = g.path || null;
  p.autoSwitch = true;
  if (/^New profile( \d+)?$/.test(p.name)) {
    p.name = uniqueName(
      ctx.store.profiles.filter((x) => x.id !== p.id).map((x) => x.name),
      g.name.replace(/\.exe$/i, ''),
    );
  }
  // Another game's picture doesn't stay on this one.
  if (p.artFromGame) {
    p.art = null;
    p.artFromGame = null;
  }
  const id = p.id;
  const linked = p.linkedGame;
  await ctx.commit();
  try {
    const art = await api.gameArt(g.appId, g.path || null);
    // Saving replaced the profile objects: find this one again.
    const fresh = ctx.store.profiles.find((x) => x.id === id);
    if (art && fresh) {
      const picture = await shrinkPicture(art);
      const now = ctx.store.profiles.find((x) => x.id === id);
      // Unlinked again, or linked to another game, meanwhile.
      if (!now || now.linkedGame !== linked) return;
      now.art = picture;
      now.artFromGame = true;
      await ctx.commit();
    } else if (g.source === 'steam') {
      toast("Steam hasn't saved a picture for this game yet. Use Change picture to pick one.");
    }
  } catch {
    // The game is linked; the picture is a bonus.
  }
}
