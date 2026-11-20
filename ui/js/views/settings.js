// @ts-check
// Settings: where data lives, backup/restore, and the device backend.

import * as api from '../api.js';
import { defaultStore } from '../model.js';
import { esc, icon, toast } from '../ui.js';

let confirmReset = false;

/** @type {import('../main.js').View} */
export const settingsView = {
  nav: 'settings',

  render(ctx) {
    const { info } = ctx;
    return `
      <header class="page-header"><h1>Settings</h1></header>

      <div class="grid-2">
        <section class="card" aria-labelledby="dev-h">
          <h2 id="dev-h">Devices</h2>
          <div class="setting-row">
            <span class="label">Device support</span>
            <span class="chip">${esc(info.backend)}</span>
          </div>
          <p class="muted">This early version uses pretend devices so every screen can be tried without hardware. Real mice and keyboards will be added one family at a time. See the GitHub page to follow along or help.</p>
          <div class="setting-row">
            <span class="label">Devices found</span>
            <span class="muted">${ctx.devices.map((d) => esc(d.name)).join(', ') || 'None'}</span>
          </div>
        </section>

        <section class="card" aria-labelledby="data-h">
          <h2 id="data-h">Your profiles</h2>
          <div class="setting-row">
            <span class="label">Mode</span>
            ${info.portable ? '<span class="badge">Portable</span>' : '<span class="chip">Installed</span>'}
          </div>
          <p class="muted small">${info.portable
            ? 'Settings are kept in the FreeTheInput-data folder next to the app, so you can carry it on a USB stick.'
            : 'To run portable instead, use the portable download, or put an empty portable.txt file next to the app.'}</p>
          <div class="field">
            <span class="label">Saved in</span>
            <code class="chip" style="word-break:break-all">${api.isDesktop ? esc(info.configPath) : 'This browser (preview mode)'}</code>
          </div>
          <div class="row wrap gap-12">
            <button type="button" class="btn" data-action="export">${icon('download', 16)} Export profiles</button>
            <label class="btn" style="position:relative">
              ${icon('upload', 16)} Import profiles
              <input type="file" accept="application/json,.json" data-change="import" style="position:absolute;inset:0;opacity:0;cursor:pointer">
            </label>
          </div>
          <p class="muted small">Export saves every profile and macro to one file you can back up or move to another computer. Importing replaces what's here now.</p>
          <div class="setting-row" style="padding-top:14px;border-top:1px solid var(--line)">
            <span class="label">Start over</span>
            <button type="button" class="btn danger ${confirmReset ? 'confirm' : ''}" data-action="reset">${confirmReset ? 'Click again to erase everything' : 'Reset all profiles'}</button>
          </div>
        </section>
      </div>`;
  },

  actions: {
    export(_el, ctx) {
      const blob = new Blob([JSON.stringify(ctx.store, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `freetheinput-profiles-${new Date().toISOString().slice(0, 10)}.json`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
      toast('Profiles exported.');
    },
    async import(el, ctx) {
      const input = /** @type {HTMLInputElement} */ (el);
      const file = input.files && input.files[0];
      if (!file) return;
      try {
        const data = JSON.parse(await file.text());
        if (!data || !Array.isArray(data.profiles)) throw new Error('That file has no profiles in it.');
        const previous = ctx.store;
        ctx.store = data;
        try {
          ctx.store = await api.saveStore(ctx.store);
        } catch (err) {
          ctx.store = previous;
          throw err;
        }
        toast(`Imported ${ctx.store.profiles.length} profile(s).`);
        await ctx.commit();
      } catch (err) {
        toast(`Couldn't import: ${err instanceof Error ? err.message : err}`, 'error');
      } finally {
        input.value = '';
      }
    },
    async reset(_el, ctx) {
      if (!confirmReset) {
        confirmReset = true;
        window.setTimeout(() => {
          confirmReset = false;
          ctx.rerender();
        }, 4000);
        ctx.rerender();
        return;
      }
      confirmReset = false;
      ctx.store = defaultStore();
      await ctx.commit();
      toast('All profiles were reset.');
    },
  },
};
