// @ts-check
// Manage Macros: record, edit and share key sequences.

import {
  DEFAULT_MOUSE_BUTTONS, allMacros, deleteMacroEverywhere, deleteMacroFromProfile, keyName, macroProfiles, macroUsage, newMacro, setMacroProfiles, uniqueName,
} from '../model.js';
import { esc, icon, backFor, openedFrom, pageHeader, profileNav, rememberDevice, segmented, toast } from '../ui.js';

/** @typedef {import('../model.js').Macro} Macro */
/** @typedef {import('../model.js').MacroStep} MacroStep */

const state = {
  selectedId: '',
  recording: false,
  lastEventAt: 0,
  /** Where the current recording started in the step list. */
  recordFrom: 0,
  /** Mouse buttons pressed during this recording and not let go yet. */
  mouseHeld: /** @type {string[]} */ ([]),
  /** Waiting for a key to add as a step ("+ Key"). */
  capturingKey: false,
  /** Shows the mouse-button choices for "+ Mouse click". */
  pickingClick: false,
  confirmDelete: '',
  /** The "Share to profiles" window: the ticked profile ids, or null while closed. */
  sharePick: /** @type {string[] | null} */ (null),
};

const MOUSE_NAMES = /** @type {Record<string, string>} */ ({ left: 'Left button', right: 'Right button', middle: 'Middle button', back: 'Back button', forward: 'Forward button' });
const MODIFIERS = ['Ctrl', 'Shift', 'Alt', 'Win'];

const TIMING = /** @type {Record<string, string>} */ ({
  recorded: 'Uses the pauses you made while recording (the wait rows).',
  fixed: 'Ignores the wait rows and pauses the same time after every step.',
  none: 'Ignores the wait rows and plays every step back to back.',
});
const PLAY = /** @type {Record<string, string>} */ ({
  once: 'Plays the whole macro one time per press.',
  whileHeld: 'Plays over and over while you hold the button, and stops when you let go.',
  toggle: 'First press starts it repeating, the next press stops it.',
  hold: 'First press holds its keys and mouse buttons down (no repeating), the next press lets them go. Switching to another program lets them go too.',
});

/**
 * One row in the step list: a group of saved steps shown as one action.
 * @typedef {Object} Item
 * @property {'press'|'down'|'up'|'wait'|'click'|'mdown'|'mup'} kind
 * @property {MacroStep[]} steps  The saved steps this row stands for.
 * @property {string[]} [keys]  For a press: the keys, e.g. ["Shift", "1"].
 */

/**
 * Groups saved steps into readable rows: "key down, (wait), key up" of the
 * same key becomes one "Press" row.
 * @param {MacroStep[]} steps
 * @returns {Item[]}
 */
function toItems(steps) {
  /** @type {Item[]} */
  const items = [];
  for (let i = 0; i < steps.length; i++) {
    const s = steps[i];
    if (s.type === 'keyDown') {
      const next = steps[i + 1];
      const after = steps[i + 2];
      if (next && next.type === 'keyUp' && next.key === s.key) {
        items.push({ kind: 'press', steps: [s, next], keys: [s.key || ''] });
        i += 1;
        continue;
      }
      if (next && next.type === 'wait' && after && after.type === 'keyUp' && after.key === s.key) {
        items.push({ kind: 'press', steps: [s, next, after], keys: [s.key || ''] });
        i += 2;
        continue;
      }
      items.push({ kind: 'down', steps: [s] });
    } else if (s.type === 'keyUp') {
      items.push({ kind: 'up', steps: [s] });
    } else if (s.type === 'wait') {
      items.push({ kind: 'wait', steps: [s] });
    } else if (s.type === 'mouseDown') {
      // "button down, (wait), button up" of the same button is one click.
      const next = steps[i + 1];
      const after = steps[i + 2];
      if (next && next.type === 'mouseUp' && next.button === s.button) {
        items.push({ kind: 'click', steps: [s, next] });
        i += 1;
      } else if (next && next.type === 'wait' && after && after.type === 'mouseUp' && after.button === s.button) {
        items.push({ kind: 'click', steps: [s, next, after] });
        i += 2;
      } else {
        items.push({ kind: 'mdown', steps: [s] });
      }
    } else if (s.type === 'mouseUp') {
      items.push({ kind: 'mup', steps: [s] });
    } else {
      items.push({ kind: 'click', steps: [s] });
    }
  }
  return combine(items);
}

/**
 * Folds "hold Shift, (wait), press 1, (wait), let go of Shift" into one
 * "press Shift+1" row, as many times as it applies (Ctrl+Shift+K too).
 * @param {Item[]} items
 * @returns {Item[]}
 */
