// @ts-check
// App start-up, routing and the shared context every screen receives.

import * as api from './api.js';
import { esc, notesHtml, toast } from './ui.js';
import { autolayout } from './keyboards.js';
import { bugIcon, openBugReport, openWelcome } from './dialogs.js';
import { ROUTINIST_ID, ensureRoutinist, manualDevices, moveReceiverKeys, nameOwnKeys } from './model.js';
import { devicesView } from './views/devices.js';
import { catalogView } from './views/catalog.js';
import { profileView } from './views/profile.js';
import { dpiView } from './views/dpi.js';
import { keybindsView } from './views/keybinds.js';
import { macrosView } from './views/macros.js';
import { forgetUpdateStatus, settingsView } from './views/settings.js';
import { aboutView } from './views/about.js';
import { deviceView } from './views/device.js';
import { addView } from './views/add.js';
import { useFoundDrawings, useOwnDrawings } from './mouseart.js';
import { watchButtons } from './ui.js';
import { askPlates, autodraw, serviceBuiltIn } from './autodraw.js';
import { askGkeys, showLookupNotice, showNextPrompt } from './sketchprompt.js';

/** @typedef {import('./model.js').Store} Store */
/** @typedef {import('./model.js').Profile} Profile */
/** @typedef {import('./model.js').Device} Device */

/**
 * @typedef {Object} Ctx
 * @property {Store} store             The data; edit it, then call commit().
 * @property {Device[]} devices            Real devices first, then demo ones.
 * @property {import('./model.js').SourceStatus[]} sources
 * @property {(force?: boolean) => Promise<void>} rescan  Look for devices again, then redraw. `force` re-asks every device.
 * @property {string[]} lastApply             What the last apply sent to each device.
 * @property {import('./api.js').AppInfo} info
 * @property {Record<string, string>} params   Values from the route, e.g. {id}.
 * @property {URLSearchParams} query
 * @property {() => Promise<void>} commit       Save, then redraw.
 * @property {() => Promise<void>} save         Save without redrawing (for a typed value the screen already shows).
 * @property {() => void} rerender             Redraw without saving.
 * @property {(hash: string) => void} go
 * @property {() => Profile|undefined} profile  The profile in the route, if any.
 */

/**
 * @typedef {Object} View
 * @property {(ctx: Ctx) => string} render
 * @property {Record<string, (el: HTMLElement, ctx: Ctx, ev: Event) => unknown>} [actions]
 * @property {(root: HTMLElement, ctx: Ctx) => (void | (() => void))} [mount]
 * @property {() => void} [leave]  Called when going to another screen (e.g. to cancel a half-done delete).
 * @property {string} [nav]   Which sidebar item to highlight.
 */

/** @type {{pattern: RegExp, keys: string[], view: View}[]} */
const ROUTES = [
  { pattern: /^\/devices$/, keys: [], view: devicesView },
  { pattern: /^\/mice$/, keys: [], view: catalogView },
  { pattern: /^\/profile\/([^/]+)$/, keys: ['id'], view: profileView },
  { pattern: /^\/profile\/([^/]+)\/dpi$/, keys: ['id'], view: dpiView },
  { pattern: /^\/profile\/([^/]+)\/keybinds$/, keys: ['id'], view: keybindsView },
  { pattern: /^\/profile\/([^/]+)\/macros$/, keys: ['id'], view: macrosView },
  { pattern: /^\/device\/([^/]+)$/, keys: ['device'], view: deviceView },
  { pattern: /^\/add\/(mouse|keyboard|controller)$/, keys: ['kind'], view: addView },
  { pattern: /^\/settings$/, keys: [], view: settingsView },
  { pattern: /^\/about$/, keys: [], view: aboutView },
];

const viewRoot = /** @type {HTMLElement} */ (document.getElementById('view'));

/** @type {View} */
let currentView = devicesView;
/** @type {(() => void) | void} */
let unmount;
let applyTimer = 0;

