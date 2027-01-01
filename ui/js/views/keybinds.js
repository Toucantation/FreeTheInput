// @ts-check
// Map Keybinds: choose what each mouse button, keyboard key or game
// controller button does.

import {
  CONTROLLER_BUTTONS, DEFAULT_MOUSE_BUTTONS, MEDIA_FUNCTIONS, MOUSE_FUNCTIONS, ROUTINIST_ID, controllerBindings,
  allMacros, bindingsOf, canCopyAction, codeLabel, copyBinding, describeAction, ensureRoutinist, getBinding, keyName, macroIds,
  recognizedSummary, setBinding, shortName,
  isBasic,
} from '../model.js';
import { gkeyLearnHeard, gkeyLearnStart, gkeyLearnStop, onMouseButton, pickButtons } from '../api.js';
import { keyboardMap, layoutKeys } from '../keyboard-layout.js';
import { KEY_LIST, bestKey, keyChoice, matchRank } from '../key-list.js';
import {
  addKeyToLayout, editing, editorActions, editorCard, editorChanges, editorGkey, editorKey, leaveEditor, mountEditor, openEditor, savedLayout,
  sizePrompt, useKeyboard,
} from './layout-editor.js';
import { OWN, drawingButtons, drawingFor, drawingLabel, drawingSvg, isGeneral, markButtons, placeLabels, slotId, whenLoaded } from '../mouseart.js';
import { plated } from '../plates.js';
import { mouseInfo, stageActions, stageEditor } from './dpi.js';
import { habitsMark, esc, icon, infoTip, backFor, openedFrom, pageHeader, profileNav, withFrom, rememberDevice, takeoverCard, toast, toggle } from '../ui.js';
import { controllerArt } from '../controllers.js';

/** @typedef {import('../model.js').Profile} Profile */

/** The keys that can be held to switch a button's macro. */
const SWITCH_MODS = /** @type {const} */ ([
  ['ctrl', 'Ctrl'],
  ['shift', 'Shift'],
  ['alt', 'Alt'],
]);

/**
 * "Switch between macros" under the macro list: an on/off switch, the
 * macros this button switches between (the one picked as above comes
 * first), and the keys held to pick the next or previous one.
 * @param {import('../model.js').Action} action
 * @param {{macro: import('../model.js').Macro, shared: boolean}[]} macros
 * @param {string} device
 */
function switchBox(action, macros, device) {
  const on = !!action.switching;
  const what = device === 'mouse' ? 'button' : device === 'controller' ? 'button' : 'key';
  const head = `<div class="row between gap-12" style="align-items:center">
      <div class="stack gap-4">
        <span id="switch-h" style="font-weight:600">Switch between macros</span>
        <span class="muted small">Keep this ${what} for several macros, and hold a key while pressing it to pick which one it runs. The in-game overlay shows the one picked.</span>
      </div>
      ${toggle({ action: 'switching', checked: on, labelledBy: 'switch-h' })}
    </div>`;
  if (!on) return `<div class="switch-box">${head}</div>`;
  const name = (/** @type {string} */ id) => macros.find((m) => m.macro.id === id)?.macro.name || 'Deleted macro';
  const ids = macroIds(action);
  const rows = ids
    .map((id, i) => `<li><span class="switch-n">${i + 1}</span><span class="grow">${esc(name(id))}</span>${i === 0
      ? '<span class="muted small">picked above</span>'
      : `<button type="button" class="btn small" data-action="switch-remove" data-value="${esc(id)}" aria-label="Take ${esc(name(id))} out">Remove</button>`}</li>`)
    .join('');
  const left = macros.filter((m) => !ids.includes(m.macro.id));
  const add = left.length
    ? `<select class="input" style="width:auto;min-height:36px" data-change="switch-add" aria-label="Add a macro to switch to"><option value="">+ Add a macro…</option>${left
        .map((m) => `<option value="${esc(m.macro.id)}">${esc(m.macro.name)}</option>`)
        .join('')}</select>`
    : '<span class="muted small">Every macro is in the list.</span>';
  const pick = (/** @type {'next'|'back'} */ which) => {
    const now = action[which] || '';
    const options = (which === 'back' ? [['', 'Off']] : []).concat(SWITCH_MODS.map(([v, l]) => [v, l]));
    return `<select class="input" style="width:auto;min-height:36px" data-change="switch-${which}" aria-label="${which === 'next' ? 'Key for the next macro' : 'Key for the previous macro'}">${options
      .map(([v, l]) => `<option value="${v}" ${v === now ? 'selected' : ''}>${l}</option>`)
      .join('')}</select>`;
  };
  const clash = action.next && action.back && action.next === action.back;
  return `<div class="switch-box">${head}
    <ol class="switch-list">${rows}</ol>
    <div class="row wrap gap-8" style="align-items:center">${add}</div>
    ${ids.length < 2 ? '<span class="muted small">Add at least one more macro to switch between.</span>' : ''}
    <div class="switch-combos">
      <span class="muted small">Next macro</span><span class="row gap-8" style="align-items:center">${pick('next')}<span class="muted small">+ this ${what}</span></span>
      <span class="muted small">Previous macro</span><span class="row gap-8" style="align-items:center">${pick('back')}${action.back ? `<span class="muted small">+ this ${what}</span>` : ''}</span>
    </div>
    ${clash ? '<span class="small" style="color:var(--danger)">Next and previous use the same key; pick different ones.</span>' : ''}
  </div>`;
}
/** @typedef {import('../model.js').Action} Action */

const CATEGORIES = [
  { id: 'keystroke', label: 'Keystroke' },
  { id: 'mouseFunction', label: 'Mouse function' },
  { id: 'macro', label: 'Macro' },
  { id: 'media', label: 'Media' },
  { id: 'launch', label: 'Launch program' },
  { id: 'disabled', label: 'Disabled' },
];

/** Where the numbered dots sit on the mouse drawing. */
const MARKERS = /** @type {Record<string, [number, number]>} */ ({
  left: [66, 58], right: [142, 58], middle: [128, 34], side_front: [0, 145], side_back: [0, 185], dpi: [128, 87],
});

const state = {
  /** Mouse button being edited, or '' (none: each time the page opens). */
  mouseSel: '',
  /** Controller button being edited. */
  padSel: '',
  /** Keyboard key code being edited, e.g. "CapsLock". */
  keySel: '',
  /** Category picked in the panel before anything is assigned. */
  cat: '',
  /** '' | 'output' (keystroke to send) | 'input' (key to remap) */
  capturing: '',
  /**
   * While setting up G-keys: the key numbers pressed so far (G1 first) and
   * how many G-keys the keyboard has.
   * @type {{heard: number[], total: number} | null}
   */
  learn: null,
  /** The keyboard and the mouse being edited (device ids); '' = the first. */
  kbId: '',
  mouseId: '',
  /** The device id in the address last used (from a device's card). */
  cardId: '',
  /** What's typed in the keystroke list's search box, and on which tab. */
  keySearch: '',
  searchFor: '',
  /** A key just pressed that isn't on the keyboard drawing (offered to add). */
  unplaced: '',
  /** The "Copy to other profiles" window: the ticked profile ids, or null while closed. */
  copyPick: /** @type {string[] | null} */ (null),
};

/**
 * The profiles a button's setting can be copied to: every other profile,
 * and ‘Habits’ (first) unless it's the one being edited.
 * @param {import('../main.js').Ctx} ctx
 * @param {Profile} p
 * @returns {Profile[]}
 */
function copyTargets(ctx, p) {
  const others = ctx.store.profiles.filter((x) => x.id !== p.id);
  return p.id === ROUTINIST_ID ? others : [ensureRoutinist(ctx.store), ...others];
}

/**
 * The "Copy to other profiles" window: every other profile with a tick box
 * and what this button does there now.
 * @param {import('../main.js').Ctx} ctx
 * @param {Profile} p
 * @param {'mouse'|'keyboard'|'controller'} device
 * @param {import('../model.js').Binding} binding
 * @param {string} what  The button's or key's name.
 */