function combine(items) {
  for (let changed = true; changed; ) {
    changed = false;
    for (let i = 0; i < items.length; i++) {
      if (items[i].kind !== 'down') continue;
      const key = items[i].steps[0].key;
      let j = i + 1;
      if (items[j] && items[j].kind === 'wait') j++;
      if (!items[j] || items[j].kind !== 'press') continue;
      let k = j + 1;
      if (items[k] && items[k].kind === 'wait') k++;
      if (!items[k] || items[k].kind !== 'up' || items[k].steps[0].key !== key) continue;
      const group = items.slice(i, k + 1);
      items.splice(i, k - i + 1, {
        kind: 'press',
        steps: group.flatMap((it) => it.steps),
        keys: [key || '', ...(items[j].keys || [])],
      });
      changed = true;
    }
  }
  return items;
}

/**
 * "1 step", "5 steps": counted as the rows the editor shows.
 * @param {MacroStep[]} steps
 */
function stepCount(steps) {
  const n = toItems(steps).length;
  return `${n} ${n === 1 ? 'step' : 'steps'}`;
}

/** @param {Item[]} items */
const toSteps = (items) => items.flatMap((it) => it.steps);

/**
 * What the macro types, in a few words: "Shift+1, H, I".
 * @param {Item[]} items
 */
function summary(items) {
  /** Modifiers held down (Shift, Ctrl, Alt, Windows): they go with the keys typed while held. */
  /** @type {string[]} */
  const held = [];
  /** @type {string[]} */
  const out = [];
  for (const it of items) {
    const key = it.steps[0].key || '';
    // A key held down on its own row is typed then, unless it's a modifier:
    // typing fast, keys overlap (N pressed before I is let go), so they're
    // recorded as separate down and up rows rather than presses.
    if (it.kind === 'down') {
      if (isModifier(key)) held.push(key);
      else out.push([...held, key].join('+'));
    } else if (it.kind === 'up') {
      const at = held.indexOf(key);
      if (at >= 0) held.splice(at, 1);
    } else if (it.kind === 'press') out.push([...held, ...(it.keys || [key])].join('+'));
    else if (it.kind === 'click') out.push(MOUSE_NAMES[it.steps[0].button || ''] || 'Click');
  }
  if (!out.length) return '';
  // Only typing (letters, digits, spaces, Shift for capitals): the text itself.
  const text = out.map((k) => {
    if (k === 'Space') return ' ';
    const m = /^(Shift\+)?([A-Z0-9])$/.exec(k);
    if (!m) return null;
    return m[1] ? m[2].toUpperCase() : m[2].toLowerCase();
  });
  if (text.every((c) => c !== null)) {
    const typed = text.join('');
    return `“${typed.length > 80 ? `${typed.slice(0, 80)}…` : typed}”`;
  }
  return out.length > 40 ? `${out.slice(0, 40).join(', ')}, …` : out.join(', ');
}

/** Modifier keys, as macros name them (key-list.js), either side. */
const MODIFIER_KEYS = new Set(['Ctrl', 'Shift', 'Alt', 'Win', 'AltGraph', 'ControlRight', 'ShiftRight', 'AltRight', 'WinRight', 'Meta', 'MetaRight', 'CtrlRight']);

/**
 * Whether a key is a modifier (Shift, Ctrl, Alt or Windows, either side).
 * @param {string} key
 */
function isModifier(key) {
  return MODIFIER_KEYS.has(key);
}

/** Shortest hold the player uses (actions.rs MIN_HOLD), in ms. */
const MIN_HOLD_MS = 30;

/**
 * "held 120 ms", or for a shorter time "held 30 ms (shortest games notice)".
 * @param {number} held  How long it's held when played.
 * @param {number} asked  How long the macro asks for.
 */
function heldLabel(held, asked) {
  return asked < MIN_HOLD_MS ? `held ${held} ms (shortest games notice)` : `held ${held} ms`;
}

/**
 * One row of the step list.
 * @param {Item} it
 * @param {number} i  Its place among all rows (hidden waits included).
 * @param {boolean} first  No visible row above it.
 * @param {boolean} last  No visible row below it.
 * @param {'recorded'|'fixed'|'none'} mode  The macro's timing.
 * @param {number} gap  The "same gap", in ms.
 */
