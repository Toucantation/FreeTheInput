// @ts-check
// Manage Macros: record, edit and share key sequences.

import {
  DEFAULT_MOUSE_BUTTONS, allMacros, clearMacroUsage, keyName, macroUsage, newMacro, uniqueName,
} from '../model.js';
import { esc, icon, pageHeader, segmented, toggle, toast } from '../ui.js';

/** @typedef {import('../model.js').Macro} Macro */
/** @typedef {import('../model.js').MacroStep} MacroStep */

const state = {
  selectedId: '',
  recording: false,
  lastEventAt: 0,
  confirmDelete: '',
};

const STEP_LABELS = /** @type {Record<string, string>} */ ({ keyDown: 'Key down', keyUp: 'Key up', wait: 'Wait', mouse: 'Mouse' });
const MOUSE_NAMES = /** @type {Record<string, string>} */ ({ left: 'Left click', right: 'Right click', middle: 'Middle click', back: 'Back', forward: 'Forward' });

/** @param {MacroStep} s */
function stepValue(s) {
  if (s.type === 'wait') return `${s.ms ?? 0} ms`;
  if (s.type === 'mouse') return MOUSE_NAMES[s.button || ''] || s.button || '';
  return s.key || '';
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
          <span class="muted small" style="white-space:nowrap">${macro.steps.length} steps</span>
        </button>`;
      })
      .join('');

    let editor = `<section class="card grow"><div class="empty">No macros yet. Click “New macro” to make one.</div></section>`;
    if (found) {
      const { macro, shared } = found;
      const uses = macroUsage(ctx.store, macro.id, buttons);
      const steps = macro.steps
        .map(
          (s, i) => `
          <div class="step">
            <span class="n">${i + 1}</span>
            <span class="pill ${s.type}">${STEP_LABELS[s.type] || s.type}</span>
            <span class="value">${esc(stepValue(s))}</span>
            <button type="button" class="icon-btn small" aria-label="Move step ${i + 1} up" data-action="up" data-index="${i}" ${i === 0 ? 'disabled' : ''}>${icon('up', 16)}</button>
            <button type="button" class="icon-btn small" aria-label="Move step ${i + 1} down" data-action="down" data-index="${i}" ${i === macro.steps.length - 1 ? 'disabled' : ''}>${icon('down', 16)}</button>
            <button type="button" class="icon-btn small" aria-label="Delete step ${i + 1}" data-action="del-step" data-index="${i}">${icon('close', 16)}</button>
          </div>`,
        )
        .join('');
      const confirming = state.confirmDelete === macro.id;

      editor = `
        <section class="card" style="flex:999 1 520px;min-width:0" aria-labelledby="ed-h">
          <h2 id="ed-h" class="sr-only">Edit macro</h2>
          <div class="row wrap gap-16 between">
            <div class="row wrap gap-16 grow">
              <div class="field" style="flex:1 1 220px">
                <label for="macro-name">Macro name</label>
                <input id="macro-name" class="input" value="${esc(macro.name)}" maxlength="40" data-change="rename" autocomplete="off">
              </div>
              <div class="share-box ${shared ? 'on' : ''}">
                <div class="stack gap-4">
                  <span id="share-l" style="font-weight:600;color:#fff">Share Across Profiles</span>
                  <span class="muted small">${shared ? 'Available in every profile' : `Only in this profile (${esc(p.name)})`}</span>
                </div>
                ${toggle({ action: 'share', checked: shared, labelledBy: 'share-l' })}
              </div>
            </div>
            <div class="row gap-8">
              <button type="button" class="btn ${state.recording ? 'recording' : ''}" aria-pressed="${state.recording}" data-action="record"><span class="rec-dot"></span>${state.recording ? 'Stop recording' : 'Record'}</button>
              <button type="button" class="btn danger ${confirming ? 'confirm' : ''}" data-action="delete">${icon('trash', 16)} ${confirming ? 'Click again' : 'Delete'}</button>
            </div>
          </div>
          <span class="muted">Assigned to: <b style="color:var(--text-soft)">${uses.length ? esc(uses.join(', ')) : 'nothing yet — pick this macro in Map Keybinds'}</b></span>

          ${state.recording ? `
            <div class="notice recording">Recording… press keys as you normally would. Click inside the box below to record mouse clicks. Click “Stop recording” when you're done.</div>
            <div class="rec-pad" id="rec-pad">Click here to record left, middle or right clicks</div>` : ''}

          <div class="steps" aria-label="Steps">${steps || '<div class="empty">No steps yet. Record some, or add them below.</div>'}</div>

          <div class="row wrap gap-8">
            <label class="sr-only" for="add-type">Step type</label>
            <select id="add-type" class="input" style="width:auto">
              <option value="keyDown">Key down</option><option value="keyUp">Key up</option>
              <option value="press">Key press (down + up)</option><option value="wait">Wait (ms)</option><option value="mouse">Mouse click</option>
            </select>
            <label class="sr-only" for="add-value">Key, milliseconds or mouse button</label>
            <input id="add-value" class="input" style="flex:1 1 140px;width:auto" placeholder="Key (e.g. B), ms (e.g. 50) or left/right/middle" autocomplete="off">
            <button type="button" class="btn dashed" data-action="add-step">${icon('plus', 16)} Add step</button>
          </div>

          <div class="grid-2" style="gap:16px;padding-top:16px;border-top:1px solid var(--line)">
            <div class="field">
              <span class="label" id="delay-l">Delays between steps</span>
              ${segmented({ action: 'delay', value: macro.delayMode, labelledBy: 'delay-l', options: [{ value: 'recorded', label: 'As recorded' }, { value: 'fixed', label: 'Fixed' }, { value: 'none', label: 'None' }] })}
              ${macro.delayMode === 'fixed' ? `<div class="row gap-8"><label class="muted" for="fixed-ms">Delay</label><input id="fixed-ms" type="number" class="input" style="width:110px" min="0" max="10000" value="${macro.fixedDelayMs}" data-change="fixed-ms"><span class="muted">ms</span></div>` : ''}
            </div>
            <div class="field">
              <span class="label" id="play-l">When the button is pressed</span>
              ${segmented({ action: 'play', value: macro.playMode, labelledBy: 'play-l', options: [{ value: 'once', label: 'Play once' }, { value: 'whileHeld', label: 'Repeat while held' }, { value: 'toggle', label: 'Toggle on/off' }] })}
            </div>
          </div>
        </section>`;
    }

    return `
      ${pageHeader({
        back: base,
        backLabel: 'Back to Edit Profile',
        eyebrow: `Edit Profile (${p.name})`,
        title: 'Manage Macros',
        right: `<button type="button" class="btn primary" data-action="new">${icon('plus', 18)} New macro</button>`,
      })}
      <div class="row wrap gap-24" style="align-items:flex-start">
        <section class="card" style="flex:1 1 300px;max-width:100%" aria-labelledby="lib-h">
          <h2 id="lib-h">Your macros</h2>
          <div class="stack gap-8">${library || '<p class="muted">Nothing here yet.</p>'}</div>
        </section>
        ${editor}
      </div>
      <div class="footer-bar">
        <span class="status"><span class="dot"></span>Assign a macro to a button from Map Keybinds</span>
        <div class="row gap-12">
          <a class="btn" href="${base}/keybinds?device=mouse">Map Keybinds</a>
          <a class="btn primary" href="${base}">Done</a>
        </div>
      </div>`;
  },

  actions: {
    async new(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      const names = allMacros(ctx.store, p).map((m) => m.macro.name);
      const macro = newMacro(uniqueName(names, 'New macro'));
      p.macros.push(macro);
      state.selectedId = macro.id;
      await ctx.commit();
    },
    select(el, ctx) {
      if (state.recording) return;
      state.selectedId = el.dataset.id || '';
      state.confirmDelete = '';
      ctx.rerender();
    },
    async rename(el, ctx) {
      const { found } = current(ctx);
      const name = /** @type {HTMLInputElement} */ (el).value.trim();
      if (!found || !name) return ctx.rerender();
      found.macro.name = name;
      await ctx.commit();
    },
    async share(_el, ctx) {
      const { p, found } = current(ctx);
      if (!found) return;
      const { macro, shared } = found;
      if (shared) {
        // Other profiles lose access, so their buttons go back to default.
        const others = ctx.store.profiles.filter((x) => x.id !== p.id);
        const before = JSON.stringify(others.map((x) => [x.mouse.bindings, x.keyboard.remaps]));
        ctx.store.sharedMacros = ctx.store.sharedMacros.filter((m) => m.id !== macro.id);
        p.macros.push(macro);
        for (const other of others) {
          for (const list of [other.mouse.bindings, other.keyboard.remaps]) {
            for (const b of [...list]) {
              if (b.action.type === 'macro' && b.action.id === macro.id) b.action = { type: 'default' };
            }
          }
        }
        if (before !== JSON.stringify(others.map((x) => [x.mouse.bindings, x.keyboard.remaps]))) {
          toast('Buttons in other profiles that used this macro were reset.');
        }
      } else {
        p.macros = p.macros.filter((m) => m.id !== macro.id);
        ctx.store.sharedMacros.push(macro);
      }
      await ctx.commit();
    },
    async record(_el, ctx) {
      state.recording = !state.recording;
      state.lastEventAt = 0;
      if (state.recording) {
        if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
        ctx.rerender();
      } else {
        await ctx.commit();
      }
    },
    async delete(_el, ctx) {
      const { p, found } = current(ctx);
      if (!found) return;
      const id = found.macro.id;
      if (state.confirmDelete !== id) {
        state.confirmDelete = id;
        ctx.rerender();
        return;
      }
      state.confirmDelete = '';
      clearMacroUsage(ctx.store, id);
      p.macros = p.macros.filter((m) => m.id !== id);
      ctx.store.sharedMacros = ctx.store.sharedMacros.filter((m) => m.id !== id);
      state.selectedId = '';
      await ctx.commit();
    },
    async 'add-step'(_el, ctx) {
      const { found } = current(ctx);
      if (!found) return;
      const type = /** @type {HTMLSelectElement} */ (document.getElementById('add-type')).value;
      const raw = /** @type {HTMLInputElement} */ (document.getElementById('add-value')).value.trim();
      const steps = found.macro.steps;
      if (type === 'wait') {
        const ms = Math.round(Number(raw));
        if (!Number.isFinite(ms) || ms < 0) return toast('Enter a number of milliseconds, like 50.', 'error');
        steps.push({ type: 'wait', ms: Math.min(ms, 60000) });
      } else if (type === 'mouse') {
        const button = raw.toLowerCase() || 'left';
        if (!MOUSE_NAMES[button]) return toast('Use left, right, middle, back or forward.', 'error');
        steps.push({ type: 'mouse', button });
      } else {
        if (!raw) return toast('Type the key to press, like B or F5.', 'error');
        const key = raw.length === 1 ? raw.toUpperCase() : raw;
        if (type === 'press') steps.push({ type: 'keyDown', key }, { type: 'keyUp', key });
        else steps.push({ type: type === 'keyUp' ? 'keyUp' : 'keyDown', key });
      }
      await ctx.commit();
    },
    async up(el, ctx) {
      const { found } = current(ctx);
      const i = Number(el.dataset.index);
      if (!found || i <= 0) return;
      const s = found.macro.steps;
      [s[i - 1], s[i]] = [s[i], s[i - 1]];
      await ctx.commit();
    },
    async down(el, ctx) {
      const { found } = current(ctx);
      const i = Number(el.dataset.index);
      if (!found || i >= found.macro.steps.length - 1) return;
      const s = found.macro.steps;
      [s[i + 1], s[i]] = [s[i], s[i + 1]];
      await ctx.commit();
    },
    async 'del-step'(el, ctx) {
      const { found } = current(ctx);
      if (!found) return;
      found.macro.steps.splice(Number(el.dataset.index), 1);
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
      found.macro.fixedDelayMs = Number.isFinite(ms) ? Math.min(Math.max(ms, 0), 10000) : 30;
      await ctx.commit();
    },
    async play(el, ctx) {
      const { found } = current(ctx);
      const v = el.dataset.value;
      if (!found || (v !== 'once' && v !== 'whileHeld' && v !== 'toggle')) return;
      found.macro.playMode = v;
      await ctx.commit();
    },
  },

  // While recording, key presses and clicks in the record box become steps.
  mount(root, ctx) {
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
      const button = names[/** @type {MouseEvent} */ (e).button] || 'left';
      add({ type: 'mouse', button });
    };
    /** @param {Event} e */
    const noMenu = (e) => e.preventDefault();
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onKey, true);
    if (pad) {
      pad.addEventListener('mousedown', onMouse);
      pad.addEventListener('contextmenu', noMenu);
    }
    const steps = root.querySelector('.steps');
    if (steps) steps.scrollTop = steps.scrollHeight;
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onKey, true);
      if (pad) {
        pad.removeEventListener('mousedown', onMouse);
        pad.removeEventListener('contextmenu', noMenu);
      }
      // Leaving the screen mid-recording stops it and keeps what was recorded.
      if (state.recording && !location.hash.endsWith('/macros')) {
        state.recording = false;
        ctx.commit();
      }
    };
  },
};