function copyPicker(ctx, p, device, binding, what) {
  const pick = state.copyPick || [];
  const targets = copyTargets(ctx, p);
  const usable = targets.filter((x) => canCopyAction(ctx.store, p, x, binding.action));
  const all = usable.length > 0 && usable.every((x) => pick.includes(x.id));
  const doing = bindingText(ctx, p, binding);
  const rows = targets
    .map((x) => {
      const routine = x.id === ROUTINIST_ID;
      const ok = canCopyAction(ctx.store, p, x, binding.action);
      const there = getBinding(bindingsOf(x, device), binding.input);
      const now = there ? bindingText(ctx, x, there) : 'Default';
      const same = !!there && JSON.stringify(there.action) === JSON.stringify(binding.action) && (there.label || null) === (binding.label || null);
      let sub = same ? 'Already the same' : `Now: ${now}`;
      if (!ok) sub = 'Only macros shared with every profile can go in ' + habitsMark();
      const on = ok && pick.includes(x.id);
      return `<label class="share-row ${ok ? '' : 'here'}">
          <span class="share-avatar" style="background:${routine ? 'var(--accent)' : esc(x.color)};${routine ? 'color:var(--accent-ink)' : ''}">${routine ? 'H' : esc((x.name.trim()[0] || '?').toUpperCase())}</span>
          <span class="grow"><span class="row gap-4" style="align-items:center"><span class="title">${routine ? habitsMark() : esc(x.name)}</span>${routine ? infoTip('copy-routine-tip', 'Adds this to your <b>' + habitsMark() + '</b>: the buttons and keys you set the same way in every game. It doesn\'t change any profile now; <b>Apply</b> on a profile\'s page copies your ' + habitsMark() + ' into that profile.', 'What does copying to Habits do?') : ''}</span><span class="muted small">${esc(sub)}</span></span>
          <input type="checkbox" class="check" data-change="copy-tick" data-value="${esc(x.id)}" ${on ? 'checked' : ''} ${ok ? '' : 'disabled'}>
        </label>`;
    })
    .join('');
  return `<div class="modal-backdrop" data-action="copy-cancel">
      <div class="modal card" role="dialog" aria-modal="true" aria-labelledby="copy-h" data-modal data-action="inside-modal">
        <div class="stack gap-4">
          <h2 id="copy-h">Copy to other profiles</h2>
          <span class="muted small">${esc(what)} will do <b style="color:#fff">${esc(doing)}</b> in the profiles you tick, in place of what it does there now. Nothing else in them changes.</span>
        </div>
        <div class="row between">
          <span class="muted small">${pick.length} of ${usable.length} ticked</span>
          <button type="button" class="btn small" data-action="copy-all" ${usable.length ? '' : 'disabled'}>${all ? 'Untick all' : 'Tick all'}</button>
        </div>
        <div class="share-list" data-keep-scroll>${rows}</div>
        <div class="row gap-12" style="justify-content:flex-end">
          <button type="button" class="btn" data-action="copy-cancel">Cancel</button>
          <button type="button" class="btn primary" data-action="copy-save" ${pick.length ? '' : 'disabled'}>${pick.length ? `Copy to ${pick.length}` : 'Copy'}</button>
        </div>
      </div>
    </div>`;
}

/**
 * The keyboard or mouse being edited: the one picked (from its card or the
 * picker), else the first one found.
 * @param {import('../main.js').Ctx} ctx
 * @param {'mouse'|'keyboard'} kind
 */
function picked(ctx, kind) {
  const id = kind === 'keyboard' ? state.kbId : state.mouseId;
  return ctx.devices.find((d) => d.kind === kind && d.id === id) || ctx.devices.find((d) => d.kind === kind);
}

/**
 * The list of keys to pick a keystroke from, grouped, with the ones not
 * matching the search hidden and the best match marked.
 * @param {string} current  The key assigned now, if any.
 */
function keyListHtml(current) {
  const best = bestKey(state.keySearch);
  const cur = current.toLowerCase();
  /** @type {Map<string, string[]>} */
  const groups = new Map();
  for (const k of KEY_LIST) {
    const hidden = matchRank(k, state.keySearch) < 0;
    const on = k.key.toLowerCase() === cur;
    const cls = ['key-opt', best && best.key === k.key ? 'best' : ''].filter(Boolean).join(' ');
    const html = `<button type="button" class="${cls}" role="option" aria-selected="${on}" data-action="pick-key" data-value="${esc(k.key)}" data-group="${esc(k.group)}"${hidden ? ' hidden' : ''}>${esc(k.label)}</button>`;
    groups.set(k.group, [...(groups.get(k.group) || []), html]);
  }
  // A group with nothing matching the search is hidden, heading too.
  return [...groups.entries()]
    .map(([g, items]) => `<div class="key-group" data-group="${esc(g)}"${items.every((h) => h.includes(' hidden>')) ? ' hidden' : ''}><span class="eyebrow">${esc(g)}</span><div class="key-opts">${items.join('')}</div></div>`)
    .join('');
}

/**
 * Filters the key list in place as the search changes (no redraw, so typing
 * isn't interrupted), marks the best match and scrolls to it.
 * @param {ParentNode} root
 */
function filterKeyList(root) {
  const best = bestKey(state.keySearch);
  root.querySelectorAll('.key-opt').forEach((el) => {
    if (!(el instanceof HTMLElement)) return;
    const k = KEY_LIST.find((x) => x.key === el.dataset.value);
    el.hidden = !k || matchRank(k, state.keySearch) < 0;
    el.classList.toggle('best', !!best && best.key === el.dataset.value);
  });
  root.querySelectorAll('.key-group').forEach((g) => {
    if (g instanceof HTMLElement) g.hidden = !g.querySelector('.key-opt:not([hidden])');
  });
  const none = root.querySelector('.key-none');
  if (none instanceof HTMLElement) none.hidden = !!root.querySelector('.key-opt:not([hidden])');
  const mark = root.querySelector('.key-opt.best');
  if (mark instanceof HTMLElement) mark.scrollIntoView({ block: 'nearest' });
}

/**
 * Assigns a keystroke from the list, keeping the modifiers already set.
 * @param {import('../main.js').Ctx} ctx
 * @param {string} key
 */
function pickKey(ctx, key) {
  const { list, input } = context(ctx);
  const b = getBinding(list, input);
  const was = b && b.action.type === 'keystroke' ? b.action : null;
  setBinding(list, input, { type: 'keystroke', key, ctrl: !!(was && was.ctrl), shift: !!(was && was.shift), alt: !!(was && was.alt) });
  state.capturing = '';
  state.cat = '';
  // The whole list again, with the key just picked marked, so other keys
  // can be tried without clearing the search first.
  state.keySearch = '';
  // Also the box itself: the redraw keeps what's typed in a focused box.
  const box = document.getElementById('key-search');
  if (box instanceof HTMLInputElement) box.value = '';
  return ctx.commit();
}

/**
 * A picker for which keyboard or mouse to edit, when there's more than one.
 * @param {import('../main.js').Ctx} ctx
 * @param {'mouse'|'keyboard'} kind
 */
function devicePicker(ctx, kind) {
  const all = ctx.devices.filter((d) => d.kind === kind);
  if (all.length < 2) return '';
  const current = picked(ctx, kind);
  return `<select class="input" style="width:auto;min-height:36px" data-change="pick-${kind}" aria-label="Which ${kind}">${all
    .map((d) => `<option value="${esc(d.id)}"${current && d.id === current.id ? ' selected' : ''}>${esc(shortName(d.name))}</option>`)
    .join('')}</select>`;
}

/** Asks the app what's been pressed while setting up G-keys. */
let learnTimer = 0;

/** Stops setting up G-keys; saves what was pressed if `save`. */
async function endLearning(/** @type {import('../main.js').Ctx} */ ctx, save) {
  window.clearInterval(learnTimer);
  learnTimer = 0;
  const ids = await gkeyLearnStop();
  const learn = state.learn;
  state.learn = null;
  if (save && learn) {
    const heard = ids.length ? ids : learn.heard;
    if (heard.length) {
      ctx.store.settings.gkeyIds = heard;
      await ctx.commit();
      toast(`G-keys set up: G1–G${heard.length}`);
      return;
    }
  }
  ctx.rerender();
}

/**
 * Set while this screen is open: called when a button is pressed on a mouse
 * whose buttons FreeTheInput handles, to select that button.
 * @type {((e: {button: string, down: boolean}) => void) | null}
 */
let onPress = null;
onMouseButton((e) => {
  if (onPress) onPress(e);
});

/**
 * G-keys on the connected keyboard that are reported by number and need
 * setting up (the G915 X's G1–G9); 0 if none.
 * @param {import('../main.js').Ctx} ctx
 */
function gkeyCount(ctx) {
  const kb = picked(ctx, 'keyboard');
  return kb ? kb.gkeys || 0 : 0;
}

/**
 * Keys beyond the usual ones on the connected keyboard (a Razer
 * BlackWidow's M1–M5, which type F13–F17).
 * @param {import('../main.js').Ctx} ctx
 */
function extraKeys(ctx) {
  const kb = picked(ctx, 'keyboard');
  return kb && kb.extraKeys ? kb.extraKeys : [];
}

/**
 * The G-key note above the keyboard drawing, with "Set up G-keys" for
 * keyboards whose G-keys send numbers (G HUB hands them out, so FreeTheInput
 * learns them: press G1, G2, … in order).
 * @param {import('../main.js').Ctx} ctx
 */
