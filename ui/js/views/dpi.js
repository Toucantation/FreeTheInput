// @ts-check
// Manage DPI: sensitivity stages, sniper mode and tracking options.

import { DEFAULT_MOUSE_BUTTONS, DPI_STAGE_COLORS, MAX_DPI, MAX_DPI_STAGES, MIN_DPI, POLLING_RATES, defaultMouse, dpiStagesText, dpiToHabits } from '../model.js';
import { habitsMark, HABITS_TIP, esc, hoverTip, icon, backFor, openedFrom, pageHeader, profileNav, rememberDevice, segmented, takeoverCard, toast, toggle } from '../ui.js';

/** @param {import('../main.js').Ctx} ctx */
export function mouseInfo(ctx) {
  // The mouse whose column or card this was opened from, else the first one.
  const id = ctx.query.get('id');
  const device = ctx.devices.find((d) => d.kind === 'mouse' && d.id === id) || ctx.devices.find((d) => d.kind === 'mouse');
  return {
    name: device ? device.name : 'Mouse',
    minDpi: (device && device.minDpi) || MIN_DPI,
    maxDpi: (device && device.maxDpi) || MAX_DPI,
    step: (device && device.dpiStep) || 50,
    rates: device && device.pollingRates && device.pollingRates.length ? device.pollingRates : POLLING_RATES,
    buttons: device && device.buttons.length ? device.buttons : DEFAULT_MOUSE_BUTTONS,
    /** A real Logitech mouse whose DPI FreeTheInput can set. */
    logitech: !!device && device.source === 'logitech' && device.supportsDpi,
    real: !!device && !device.simulated,
  };
}

/**
 * Keeps a DPI within the mouse's limits, on its step size.
 * @param {number} n
 * @param {{minDpi: number, maxDpi: number, step: number}} info
 */
function fitDpi(n, info) {
  const stepped = Math.round(n / info.step) * info.step;
  return Math.min(info.maxDpi, Math.max(info.minDpi, stepped));
}

/** @param {number} n */
const fmt = (n) => n.toLocaleString('en-US');

/**
 * Reads a DPI from a slider or number box: rounds to the mouse's step size and
 * keeps it within the mouse's range. Returns null if the box is empty or not a
 * number, so the screen can put the old value back.
 * @param {HTMLElement} el
 * @param {import('../main.js').Ctx} ctx
 * @param {number} [max]
 */
function typedDpi(el, ctx, max) {
  const raw = /** @type {HTMLInputElement} */ (el).value.trim().replace(/[,\s]/g, '');
  const n = Number(raw);
  if (raw === '' || !Number.isFinite(n)) return null;
  const info = mouseInfo(ctx);
  return fitDpi(n, { ...info, maxDpi: Math.min(max || info.maxDpi, info.maxDpi) });
}

/**
 * The list of DPI stages with its sliders and "Add stage": on Manage DPI,
 * and for ‘Habits’ on their Map Keybinds page. `pre` goes before the names
 * of its actions (see stageActions).
 * @param {import('../model.js').MouseSettings} m
 * @param {ReturnType<typeof mouseInfo>} info
 * @param {string} pre
 * @param {string} labelledBy
 */
