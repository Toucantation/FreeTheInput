// @ts-check
// About: version, license and project links.

import * as api from '../api.js';
import { esc, icon } from '../ui.js';
import { bugIcon, openBugReport, openWelcome } from '../dialogs.js';

/** The third-party notices, once loaded, and whether they're shown. */
let notices = '';
let showNotices = false;

const REPO = 'https://github.com/Toucantation/FreeTheInput';

/** @type {import('../main.js').View} */
export const aboutView = {
  nav: 'about',

  render(ctx) {
    return `
      <section class="card" style="gap:28px">
        <div class="about-hero">
          <img src="assets/icon.png" alt="">
          <div class="stack gap-12">
            <div class="wordmark"><b>Free</b><span>The</span><em>Input</em></div>
            <span class="muted">Version ${esc(ctx.info.version)} · Open-source peripheral control</span>
          </div>
        </div>
        <p style="max-width:680px;color:var(--text-soft)">FreeTheInput is a free, open-source alternative to vendor apps like G Hub and Razer Synapse: one app for profiles, DPI, button mapping and macros across brands, without accounts or background bloat.</p>
        <div class="row wrap gap-12">
          <a class="btn primary" href="${REPO}" data-external>${icon('branch', 18)} Source code on GitHub</a>
          <button type="button" class="btn" data-action="report">${bugIcon(18)} Report a bug</button>
          <button type="button" class="btn" data-action="welcome">Show welcome message</button>
        </div>
      </section>

      <section class="card" aria-labelledby="lic-h">
        <h2 id="lic-h">License</h2>
        <p class="muted">FreeTheInput is free software under the GNU General Public License v3.0 or later. You can use, study, share and change it. If you share a changed version, it stays under the same license.</p>
        <p class="muted">Built with Tauri and Rust, and many open-source libraries and device lists; their licenses are below and in THIRD-PARTY-NOTICES.md next to the program.</p>
        <p class="muted">FreeTheInput comes without any warranty: it changes settings on your devices, and you use it at your own risk (sections 15 and 16 of the license).</p>
        <p class="muted">FreeTheInput isn't affiliated with, endorsed by or sponsored by Logitech, Razer, SteelSeries, Microsoft, Valve or any other company whose products it works with. Their names are used only to say what it works with, and belong to their owners.</p>
        <div><button type="button" class="btn small" data-action="notices" aria-expanded="${showNotices}">${showNotices ? 'Hide' : 'Show'} third-party licenses</button></div>
        ${showNotices ? `<pre class="notices" tabindex="0" aria-label="Third-party licenses" style="white-space:pre-wrap;max-height:420px;overflow:auto;font-size:12px;margin:0">${esc(notices || 'Loading…')}</pre>` : ''}
      </section>`;
  },

  actions: {
    report(_el, ctx) {
      openBugReport(ctx);
    },
    welcome(_el, ctx) {
      openWelcome(ctx);
    },
    async notices(_el, ctx) {
      showNotices = !showNotices;
      ctx.rerender();
      if (showNotices && !notices) {
        notices = await api.thirdPartyNotices().catch(() => "Couldn't load the list.");
        ctx.rerender();
      }
    },
  },
};