function itemRow(it, i, first, last, mode, gap) {
  const s = it.steps[0];
  const moves = `
    <button type="button" class="icon-btn small" aria-label="Move up" data-action="up" data-index="${i}" ${first ? 'disabled' : ''}>${icon('up', 16)}</button>
    <button type="button" class="icon-btn small" aria-label="Move down" data-action="down" data-index="${i}" ${last ? 'disabled' : ''}>${icon('down', 16)}</button>
    <button type="button" class="icon-btn small" aria-label="Delete" data-action="del-step" data-index="${i}">${icon('close', 16)}</button>`;
  if (it.kind === 'wait') {
    return `
      <div class="step wait">
        <span class="what">Wait</span>
        <input class="input ms" type="number" min="0" max="60000" value="${s.ms ?? 0}" aria-label="Wait in milliseconds" data-change="wait-ms" data-index="${i}">
        <span class="muted small grow">ms</span>
        ${moves}
      </div>`;
  }
  // How long a press or click is held when played, with this timing.
  const recordedHold = it.steps.length === 3 ? it.steps[1].ms || 0 : 0;
  let held = 0;
  if (mode === 'recorded') held = recordedHold ? Math.max(recordedHold, MIN_HOLD_MS) : 0;
  else if (mode === 'fixed') held = Math.max(gap, MIN_HOLD_MS);
  const heldText = held
    ? `<span class="muted small${mode === 'fixed' ? ' held-gap' : ''}">${heldLabel(held, mode === 'fixed' ? gap : recordedHold)}</span>`
    : '';
  let body = '';
  if (it.kind === 'press') {
    const keys = it.keys || [s.key || ''];
    const caps = keys.map((k) => `<span class="keycap small">${esc(k)}</span>`).join('<span class="plus">+</span>');
    body = `<span class="what">Press</span><span class="row gap-8">${caps}</span>${heldText}`;
  } else if (it.kind === 'down') {
    body = `<span class="what">Hold down</span><span class="keycap small">${esc(s.key || '')}</span><span class="muted small">until it's let go below</span>`;
  } else if (it.kind === 'up') {
    body = `<span class="what">Let go of</span><span class="keycap small">${esc(s.key || '')}</span>`;
  } else {
    const name = esc(MOUSE_NAMES[s.button || ''] || s.button || '');
    if (it.kind === 'mdown') body = `<span class="what">Hold down</span><span class="value">${name}</span><span class="muted small">until it's let go below</span>`;
    else if (it.kind === 'mup') body = `<span class="what">Let go of</span><span class="value">${name}</span>`;
    else body = `<span class="what">Click</span><span class="value" style="flex:0 1 auto">${name}</span>${heldText}`;
  }
  return `<div class="step"><span class="row gap-12 grow">${body}</span>${moves}</div>`;
}

/**
 * The step list as it will play: with "As recorded" the wait rows (which
 * you can edit); with "Same gap" the recorded waits are hidden and the gap
 * shows between steps; with "As fast as possible" no waits at all.
 * @param {Item[]} items
 * @param {'recorded'|'fixed'|'none'} mode
 * @param {number} gap
 */
function stepRows(items, mode, gap) {
  const shown = items.map((it, i) => ({ it, i })).filter(({ it }) => mode === 'recorded' || it.kind !== 'wait');
  return shown
    .map(({ it, i }, k) => {
      const row = itemRow(it, i, k === 0, k === shown.length - 1, mode, gap);
      const between = mode === 'fixed' && k < shown.length - 1
        ? `<div class="step wait gap-row"><span class="what">Wait</span><span class="value gap-ms" style="flex:0 1 auto">${gap} ms</span><span class="muted small grow">(Same gap currently selected in 3. Timing)</span></div>`
        : '';
      return row + between;
    })
    .join('');
}

/**
 * One line saying where a macro is available.
 * @param {import('../main.js').Ctx} ctx
 * @param {Macro} macro
 * @param {boolean} shared
 * @param {import('../model.js').Profile} p
 */
function shareSummary(ctx, macro, shared, p) {
  if (!shared) return 'Only in this profile';
  const ids = macroProfiles(ctx.store, macro.id);
  if (ids.length === ctx.store.profiles.length) return 'In every profile';
  if (ids.length <= 1) return 'Only in this profile';
  const names = ctx.store.profiles.filter((x) => ids.includes(x.id)).map((x) => x.name);
  return names.length <= 3 ? `In ${names.join(', ')}` : `In ${names.length} profiles`;
}

/**
 * The "Share to profile" window: every profile with a tick box. The
 * profile being edited stays ticked; to take the macro out of it, delete it
 * here or untick it from another profile.
 * @param {import('../main.js').Ctx} ctx
 * @param {Macro} macro
 * @param {import('../model.js').Profile} p
 */
function sharePicker(ctx, macro, p) {
  const pick = state.sharePick || [];
  const all = ctx.store.profiles.length === pick.length;
  const rows = ctx.store.profiles
    .map((x) => {
      const here = x.id === p.id;
      const on = here || pick.includes(x.id);
      return `<label class="share-row ${here ? 'here' : ''}">
          <span class="share-avatar" style="background:${esc(x.color)}">${esc((x.name.trim()[0] || '?').toUpperCase())}</span>
          <span class="grow"><span class="title">${esc(x.name)}</span>${here ? '<span class="muted small">This profile</span>' : ''}</span>
          <input type="checkbox" class="check" data-change="share-tick" data-value="${esc(x.id)}" ${on ? 'checked' : ''} ${here ? 'disabled' : ''}>
        </label>`;
    })
    .join('');
  return `<div class="modal-backdrop" data-action="share-cancel">
      <div class="modal card" role="dialog" aria-modal="true" aria-labelledby="share-h" data-modal data-action="inside-modal">
        <div class="stack gap-4">
          <h2 id="share-h">Share to profiles</h2>
          <span class="muted small">Pick the profiles “${esc(macro.name)}” is in. Changes to it show up in all of them.</span>
        </div>
        <div class="row between">
          <span class="muted small">${pick.length} of ${ctx.store.profiles.length} profiles</span>
          <button type="button" class="btn small" data-action="share-all">${all ? 'Only this profile' : 'Tick all'}</button>
        </div>
        <div class="share-list" data-keep-scroll>${rows}</div>
        <div class="row gap-12" style="justify-content:flex-end">
          <button type="button" class="btn" data-action="share-cancel">Cancel</button>
          <button type="button" class="btn primary" data-action="share-save">Save</button>
        </div>
      </div>
    </div>`;
}