export function stageEditor(m, info, pre, labelledBy) {
  const stages = m.dpiStages
    .map((dpi, i) => {
      const on = m.activeDpiStage === i;
      const color = DPI_STAGE_COLORS[i % DPI_STAGE_COLORS.length];
      return `
      <div class="stage ${on ? 'active' : ''}">
        <button type="button" class="stage-radio" role="radio" aria-checked="${on}" aria-label="Make stage ${i + 1} active" data-action="${pre}pick" data-index="${i}" style="border-color:${color}">
          <span style="background:${on ? color : 'transparent'}"></span>
        </button>
        <div class="stage-value">
          <label class="muted small" for="dpi-num-${i}">Stage ${i + 1}</label>
          <span class="row gap-8">
            <input id="dpi-num-${i}" class="input dpi-num" type="number" inputmode="numeric" min="${info.minDpi}" max="${info.maxDpi}" step="${info.step}" value="${dpi}"
              data-input="${pre}sync" data-change="${pre}set" data-index="${i}" data-pair="dpi-range-${i}">
            <span class="muted small">DPI</span>
          </span>
        </div>
        <input id="dpi-range-${i}" type="range" min="${info.minDpi}" max="${info.maxDpi}" step="${info.step}" value="${dpi}" aria-label="Stage ${i + 1} DPI slider"
          style="accent-color:${color}" data-input="${pre}sync" data-change="${pre}set" data-index="${i}" data-pair="dpi-num-${i}">
        <button type="button" class="icon-btn small" aria-label="Remove stage ${i + 1}" data-action="${pre}remove" data-index="${i}" ${m.dpiStages.length === 1 ? 'disabled' : ''}>${icon('close', 16)}</button>
      </div>`;
    })
    .join('');
  return `
          <div class="stack gap-8" role="radiogroup" aria-labelledby="${labelledBy}">${stages}</div>
          <div class="row between muted small"><span>${fmt(info.minDpi)}</span><span>Drag a slider or type a value (steps of ${info.step})</span><span>${fmt(info.maxDpi)}</span></div>
          <button type="button" class="btn dashed" data-action="${pre}add" ${m.dpiStages.length >= MAX_DPI_STAGES ? 'disabled' : ''}>${icon('plus', 16)} Add stage</button>`;
}

/**
 * What the stage editor's controls do, for the profile (or ‘Habits’) the
 * page is showing.
 * @param {string} pre
 */
export function stageActions(pre) {
  return {
    // Keeps a slider and its number box showing the same value while you drag or type.
    [`${pre}sync`](/** @type {HTMLElement} */ el) {
      const input = /** @type {HTMLInputElement} */ (el);
      const pair = el.dataset.pair ? document.getElementById(el.dataset.pair) : null;
      if (pair instanceof HTMLInputElement && input.value !== '' && Number.isFinite(Number(input.value))) {
        pair.value = input.value;
      }
    },
    async [`${pre}set`](/** @type {HTMLElement} */ el, /** @type {import('../main.js').Ctx} */ ctx) {
      const p = ctx.profile();
      const dpi = typedDpi(el, ctx);
      if (!p || dpi === null) return ctx.rerender();
      p.mouse.dpiStages[Number(el.dataset.index)] = dpi;
      await ctx.commit();
    },
    async [`${pre}pick`](/** @type {HTMLElement} */ el, /** @type {import('../main.js').Ctx} */ ctx) {
      const p = ctx.profile();
      if (!p) return;
      p.mouse.activeDpiStage = Number(el.dataset.index);
      await ctx.commit();
    },
    async [`${pre}add`](/** @type {HTMLElement} */ _el, /** @type {import('../main.js').Ctx} */ ctx) {
      const p = ctx.profile();
      if (!p || p.mouse.dpiStages.length >= MAX_DPI_STAGES) return;
      const last = p.mouse.dpiStages[p.mouse.dpiStages.length - 1] || 800;
      p.mouse.dpiStages.push(fitDpi(last * 2, mouseInfo(ctx)));
      await ctx.commit();
    },
    async [`${pre}remove`](/** @type {HTMLElement} */ el, /** @type {import('../main.js').Ctx} */ ctx) {
      const p = ctx.profile();
      if (!p || p.mouse.dpiStages.length <= 1) return;
      const i = Number(el.dataset.index);
      p.mouse.dpiStages.splice(i, 1);
      if (p.mouse.activeDpiStage >= p.mouse.dpiStages.length || p.mouse.activeDpiStage > i) {
        p.mouse.activeDpiStage = Math.max(0, p.mouse.activeDpiStage - 1);
      }
      await ctx.commit();
    },
  };
}

