// @ts-check
// About: version, license and project links.

import { esc, icon } from '../ui.js';

const REPO = 'https://github.com/jwolf1199/FreeTheInput';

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
        <p style="max-width:680px;color:var(--text-soft)">FreeTheInput is a free, open-source alternative to vendor apps like G Hub, Razer Synapse and iCUE: one app for profiles, DPI, button mapping, macros and lighting across brands, without accounts or background bloat.</p>
        <div class="row wrap gap-12">
          <a class="btn primary" href="${REPO}" data-external>${icon('branch', 18)} Source code on GitHub</a>
          <a class="btn" href="${REPO}/issues" data-external>Report a problem</a>
        </div>
      </section>

      <section class="card" aria-labelledby="lic-h">
        <h2 id="lic-h">License</h2>
        <p class="muted">FreeTheInput is free software under the GNU General Public License v3.0 or later. You can use, study, share and change it. If you share a changed version, it stays under the same license.</p>
        <p class="muted">Built with Tauri and Rust.</p>
      </section>`;
  },
};