/**
 * Escape closes the share window; clicks inside it don't reach the backdrop.
 * @param {HTMLElement} root
 * @param {import('../main.js').Ctx} ctx
 */
function sharePickerKeys(root, ctx) {
  const box = root.querySelector('[data-modal]');
  if (box instanceof HTMLElement) {
    const first = box.querySelector('input:not([disabled]), button');
    if (first instanceof HTMLElement && !box.contains(document.activeElement)) first.focus({ preventScroll: true });
  }
  /** @param {KeyboardEvent} e */
  const onKey = (e) => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    state.sharePick = null;
    ctx.rerender();
  };
  window.addEventListener('keydown', onKey, true);
  return () => window.removeEventListener('keydown', onKey, true);
}

/** @param {import('../main.js').Ctx} ctx */
function current(ctx) {
  const p = /** @type {import('../model.js').Profile} */ (ctx.profile());
  const all = allMacros(ctx.store, p);
  const found = all.find((m) => m.macro.id === state.selectedId) || all[0];
  if (found) state.selectedId = found.macro.id;
  return { p, all, found };
}

/** @param {import('../main.js').Ctx} ctx */
function mouseButtons(ctx) {
  const mouse = ctx.devices.find((d) => d.kind === 'mouse');
  return mouse && mouse.buttons.length ? mouse.buttons : DEFAULT_MOUSE_BUTTONS;
}