function gkeyNote(ctx) {
  const board = picked(ctx, 'keyboard');
  // Only Logitech keyboards have G-keys.
  if (board && board.source !== 'logitech' && !board.gkeys && !state.learn) return '';
  const total = gkeyCount(ctx);
  const learn = state.learn;
  if (learn) {
    const next = learn.heard.length + 1;
    const dots = Array.from({ length: learn.total }, (_, n) => `<span class="keycap small" style="opacity:${n < learn.heard.length ? 1 : 0.35}">G${n + 1}</span>`).join('');
    return `
        <div class="notice" role="status" aria-live="polite">
          <div class="row between" style="flex-wrap:wrap;gap:12px">
            <b style="color:#fff">Press G${next} on your keyboard</b>
            <span class="row" style="gap:8px">
              <button type="button" class="btn" data-action="gkeys-done" ${learn.heard.length ? '' : 'disabled'}>Done</button>
              <button type="button" class="btn" data-action="gkeys-cancel">Cancel</button>
            </span>
          </div>
          <p class="muted small" style="margin:8px 0">Press each G-key once, in order. A key pressed again is skipped. If your keyboard has fewer G-keys, press Done after the last one. G-keys do nothing else until you're done.</p>
          <div class="row" style="gap:6px;flex-wrap:wrap">${dots}</div>
        </div>`;
  }
  const saved = ctx.store.settings.gkeyIds || [];
  // Sending numbers (set up in G HUB), and not switched over.
  const numbered = !!(board && board.gkeysNumbered) && ctx.store.settings.gkeysAsFkeys !== true;
  const fkeys = !ctx.store.settings.gkeysOff && !numbered;
  return `
        <div class="row between" style="flex-wrap:wrap;gap:12px">
          <p class="muted small" style="margin:0;flex:1 1 320px">${total
            ? (fkeys
              ? `G1–G${total} on your keyboard: press one, or click it here, to change it. One you haven't changed does nothing.`
              : numbered
                ? `G1–G${total} on your keyboard: press one, or click it here, to change it. They're set up in G HUB, so they send numbers that can change after a restart. ${saved.length ? `Set up here (G1–G${saved.length}).` : 'Click Set up G-keys so FreeTheInput knows which is which'}${saved.length ? ' If one picks the wrong key, use Let FreeTheInput handle them, which fixes it for good.' : ', or let FreeTheInput handle them, which needs no setup.'}`
                : `Your G-keys type F13–F${12 + total}, and FreeTheInput leaves them alone: Settings → Read F13–F21 as G-keys is off.`)
            : 'G1–G5 work on Logitech keyboards that have them: press one, or click it here, to change it. On older keyboards, G-keys only report presses once one is changed, and then FreeTheInput handles all of them, so set the others too.'}</p>
          ${numbered ? `<span class="row wrap gap-8"><button type="button" class="btn" data-action="gkeys-take">Let FreeTheInput handle them</button><button type="button" class="btn" data-action="gkeys-setup">${saved.length ? 'Set up G-keys again' : 'Set up G-keys'}</button></span>` : ''}
        </div>`;
}

/**
 * The mouse's drawing and its file, once loaded (null until then, and the
 * old outline is drawn meanwhile).
 * @param {import('../main.js').Ctx} ctx
 * @param {import('../model.js').Device | undefined} mouse
 * @returns {{file: string, svg: string} | null}
 */
function mouseDrawing(ctx, mouse) {
  const file = drawingFor(mouse || { name: '', usbId: null }, ctx.store.settings.mouseModels);
  if (!file) return null;
  const svg = plated(drawingSvg(file), mouse, ctx.store.settings);
  return svg ? { file, svg } : null;
}

/**
 * @param {import('../main.js').Ctx} ctx
 * @param {Profile} p
 */
function macros(ctx, p) {
  return allMacros(ctx.store, p);
}

/** @param {import('../main.js').Ctx} ctx */
function context(ctx) {
  const p = /** @type {Profile} */ (ctx.profile());
  const asked = ctx.query.get('device');
  /** @type {import('../model.js').BindKind} */
  const device = asked === 'keyboard' || asked === 'controller' ? asked : 'mouse';
  // A search typed for the other tab doesn't carry over.
  if (state.searchFor !== device) {
    state.searchFor = device;
    state.keySearch = '';
  }
  // Opened from a device's card: that device.
  const fromCard = ctx.query.get('id') || '';
  if (fromCard !== state.cardId && ctx.devices.some((d) => d.id === fromCard && d.kind === device)) {
    state.cardId = fromCard;
    if (device === 'keyboard') state.kbId = fromCard;
    else state.mouseId = fromCard;
  }
  rememberDevice(device);
  const mouse = picked(ctx, 'mouse');
  // A mouse FreeTheInput doesn't control: the buttons every mouse has
  // (the DPI button only works on a controlled mouse).
  const buttons = mouse && mouse.buttons.length
    ? mouse.buttons
    : mouse && isBasic(mouse) ? DEFAULT_MOUSE_BUTTONS.filter((b) => b.id !== 'dpi') : DEFAULT_MOUSE_BUTTONS;
  if (device === 'mouse' && !buttons.some((b) => b.id === state.mouseSel)) state.mouseSel = '';
  const list = device === 'mouse' ? p.mouse.bindings : device === 'controller' ? controllerBindings(p) : p.keyboard.remaps;
  const input = device === 'mouse' ? state.mouseSel : device === 'controller' ? state.padSel : state.keySel;
  const deviceInfo = device === 'controller'
    ? ctx.devices.find((d) => d.kind === 'controller' && d.id === fromCard) || ctx.devices.find((d) => d.kind === 'controller')
    : picked(ctx, device);
  // A real Logitech mouse whose buttons FreeTheInput can take over.
  const logitech = device === 'mouse' && !!mouse && mouse.source === 'logitech' && mouse.supportsButtons;
  return {
    p, device, buttons, list, input, logitech, mouse,
    pad: device === 'controller' ? deviceInfo : undefined,
    takeover: ctx.store.settings.logitechDpiTakeover,
    deviceName: deviceInfo ? deviceInfo.name : device === 'controller' ? 'controllers' : device,
  };
}

/**
 * @param {string} device
 * @param {string} input
 * @param {{id: string, label: string}[]} buttons
 */
function inputLabel(device, input, buttons) {
  if (device === 'keyboard') return `Key ${codeLabel(input)}`;
  if (device === 'controller') {
    const c = CONTROLLER_BUTTONS.find((x) => x.id === input);
    return c ? c.label : input;
  }
  const b = buttons.find((x) => x.id === input);
  return b ? b.label : input;
}

/**
 * @param {import('../main.js').Ctx} ctx
 * @param {Profile} p
 * @param {import('../model.js').Binding|undefined} binding
 */
function bindingText(ctx, p, binding) {
  if (!binding) return 'Default';
  const desc = describeAction(binding.action, ctx.store, p);
  return binding.label ? `${binding.label} · ${desc}` : desc;
}

/**
 * The keyboard card: the size question the first time, the layout editor,
 * or the keyboard drawing to pick keys on.
 * @param {import('../main.js').Ctx} ctx
 * @param {Profile} p
 * @param {import('../model.js').Binding[]} list
 * @param {string} input
 */
function keyboardCard(ctx, p, list, input) {
  const board = picked(ctx, 'keyboard');
  useKeyboard(board);
  const picker = devicePicker(ctx, 'keyboard');
  const pickerRow = picker ? `<div class="row wrap gap-12" style="align-items:center"><span class="muted small">Keyboard:</span>${picker}</div>` : '';
  if (editing()) return pickerRow + editorCard(esc, codeLabel);
  const layout = savedLayout(ctx);
  if (!layout) return pickerRow + sizePrompt();
  return `
      ${pickerRow}
      <section class="card" aria-labelledby="kbmap-h">
        <div class="card-head"><h2 id="kbmap-h">${esc(board ? board.name : 'Keyboard')}</h2><span class="row wrap gap-12" style="align-items:center"><span class="muted small">Click a key, or press it, to change it · <span class="kb-legend"></span> changed</span>${infoTip('kb-press-tip', 'Pressing a key here only picks it: Tab, Enter, Space, the arrows, F5 and the rest don\'t do their usual job on this page. To move around with the keyboard instead, press <b>Shift+Tab</b>; click anywhere to go back to picking keys.')}<button type="button" class="btn small" data-action="layout-edit">Edit layout</button></span></div>
        ${gkeyNote(ctx)}
        ${state.unplaced ? `
        <div class="notice row between" role="status" style="flex-wrap:wrap;gap:12px">
          <span>You pressed <b>${esc(codeLabel(state.unplaced))}</b>, which isn't on the drawing. Add it, so it can be changed like the other keys.</span>
          <span class="row" style="gap:8px">
            <button type="button" class="btn small primary" data-action="key-add-pressed">Add it</button>
            <button type="button" class="btn small" data-action="key-add-dismiss">Not now</button>
          </span>
        </div>` : ''}
        ${keyboardMap({
          keys: layoutKeys(layout, gkeyCount(ctx), extraKeys(ctx)),
          selected: input,
          changed: new Set(list.filter((b) => b.action.type !== 'default').map((b) => b.input)),
          describe: (code) => bindingText(ctx, p, getBinding(list, code)),
          esc,
        })}
      </section>`;
}

/**
 * The code a key press stands for: F13–F21 are G1–G9 on a G915 X out of the
 * box (unless that's switched off in Settings).
 * @param {import('../main.js').Ctx} ctx
 * @param {string} code
 */
function pressedCode(ctx, code) {
  const f = /^F(1[3-9]|2[01])$/.exec(code);
  // Whichever keyboard's drawing is open: the key says nothing about where
  // it came from.
  const n = Math.max(0, ...ctx.devices.filter((d) => d.kind === 'keyboard').map((d) => d.gkeys || 0));
  return f && !ctx.store.settings.gkeysOff && Number(f[1]) - 12 <= n ? `G${Number(f[1]) - 12}` : code;
}

/**
 * The DPI stages kept in ‘Habits’, above their mouse buttons: switched on,
 * applying Habits sets a profile's DPI stages to these.
 * @param {import('../main.js').Ctx} ctx
 * @param {Profile} p  Habits themselves.
 */
function habitDpi(ctx, p) {
  const on = !!ctx.store.routinistDpi;
  const m = p.mouse;
  return `
      <section class="card" aria-labelledby="habit-dpi-h">
        <div class="setting-row">
          <div class="stack gap-4">
            <h2 id="habit-dpi-h">DPI stages</h2>
            <span class="muted">${on ? `One of your ${habitsMark()}: applying them sets a profile's DPI stages to these. Starts at <b style="color:#fff">${(m.dpiStages[m.activeDpiStage] || m.dpiStages[0]).toLocaleString('en-US')} DPI</b>; click a circle to start at another.` : 'Not one of your ' + habitsMark() + ': applying them leaves each profile\'s DPI as it is. Turn this on to use the same DPI stages in every game.'}</span>
          </div>
          ${toggle({ action: 'habit-dpi', checked: on, labelledBy: 'habit-dpi-h' })}
        </div>
        ${on ? stageEditor(m, mouseInfo(ctx), 'habit-dpi-', 'habit-dpi-h') : ''}
      </section>`;
}

/** Keys held down now, lit on the keyboard drawing. @type {Set<string>} */
const heldKeys = new Set();

/** Keys this window saw go down and not up yet, before it's clear who pressed them. @type {Set<string>} */
const downHere = new Set();

/** Shows which keys are held down. @param {ParentNode} root */
function lightKeys(root) {
  root.querySelectorAll('.kb-map .kb-key[data-input]').forEach((k) => {
    if (k instanceof HTMLElement) k.classList.toggle('down', heldKeys.has(k.dataset.input || ''));
  });
}

/**
 * A changed button or key types other keys (A set to B types B), and those
 * reach this window like any key. Until `until` they're taken as its typing
 * and not as keys you pressed; a macro's keys each add `more` ms.
 */
const typing = { until: 0, more: 0 };

/** @param {string} button @param {import('../main.js').Ctx} ctx */
function expectTyping(button, ctx) {
  const active = ctx.store.profiles.find((x) => x.id === ctx.store.activeProfileId);
  if (!active) return;
  const key = button.startsWith('kbd:');
  const b = getBinding(bindingsOf(active, key ? 'keyboard' : 'mouse'), key ? button.slice(4) : button);
  if (!b || b.action.type === 'default') return;
  typing.more = b.action.type === 'macro' ? 400 : 0;
  typing.until = performance.now() + (typing.more || 150);
}

/** Whether a key that came in now was typed by a changed button or key. */
function wasTyped() {
  const now = performance.now();
  if (now >= typing.until) return false;
  if (typing.more) typing.until = now + typing.more;
  return true;
}

/**
 * Keys on this page only pick themselves: Tab, Space, F5 and the like don't
 * do their usual job. Someone who gets around without a mouse still can:
 * Shift+Tab turns `steering` on, and those keys work as usual until a click.
 */
let steering = false;

/** The keys that move around the page: not picked while steering. */
const STEERS = /^(Tab|Enter|NumpadEnter|Space|Escape|Arrow\w+|Page(Up|Down)|Home|End|Shift(Left|Right))$/;

const MODIFIER = /^(Shift|Control|Alt|Meta)(Left|Right)$/;

/**
 * Whether a key pressed now is for the keyboard drawing.
 * @param {KeyboardEvent} e
 * @param {import('../main.js').Ctx} ctx
 */
function forDrawing(e, ctx) {
  const t = e.target;
  if (t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement) return false;
  if (state.capturing || state.copyPick || state.learn || editing() || document.querySelector('.modal-backdrop')) return false;
  return context(ctx).device === 'keyboard' && !!savedLayout(ctx);
}

/**
 * Whether a key's usual job is held back. Shortcuts (Ctrl+C, Alt+F4) keep
 * working.
 * @param {KeyboardEvent} e
 */
function heldBack(e) {
  if (steering && STEERS.test(e.code)) return false;
  return MODIFIER.test(e.code) || !(e.ctrlKey || e.altKey || e.metaKey);
}

/** How long to wait for word that a changed key typed this one (ms). */
const TYPED_WAIT = 40;

/**
 * A key pressed on the keyboard screen: lit while it's held, and picked, or
 * offered if it isn't on the drawing.
 * @param {KeyboardEvent} e
 * @param {import('../main.js').Ctx} ctx
 */
function keyPressed(e, ctx) {
  if (!e.code || !forDrawing(e, ctx)) return;
  if (e.code === 'Tab' && e.shiftKey) steering = true;
  if (heldBack(e)) e.preventDefault();
  if (e.repeat) return;
  const layout = savedLayout(ctx);
  if (!layout) return;
  const code = pressedCode(ctx, e.code);
  const only = !heldBack(e);
  downHere.add(code);
  window.setTimeout(() => {
    // Gone to another screen, or waiting for a key, in the meantime.
    if (!onPress || state.capturing || state.copyPick || editing() || context(ctx).device !== 'keyboard') return;
    if (wasTyped()) return;
    if (downHere.has(code)) heldKeys.add(code);
    lightKeys(document);
    const onDrawing = layoutKeys(layout, gkeyCount(ctx), extraKeys(ctx)).some((k) => k.code === code);
    if (!onDrawing) {
      if (code === 'Unidentified' || state.unplaced === code) return;
      state.unplaced = code;
      ctx.rerender();
      return;
    }
    if (only || state.keySel === code) return;
    state.keySel = code;
    state.cat = '';
    ctx.rerender();
  }, TYPED_WAIT);
}

/** @type {import('../main.js').View} */
export const keybindsView = {
  nav: 'devices',

  render(ctx) {
    const { p, device, buttons, list, input, deviceName, takeover, mouse } = context(ctx);
    // The Routinist isn't sent to any device, so no Logitech takeover here.
    const routine = p.id === ROUTINIST_ID;
    const logitech = context(ctx).logitech && !routine;
    const base = `#/profile/${encodeURIComponent(p.id)}`;
    const binding = input ? getBinding(list, input) : undefined;
    const action = binding ? binding.action : /** @type {Action} */ ({ type: 'default' });
    const cat = state.cat || (action.type === 'default' ? 'keystroke' : action.type);

    // Left side: what can be remapped.
    let left;
    if (device === 'controller') {
      const rows = CONTROLLER_BUTTONS
        .map(
          (b) => `
          <button type="button" class="option" role="radio" aria-checked="${b.id === input}" data-action="select" data-input="${esc(b.id)}">
            <span class="keycap small">${esc(b.label.split(' (')[0])}</span>
            <span class="grow">${b.label.length > 2 ? `<span class="sub">${esc(b.label)}</span>` : ''}<span class="title">${esc(bindingText(ctx, p, getBinding(list, b.id)))}</span></span>
          </button>`,
        )
        .join('');
      left = `
        <section class="card" aria-labelledby="pad-h">
          <div class="card-head"><h2 id="pad-h">Controller buttons</h2><span class="muted small">Pick a button to change it, here or on the picture</span></div>
          <div class="notice">${ctx.info && ctx.info.os === 'linux'
            ? 'Controller buttons only work on Windows for now. Changes are saved in the profile.'
            : 'Works with Xbox controllers and others that work as one (XInput), any of them. What you pick here happens <b>as well as</b> what the button does in the game: the game still sees the button. Best for buttons a game doesn\'t use, or for the desktop.'}</div>
          <div class="device-art pad-pick" style="margin:8px 0">${controllerArt(ctx.store.settings, context(ctx).pad, { width: 340, picked: input, pick: true })}</div>
          <div class="stack gap-8" role="radiogroup" aria-labelledby="pad-h">${rows}</div>
        </section>`;
    } else if (device === 'mouse' && mouseDrawing(ctx, mouse)) {
      // The mouse's own drawing, each button labelled at the end of its line.
      const art = /** @type {{file: string, svg: string}} */ (mouseDrawing(ctx, mouse));
      const fixedLeft = !!(logitech || (mouse && isBasic(mouse)));
      const nums = drawingButtons(art.svg);
      const ids = buttons.map((b) => b.id);
      const onDrawing = new Set(nums.map((n) => slotId(n, ids)));
      const labels = nums
        .map((n) => {
          const id = slotId(n, ids);
          const b = buttons.find((x) => x.id === id);
          if (!b) return `<span class="mouse-label missing" data-n="${n}" hidden><span class="n">${esc(drawingLabel(art.svg, n))}</span><span class="v">Not supported yet</span></span>`;
          const binding = getBinding(list, id);
          const value = fixedLeft && id === 'left' ? "Can't be reassigned" : bindingText(ctx, p, binding);
          return `<button type="button" class="mouse-label${binding && binding.action.type !== 'default' ? ' set' : ''}${id === input ? ' picked' : ''}${fixedLeft && id === 'left' ? ' fixed' : ''}" data-n="${n}" data-action="select" data-input="${esc(id)}" role="radio" aria-checked="${id === input}" hidden><span class="n">${esc(b.label)}</span><span class="v">${esc(value)}</span></button>`;
        })
        .join('');
      const more = buttons.filter((b) => !onDrawing.has(b.id));
      const moreRows = more
        .map((b) => `<button type="button" class="option" role="radio" aria-checked="${b.id === input}" data-action="select" data-input="${esc(b.id)}"><span class="grow"><span class="sub">${esc(b.label)}</span><span class="title">${esc(bindingText(ctx, p, getBinding(list, b.id)))}</span></span></button>`)
        .join('');
      left = `
        <section class="card" aria-labelledby="btns-h">
          <div class="card-head"><h2 id="btns-h">Buttons</h2><span class="row wrap gap-12" style="align-items:center">${devicePicker(ctx, 'mouse')}<span class="muted small">Click a button or its label, or press it on your mouse</span></span></div>
          ${mouse && isBasic(mouse) ? `<div class="notice">Your ${esc(shortName(mouse.name))}${recognizedSummary(mouse) ? ` (${esc(recognizedSummary(mouse))})` : ''}: its right button, wheel click and side buttons can be changed, like on any mouse (Windows). The left button always clicks. Extra buttons beyond these need FreeTheInput to support this mouse.</div>` : ''}
          <div class="mouse-art" role="radiogroup" aria-labelledby="btns-h">${art.svg}${labels}</div>
          ${mouse && !mouse.simulated ? `<p class="muted small" style="margin:0;text-align:center">${art.file.startsWith(OWN)
            ? 'This is the drawing you made of this mouse.'
            : isGeneral(art.file)
              ? "There's no drawing of this mouse yet, so this is a general one."
              : art.file.startsWith('found:') ? 'FreeTheInput found a photo of this mouse online and drew it.' : ''} <a href="#/device/${encodeURIComponent(mouse.id)}">About its picture</a></p>` : ''}
          ${more.length ? `<div class="stack gap-8"><span class="eyebrow">More buttons</span><div class="rows-2">${moreRows}</div></div>` : ''}
        </section>`;
    } else if (device === 'mouse') {
      const markers = buttons
        .map((b, i) => {
          const pos = MARKERS[b.id];
          if (!pos) return '';
          return `<button type="button" class="marker ${b.id === input ? 'selected' : ''}" style="left:${pos[0]}px;top:${pos[1]}px" aria-label="${esc(b.label)}" data-action="select" data-input="${esc(b.id)}">${i + 1}</button>`;
        })
        .join('');
      // The left button always clicks on mice FreeTheInput handles.
      const fixedLeft = !!(logitech || (mouse && isBasic(mouse)));
      const rows = buttons
        .map(
          (b, i) => `
          <button type="button" class="option" role="radio" aria-checked="${b.id === input}" data-action="select" data-input="${esc(b.id)}">
            <span class="num">${i + 1}</span>
            <span class="grow"><span class="sub">${esc(b.label)}</span><span class="title">${esc(bindingText(ctx, p, getBinding(list, b.id)))}</span></span>
            ${fixedLeft && b.id === 'left' ? '<span class="small" style="color:var(--danger);text-align:right">This button can\'t be reassigned</span>' : ''}
          </button>`,
        )
        .join('');
      left = `
        <section class="card" aria-labelledby="btns-h">
          <div class="card-head"><h2 id="btns-h">Buttons</h2><span class="row wrap gap-12" style="align-items:center">${devicePicker(ctx, 'mouse')}<span class="muted small">${logitech && takeover ? 'Pick a button, or press it on your mouse' : 'Pick a button, or press it on your mouse (for the left one, click it here)'}</span></span></div>
          ${mouse && isBasic(mouse) ? `<div class="notice">Your ${esc(shortName(mouse.name))}${recognizedSummary(mouse) ? ` (${esc(recognizedSummary(mouse))})` : ''}: its right button, wheel click and side buttons can be changed, like on any mouse (Windows). The left button always clicks. Extra buttons beyond these need FreeTheInput to support this mouse.</div>` : ''}
          <div class="row wrap gap-24">
            <div class="mouse-map">
              <svg aria-hidden="true" width="200" height="300" viewBox="0 0 200 300" fill="none">
                <rect x="22" y="140" width="16" height="34" rx="6" fill="#C9CFDA"/><rect x="22" y="180" width="16" height="34" rx="6" fill="#C9CFDA"/>
                <rect x="30" y="8" width="140" height="284" rx="70" fill="#10141C" stroke="#E7EAF0" stroke-width="6"/>
                <path d="M100 8v112" stroke="#E7EAF0" stroke-width="4"/><path d="M34 124 Q100 142 166 124" stroke="#E7EAF0" stroke-width="4"/>
                <rect x="91" y="38" width="18" height="42" rx="9" fill="#C9CFDA"/><rect x="93" y="92" width="14" height="14" rx="3" fill="#C9CFDA"/>
              </svg>
              ${markers}
            </div>
            <div class="stack gap-8 grow" role="radiogroup" aria-labelledby="btns-h" style="flex-basis:220px">${rows}</div>
          </div>
        </section>`;
    } else {
      const inputs = list.map((b) => b.input);
      if (input && !inputs.includes(input)) inputs.push(input);
      const rows = inputs
        .map((code) => {
          const b = getBinding(list, code);
          return `
          <button type="button" class="option" role="radio" aria-checked="${code === input}" data-action="select" data-input="${esc(code)}">
            <span class="keycap small">${esc(codeLabel(code))}</span>
            ${icon('chevron', 16, 'var(--muted)')}
            <span class="grow"><span class="title">${esc(b ? bindingText(ctx, p, b) : 'Not changed yet')}</span></span>
          </button>`;
        })
        .join('');
      const listening = state.capturing === 'input';
      left = `
        <section class="card" aria-labelledby="keys-h">
          <div class="card-head"><h2 id="keys-h">Changed keys</h2><span class="muted small">Every other key works as normal</span></div>
          ${ctx.info && ctx.info.os === 'linux'
            ? '<div class="notice">Changing keys doesn\'t work on Linux yet. Changes are saved in the profile for when it does.</div>'
            : `<p class="muted small">Works on any keyboard, in every program, while FreeTheInput is running.${ctx.devices.filter((d) => d.kind === 'keyboard').length > 1 ? ' A changed key changes on <b>every</b> keyboard (Windows doesn\'t say which keyboard a key came from).' : ''} Programs running as administrator only see the change if FreeTheInput runs as administrator too.</p>`}
          <div class="stack gap-8" role="radiogroup" aria-labelledby="keys-h">${rows || '<div class="empty">No keys changed in this profile yet.</div>'}</div>
          <button type="button" class="capture ${listening ? 'listening' : ''}" data-action="capture-input">
            ${listening ? '<b>Press the key you want to change…</b><span class="small">Esc to cancel</span>' : `${icon('plus', 20, 'var(--accent)')}<b>Change a key</b><span class="small">Click, then press the key on your keyboard</span>`}
          </button>
        </section>`;
    }

    if (logitech) {
      left = `<div class="stack gap-24">${takeoverCard(takeover, deviceName)}${left}</div>`;
    }

    // Right side: what the selected input does.
    let right;
    if ((logitech || (mouse && isBasic(mouse))) && input === 'left') {
      right = `<section class="card"><span class="eyebrow">Assign</span><h2>Left button</h2><p style="color:var(--danger);margin:0">This button can't be reassigned.</p><p class="muted">The left button always clicks, so you can never lose it. Pick another button to change it.</p></section>`;
    } else if (!input) {
      right = `<section class="card"><h2>Assign</h2><p class="muted">${device === 'keyboard' ? 'Click a key on the keyboard above, or use “Change a key” and press it.' : `Click a button, or press it on your ${device}, to change it.`}</p></section>`;
    } else {
      const cats = CATEGORIES.filter((c) => device !== 'controller' || c.id !== 'disabled').map(
        (c) =>
          `<button type="button" class="option" style="min-height:48px;justify-content:center" role="radio" aria-checked="${c.id === cat}" data-action="category" data-value="${c.id}">${c.label}</button>`,
      ).join('');

      let panel = '';
      if (cat === 'keystroke') {
        const hasKey = action.type === 'keystroke' && action.key;
        const listening = state.capturing === 'output';
        const caps = hasKey
          ? [action.ctrl && 'Ctrl', action.shift && 'Shift', action.alt && 'Alt', (keyChoice(action.key) || { label: action.key }).label]
              .filter(Boolean)
              .map((k) => `<span class="keycap">${esc(k)}</span>`)
              .join('<span class="plus">+</span>')
          : '';
        const mods = ['ctrl', 'shift', 'alt']
          .map((m) => {
            const on = Boolean(hasKey && /** @type {any} */ (action)[m]);
            return `<button type="button" class="btn ${on ? 'primary' : ''}" aria-pressed="${on}" data-action="mod" data-mod="${m}" ${hasKey ? '' : 'disabled'}>${m.charAt(0).toUpperCase() + m.slice(1)}</button>`;
          })
          .join('');
        panel = `
          <button type="button" class="capture ${listening ? 'listening' : ''}" data-action="capture-output">
            ${listening ? '<b>Press a key now…</b><span class="small">Esc to cancel</span>' : caps ? `<span class="row wrap gap-8" style="justify-content:center">${caps}</span><span class="small">Click to change</span>` : '<b>Click, then press a key</b>'}
          </button>
          <div class="row wrap gap-8"><span class="label" style="margin-right:4px">Add modifier</span>${mods}</div>
          <div class="field">
            <label class="label" for="key-search">Or pick a key from the list</label>
            <input id="key-search" class="input" type="search" placeholder="Search keys, e.g. F24 or volume" value="${esc(state.keySearch)}" data-input="key-search" autocomplete="off" spellcheck="false" aria-controls="key-list">
            <div class="key-list" id="key-list" role="listbox" aria-label="Keys">${keyListHtml(hasKey ? action.key : '')}<p class="muted small key-none"${KEY_LIST.some((x) => matchRank(x, state.keySearch) >= 0) ? ' hidden' : ''}>No key matches “${esc(state.keySearch)}”.</p></div>
            <span class="muted small">Type to search, then press Enter or click a key.</span>
          </div>`;
      } else if (cat === 'mouseFunction' || cat === 'media') {
        const options = cat === 'media' ? MEDIA_FUNCTIONS : MOUSE_FUNCTIONS;
        panel = `<div class="opt-grid" role="radiogroup" aria-label="${cat === 'media' ? 'Media controls' : 'Mouse functions'}">${options
          .map((fn) => {
            const on = action.type === cat && action.function === fn;
            return `<button type="button" class="option" style="min-height:48px" role="radio" aria-checked="${on}" data-action="choose" data-value="${esc(fn)}"><span class="radio-dot"></span>${esc(fn)}</button>`;
          })
          .join('')}</div>`;
      } else if (cat === 'macro') {
        const macros = allMacros(ctx.store, p);
        panel = macros.length
          ? `<div class="opt-grid" role="radiogroup" aria-label="Macros">${macros
              .map(({ macro, shared }) => {
                const on = action.type === 'macro' && action.id === macro.id;
                return `<button type="button" class="option" style="min-height:48px" role="radio" aria-checked="${on}" data-action="choose-macro" data-value="${esc(macro.id)}"><span class="radio-dot"></span><span class="grow"><span class="title">${esc(macro.name)}</span>${shared ? '<span class="sub">Shared</span>' : ''}</span></button>`;
              })
              .join('')}</div>${action.type === 'macro' && action.id ? switchBox(action, macros, device) : ''}`
          : routine
            ? '<div class="notice">No macros shared with every profile yet. In a profile\'s <b>Manage Macros</b>, use <b>Share to profile…</b> then <b>Tick all</b>, and the macro shows up here.</div>'
            : `<div class="notice">No macros yet. <a href="${base}/macros?device=${device}">Create one in Manage Macros</a>.</div>`;
      } else if (cat === 'launch') {
        panel = `
          <div class="field">
            <label for="launch-path">Program to open</label>
            <input id="launch-path" class="input" placeholder="C:\\Games\\game.exe  or  /usr/bin/obs" value="${esc(action.type === 'launch' ? action.path : '')}" data-change="launch" spellcheck="false" autocomplete="off">
            <span class="muted small">Paste the full path. Press Enter to save.</span>
          </div>`;
      } else if (cat === 'disabled') {
        panel =
          action.type === 'disabled'
            ? `<div class="notice">This ${device === 'mouse' ? 'button' : 'key'} does nothing while this profile is active.</div>`
            : `<button type="button" class="btn" data-action="disable">Disable this ${device === 'mouse' ? 'button' : 'key'}</button>`;
      }

      right = `
        <section class="card" aria-labelledby="assign-h">
          <div class="stack gap-4">
            <span class="eyebrow">Assign</span>
            <h2 id="assign-h">${esc(inputLabel(device, input, buttons))}</h2>
            <span class="muted">Now: ${esc(bindingText(ctx, p, binding))}</span>
          </div>
          ${logitech && !takeover ? '<div class="notice">Saved in this profile. Turn on <b>Control from FreeTheInput</b> to use it on your mouse.</div>' : ''}
          ${routine ? `<span class="muted small">${binding ? 'One of your ' + habitsMark() + ': applying them to a profile sets this there.' : 'Not one of your ' + habitsMark() + ': applying them leaves this as it is in each profile.'}</span>` : ''}
          <div class="opt-grid" style="grid-template-columns:repeat(3,minmax(0,1fr))" role="radiogroup" aria-label="Action type">${cats}</div>
          ${panel}
          <div class="field">
            <label for="bind-label">Label (optional)</label>
            <input id="bind-label" class="input" placeholder="e.g. Melee" maxlength="30" value="${esc(binding && binding.label ? binding.label : '')}" data-change="label" autocomplete="off">
          </div>
          ${routine && macros(ctx, p).length ? '<span class="muted small">' + habitsMark() + ' can use macros shared with every profile.</span>' : ''}
          <div class="row wrap gap-8" style="justify-content:flex-end;padding-top:8px;border-top:1px solid var(--line)">
            <button type="button" class="btn" data-action="copy-open" ${binding && binding.action.type !== 'default' ? '' : 'disabled title="Set it first"'}>${icon('copy', 16)} ${routine ? 'Copy to profiles…' : 'Copy to other profiles…'}</button>
            <button type="button" class="btn" data-action="reset" ${binding ? '' : 'disabled'}>${routine ? `<span>Take out of ${habitsMark()}</span>` : device === 'keyboard' ? 'Remove this change' : 'Reset to default'}</button>
          </div>
        </section>`;
    }

    return `
      ${pageHeader({
        ...(routine ? { back: '#/devices', backLabel: 'Back to Devices & Profiles' } : backFor(ctx.query, base)),
        eyebrow: routine ? undefined : `Edit Profile (${p.name})`,
        eyebrowHtml: routine ? habitsMark() : undefined,
        title: 'Map Keybinds',
        nav: routine ? '<a class="btn small primary" href="#/devices">Done</a>' : profileNav(base, 'keybinds', openedFrom(ctx.query)),
        right: `<div class="seg" role="radiogroup" aria-label="Device">
          <a role="radio" aria-checked="${device === 'mouse'}" href="${withFrom(`${base}/keybinds?device=mouse`, openedFrom(ctx.query))}" style="display:inline-flex;align-items:center;min-height:40px;padding:0 14px;border-radius:9px;text-decoration:none;font-weight:600;font-size:14px;color:${device === 'mouse' ? '#fff' : 'var(--muted-2)'};background:${device === 'mouse' ? '#232B3B' : 'transparent'}">Mouse</a>
          <a role="radio" aria-checked="${device === 'keyboard'}" href="${withFrom(`${base}/keybinds?device=keyboard`, openedFrom(ctx.query))}" style="display:inline-flex;align-items:center;min-height:40px;padding:0 14px;border-radius:9px;text-decoration:none;font-weight:600;font-size:14px;color:${device === 'keyboard' ? '#fff' : 'var(--muted-2)'};background:${device === 'keyboard' ? '#232B3B' : 'transparent'}">Keyboard</a>
          ${device === 'controller' || ctx.devices.some((d) => d.kind === 'controller') || controllerBindings(p).length ? `<a role="radio" aria-checked="${device === 'controller'}" href="${withFrom(`${base}/keybinds?device=controller`, openedFrom(ctx.query))}" style="display:inline-flex;align-items:center;min-height:40px;padding:0 14px;border-radius:9px;text-decoration:none;font-weight:600;font-size:14px;color:${device === 'controller' ? '#fff' : 'var(--muted-2)'};background:${device === 'controller' ? '#232B3B' : 'transparent'}">Controller</a>` : ''}
        </div>`,
      })}
      ${routine ? `<div class="notice"><b style="color:#fff">Your ${habitsMark()}</b> are the buttons and keys you set the same way in every game. Set only those here: anything left at Default isn't one of them. On a profile's page, <b>Apply</b> copies these into that profile and leaves the rest of it alone. Nothing here does anything by itself.</div>` : ''}
      ${routine && device === 'mouse' ? habitDpi(ctx, p) : ''}
      ${device === 'keyboard' ? keyboardCard(ctx, p, list, input) : ''}
      <div class="${device === 'mouse' && mouseDrawing(ctx, mouse) ? 'stack gap-24' : 'grid-2'}">${left}${right}</div>
      <div class="footer-bar">
        <span class="status"><span class="dot"></span>${routine ? '<span>' + 'Changes to your ' + habitsMark() + ' save as you make them. They reach a profile when you apply them there.</span>' : `Changes to ${esc(deviceName)} save as you make them`}</span>
      </div>
      ${state.copyPick && binding ? copyPicker(ctx, p, device, binding, inputLabel(device, input, buttons)) : ''}`;
  },

  actions: {
    'key-add-pressed'(_el, ctx) {
      const code = state.unplaced;
      state.unplaced = '';
      if (!code) return;
      addKeyToLayout(ctx, code, gkeyCount(ctx), extraKeys(ctx));
      state.keySel = code;
      state.cat = '';
      ctx.commit();
    },
    'key-add-dismiss'(_el, ctx) {
      state.unplaced = '';
      ctx.rerender();
    },
    async 'habit-dpi'(_el, ctx) {
      ensureRoutinist(ctx.store);
      ctx.store.routinistDpi = !ctx.store.routinistDpi;
      await ctx.commit();
    },
    ...stageActions('habit-dpi-'),
    'copy-open'(_el, ctx) {
      const { list, input } = context(ctx);
      if (!input || !getBinding(list, input)) return;
      state.copyPick = [];
      state.capturing = '';
      ctx.rerender();
    },
    'copy-tick'(el, ctx) {
      if (!state.copyPick) return;
      const id = el.dataset.value || '';
      const on = /** @type {HTMLInputElement} */ (el).checked;
      state.copyPick = on ? [...state.copyPick.filter((x) => x !== id), id] : state.copyPick.filter((x) => x !== id);
      ctx.rerender();
    },
    'copy-all'(_el, ctx) {
      const { p, list, input } = context(ctx);
      const b = getBinding(list, input);
      if (!state.copyPick || !b) return;
      const usable = copyTargets(ctx, p).filter((x) => canCopyAction(ctx.store, p, x, b.action)).map((x) => x.id);
      state.copyPick = usable.every((id) => state.copyPick && state.copyPick.includes(id)) ? [] : usable;
      ctx.rerender();
    },
    'copy-cancel'(_el, ctx) {
      state.copyPick = null;
      ctx.rerender();
    },
    async 'copy-save'(_el, ctx) {
      const { p, device, list, input } = context(ctx);
      const b = getBinding(list, input);
      const pick = state.copyPick || [];
      state.copyPick = null;
      if (!b || !pick.length) return ctx.rerender();
      let done = 0;
      for (const target of copyTargets(ctx, p)) {
        if (pick.includes(target.id) && copyBinding(ctx.store, p, target, device, b)) done++;
      }
      await ctx.commit();
      toast(`Copied to ${done} profile${done === 1 ? '' : 's'}.`);
    },
    ...editorActions,
    ...editorChanges,
    'key-search'(el) {
      state.keySearch = el instanceof HTMLInputElement ? el.value : '';
      filterKeyList(el.closest('.card') || document);
    },
    'pick-key'(el, ctx) {
      return pickKey(ctx, el.dataset.value || '');
    },
    'pick-keyboard'(el, ctx) {
      state.kbId = el instanceof HTMLSelectElement ? el.value : '';
      state.keySel = '';
      state.cat = '';
      ctx.rerender();
    },
    'pick-mouse'(el, ctx) {
      state.mouseId = el instanceof HTMLSelectElement ? el.value : '';
      state.cat = '';
      ctx.rerender();
    },
    'layout-edit'(_el, ctx) {
      openEditor(ctx, gkeyCount(ctx), extraKeys(ctx));
      state.capturing = '';
      ctx.rerender();
    },
    async 'gkeys-take'(_el, ctx) {
      ctx.store.settings.gkeysAsFkeys = true;
      ctx.store.settings.gkeysOff = false;
      await ctx.commit();
      window.setTimeout(() => ctx.rescan(), 1500);
    },
    async 'gkeys-setup'(_el, ctx) {
      const total = gkeyCount(ctx);
      if (!total || state.learn) return;
      await gkeyLearnStart();
      state.learn = { heard: [], total };
      state.capturing = '';
      window.clearInterval(learnTimer);
      learnTimer = window.setInterval(async () => {
        const heard = await gkeyLearnHeard();
        const learn = state.learn;
        if (!learn) return;
        if (!heard) {
          // The app stopped it (e.g. it restarted).
          endLearning(ctx, false);
          return;
        }
        if (heard.length === learn.heard.length) return;
        learn.heard = heard;
        if (heard.length >= learn.total) endLearning(ctx, true);
        else ctx.rerender();
      }, 150);
      ctx.rerender();
    },
    'gkeys-done'(_el, ctx) {
      return endLearning(ctx, true);
    },
    'gkeys-cancel'(_el, ctx) {
      return endLearning(ctx, false);
    },
    async takeover(_el, ctx) {
      ctx.store.settings.logitechDpiTakeover = !ctx.store.settings.logitechDpiTakeover;
      await ctx.commit();
    },
    select(el, ctx) {
      const { device } = context(ctx);
      const input = el.dataset.input || '';
      if (device === 'mouse') state.mouseSel = input;
      else if (device === 'controller') state.padSel = input;
      else state.keySel = input;
      state.cat = '';
      state.capturing = '';
      state.keySearch = '';
      ctx.rerender();
    },
    category(el, ctx) {
      state.cat = el.dataset.value || '';
      state.capturing = '';
      ctx.rerender();
    },
    'capture-input'(_el, ctx) {
      state.capturing = state.capturing === 'input' ? '' : 'input';
      ctx.rerender();
    },
    'capture-output'(_el, ctx) {
      state.capturing = state.capturing === 'output' ? '' : 'output';
      ctx.rerender();
    },
    async mod(el, ctx) {
      const { list, input } = context(ctx);
      const b = getBinding(list, input);
      const m = el.dataset.mod;
      if (!b || b.action.type !== 'keystroke' || (m !== 'ctrl' && m !== 'shift' && m !== 'alt')) return;
      b.action[m] = !b.action[m];
      await ctx.commit();
    },
    async choose(el, ctx) {
      const { list, input } = context(ctx);
      const type = state.cat === 'media' ? 'media' : 'mouseFunction';
      setBinding(list, input, { type, function: el.dataset.value || '' });
      await ctx.commit();
    },
    async 'choose-macro'(el, ctx) {
      const { list, input } = context(ctx);
      const id = el.dataset.value || '';
      const b = getBinding(list, input);
      if (b && b.action.type === 'macro') {
        // Keeps its list and combos: the picked macro becomes the first.
        const more = macroIds(b.action).filter((m) => m !== id);
        b.action.id = id;
        if (more.length) b.action.more = more;
        else delete b.action.more;
      } else {
        setBinding(list, input, { type: 'macro', id });
      }
      await ctx.commit();
    },
    async switching(_el, ctx) {
      const { list, input } = context(ctx);
      const b = getBinding(list, input);
      if (!b || b.action.type !== 'macro') return;
      if (b.action.switching) delete b.action.switching;
      else {
        b.action.switching = true;
        if (!b.action.next) b.action.next = 'ctrl';
      }
      await ctx.commit();
    },
    async 'switch-add'(el, ctx) {
      const { list, input } = context(ctx);
      const b = getBinding(list, input);
      const id = /** @type {HTMLSelectElement} */ (el).value;
      if (!b || b.action.type !== 'macro' || !id || macroIds(b.action).includes(id)) return;
      b.action.more = [...(b.action.more || []), id];
      await ctx.commit();
    },
    async 'switch-remove'(el, ctx) {
      const { list, input } = context(ctx);
      const b = getBinding(list, input);
      if (!b || b.action.type !== 'macro') return;
      const more = (b.action.more || []).filter((m) => m !== el.dataset.value);
      if (more.length) b.action.more = more;
      else delete b.action.more;
      await ctx.commit();
    },
    async 'switch-next'(el, ctx) {
      const { list, input } = context(ctx);
      const b = getBinding(list, input);
      const v = /** @type {HTMLSelectElement} */ (el).value;
      if (!b || b.action.type !== 'macro' || (v !== 'ctrl' && v !== 'shift' && v !== 'alt')) return;
      b.action.next = v;
      await ctx.commit();
    },
    async 'switch-back'(el, ctx) {
      const { list, input } = context(ctx);
      const b = getBinding(list, input);
      const v = /** @type {HTMLSelectElement} */ (el).value;
      if (!b || b.action.type !== 'macro') return;
      if (v === 'ctrl' || v === 'shift' || v === 'alt') b.action.back = v;
      else delete b.action.back;
      await ctx.commit();
    },
    async launch(el, ctx) {
      const { list, input } = context(ctx);
      const path = /** @type {HTMLInputElement} */ (el).value.trim();
      setBinding(list, input, path ? { type: 'launch', path } : { type: 'default' });
      await ctx.commit();
    },
    async disable(_el, ctx) {
      const { list, input } = context(ctx);
      setBinding(list, input, { type: 'disabled' });
      await ctx.commit();
    },
    async label(el, ctx) {
      const { list, input } = context(ctx);
      const text = /** @type {HTMLInputElement} */ (el).value.trim();
      const b = getBinding(list, input);
      if (b) {
        b.label = text || null;
        if (!b.label && b.action.type === 'default') list.splice(list.indexOf(b), 1);
      } else if (text) {
        list.push({ input, action: { type: 'default' }, label: text });
      }
      await ctx.commit();
    },
    async reset(_el, ctx) {
      const { list, input } = context(ctx);
      const b = getBinding(list, input);
      if (b) list.splice(list.indexOf(b), 1);
      state.cat = '';
      await ctx.commit();
    },
  },

  // Leaving the screen cancels setting up G-keys.
  leave() {
    leaveEditor();
    pickButtons(false);
    steering = false;
    downHere.clear();
    heldKeys.clear();
    state.keySearch = '';
    state.copyPick = null;
    // Nothing is picked when the page is opened again.
    state.mouseSel = '';
    state.padSel = '';
    state.keySel = '';
    state.cat = '';
    state.capturing = '';
    state.unplaced = '';
    if (!state.learn) return;
    window.clearInterval(learnTimer);
    learnTimer = 0;
    state.learn = null;
    gkeyLearnStop();
  },

  // Listens for key presses while a capture box is waiting for one.
  mount(root, ctx) {
    // Opened with "Edit its layout" from a keyboard's page: the editor opens
    // (once: the address loses the request).
    if (ctx.query.get('edit') === 'layout' && context(ctx).device === 'keyboard' && !editing()) {
      history.replaceState(null, '', location.hash.replace(/([?&])edit=layout(&|$)/, (_m, a, b) => (b ? a : '')));
      openEditor(ctx, gkeyCount(ctx), extraKeys(ctx));
      queueMicrotask(() => ctx.rerender());
    }
    /** @param {KeyboardEvent} e */
    const onKey = (e) => {
      // The "Copy to other profiles" window: Escape closes it; nothing else here.
      if (state.copyPick) {
        if (e.key === 'Escape') {
          e.preventDefault();
          state.copyPick = null;
          ctx.rerender();
        }
        return;
      }
      // The keystroke search box: Enter picks the best match; other keys type.
      if (e.target instanceof HTMLInputElement && e.target.dataset.input === 'key-search') {
        if (e.key === 'Enter') {
          e.preventDefault();
          const best = bestKey(state.keySearch);
          if (best) pickKey(ctx, best.key);
        }
        return;
      }
      if (editorKey(e, ctx, (code) => pressedCode(ctx, code))) return;
      if (!state.capturing) {
        keyPressed(e, ctx);
        return;
      }
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') {
        state.capturing = '';
        ctx.rerender();
        return;
      }
      if (state.capturing === 'input') {
        // A G915 X's G-keys type F13–F21 until G HUB sets them up.
        state.keySel = e.code ? pressedCode(ctx, e.code) : e.key;
        state.cat = '';
        state.capturing = '';
        ctx.rerender();
        return;
      }
      // Wait for a real key; modifiers are read from the event.
      if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return;
      const { list, input } = context(ctx);
      setBinding(list, input, { type: 'keystroke', key: keyName(e), ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey });
      state.capturing = '';
      state.cat = '';
      ctx.commit();
    };
    window.addEventListener('keydown', onKey, true);
    /** @param {KeyboardEvent} e */
    const onKeyUp = (e) => {
      // Letting go of Space or Enter presses a button, and Alt opens a menu.
      if (forDrawing(e, ctx) && heldBack(e)) e.preventDefault();
      const code = pressedCode(ctx, e.code);
      downHere.delete(code);
      heldKeys.delete(code);
      lightKeys(root);
    };
    window.addEventListener('keyup', onKeyUp, true);
    // Keys let go in another window aren't heard here.
    const onBlur = () => {
      downHere.clear();
      heldKeys.clear();
      lightKeys(root);
    };
    window.addEventListener('blur', onBlur);
    const onClick = () => {
      steering = false;
    };
    window.addEventListener('pointerdown', onClick, true);
    lightKeys(root);
    // Pressing a button on the mouse selects it (not the left button: that's
    // how you click around this screen), and does nothing else here.
    pickButtons(context(ctx).device === 'mouse');
    onPress = (e) => {
      const { device, buttons } = context(ctx);
      if (e.down) expectTyping(e.button, ctx);
      if (e.button.startsWith('kbd:')) {
        if (e.down) heldKeys.add(e.button.slice(4));
        else heldKeys.delete(e.button.slice(4));
        lightKeys(root);
      }
      if (!e.down) return;
      // A G-key or changed key on the keyboard: selects it, also while
      // "Change a key" waits for a key (they don't reach the window as key
      // presses).
      if (device === 'keyboard' && e.button.startsWith('kbd:')) {
        const code = e.button.slice(4);
        if (editorGkey(code, ctx)) return;
        if (state.capturing === 'output' || editing()) return;
        if (state.keySel !== code || state.capturing) {
          state.keySel = code;
          state.cat = '';
          state.capturing = '';
          ctx.rerender();
        }
        return;
      }
      if (state.capturing) return;
      if (e.button === 'left' || device !== 'mouse') return;
      if (!buttons.some((b) => b.id === e.button) || state.mouseSel === e.button) return;
      state.mouseSel = e.button;
      state.cat = '';
      ctx.rerender();
    };
    // The mouse drawing: labels at the ends of their lines, the picked and
    // changed buttons marked, and clicking a button on it picks it.
    whenLoaded(() => ctx.rerender());
    const drawn = () => {
      const { device, buttons, list, input } = context(ctx);
      if (device !== 'mouse') return;
      placeLabels(root);
      const svg = root.querySelector('.mouse-art svg');
      if (!svg) return;
      const nums = drawingButtons(svg.outerHTML);
      const ids = buttons.map((b) => b.id);
      const picked = nums.find((n) => slotId(n, ids) === input);
      markButtons(
        root,
        picked === undefined ? null : picked,
        nums.filter((n) => { const b = getBinding(list, slotId(n, ids)); return !!b && b.action.type !== 'default'; }),
        nums.filter((n) => !ids.includes(slotId(n, ids))),
      );
    };
    drawn();
    /** @param {MouseEvent} e */
    const onArt = (e) => {
      const t = e.target instanceof Element ? e.target.closest('.mouse-art svg [id^="button"]') : null;
      const m = t ? /^button(\d+)(-path)?$/.exec(t.id) : null;
      if (!m) return;
      const { buttons } = context(ctx);
      const id = slotId(Number(m[1]), buttons.map((b) => b.id));
      if (!buttons.some((b) => b.id === id) || state.mouseSel === id) return;
      state.mouseSel = id;
      state.cat = '';
      ctx.rerender();
    };
    root.addEventListener('click', onArt);
    window.addEventListener('resize', drawn);
    const stopEditor = mountEditor(root, ctx);
    return () => {
      root.removeEventListener('click', onArt);
      window.removeEventListener('resize', drawn);
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onKeyUp, true);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('pointerdown', onClick, true);
      onPress = null;
      stopEditor();
    };
  },
};