/** @type {Ctx} */
const ctx = {
  store: /** @type {Store} */ (/** @type {unknown} */ (null)),
  devices: [],
  sources: [],
  lastApply: [],
  rescan,
  info: { version: '', configPath: '', portable: false },
  params: {},
  query: new URLSearchParams(),
  commit,
  save,
  rerender: render,
  go(hash) {
    if (location.hash === hash) render();
    else location.hash = hash;
  },
  profile() {
    // The Routinist is edited like a profile (Map Keybinds) but isn't one.
    if (ctx.params.id === ROUTINIST_ID) return ensureRoutinist(ctx.store);
    return ctx.store.profiles.find((p) => p.id === ctx.params.id);
  },
};

/** Saves without redrawing, so typing and Tab aren't interrupted. */
async function save() {
  try {
    ctx.store = await api.saveStore(ctx.store);
  } catch (err) {
    toast(`Couldn't save: ${err}`, 'error');
    ctx.store = await api.loadStore();
    render();
  }
  scheduleApply();
}

async function commit() {
  try {
    ctx.store = await api.saveStore(ctx.store);
  } catch (err) {
    toast(`Couldn't save: ${err}`, 'error');
    // Reload what is actually saved so the screen doesn't show unsaved data.
    ctx.store = await api.loadStore();
  }
  render();
  scheduleApply();
}

let lastScanAt = 0;
let scanTimer = 0;

/** @param {boolean} [force] */
async function rescan(force = false) {
  lastScanAt = Date.now();
  try {
    const scan = await api.scanDevices(ctx.store.settings, force);
    // Real devices first, so screens that show "the mouse" pick a real one.
    // Then devices added by hand, then pretend ones.
    ctx.devices = [...scan.devices, ...manualDevices(ctx.store.settings)].sort((a, b) => Number(a.simulated) - Number(b.simulated));
    ctx.sources = scan.sources;
    nameOwnKeys(ctx.devices);
    if (moveReceiverKeys(ctx.store.settings, ctx.devices)) await ctx.commit();
  } catch (err) {
    toast(`Couldn't look for devices: ${err}`, 'error');
  }
  render();
  scheduleApply();
  // Mice with no drawing: their sketches (autodraw.js), and the prompt
  // when one waits.
  askPlates(ctx, showNextPrompt);
  autodraw(ctx, showNextPrompt, force);
  autolayout(ctx);
  if (ctx.store.settings.welcomeSeen) askGkeys(ctx);
}

/** Sends the active profile to the devices, at most a few times a second. */
function scheduleApply() {
  window.clearTimeout(applyTimer);
  applyTimer = window.setTimeout(async () => {
    try {
      const log = await api.applyProfile(ctx.store.activeProfileId);
      log.forEach((line) => console.debug('[apply]', line));
      ctx.lastApply = log;
      if (currentView.nav === 'settings') render();
    } catch (err) {
      toast(`Couldn't apply profile: ${err}`, 'error');
    }
  }, 300);
}