/** @type {import('../main.js').View} */
export const macrosView = {
  nav: 'devices',

  render(ctx) {
    // Opened from a device's Actions: the other pages' links follow that device.
    const from = ctx.query.get('device');
    if (from === 'mouse' || from === 'keyboard' || from === 'controller') rememberDevice(from);
    const { p, all, found } = current(ctx);
    const base = `#/profile/${encodeURIComponent(p.id)}`;
    const buttons = mouseButtons(ctx);

    const library = all
      .map(({ macro, shared }) => {
        const uses = macroUsage(ctx.store, macro.id, buttons);
        return `
        <button type="button" class="option" aria-pressed="${found && macro.id === found.macro.id}" data-action="select" data-id="${esc(macro.id)}">
          <span class="grow">
            <span class="row gap-8"><span class="title">${esc(macro.name)}</span>${shared ? '<span class="badge soft">Shared</span>' : ''}</span>
            <span class="sub">${uses.length ? esc(uses.join(', ')) : 'Not assigned yet'}</span>
          </span>
          <span class="muted small" style="white-space:nowrap">${stepCount(macro.steps)}</span>
        </button>`;
      })
      .join('');

    let editor = `
      <section class="card" style="flex:999 1 520px;min-width:0">
        <div class="empty-box">
          <span>No macros yet. Click “New macro” to make one.</span>
          <button type="button" class="btn primary" data-action="new">${icon('plus', 18)} New macro</button>
        </div>
      </section>`;
    if (found) {
      const { macro, shared } = found;
      const uses = macroUsage(ctx.store, macro.id, buttons);
      const items = toItems(macro.steps);
      const rows = stepRows(items, macro.delayMode, macro.fixedDelayMs);
      const hiddenWaits = macro.delayMode !== 'recorded' && items.some((it) => it.kind === 'wait');
      const recorded = state.recording ? summary(toItems(macro.steps.slice(state.recordFrom))) : '';
      const confirming = state.confirmDelete === macro.id;
      const types = summary(items);

      let recorder;
      if (state.recording) {
        recorder = `
          <div class="recorder live">
            <div class="row between wrap gap-12">
              <span class="row gap-8"><span class="rec-dot blink"></span><b>Recording — type the keys now</b></span>
              <button type="button" class="btn recording" data-action="record"><span class="rec-dot"></span>Stop recording</button>
            </div>
            <div class="rec-keys">${recorded ? esc(recorded) : '<span class="muted">Nothing yet…</span>'}</div>
            <div class="rec-pad" id="rec-pad">Press a mouse button in this box to record it (how long you hold it is recorded too). Side buttons are recorded anywhere.</div>
          </div>`;
      } else if (!macro.steps.length) {
        recorder = `
          <button type="button" class="capture" data-action="record">
            <span class="row gap-8"><span class="rec-dot"></span><b style="color:#fff">Record</b></span>
            <span class="small">Click, then type the keys you want this macro to press. Click <b>Stop recording</b> when you're done.</span>
          </button>`;
      } else {
        recorder = `
          <div class="row wrap gap-8">
            <button type="button" class="btn" data-action="rerecord"><span class="rec-dot"></span>Record again</button>
            <button type="button" class="btn" data-action="record-more">${icon('plus', 16)} Record more at the end</button>
          </div>`;
      }

      const adding = state.capturingKey
        ? `<div class="capture listening" style="padding:14px"><b>Press the key to add…</b><span class="small">Hold Ctrl, Shift or Alt with it for a combination · Esc to cancel</span></div>`
        : state.pickingClick
          ? `<div class="row wrap gap-8"><span class="label">Which click?</span>${Object.entries(MOUSE_NAMES)
              .map(([id, label]) => `<button type="button" class="btn" data-action="add-click" data-value="${id}">${label}</button>`)
              .join('')}<button type="button" class="btn" data-action="cancel-add">Cancel</button></div>`
          : `<div class="row wrap gap-8">
              <button type="button" class="btn dashed" data-action="add-key">${icon('plus', 16)} Key</button>
              <button type="button" class="btn dashed" data-action="add-wait">${icon('plus', 16)} Wait</button>
              <button type="button" class="btn dashed" data-action="pick-click">${icon('plus', 16)} Mouse click</button>
            </div>`;

      editor = `
        <section class="card" style="flex:999 1 520px;min-width:0" aria-labelledby="ed-h">
          <h2 id="ed-h" class="sr-only">Edit macro</h2>
          <div class="row wrap gap-16 between">
            <div class="field" style="flex:1 1 220px">
              <label for="macro-name">Macro name</label>
              <input id="macro-name" class="input" value="${esc(macro.name)}" maxlength="40" data-change="rename" autocomplete="off">
            </div>
            <div class="row gap-8" style="align-self:flex-end">
              <button type="button" class="btn share-btn ${shared ? 'on' : ''}" data-action="share-pick" ${ctx.store.profiles.length < 2 ? 'disabled title="Make another profile first"' : ''}>
                <span class="label">Share to profile…</span>
                <span class="muted small">${esc(shareSummary(ctx, macro, shared, p))}</span>
              </button>
              ${confirming
                ? `<div class="row gap-8 confirm-group" role="group" aria-label="Delete this macro?">
                    <button type="button" class="btn danger confirm" data-action="delete-here">${icon('trash', 16)} Delete for profile</button>
                    ${shared ? `<button type="button" class="btn danger confirm" data-action="delete-all">${icon('trash', 16)} Delete for all profiles</button>` : ''}
                    <button type="button" class="btn" data-action="cancel-delete">Cancel</button>
                  </div>`
                : `<button type="button" class="btn danger" data-action="delete">${icon('trash', 16)} Delete</button>`}
            </div>
          </div>
          <span class="muted">Used by: <b style="color:var(--text-soft)">${uses.length ? esc(uses.join(', ')) : 'nothing yet — pick this macro for a button in Map Keybinds'}</b></span>

          <div class="stack gap-12" style="padding-top:16px;border-top:1px solid var(--line)">
            <div class="row between wrap gap-8">
              <h3 style="margin:0">1. What it does</h3>
              ${types && !state.recording ? `<span class="muted">Types: <b style="color:#fff">${esc(types)}</b></span>` : ''}
            </div>
            ${recorder}
            ${rows ? `<div class="steps" aria-label="Steps">${rows}</div>` : ''}
            ${hiddenWaits ? '<span class="muted small">The pauses you recorded are hidden with this timing, and come back with “As recorded”.</span>' : ''}
            ${state.recording ? '' : `<div class="stack gap-8"><span class="muted small">Or add steps by hand:</span>${adding}</div>`}
          </div>

          <div class="grid-2" style="gap:16px;padding-top:16px;border-top:1px solid var(--line)">
            <div class="field">
              <h3 style="margin:0" id="play-l">2. When the button is pressed</h3>
              ${segmented({ action: 'play', value: macro.playMode, labelledBy: 'play-l', options: [{ value: 'once', label: 'Play once' }, { value: 'whileHeld', label: 'Repeat while held' }, { value: 'toggle', label: 'Repeat on/off' }, { value: 'hold', label: 'Hold on/off' }] })}
              <span class="muted small">${PLAY[macro.playMode]}</span>
            </div>
            <div class="field">
              <h3 style="margin:0" id="delay-l">3. Timing</h3>
              ${segmented({ action: 'delay', value: macro.delayMode, labelledBy: 'delay-l', options: [{ value: 'recorded', label: 'As recorded' }, { value: 'fixed', label: 'Same gap' }, { value: 'none', label: 'As fast as possible' }] })}
              <span class="muted small">${TIMING[macro.delayMode]}</span>
              ${macro.delayMode === 'fixed' ? `<div class="row gap-8"><label class="muted" for="fixed-ms">Gap</label><input id="fixed-ms" type="number" class="input" style="width:110px" min="0" max="10000" value="${macro.fixedDelayMs}" data-change="fixed-ms"><span class="muted">ms</span></div>` : ''}
            </div>
          </div>
        </section>`;
    }

    return `
      ${pageHeader({
        ...backFor(ctx.query, base),
        eyebrow: `Edit Profile (${p.name})`,
        title: 'Manage Macros',
        nav: profileNav(base, 'macros', openedFrom(ctx.query)),
      })}
      <div class="row wrap gap-24" style="align-items:flex-start">
        <section class="card" style="flex:0 1 280px;max-width:100%" aria-labelledby="lib-h">
          <h2 id="lib-h">Your macros</h2>
          ${library
            ? `<div class="stack gap-8">${library}</div>
               <button type="button" class="btn dashed" data-action="new">${icon('plus', 16)} New macro</button>`
            : '<span class="muted small">Nothing here yet</span>'}
        </section>
        ${editor}
      </div>
      <div class="footer-bar">
        <span class="status"><span class="dot"></span>Assign a macro to a button from Map Keybinds</span>
      </div>
      ${found && state.sharePick ? sharePicker(ctx, found.macro, p) : ''}`;
  },

  // Going to another screen cancels a half-done delete.
  leave() {
    state.confirmDelete = '';
  },

  actions: {
    async new(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      const names = allMacros(ctx.store, p).map((m) => m.macro.name);
      const macro = newMacro(uniqueName(names, 'New macro'));
      p.macros.push(macro);
      state.selectedId = macro.id;
      state.confirmDelete = '';
      await ctx.commit();
    },
    select(el, ctx) {
      if (state.recording) return;
      state.selectedId = el.dataset.id || '';
      state.confirmDelete = '';
      state.sharePick = null;
      ctx.rerender();
    },
    async rename(el, ctx) {
      const { found } = current(ctx);
      const name = /** @type {HTMLInputElement} */ (el).value.trim();
      if (!found || !name) return ctx.rerender();
      found.macro.name = name;
      await ctx.commit();
    },
    'share-pick'(_el, ctx) {
      const { found } = current(ctx);
      if (!found || state.recording) return;
      state.sharePick = macroProfiles(ctx.store, found.macro.id);
      ctx.rerender();
    },
    'share-tick'(el, ctx) {
      const id = el.dataset.value || '';
      const p = ctx.profile();
      if (!state.sharePick || !p || id === p.id) return;
      const on = /** @type {HTMLInputElement} */ (el).checked;
      state.sharePick = on ? [...state.sharePick.filter((x) => x !== id), id] : state.sharePick.filter((x) => x !== id);
      ctx.rerender();
    },
    'share-all'(_el, ctx) {
      if (!state.sharePick) return;
      const p = ctx.profile();
      const all = ctx.store.profiles.map((x) => x.id);
      state.sharePick = state.sharePick.length === all.length && p ? [p.id] : all;
      ctx.rerender();
    },
    'share-cancel'(_el, ctx) {
      state.sharePick = null;
      ctx.rerender();
    },
    async 'share-save'(_el, ctx) {
      const { p, found } = current(ctx);
      const pick = state.sharePick;
      state.sharePick = null;
      if (!found || !pick) return ctx.rerender();
      // Exactly the ticked profiles, so a profile made later doesn't get it
      // unless it's ticked here (a duplicate keeps its original's macros).
      const reset = setMacroProfiles(ctx.store, found.macro.id, [...new Set([p.id, ...pick])]);
      if (reset) toast(`${reset} button${reset === 1 ? '' : 's'} in profiles that lost this macro went back to default.`);
      await ctx.commit();
    },
    async record(_el, ctx) {
      if (state.recording) return stopRecording(ctx);
      startRecording(ctx, false);
    },
    rerecord(_el, ctx) {
      startRecording(ctx, true);
    },
    'record-more'(_el, ctx) {
      startRecording(ctx, false);
    },
    delete(_el, ctx) {
      const { found } = current(ctx);
      if (!found) return;
      state.confirmDelete = found.macro.id;
      ctx.rerender();
    },
    'cancel-delete'(_el, ctx) {
      state.confirmDelete = '';
      ctx.rerender();
    },
    async 'delete-here'(_el, ctx) {
      const { p, found } = current(ctx);
      if (!found || state.confirmDelete !== found.macro.id) return;
      state.confirmDelete = '';
      deleteMacroFromProfile(ctx.store, p, found.macro.id);
      state.selectedId = '';
      if (found.shared) toast(`Deleted from ${p.name}. Other profiles still have it.`);
      await ctx.commit();
    },
    async 'delete-all'(_el, ctx) {
      const { found } = current(ctx);
      if (!found || state.confirmDelete !== found.macro.id) return;
      state.confirmDelete = '';
      deleteMacroEverywhere(ctx.store, found.macro.id);
      state.selectedId = '';
      toast('Deleted from every profile.');
      await ctx.commit();
    },
    'add-key'(_el, ctx) {
      state.capturingKey = true;
      state.pickingClick = false;
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
      ctx.rerender();
    },
    async 'add-wait'(_el, ctx) {
      const { found } = current(ctx);
      if (!found) return;
      found.macro.steps.push({ type: 'wait', ms: 50 });
      await ctx.commit();
    },
    'pick-click'(_el, ctx) {
      state.pickingClick = true;
      state.capturingKey = false;
      ctx.rerender();
    },
    'cancel-add'(_el, ctx) {
      state.pickingClick = false;
      state.capturingKey = false;
      ctx.rerender();
    },
    async 'add-click'(el, ctx) {
      const { found } = current(ctx);
      state.pickingClick = false;
      if (!found) return ctx.rerender();
      found.macro.steps.push({ type: 'mouse', button: el.dataset.value || 'left' });
      await ctx.commit();
    },
    async 'wait-ms'(el, ctx) {
      const { found } = current(ctx);
      if (!found) return;
      const items = toItems(found.macro.steps);
      const it = items[Number(el.dataset.index)];
      const ms = Math.round(Number(/** @type {HTMLInputElement} */ (el).value));
      if (!it || it.kind !== 'wait' || !Number.isFinite(ms) || ms < 0) return ctx.rerender();
      it.steps[0].ms = Math.min(ms, 60000);
      /** @type {HTMLInputElement} */ (el).value = String(it.steps[0].ms);
      // The field already shows the number: save without redrawing, so the
      // list doesn't move and Tab goes on to the next field.
      await ctx.save();
    },
    async up(el, ctx) {
      await moveItem(ctx, Number(el.dataset.index), -1);
    },
    async down(el, ctx) {
      await moveItem(ctx, Number(el.dataset.index), 1);
    },
    async 'del-step'(el, ctx) {
      const { found } = current(ctx);
      if (!found) return;
      const items = toItems(found.macro.steps);
      items.splice(Number(el.dataset.index), 1);
      found.macro.steps = toSteps(items);
      await ctx.commit();
    },
    async delay(el, ctx) {
      const { found } = current(ctx);
      const v = el.dataset.value;
      if (!found || (v !== 'recorded' && v !== 'fixed' && v !== 'none')) return;
      found.macro.delayMode = v;
      await ctx.commit();
    },
    async 'fixed-ms'(el, ctx) {
      const { found } = current(ctx);
      if (!found) return;
      const ms = Math.round(Number(/** @type {HTMLInputElement} */ (el).value));
      const gap = Number.isFinite(ms) ? Math.min(Math.max(ms, 0), 10000) : 30;
      found.macro.fixedDelayMs = gap;
      /** @type {HTMLInputElement} */ (el).value = String(gap);
      // Update the gap shown in the step list in place (no redraw, so Tab
      // goes on to the next field and nothing moves).
      document.querySelectorAll('.steps .gap-ms').forEach((e) => {
        e.textContent = `${gap} ms`;
      });
      document.querySelectorAll('.steps .held-gap').forEach((e) => {
        e.textContent = heldLabel(Math.max(gap, MIN_HOLD_MS), gap);
      });
      await ctx.save();
    },
    async play(el, ctx) {
      const { found } = current(ctx);
      const v = el.dataset.value;
      if (!found || (v !== 'once' && v !== 'whileHeld' && v !== 'toggle' && v !== 'hold')) return;
      found.macro.playMode = v;
      await ctx.commit();
    },
  },

  // While recording, key presses and clicks in the record box become steps.
  // "+ Key" also listens for one key (with any Ctrl/Shift/Alt held).
  mount(root, ctx) {
    if (state.sharePick) return sharePickerKeys(root, ctx);
    if (state.capturingKey) return captureOneKey(ctx);
    if (state.confirmDelete && !state.recording) {
      // Esc cancels the delete.
      /** @param {KeyboardEvent} e */
      const onEsc = (e) => {
        if (e.key !== 'Escape') return;
        state.confirmDelete = '';
        ctx.rerender();
      };
      window.addEventListener('keydown', onEsc);
      return () => window.removeEventListener('keydown', onEsc);
    }
    if (!state.recording) return;
    /** @param {MacroStep} step */
    const add = (step) => {
      const { found } = current(ctx);
      if (!found) return;
      const now = performance.now();
      if (state.lastEventAt && now - state.lastEventAt >= 10) {
        found.macro.steps.push({ type: 'wait', ms: Math.round(now - state.lastEventAt) });
      }
      state.lastEventAt = now;
      found.macro.steps.push(step);
      ctx.rerender();
    };
    /** @param {KeyboardEvent} e */
    const onKey = (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;
      add({ type: e.type === 'keydown' ? 'keyDown' : 'keyUp', key: keyName(e) });
    };
    const pad = root.querySelector('#rec-pad');
    const names = ['left', 'middle', 'right', 'back', 'forward'];
    /** @param {Event} e */
    const onMouse = (e) => {
      e.preventDefault();
      e.stopPropagation();
      const button = names[/** @type {MouseEvent} */ (e).button] || 'left';
      if (!state.mouseHeld.includes(button)) state.mouseHeld.push(button);
      add({ type: 'mouseDown', button });
    };
    // Side buttons don't click anything on screen, so they're recorded
    // wherever the pointer is.
    /** @param {MouseEvent} e */
    const onSide = (e) => {
      if (e.button !== 3 && e.button !== 4) return;
      if (pad && pad.contains(/** @type {Node} */ (e.target))) return;
      onMouse(e);
    };
    // A button pressed while recording is let go wherever the pointer is.
    /** @param {MouseEvent} e */
    const onUp = (e) => {
      const button = names[e.button] || 'left';
      const at = state.mouseHeld.indexOf(button);
      if (at < 0) return;
      e.preventDefault();
      state.mouseHeld.splice(at, 1);
      add({ type: 'mouseUp', button });
    };
    /** @param {Event} e */
    const noMenu = (e) => e.preventDefault();
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onKey, true);
    window.addEventListener('mousedown', onSide, true);
    window.addEventListener('mouseup', onUp, true);
    if (pad) {
      pad.addEventListener('mousedown', onMouse);
      pad.addEventListener('contextmenu', noMenu);
    }
    const steps = root.querySelector('.steps');
    if (steps) steps.scrollTop = steps.scrollHeight;
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onKey, true);
      window.removeEventListener('mousedown', onSide, true);
      window.removeEventListener('mouseup', onUp, true);
      if (pad) {
        pad.removeEventListener('mousedown', onMouse);
        pad.removeEventListener('contextmenu', noMenu);
      }
      // Leaving the screen mid-recording stops it and keeps what was recorded.
      if (state.recording && !location.hash.split('?')[0].endsWith('/macros')) stopRecording(ctx);
    };
  },
};

