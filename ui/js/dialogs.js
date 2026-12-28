// @ts-check
// Windows over the whole app: the welcome (first start) and Report a bug.

import * as api from './api.js';
import { esc, toast } from './ui.js';

export const REPO = 'https://github.com/Toucantation/FreeTheInput';

/**
 * The bug icon with a line through it (Report a bug):
 * yellow-green and red everywhere, whatever it's on.
 * @param {number} [size]
 */
export function bugIcon(size = 20) {
  return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="var(--accent)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 8.5a3 3 0 0 1 6 0"/><rect x="8" y="8.5" width="8" height="10" rx="4"/><path d="M12 12v6.5M8 13H5M19 13h-3M8.5 17l-2.5 2M15.5 17l2.5 2M8.5 9.5 6 8M15.5 9.5 18 8"/><circle cx="12" cy="12" r="10.5" stroke="var(--danger)"/><path d="M4.6 4.6l14.8 14.8" stroke="var(--danger)"/></svg>`;
}

/**
 * Opens a window over the app. `render` draws its inside; `onClose` runs
 * once when it closes (Escape, the backdrop, or a [data-close] button).
 * @param {string} html  The window's inside.
 * @param {{labelledBy: string, onClose?: () => void, wide?: boolean}} opts
 */
export function openWindow(html, opts) {
  const box = document.createElement('div');
  box.className = 'modal-backdrop';
  box.innerHTML = `<div class="modal card${opts.wide ? ' wide' : ''}" role="dialog" aria-modal="true" aria-labelledby="${opts.labelledBy}">${html}</div>`;
  const before = document.activeElement;
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    box.remove();
    window.removeEventListener('keydown', onKey, true);
    if (before instanceof HTMLElement) before.focus({ preventScroll: true });
    if (opts.onClose) opts.onClose();
  };
  /** @param {KeyboardEvent} e */
  const onKey = (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  };
  box.addEventListener('mousedown', (e) => {
    if (e.target === box) close();
  });
  box.addEventListener('click', (e) => {
    const t = e.target;
    if (t instanceof Element && t.closest('[data-close]')) close();
  });
  window.addEventListener('keydown', onKey, true);
  document.body.appendChild(box);
  return { box, close };
}

/**
 * The welcome window: what FreeTheInput is in its beta, how to report
 * bugs, and hardware support. Shown once on the first start, and from
 * About whenever asked.
 * @param {import('./main.js').Ctx} ctx
 * @param {boolean} [first]  The first start: closing it remembers that.
 * @param {() => void} [after]  Runs once it's closed (not when it opens Report a bug).
 */
export function openWelcome(ctx, first = false, after = undefined) {
  const html = `
    <div class="stack gap-4">
      <span class="eyebrow">Beta</span>
      <h2 id="welcome-h">Welcome to the FreeTheInput Beta!</h2>
    </div>
    <div class="notes-box welcome" tabindex="0">
      <p>FTI is currently in its beta testing phase. While we're working hard to provide a reliable experience, bugs, unexpected behavior, and compatibility issues are to be expected.</p>
      <h3 class="hl">Found a bug or something isn't working as intended? Please report it!</h3>
      <p>We cannot fix issues we don't know exist. Every bug report helps us identify problems, improve compatibility and stability, and make FTI better for everyone. Please use the <b>Report a bug</b> button to submit a detailed description of any issues you encounter. The more information you provide, the easier it is for us to investigate and resolve the problem.</p>
      <p>Unsure if something is worth reporting? If something seems off, unexpected, or simply isn't working as intended, we'd rather hear about it!</p>
      <h3 class="hl">Hardware Compatibility</h3>
      <p>FTI staff do not have access to every keyboard, mouse, or peripheral on the market for testing. As a result, some devices may not be recognized correctly or may have limited functionality when first installed.</p>
      <p>If your hardware isn't recognized or certain features aren't working as expected, please let us know through the <b>Report a bug</b> button. Your reports help us identify compatibility gaps and work toward supporting a wider range of devices.</p>
      <p>If your hardware isn't quite matching up with the pre-generated image for our initial mouse/keyboard layouts, you may use the <b>Edit layout</b> button to add, drag, or label new or existing buttons.</p>
      <p>FTI does not control lighting. OpenRGB is a wonderful option for that, and works alongside FTI.</p>
      <h3>Thank you for downloading!</h3>
      <p>Our goal is to make FTI as versatile, accessible, and user-friendly as possible. Your feedback, bug reports, and suggestions play an important role in getting us there.</p>
      <p>Thank you for helping us make FTI better. Every report brings us one step closer to becoming the #1-rated peripheral management software!</p>
    </div>
    <div class="row between wrap gap-12">
      <span class="muted small">You can see this message again under <b>About</b>.</span>
      <span class="row gap-8">
        <button type="button" class="btn" data-welcome-report>${bugIcon(16)} Report a bug</button>
        <button type="button" class="btn primary" data-close>Got it</button>
      </span>
    </div>`;
  let reporting = false;
  const { box, close } = openWindow(html, {
    labelledBy: 'welcome-h',
    wide: true,
    onClose: () => {
      if (first && !ctx.store.settings.welcomeSeen) {
        ctx.store.settings.welcomeSeen = true;
        ctx.commit();
      }
      if (after && !reporting) after();
    },
  });
  const report = box.querySelector('[data-welcome-report]');
  if (report) {
    report.addEventListener('click', () => {
      reporting = true;
      close();
      openBugReport(ctx);
    });
  }
  const ok = box.querySelector('[data-close].primary');
  if (ok instanceof HTMLElement) ok.focus({ preventScroll: true });
}

/** What can go wrong, by category (Report a bug). */
export const BUG_CATEGORIES = [
  { name: 'Device Detection & Connectivity', issues: ['Software not detecting/registering device', 'Device disconnecting or reconnecting unexpectedly', 'Device detected but showing incorrect information', 'Device detected but not fully functional', 'Multiple devices conflicting with each other'] },
  { name: 'Assignments & Keybindings', issues: ['Key/button assignments not saving', 'Key/button assignments not working', 'Incorrect key or button being registered', 'Reassignments not applying', 'G-keys/special function keys not working', 'Modifier keys or key combinations not working'] },
  { name: 'Profiles & Configuration', issues: ['Profiles not saving', 'Profiles not loading', 'Automatic profile switching not working', 'Application/game detection not working', 'Settings resetting unexpectedly', 'Unable to import/export profiles'] },
  { name: 'Macros & Automation', issues: ['Macro recording not working', 'Macros not saving', 'Macros not executing correctly', 'Incorrect macro timing or delays', 'Repeating/looping macros not working', 'Macro playback behaving unexpectedly'] },
  { name: 'Mouse Functionality', issues: ['DPI/sensitivity settings not applying', 'Polling rate settings not applying', 'Mouse buttons not registering', 'Scroll wheel functionality issues', 'Lift-off distance or other sensor settings not working'] },
  { name: 'Keyboard Functionality', issues: ['Keyboard keys not registering', 'Keyboard keys registering incorrectly', 'Rapid Trigger/actuation settings not working (if supported)', 'N-Key rollover/anti-ghosting issues', 'Keyboard-specific features not working'] },
  { name: 'Software Performance & Stability', issues: ['Software crashing unexpectedly', 'Software freezing or becoming unresponsive', 'High CPU / RAM usage', 'Slow startup or loading times', 'Software not launching', 'Unexpected behavior or visual glitches'] },
  { name: 'Installation & Updates', issues: ['Installation failing', 'Uninstallation issues', 'Software update failing', 'Software failing to launch after an update', 'Previous settings not being retained after an update'] },
  { name: 'User Interface & Usability', issues: ['Buttons or menus not working', 'Incorrect or missing text', 'Visual/layout issues', 'Settings or options difficult to find', 'Display scaling/resolution issues', 'Accessibility issues'] },
  { name: 'Hardware Compatibility', issues: ['Device model not supported', 'Device partially supported', 'Manufacturer-specific features not working', 'Firmware compatibility issues', 'Conflicts with other peripheral software'] },
  { name: 'Other/Uncategorized', issues: ["Something else isn't working", 'Unexpected behavior not covered by the above categories'] },
];

/**
 * What the report file says about the app, besides the logs: devices
 * (without serial numbers) and the settings that matter for bugs.
 * @param {import('./main.js').Ctx} ctx
 */
function reportDetails(ctx) {
  const s = ctx.store.settings;
  const lines = ctx.devices.map((d) => `${d.kind}: ${d.name} (${d.vendor || 'unknown maker'}, ${d.connection || 'unknown connection'}, ${d.source}${d.simulated ? ', demo' : ''}, ${d.buttons.length} buttons)`);
  if (!lines.length) lines.push('No devices found');
  const active = ctx.store.profiles.find((p) => p.id === ctx.store.activeProfileId);
  lines.push(`Profiles: ${ctx.store.profiles.length}${active ? ' (one active)' : ''}; macros: ${ctx.store.profiles.reduce((n, p) => n + p.macros.length, 0) + ctx.store.sharedMacros.length}`);
  lines.push(`Settings: Logitech direct ${s.logitechEnabled ? 'on' : 'off'}, control from FreeTheInput ${s.logitechDpiTakeover ? 'on' : 'off'}, F13–F21 as G-keys ${s.gkeysOff ? 'off' : 'on'}${s.gkeysAsFkeys ? ' (keyboard switched over)' : ''}, overlay ${s.gameOverlay ? 'on' : 'off'}, demo devices ${s.demoDevices ? 'on' : 'off'}`);
  for (const l of ctx.lastApply) lines.push(`Last sent: ${l}`);
  return lines;
}

/**
 * Report a bug: pick a category, then what's wrong, then describe it.
 * Saving writes the report file (shown in its folder) and opens a GitHub
 * issue filled in with the same, to drag the file onto.
 * @param {import('./main.js').Ctx} ctx
 */
export function openBugReport(ctx) {
  /** @type {{cat: number, issue: string, text: string, saved: string}} */
  const st = { cat: -1, issue: '', text: '', saved: '' };
  const { box } = openWindow('<div data-body class="stack gap-16" style="min-height:0"></div>', { labelledBy: 'bug-h', wide: true });
  const body = /** @type {HTMLElement} */ (box.querySelector('[data-body]'));

  const draw = () => {
    const cat = BUG_CATEGORIES[st.cat];
    let inner = '';
    if (st.saved) {
      inner = `
        <p style="margin:0">Your report is saved as <b style="color:#fff">${esc(st.saved)}</b>, and its folder is open.</p>
        <p class="muted" style="margin:0">GitHub opened in your browser with a new issue filled in. Drag the report file onto the issue's text box to attach it, then click <b>Create</b>. You need a GitHub account (free).</p>
        <div class="row gap-8" style="justify-content:flex-end"><button type="button" class="btn" data-again>Open GitHub again</button><button type="button" class="btn primary" data-close>Done</button></div>`;
    } else if (!cat) {
      inner = `
        <p class="muted small" style="margin:0">What's it about?</p>
        <div class="bug-cats">${BUG_CATEGORIES.map((c, i) => `<button type="button" class="option" data-cat="${i}"><span class="grow"><span class="title">${esc(c.name)}</span></span></button>`).join('')}</div>`;
    } else {
      inner = `
        <button type="button" class="btn small" style="align-self:flex-start" data-back>← ${esc(cat.name)}</button>
        <div class="stack gap-8" role="radiogroup" aria-label="What's wrong">
          ${cat.issues.map((t) => `<button type="button" class="option" role="radio" aria-checked="${t === st.issue}" data-issue="${esc(t)}"><span class="radio-dot"></span>${esc(t)}</button>`).join('')}
        </div>
        <label class="stack gap-8"><span class="label">Describe the issue you're having</span>
          <textarea class="input" data-text rows="5" style="padding:12px;line-height:1.5;font-family:var(--font);font-size:15px" placeholder="What did you do, what did you expect, and what happened instead? Which device?">${esc(st.text)}</textarea>
        </label>
        <p class="muted small" style="margin:0">Saving makes a report file with this, your devices and FreeTheInput's logs (personal folder names taken out), shows it in its folder, and opens GitHub to post it.</p>
        <div class="row gap-8" style="justify-content:flex-end"><button type="button" class="btn" data-close>Cancel</button><button type="button" class="btn primary" data-save ${st.issue ? '' : 'disabled title="Pick what\'s wrong first"'}>Save report &amp; open GitHub</button></div>`;
    }
    body.innerHTML = `
      <div class="row gap-12" style="align-items:center">${bugIcon(28)}<h2 id="bug-h" style="margin:0">Report a bug</h2></div>
      ${inner}`;
    const ta = body.querySelector('[data-text]');
    if (ta instanceof HTMLTextAreaElement) ta.addEventListener('input', () => (st.text = ta.value));
  };

  /** The GitHub issue page, filled in (the file is dragged on by hand). */
  const issueUrl = () => {
    const cat = BUG_CATEGORIES[st.cat];
    const title = `[${cat.name}] ${st.issue}`;
    const text = [
      `**Category:** ${cat.name}`,
      `**Issue:** ${st.issue}`,
      `**FreeTheInput:** ${ctx.info.version}`,
      '',
      '**What happened:**',
      st.text.trim() || '(not written)',
      '',
      `**Report file:** drag ${st.saved || 'the report file'} here.`,
    ].join('\n');
    return `${REPO}/issues/new?title=${encodeURIComponent(title)}&body=${encodeURIComponent(text.slice(0, 6000))}`;
  };

  body.addEventListener('click', async (e) => {
    const t = e.target instanceof Element ? e.target : null;
    if (!t) return;
    const catBtn = t.closest('[data-cat]');
    if (catBtn) {
      st.cat = Number(catBtn.getAttribute('data-cat'));
      st.issue = '';
      draw();
      return;
    }
    if (t.closest('[data-back]')) {
      st.cat = -1;
      st.issue = '';
      draw();
      return;
    }
    const issueBtn = t.closest('[data-issue]');
    if (issueBtn) {
      st.issue = issueBtn.getAttribute('data-issue') || '';
      draw();
      return;
    }
    if (t.closest('[data-again]')) {
      api.openExternal(issueUrl()).catch((err) => toast(`Couldn't open GitHub: ${err}`, 'error'));
      return;
    }
    if (t.closest('[data-save]')) {
      const cat = BUG_CATEGORIES[st.cat];
      try {
        st.saved = await api.saveBugReport({ category: cat.name, issue: st.issue, description: st.text, details: reportDetails(ctx) });
      } catch (err) {
        toast(String(err), 'error');
        return;
      }
      draw();
      api.openExternal(issueUrl()).catch((err) => toast(`Couldn't open GitHub: ${err}`, 'error'));
    }
  });
  draw();
}