function route() {
  const hash = location.hash.replace(/^#/, '') || '/devices';
  const [path, query = ''] = hash.split('?');
  for (const r of ROUTES) {
    const m = r.pattern.exec(path);
    if (m) {
      /** @type {Record<string, string>} */
      const params = {};
      r.keys.forEach((k, i) => {
        params[k] = decodeURIComponent(m[i + 1]);
      });
      return { view: r.view, params, query: new URLSearchParams(query) };
    }
  }
  return { view: devicesView, params: {}, query: new URLSearchParams() };
}

/** Scrolling boxes inside a screen whose position survives a redraw. */
const KEEP_SCROLL = '.steps, .game-list, [data-keep-scroll]';

/**
 * Something that identifies a focused field across a redraw: its id, or
 * its handler and row number.
 * @param {Element | null} el
 */
function focusKey(el) {
  if (!(el instanceof HTMLElement) || !viewRoot.contains(el)) return '';
  if (el.id) return `#${el.id}`;
  const d = el.dataset;
  const handler = d.change || d.input || d.action;
  return handler ? `${handler}|${d.index || ''}|${d.input || ''}|${d.value || ''}` : '';
}

/** Text fields whose typing (and cursor) survive a redraw. */
const TEXT_TYPES = ['text', 'search', 'url', 'tel', 'email', 'password', 'number'];

/**
 * What's being typed in the focused text field: its text, its cursor and the
 * value it was drawn with (fields save when you leave them, so a redraw in
 * between, e.g. a battery reading coming in, would put the old text back).
 * @param {Element | null} el
 */
function typingIn(el) {
  const text = (el instanceof HTMLInputElement && TEXT_TYPES.includes(el.type)) || el instanceof HTMLTextAreaElement;
  if (!text) return null;
  const f = /** @type {HTMLInputElement | HTMLTextAreaElement} */ (el);
  let start = null;
  let end = null;
  let dir = /** @type {'forward'|'backward'|'none'|undefined} */ (undefined);
  try {
    start = f.selectionStart;
    end = f.selectionEnd;
    dir = f.selectionDirection || undefined;
  } catch {
    // Number fields have no cursor to read.
  }
  return { value: f.value, drawn: f.defaultValue, start, end, dir };
}

/**
 * Puts back what was being typed, unless the saved value itself changed.
 * @param {Element | null} el
 * @param {ReturnType<typeof typingIn>} t
 */
function keepTyping(el, t) {
  if (!t || !((el instanceof HTMLInputElement && TEXT_TYPES.includes(el.type)) || el instanceof HTMLTextAreaElement)) return;
  if (el.value === t.drawn && t.value !== t.drawn) el.value = t.value;
  if (t.start === null || t.end === null) return;
  try {
    el.setSelectionRange(t.start, t.end, t.dir);
  } catch {
    // Number fields have no cursor to set.
  }
}

/** @param {string} key */
function findFocus(key) {
  if (!key) return null;
  if (key.startsWith('#')) return document.getElementById(key.slice(1));
  for (const el of viewRoot.querySelectorAll('[data-change], [data-input], [data-action]')) {
    if (focusKey(el) === key) return el;
  }
  return null;
}

function render() {
  useOwnDrawings(ctx.store && ctx.store.settings ? ctx.store.settings.mouseDrawings : {});
  useFoundDrawings(ctx.store && ctx.store.settings ? ctx.store.settings.foundDrawings : {});
  const r = route();
  const sameScreen = r.view === currentView && JSON.stringify(r.params) === JSON.stringify(ctx.params);
  if (!sameScreen) {
    viewRoot.scrollTop = 0;
    if (currentView.leave) currentView.leave();
  }
  // Redrawing the same screen (e.g. after a save) keeps where you were:
  // the page's scroll, scrolling lists, and the focused field.
  const pageScroll = [viewRoot.scrollTop, document.scrollingElement ? document.scrollingElement.scrollTop : 0];
  const boxScroll = sameScreen ? [...viewRoot.querySelectorAll(KEEP_SCROLL)].map((b) => b.scrollTop) : [];
  const focused = sameScreen ? focusKey(document.activeElement) : '';
  const typing = sameScreen ? typingIn(document.activeElement) : null;
  currentView = r.view;
  ctx.params = r.params;
  ctx.query = r.query;

  // A profile route for a profile that no longer exists goes home.
  if (ctx.params.id && !ctx.profile()) {
    location.hash = '#/devices';
    return;
  }
  // The Routinist only has Map Keybinds.
  if (ctx.params.id === ROUTINIST_ID && currentView !== keybindsView) {
    location.hash = `#/profile/${ROUTINIST_ID}/keybinds`;
    return;
  }

  if (unmount) unmount();
  viewRoot.innerHTML = currentView.render(ctx);
  if (sameScreen) {
    viewRoot.querySelectorAll(KEEP_SCROLL).forEach((b, i) => {
      if (boxScroll[i] !== undefined) b.scrollTop = boxScroll[i];
    });
    viewRoot.scrollTop = pageScroll[0];
    if (document.scrollingElement) document.scrollingElement.scrollTop = pageScroll[1];
    const again = findFocus(focused);
    if (again instanceof HTMLElement) {
      again.focus({ preventScroll: true });
      keepTyping(again, typing);
    }
  }
  unmount = currentView.mount ? currentView.mount(viewRoot, ctx) : undefined;

  const nav = currentView.nav || 'devices';
  document.querySelectorAll('.nav a').forEach((a) => {
    if (a instanceof HTMLElement && a.dataset.nav === nav) a.setAttribute('aria-current', 'page');
    else a.removeAttribute('aria-current');
  });
}

/**
 * Runs a screen's handler for elements marked data-action / data-change / data-input.
 * @param {Event} ev
 * @param {'action'|'change'|'input'} attr
 */
function dispatch(ev, attr) {
  const found = ev.target instanceof Element ? ev.target.closest(`[data-${attr}]`) : null;
  // Parts of a drawing (SVG) can be clicked too; handlers only read its dataset.
  if (!(found instanceof HTMLElement || found instanceof SVGElement) || !viewRoot.contains(found)) return;
  const target = /** @type {HTMLElement} */ (found);
  const name = target.dataset[attr];
  const handler = name && currentView.actions ? currentView.actions[name] : undefined;
  if (!handler) return;
  if (attr === 'action') ev.preventDefault();
  Promise.resolve(handler(target, ctx, ev)).catch((err) => toast(String(err), 'error'));
}

viewRoot.addEventListener('click', (ev) => dispatch(ev, 'action'));
viewRoot.addEventListener('change', (ev) => dispatch(ev, 'change'));
viewRoot.addEventListener('input', (ev) => dispatch(ev, 'input'));

// Links marked data-external open in the normal browser, not inside the app.
document.addEventListener('click', (ev) => {
  const a = ev.target instanceof Element ? ev.target.closest('a[data-external]') : null;
  if (a instanceof HTMLAnchorElement) {
    ev.preventDefault();
    api.openExternal(a.href).catch((err) => toast(`Couldn't open link: ${err}`, 'error'));
  }
});

window.addEventListener('hashchange', render);

// The web view's own shortcuts: F5 would reload the app, F3 opens a search
// box that takes the keyboard, F7 asks about a text cursor. Not in a browser,
// where they're the browser's.
if (api.isDesktop) {
  window.addEventListener('keydown', (e) => {
    const ctrl = e.ctrlKey && !e.altKey && ['KeyF', 'KeyG', 'KeyJ', 'KeyP', 'KeyR', 'KeyU'].includes(e.code);
    if (ctrl || ['F3', 'F5', 'F7'].includes(e.code)) e.preventDefault();
  }, true);
}

// An (i)'s explanation is placed on the screen itself (not inside its box),
// so a scrolling list or a window around it can't cut it off. Below the (i),
// or above it near the bottom, and kept inside the window.
/** @param {Event} ev */
function placeTip(ev) {
  const tip = ev.target instanceof Element ? ev.target.closest('.info-tip') : null;
  const pop = tip ? tip.querySelector('.tip-pop') : null;
  const btn = tip ? tip.firstElementChild : null;
  if (!(pop instanceof HTMLElement) || !btn) return;
  const r = btn.getBoundingClientRect();
  pop.style.position = 'fixed';
  pop.style.transform = 'none';
  pop.style.left = '0px';
  pop.style.top = '0px';
  const w = pop.offsetWidth;
  const h = pop.offsetHeight;
  const left = Math.min(Math.max(8, r.left + r.width / 2 - w / 2), window.innerWidth - w - 8);
  const top = r.bottom + 8 + h > window.innerHeight - 8 ? r.top - 8 - h : r.bottom + 8;
  pop.style.left = `${left}px`;
  pop.style.top = `${Math.max(8, top)}px`;
}
document.addEventListener('mouseover', placeTip);
document.addEventListener('focusin', placeTip);

// Auto-refresh without polling: the app tells us when devices come and go,
// and we take a quick look when the window comes back into focus.
// A mouse's Back/Forward side buttons would act like a browser's Back
// button and leave the screen (e.g. in the middle of recording a macro).
// The app has its own back buttons, so they do nothing here.
for (const type of ['mousedown', 'mouseup', 'auxclick']) {
  window.addEventListener(
    type,
    (e) => {
      const button = /** @type {MouseEvent} */ (e).button;
      if (button === 3 || button === 4) e.preventDefault();
    },
    true,
  );
}

// A game's profile was switched to (or back from) automatically.
api.onStoreChanged(async () => {
  try {
    const before = new Set(ctx.store.profiles.map((p) => p.id));
    ctx.store = await api.loadStore();
    for (const p of ctx.store.profiles) {
      if (!before.has(p.id) && p.linkedGame) toast(`Added a profile for ${p.linkedGame}.`);
    }
    render();
  } catch {
    // Keep showing what we have.
  }
});

// A check (at start or once a day) found a newer version.
api.onUpdateAvailable(() => {
  forgetUpdateStatus();
  toast('A new version of FreeTheInput is available: see Settings → Updates.', 'info', 8000);
  if (currentView.nav === 'settings') render();
});

api.onDevicesChanged(() => {
  window.clearTimeout(scanTimer);
  scanTimer = window.setTimeout(() => rescan(false), 700);
});
window.addEventListener('focus', () => {
  // Not while a color picker is open: the redraw after the scan would
  // close it (its window taking focus and giving it back counts too).
  const a = document.activeElement;
  if (a instanceof HTMLInputElement && a.type === 'color') return;
  if (ctx.store && Date.now() - lastScanAt > 10000) rescan(false);
});

/**
 * After an update: its patch notes, once, in a window ("What's new in
 * 0.1.2"). Closing it forgets them.
 */
/** @param {() => void} [after]  Then this (also when there are no notes). */
function whatsNew(after) {
  const n = ctx.store.settings.updateNotes;
  if (!n) {
    if (after) after();
    return;
  }
  if (n.version !== ctx.info.version) {
    // Notes for a version that didn't get installed.
    ctx.store.settings.updateNotes = null;
    commit();
    if (after) after();
    return;
  }
  const box = document.createElement('div');
  box.className = 'modal-backdrop';
  box.innerHTML = `
    <div class="modal card" role="dialog" aria-modal="true" aria-labelledby="wn-h">
      <div class="stack gap-4">
        <span class="eyebrow">Updated</span>
        <h2 id="wn-h">What's new in ${esc(n.version)}</h2>
      </div>
      <div class="notes-box" tabindex="0">${n.notes.trim() ? notesHtml(n.notes) : '<p class="muted">No notes came with this version.</p>'}</div>
      <div class="row" style="justify-content:flex-end"><button type="button" class="btn primary" data-wn-close>Got it</button></div>
    </div>`;
  const close = () => {
    box.remove();
    window.removeEventListener('keydown', onKey, true);
    ctx.store.settings.updateNotes = null;
    commit();
    if (after) after();
  };
  /** @param {KeyboardEvent} e */
  const onKey = (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      close();
    }
  };
  box.addEventListener('click', (e) => {
    const t = e.target;
    if (t === box || (t instanceof Element && t.closest('[data-wn-close]'))) close();
  });
  window.addEventListener('keydown', onKey, true);
  document.body.appendChild(box);
  const btn = box.querySelector('[data-wn-close]');
  if (btn instanceof HTMLElement) btn.focus();
}