/**
 * @param {import('../main.js').Ctx} ctx
 * @param {boolean} replace  Start over instead of adding at the end.
 */
function startRecording(ctx, replace) {
  const { found } = current(ctx);
  if (!found) return;
  if (replace) found.macro.steps = [];
  state.recording = true;
  state.capturingKey = false;
  state.pickingClick = false;
  state.lastEventAt = 0;
  state.mouseHeld = [];
  state.recordFrom = found.macro.steps.length;
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
  ctx.rerender();
}

/** @param {import('../main.js').Ctx} ctx */
async function stopRecording(ctx) {
  state.recording = false;
  const { found } = current(ctx);
  if (found) {
    // Keys still held when Stop was clicked are let go at the end.
    const held = [];
    for (const s of found.macro.steps.slice(state.recordFrom)) {
      if (s.type === 'keyDown' && s.key) held.push(s.key);
      if (s.type === 'keyUp') {
        const at = held.lastIndexOf(s.key || '');
        if (at >= 0) held.splice(at, 1);
      }
    }
    for (const key of held.reverse()) found.macro.steps.push({ type: 'keyUp', key });
    for (const button of state.mouseHeld.reverse()) found.macro.steps.push({ type: 'mouseUp', button });
  }
  state.mouseHeld = [];
  await ctx.commit();
}