/** @type {import('../main.js').View} */
export const dpiView = {
  nav: 'devices',

  render(ctx) {
    // DPI is a mouse page, so the other pages' links follow the mouse.
    rememberDevice('mouse');
    const p = /** @type {import('../model.js').Profile} */ (ctx.profile());
    const m = p.mouse;
    const info = mouseInfo(ctx);
    const base = `#/profile/${encodeURIComponent(p.id)}`;

    const r = ctx.store.routinist;
    const habitsHaveThese = !!ctx.store.routinistDpi && !!r && JSON.stringify(r.mouse.dpiStages) === JSON.stringify(m.dpiStages) && r.mouse.activeDpiStage === m.activeDpiStage;
    const buttonOptions = info.buttons
      .map((b) => `<option value="${esc(b.id)}" ${b.id === m.sniper.button ? 'selected' : ''}>${esc(b.label)}</option>`)
      .join('');

    return `
      ${pageHeader({
        ...backFor(ctx.query, base),
        eyebrow: `Edit Profile (${p.name})`,
        title: 'Manage DPI',
        nav: profileNav(base, 'dpi', openedFrom(ctx.query)),
        right: `<span class="chip">Mouse · ${esc(info.name)}</span>`,
      })}

      <div class="grid-2">
        <section class="card" aria-labelledby="stages-h">
          <div class="card-head">
            <h2 id="stages-h">DPI stages</h2>
            <span class="muted">Active: <b style="color:#fff">Stage ${m.activeDpiStage + 1} · ${fmt(m.dpiStages[m.activeDpiStage])} DPI</b></span>
          </div>
          ${ctx.store.settings.alwaysDpi === true ? `<p class="notice">Settings → Always use one DPI is on, so your mouse stays at <b>${fmt(ctx.store.settings.alwaysDpiValue || 800)} DPI</b> and these stages aren't used. Turn it off in <a href="#/settings">Settings</a> to use them.</p>` : ''}
          <p class="muted">${info.logitech
            ? 'Click a circle to make that stage active; it is sent to your mouse. A button set to DPI cycle switches between them.'
            : 'The DPI button on your mouse cycles through these stages. Click a circle to make that stage active.'}</p>
          ${stageEditor(m, info, '', 'stages-h')}
          <div class="row between wrap gap-12" style="align-items:center;padding-top:12px;border-top:1px solid var(--line)">
            <span class="muted small" style="flex:1 1 220px">${habitsHaveThese ? 'These DPI stages are in your ' + habitsMark() + '.' : 'Use these DPI stages in every game: put them in your ' + habitsMark() + ', then apply them on any profile\'s page.'}</span>
            ${hoverTip(`<button type="button" class="btn small" data-action="to-habits">${icon('copy', 16)} <span>Copy to ${habitsMark()}${habitsHaveThese ? ' again' : ''}</span></button>`, 'dpi-habits-tip', HABITS_TIP)}
          </div>
        </section>

        <div class="stack gap-24">
          ${info.logitech ? takeoverCard(ctx.store.settings.logitechDpiTakeover, info.name) : ''}
          <section class="card" aria-labelledby="sniper-h">
            <div class="setting-row">
              <div class="stack gap-4">
                <h2 id="sniper-h">Sniper mode</h2>
                <span class="muted">Drops to a low DPI while you hold a button</span>
              </div>
              ${toggle({ action: 'sniper', checked: m.sniper.enabled, labelledBy: 'sniper-h' })}
            </div>
            <div class="setting-row">
              <label class="label" for="sniper-btn">Hold to activate</label>
              <select id="sniper-btn" class="input" style="width:auto" data-change="sniper-button">${buttonOptions}</select>
            </div>
            <div class="slider-row">
              <label class="label" for="sniper-num">Sniper DPI</label>
              <input id="sniper-range" type="range" min="100" max="3200" step="50" value="${m.sniper.dpi}" aria-label="Sniper DPI slider"
                data-input="sync" data-change="sniper-dpi" data-pair="sniper-num">
              <input id="sniper-num" class="input dpi-num" type="number" inputmode="numeric" min="100" max="3200" step="50" value="${m.sniper.dpi}"
                data-input="sync" data-change="sniper-dpi" data-pair="sniper-range">
            </div>
          </section>

          <section class="card" aria-labelledby="track-h">
            <h2 id="track-h">Tracking</h2>
            <div class="setting-row">
              <span class="label" id="poll-l">Polling rate</span>
              ${segmented({ action: 'poll', value: m.pollingRateHz, labelledBy: 'poll-l', options: info.rates.map((r) => ({ value: r, label: `${r} Hz` })) })}
            </div>
            <div class="setting-row">
              <span class="label" id="lod-l">Lift-off distance</span>
              ${segmented({ action: 'lod', value: m.liftOff, labelledBy: 'lod-l', options: [{ value: 'low', label: 'Low' }, { value: 'high', label: 'High' }] })}
            </div>
            <div class="setting-row">
              <span class="label" id="snap-l">Angle snapping</span>
              ${toggle({ action: 'snap', checked: m.angleSnapping, labelledBy: 'snap-l' })}
            </div>
            ${info.real ? `<p class="muted small">${info.logitech ? 'Sniper mode works while Control from FreeTheInput is on. ' : ''}Lift-off distance and angle snapping are saved in the profile but not sent to real mice yet.</p>` : ''}
          </section>

          <section class="card" aria-labelledby="test-h">
            <h2 id="test-h">Test area</h2>
            <div class="test-pad" id="test-pad">
              ${icon('crosshair', 28, 'var(--accent)')}
              <span id="test-text">Move your pointer here to feel the current sensitivity</span>
            </div>
          </section>
        </div>
      </div>

      <div class="footer-bar">
        <span class="status"><span class="dot"></span>Changes save as you make them</span>
        <div class="row gap-12">
          <button type="button" class="btn" data-action="reset">Reset to default</button>
        </div>
      </div>`;
  },

  actions: {
    async 'to-habits'(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      dpiToHabits(ctx.store, p);
      await ctx.commit();
      toast(`DPI stages copied to ‘Habits’: ${dpiStagesText(p.mouse)}.`);
    },
    ...stageActions(''),
    async sniper(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      p.mouse.sniper.enabled = !p.mouse.sniper.enabled;
      await ctx.commit();
    },
    async 'sniper-button'(el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      p.mouse.sniper.button = /** @type {HTMLSelectElement} */ (el).value;
      await ctx.commit();
    },
    async 'sniper-dpi'(el, ctx) {
      const p = ctx.profile();
      const dpi = typedDpi(el, ctx, 3200);
      if (!p || dpi === null) return ctx.rerender();
      p.mouse.sniper.dpi = dpi;
      await ctx.commit();
    },
    async poll(el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      p.mouse.pollingRateHz = Number(el.dataset.value);
      await ctx.commit();
    },
    async lod(el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      p.mouse.liftOff = el.dataset.value === 'high' ? 'high' : 'low';
      await ctx.commit();
    },
    async snap(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      p.mouse.angleSnapping = !p.mouse.angleSnapping;
      await ctx.commit();
    },
    async takeover(_el, ctx) {
      ctx.store.settings.logitechDpiTakeover = !ctx.store.settings.logitechDpiTakeover;
      await ctx.commit();
    },
    async reset(_el, ctx) {
      const p = ctx.profile();
      if (!p) return;
      const keep = { bindings: p.mouse.bindings };
      const fresh = defaultMouse();
      p.mouse = { ...fresh, ...keep };
      await ctx.commit();
    },
  },

  // The test pad counts how far the pointer travels across it.
  mount(root) {
    const pad = root.querySelector('#test-pad');
    const text = root.querySelector('#test-text');
    if (!(pad instanceof HTMLElement) || !text) return;
    let distance = 0;
    /** @param {PointerEvent} e */
    const onMove = (e) => {
      distance += Math.hypot(e.movementX, e.movementY);
      text.textContent = `Pointer moved ${Math.round(distance).toLocaleString('en-US')} px`;
    };
    const onLeave = () => {
      distance = 0;
    };
    pad.addEventListener('pointermove', onMove);
    pad.addEventListener('pointerleave', onLeave);
    return () => {
      pad.removeEventListener('pointermove', onMove);
      pad.removeEventListener('pointerleave', onLeave);
    };
  },
};