async function start() {
  // Every button a bar, as screens and windows draw.
  watchButtons();
  try {
    const [store, info] = await Promise.all([api.loadStore(), api.appInfo()]);
    ctx.store = store;
    ctx.info = info;
  } catch (err) {
    viewRoot.innerHTML = `<div class="card error-card"><h1>FreeTheInput couldn't start</h1><p>${esc(err)}</p></div>`;
    return;
  }
  const version = document.getElementById('version');
  if (version) version.textContent = `FTI Ver. ${ctx.info.version}${ctx.info.build ? ` · ${ctx.info.build}` : ''}`;
  await serviceBuiltIn();
  if (!api.isDesktop) document.body.classList.add('browser-preview');
  render();
  // First start: the welcome, then any update's notes, then (once, also
  // after an update) the notice about the sketch service: nothing is sent
  // to it before that.
  const notice = () => showLookupNotice(ctx, () => {
    autodraw(ctx, showNextPrompt);
    autolayout(ctx);
  });
  if (!ctx.store.settings.welcomeSeen) openWelcome(ctx, true, () => whatsNew(notice));
  else whatsNew(notice);
  const report = document.getElementById('report-bug');
  if (report) {
    report.insertAdjacentHTML('afterbegin', bugIcon(18));
    report.addEventListener('click', () => openBugReport(ctx));
  }
  if (ctx.info.carriedFrom) {
    toast(`New portable copy: brought over your settings from ${ctx.info.carriedFrom}`, 'info', 8000);
  }
  await rescan();
}

start();