/**
 * @param {import('../main.js').Ctx} ctx
 * @param {number} index  Row to move.
 * @param {number} by  -1 up, 1 down.
 */
async function moveItem(ctx, index, by) {
  const { found } = current(ctx);
  if (!found) return;
  const items = toItems(found.macro.steps);
  // Hidden waits (other timings) are stepped over, so a row moves past the
  // next row you can see.
  const hidden = (/** @type {number} */ j) => found.macro.delayMode !== 'recorded' && items[j].kind === 'wait';
  let to = index + by;
  while (to >= 0 && to < items.length && hidden(to)) to += by;
  if (to < 0 || to >= items.length) return;
  const [moving] = items.splice(index, 1);
  items.splice(to, 0, moving);
  found.macro.steps = toSteps(items);
  await ctx.commit();
}

/**
 * Waits for one key for "+ Key". A plain key becomes a press; with Ctrl,
 * Shift or Alt held it becomes "hold Ctrl, press C, let go of Ctrl".
 * A modifier pressed and released on its own becomes a press of it.
 * @param {import('../main.js').Ctx} ctx
 */
function captureOneKey(ctx) {
  /** @param {KeyboardEvent} e */
  const onKey = (e) => {
    e.preventDefault();
    e.stopPropagation();
    const name = keyName(e);
    if (e.type === 'keydown' && e.key === 'Escape') {
      state.capturingKey = false;
      ctx.rerender();
      return;
    }
    const isModifier = MODIFIERS.includes(name);
    if (e.type === 'keydown' && isModifier) return;
    if (e.type === 'keyup' && !isModifier) return;
    const { found } = current(ctx);
    state.capturingKey = false;
    if (!found) return ctx.rerender();
    /** @type {string[]} */
    const mods = [];
    if (!isModifier) {
      if (e.ctrlKey) mods.push('Ctrl');
      if (e.shiftKey) mods.push('Shift');
      if (e.altKey) mods.push('Alt');
      if (e.metaKey) mods.push('Win');
    }
    const steps = found.macro.steps;
    for (const m of mods) steps.push({ type: 'keyDown', key: m });
    steps.push({ type: 'keyDown', key: name }, { type: 'keyUp', key: name });
    for (const m of [...mods].reverse()) steps.push({ type: 'keyUp', key: m });
    ctx.commit();
  };
  window.addEventListener('keydown', onKey, true);
  window.addEventListener('keyup', onKey, true);
  return () => {
    window.removeEventListener('keydown', onKey, true);
    window.removeEventListener('keyup', onKey, true);
  };
}
