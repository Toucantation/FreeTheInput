// @ts-check
// Settings: device sources (Logitech, demo devices), where data lives, backup/restore.

import { serviceState } from '../autodraw.js';
import * as api from '../api.js';
import { MAX_DPI, MIN_DPI, defaultStore } from '../model.js';
import { esc, icon, notesHtml, toast, toggle } from '../ui.js';

let confirmReset = false;

/** @type {import('../api.js').UpdateStatus | null} */
let update = null;
let updateLoading = false;
/** 'check' or 'install' while one runs. */
let updateBusy = '';

/**
 * SHA-256 of the tester code (upper case, spaces taken out). The code
 * itself isn't in the app. It only keeps casual users away from test
 * builds: they're public downloads anyway.
 */
const TESTER_HASH = 'a678da651ee75bd67bdc612734bd7fd43c0c8b37486219c0ac506feba413a9b6';

/** The tester code box: open, and what's typed. */
const testerBox = { open: false, code: '' };

/**
 * Whether a typed code is the tester code.
 * @param {string} code
 */
async function isTesterCode(code) {
  const text = code.replace(/\s+/g, '').toUpperCase();
  if (!text || !globalThis.crypto || !crypto.subtle) return false;
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  const hex = [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('');
  return hex === TESTER_HASH;
}

/**
 * A branch name, as typed, to its test builds' tag: "main" → "latest-build",
 * "feat/x" → "test-feat-x". '' if it can't be one.
 * @param {string} branch
 */
export function testTag(branch) {
  const b = branch.trim().replace(/^test-/, '');
  if (!b) return '';
  if (b === 'main') return 'latest-build';
  const name = b.replace(/\//g, '-');
  return /^[A-Za-z0-9._-]{1,100}$/.test(name) ? `test-${name}` : '';
}

/** @param {string|null|undefined} tag */
function branchOf(tag) {
  if (!tag) return '';
  return tag === 'latest-build' ? 'main' : tag.replace(/^test-/, '');
}

/**
 * Follows a branch's test builds and looks for its newest one.
 * @param {import('../main.js').Ctx} ctx
 * @param {string} branch
 */
async function followBranch(ctx, branch) {
  const tag = testTag(branch);
  if (!tag) {
    toast('Type a branch name, like routinist or main.', 'error');
    return;
  }
  ctx.store.settings.testChannel = tag;
  await ctx.commit();
  if (!api.isDesktop) return;
  updateBusy = 'check';
  ctx.rerender();
  try {
    update = await api.updateStatus(true);
  } catch (err) {
    toast(String(err), 'error');
  }
  updateBusy = '';
  ctx.rerender();
}

/**
 * The Test builds rows: a quiet "Tester code" link until unlocked, then
 * which branch's test builds to follow.
 * @param {import('../main.js').Ctx} ctx
 * @param {import('../api.js').UpdateStatus} u
 */
function testerRows(ctx, u) {
  const s = ctx.store.settings;
  if (!s.tester) {
    if (!testerBox.open) {
      return '<div class="row" style="justify-content:flex-end"><button type="button" class="btn small" style="opacity:.6" data-action="tester-open">Tester code</button></div>';
    }
    return `
      <div class="setting-row">
        <div class="stack gap-4"><label class="label" for="tester-code">Tester code</label><span class="muted small">For the people making FreeTheInput: unlocks test builds.</span></div>
        <span class="row gap-8 wrap">
          <input id="tester-code" class="input" style="width:200px" value="${esc(testerBox.code)}" data-input="tester-typed" autocomplete="off" spellcheck="false" aria-label="Tester code">
          <button type="button" class="btn small primary" data-action="tester-unlock">Unlock</button>
          <button type="button" class="btn small" data-action="tester-close">Cancel</button>
        </span>
      </div>`;
  }
  const following = branchOf(s.testChannel);
  let state = 'Off: this copy gets published releases only.';
  if (following) {
    if (!u.supported) state = `Following <b>${esc(following)}</b>, but this copy can't update itself (a build without the update key).`;
    else if (u.testError) state = `Following <b>${esc(following)}</b>. ${esc(u.testError)}`;
    else if (u.latest && u.latestIsTest) state = `Following <b>${esc(following)}</b>: test build ${esc(u.latest)} is ready (above).`;
    else if (u.checked) state = `Following <b>${esc(following)}</b>: you have its newest test build.`;
    else state = `Following <b>${esc(following)}</b>. Click Check now above to look.`;
  }
  return `
      <div class="setting-row">
        <div class="stack gap-4">
          <label class="label" for="test-branch">Test builds</label>
          <span class="muted small">Unfinished builds of a branch, for testing: they can break. This copy updates to the branch's newest test build, the same way as to releases (and takes a release when it's newer). The next release replaces a test build. Type a branch, e.g. <b>patch-notes</b>, or <b>main</b> for the latest build. To follow another one, type it and click <b>Switch</b> (or press Enter).</span>
          <span class="small" style="color:var(--text-soft)">${state}</span>
        </div>
        <span class="row gap-8 wrap">
          <input id="test-branch" class="input" style="width:180px" placeholder="branch" value="${esc(following)}" data-change="test-branch" autocomplete="off" spellcheck="false" aria-label="Branch to follow">
          ${following ? '<button type="button" class="btn small" data-action="test-follow" title="Follow the branch typed in the box instead">Switch</button><button type="button" class="btn small" data-action="test-stop">Stop</button>' : '<button type="button" class="btn small primary" data-action="test-follow">Follow</button>'}
          <button type="button" class="btn small" data-action="tester-forget" title="Hide Test builds again">Lock</button>
        </span>
      </div>`;
}

/** Reads the update status again next time Settings is drawn (a check found something). */
export function forgetUpdateStatus() {
  update = null;
}

/**
 * The Updates rows: the version, what the last check found, and the two
 * switches.
 * @param {import('../main.js').Ctx} ctx
 */
function updateRows(ctx) {
  const s = ctx.store.settings;
  if (!update) {
    if (!updateLoading) {
      updateLoading = true;
      api
        .updateStatus(false)
        .then((u) => {
          update = u;
        })
        .catch(() => {})
        .finally(() => {
          updateLoading = false;
          ctx.rerender();
        });
    }
    return '<div class="setting-row"><span class="muted small">Reading…</span></div>';
  }
  const u = update;
  let line = '';
  let button = '';
  if (!u.supported) {
    line = "This copy can't update itself: it's a test build. Versions published on GitHub update themselves.";
  } else if (updateBusy === 'check') {
    line = 'Looking for a newer version…';
  } else if (updateBusy === 'install') {
    line = `Downloading version ${esc(u.latest || '')}… FreeTheInput restarts when it's installed.`;
  } else if (u.latest) {
    line = `<b>${u.latestIsTest ? 'Test build' : 'Version'} ${esc(u.latest)} is available.</b>`;
    button = u.portable
      ? `<a class="btn small primary" href="${esc(u.page)}" data-external>Download it</a>`
      : '<button type="button" class="btn small primary" data-action="update-install">Update and restart</button>';
    if (u.portable) line += ' The portable version is updated by hand: download the new one and replace this folder\'s FreeTheInput.exe (your settings stay).';
  } else if (u.error) {
    line = esc(u.error);
    button = '<button type="button" class="btn small" data-action="update-check">Check again</button>';
  } else if (u.checked) {
    line = 'You have the newest version.';
    button = '<button type="button" class="btn small" data-action="update-check">Check again</button>';
  } else {
    line = 'Not checked yet.';
    button = '<button type="button" class="btn small" data-action="update-check">Check now</button>';
  }
  return `
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label">Version ${esc(u.current)}${u.current.includes('-') ? ' <span class="badge grey">Test build</span>' : ''}</span>
              <span class="muted small">${line}</span>
            </div>
            ${button}
          </div>
          ${u.latest && u.notes && updateBusy !== 'check' ? `<div class="notes-box" data-keep-scroll aria-label="What's in ${esc(u.latest)}"><span class="eyebrow">What's in ${esc(u.latest)}</span>${notesHtml(u.notes)}</div>` : ''}
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="upd-check-l">Check for updates automatically</span>
              <span class="muted small">When FreeTheInput starts and once a day while it runs. You get a notification when there's a new version.</span>
            </div>
            ${toggle({ action: 'update-auto-check', checked: s.checkUpdates !== false, labelledBy: 'upd-check-l', disabled: !u.supported })}
          </div>
          ${u.portable ? '' : `
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="upd-install-l">Install updates automatically</span>
              <span class="muted small">Installs a new version as soon as it's found, and FreeTheInput restarts by itself. Off: you choose when, here.</span>
            </div>
            ${toggle({ action: 'update-auto-install', checked: s.installUpdates === true, labelledBy: 'upd-install-l', disabled: !u.supported || s.checkUpdates === false })}
          </div>`}
          ${testerRows(ctx, u)}`;
}
/** Last Logitech diagnostics report, shown until the app is closed. */
let diagnostics = '';
/** How long "Listen" records, in seconds. */
let listenSeconds = 20;
/** What the Logitech tools are doing now: '', 'diagnose' or 'listen'. */
let busy = '';
/** Seconds left while listening. */
let listenLeft = 0;

/**
 * Adds a section to the report (newest at the bottom), so copying always
 * includes every run.
 * @param {string} text
 */
function addToReport(text) {
  const time = new Date().toLocaleTimeString();
  const section = `──── ${time} ────\n${text.trimEnd()}`;
  diagnostics = diagnostics ? `${diagnostics}\n\n${section}` : section;
}

/**
 * First test recipe for a keyboard's G-keys: tries what G HUB was seen doing
 * when it started (0x8051 functions 3 and 1, 0x1B05 functions 1 and 4),
 * listens for G-key events after each, then undoes it the way G HUB does
 * when it quits (0x8051 functions 2, 3, 2).
 */
const GKEYS_RECIPE = `# G-keys, round 1: uses your Logitech keyboard
# (add a line "device <part of a device's name>" to pick another one).
# Keep pressing G1, G2, G3, G4, G5 (slowly, over and over) until it finishes.
send 8101 6        # which profile is on (03 = built-in)
send 8051 0
listen 8           # 1) nothing changed yet
send 8051 3        # 2) what G HUB did when it started
send 8051 1
send 8101 6
send 8051 0
listen 10
send 1b05 1        # 3) G HUB's 1B05 calls
send 1b05 4
send 8101 6
listen 10
send 8051 2        # put it back like G HUB does when it quits
send 8051 3
send 8051 2
send 8101 6
listen 5`;

/** Whether the F13–F21 setting's explanation is open. */
let fkeysExplain = false;

/** Whether the Test commands section is open (it stays open after a run). */
let recipeOpen = false;
/** The test recipe being edited. */
let recipe = GKEYS_RECIPE;
/** Seconds left while a recipe runs. */
let recipeLeft = 0;

/** Roughly how long a recipe takes, in seconds. @param {string} text */
function recipeSeconds(text) {
  let total = 2;
  for (const raw of text.split('\n')) {
    const [word, n] = raw.split('#')[0].trim().split(/\s+/);
    if (word === 'listen') total += Number(n) || 0;
    else if (word === 'wait') total += (Number(n) || 0) / 1000;
    else if (word === 'send') total += 0.2;
  }
  return Math.ceil(total);
}

/** Text of the Run button. */
function recipeLabel() {
  if (busy !== 'recipe') return 'Run test';
  return recipeLeft > 0 ? `Running… ${recipeLeft} s — keep pressing G1–G5` : 'Finishing…';
}

/** Text of the Listen button. */
function listenLabel() {
  if (busy !== 'listen') return 'Listen';
  return listenLeft > 0 ? `Listening… ${listenLeft} s left — press your keys now` : 'Finishing…';
}

/** @type {import('../main.js').View} */
export const settingsView = {
  nav: 'settings',

  render(ctx) {
    const { info } = ctx;
    const s = ctx.store.settings;
    const logi = ctx.sources.find((x) => x.id === 'logitech');
    return `
      <header class="page-header"><h1>Settings</h1></header>

      <div class="grid-2">
        <section class="card" aria-labelledby="dev-h">
          <h2 id="dev-h">Devices</h2>

          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="lookup-l">Find pictures of new mice online</span>
              <span class="muted small">For a mouse FreeTheInput has no picture of, it makes a sketch from a photo found online and asks you to check it; sketches reach everyone once 3 people say they look good, or FreeTheInput approves them. For a keyboard it doesn't know, it uses the shape 3 people with it picked, and sends yours. Sent: the device's name, USB ID and what FreeTheInput can change on it, your answers, the sketch or keyboard shape, and a random ID made by FreeTheInput. Photos found are never saved. Never your user name, profiles, macros or key presses. Off: nothing is sent.</span>
            </div>
            ${toggle({ action: 'lookup-online', checked: s.lookupOnline !== false && serviceState(ctx) !== 'notice', labelledBy: 'lookup-l' })}
          </div>

          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="logi-l">Logitech devices (direct)</span>
              <span class="muted small">DPI, polling rate, buttons and G-keys for Logitech mice and keyboards over USB or their wireless receiver. Close Logitech G Hub while using this. Turning it off gives your mouse its own settings back.</span>
            </div>
            ${toggle({ action: 'logitech', checked: s.logitechEnabled, labelledBy: 'logi-l' })}
          </div>
          ${s.logitechEnabled ? `
          <div class="notice row gap-12" style="align-items:flex-start">
            <span class="dot" style="margin-top:6px;background:${logi && logi.connected ? 'var(--accent)' : 'var(--muted)'}"></span>
            <span>${logi ? esc(logi.detail) : 'Checking…'}</span>
          </div>
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="fkeys-l">Read F13–F21 as G-keys</span>
              <span class="row gap-8" style="align-items:center"><span class="muted small">What does this setting do?</span><button type="button" class="btn small" data-action="fkeys-explain" aria-expanded="${fkeysExplain}" aria-controls="fkeys-explain">${fkeysExplain ? 'Hide' : 'Explain'}</button></span>
            </div>
            ${toggle({ action: 'gkey-fkeys', checked: !s.gkeysOff, labelledBy: 'fkeys-l' })}
          </div>
          ${fkeysExplain ? `<div class="notes-box" id="fkeys-explain"><div class="patch-notes">
                <p>Logitech keyboards don't have F13–F21 keys, but many of their G1–G9 keys tell your computer that's what they are.</p>
                <p>With this <b>ON</b> (the default), FTI recognizes F13–F21 as G1–G9 while a Logitech keyboard with G-keys is connected. Turn it off if something else you use really sends F13–F21.</p>
                <h3>How to see the difference</h3>
                <ul><li>Go to Keyboard → Map Keybinds → Changed keys.</li><li>You should now see your Logitech G-keys recognized as G1–G9.</li></ul>
                <h3>Here's what happens when it's ON</h3>
                <ul>
                  <li><b>G1–G9 are recognized correctly:</b> FTI treats F13–F21 as G1–G9 whenever a Logitech keyboard with the relevant keys is connected.</li>
                  <li><b>Your keybinds work properly:</b> any G-keys you customize in Map Keybinds will display and function as G1–G9.</li>
                  <li><b>Unassigned G-keys do nothing:</b> other programs no longer see them as F13–F21. To have one type F13 anyway, assign F13 to it in Map Keybinds.</li>
                  <li><b>Your settings stay consistent:</b> if your G-keys were set up in G HUB, FTI asks before it turns off Logitech's key customization (Fn+1 or G HUB turn it on). That keeps your G-keys from switching to different codes after you restart your computer.</li>
                </ul>
                <h3>OFF</h3>
                <ul><li>F13–F21 remain separate keys and are not treated as G1–G9.</li></ul>
                <p>If you prefer to keep these keys registered as F13–F21, you can change how they're displayed under Keyboard → Map Keybinds → <b>Edit layout</b> for the keyboard in question. This only changes their displayed names in FTI to match the labels on your physical keyboard. The keys will still function as F13–F21.</p>
              </div></div>` : ''}
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="always-dpi-l">Always use one DPI</span>
              <span class="muted small">Your mouse stays at this DPI in every profile, and DPI up, down and cycle buttons don't change it. Sniper mode still works while you hold its button. Off: each profile's DPI stages are used.</span>
              ${s.alwaysDpi === true ? `<span class="row gap-8" style="margin-top:6px">
                <input id="always-dpi-num" class="input dpi-num" type="number" inputmode="numeric" min="${MIN_DPI}" max="${MAX_DPI}" step="50" value="${s.alwaysDpiValue || 800}" data-change="always-dpi-value" aria-label="DPI to always use" style="width:110px">
                <span class="muted small">DPI</span>
              </span>` : ''}
            </div>
            ${toggle({ action: 'always-dpi', checked: s.alwaysDpi === true, labelledBy: 'always-dpi-l' })}
          </div>
          <div class="row wrap gap-12">
            <button type="button" class="btn" data-action="diagnose"${busy ? ' disabled' : ''}>${busy === 'diagnose' ? 'Checking devices…' : 'Run Logitech diagnostics'}</button>
            ${diagnostics ? `<button type="button" class="btn" data-action="copy-diag"${busy ? ' disabled' : ''}>Copy report</button>
            <button type="button" class="btn" data-action="clear-diag"${busy ? ' disabled' : ''}>Clear</button>` : ''}
          </div>
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="listen-l">Listen to keys</span>
              <span class="muted small">Records everything your Logitech devices send while you press keys, for working out keys FreeTheInput can't use yet (like some keyboards' G-keys). It only listens and changes nothing. The result is added to the bottom of the report.</span>
            </div>
            <div class="row gap-8">
              <select class="input" data-change="listen-length" aria-labelledby="listen-l" style="width:auto"${busy ? ' disabled' : ''}>
                ${[10, 20, 60, 120].map((n) => `<option value="${n}"${n === listenSeconds ? ' selected' : ''}>${n} seconds</option>`).join('')}
              </select>
              <button type="button" class="btn" data-action="listen"${busy ? ' disabled' : ''}>${listenLabel()}</button>
            </div>
          </div>
          <details class="stack gap-8"${recipeOpen ? ' open' : ''}>
            <summary class="label" style="cursor:pointer" data-action="recipe-open">Test commands (advanced)</summary>
            <p class="muted small">Sends the commands below to a Logitech device and records what it sends back, for working out features nobody has documented (like some keyboards' G-keys). Only run recipes you were given for this. If the device acts oddly afterwards, unplug it and plug it back in. The result is added to the bottom of the report.</p>
            <textarea class="input" data-input="recipe-text" spellcheck="false" aria-label="Test recipe" style="min-height:200px;padding:12px;font-family:ui-monospace,Consolas,monospace;font-size:12px;line-height:1.5;white-space:pre"${busy ? ' disabled' : ''}>${esc(recipe)}</textarea>
            <div class="row gap-8 wrap">
              <button type="button" class="btn primary" data-action="run-recipe"${busy ? ' disabled' : ''}>${recipeLabel()}</button>
              <button type="button" class="btn" data-action="reset-recipe"${busy ? ' disabled' : ''}>Back to the starting recipe</button>
            </div>
          </details>
          ${diagnostics ? `<textarea id="diag" class="input" readonly spellcheck="false" style="min-height:220px;padding:12px;font-family:ui-monospace,Consolas,monospace;font-size:12px;line-height:1.5;white-space:pre">${esc(diagnostics)}</textarea>` : ''}` : ''}

          <div class="setting-row" style="padding-top:14px;border-top:1px solid var(--line)">
            <div class="stack gap-4">
              <span class="label" id="demo-l">Demo devices</span>
              <span class="muted small">A pretend mouse and keyboard, for trying every screen. Shown only while no real mouse or keyboard is connected.</span>
            </div>
            ${toggle({ action: 'demo', checked: s.demoDevices, labelledBy: 'demo-l' })}
          </div>
          <p class="muted small">FreeTheInput sets DPI, polling rate, buttons and macros on Logitech mice with built-in profiles while it's running; closing it gives the mouse its own settings back. To hand the mouse back for a while, turn off <b>Control from FreeTheInput</b> under Manage DPI or Map Keybinds; it's on again the next time FreeTheInput starts. Changed keyboard keys work on any keyboard on Windows (Linux is coming).</p>
          ${ctx.lastApply.length ? `
          <details class="notice">
            <summary style="cursor:pointer;font-weight:600;color:#fff">Last sent to your devices</summary>
            <ul class="muted small" style="margin:10px 0 0;padding-left:18px;line-height:1.7">${ctx.lastApply.map((l) => `<li>${esc(l)}</li>`).join('')}</ul>
          </details>` : ''}
        </section>

        <section class="card" aria-labelledby="data-h">
          <h2 id="data-h">Your profiles</h2>
          <div class="setting-row">
            <span class="label">Mode</span>
            ${info.portable ? '<span class="badge">Portable</span>' : '<span class="chip">Installed</span>'}
          </div>
          <p class="muted small">${info.portable
            ? 'Settings are kept in the FreeTheInput-data folder next to the app, so you can carry it on a USB stick. A new portable copy (say, a newer version unzipped into another folder) starts with the settings of the copy you used last.'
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
          <h2 id="games-h" style="padding-top:14px;border-top:1px solid var(--line)">Games</h2>
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="addgames-l">Add a profile when a new Steam game starts</span>
              <span class="muted small">A copy of the profile you're using, named after the game, with its picture. It's used while you play. A deleted game profile comes back the next time you play that game.</span>
            </div>
            ${toggle({ action: 'add-games', checked: s.autoAddGames, labelledBy: 'addgames-l' })}
          </div>
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="overlay-l">Show macro overlay in games</span>
              <span class="muted small">While you play a game that has its own profile, a small list on the screen shows which buttons run a macro and the macros' names (top-right, or where you move it: drag it, then Done; a game's own spot is set on its profile page). Clicks go through it to the game. It shows over games in borderless or windowed fullscreen, not exclusive fullscreen.</span>
            </div>
            <span class="row gap-12" style="align-items:center">
              ${api.isDesktop ? `<button type="button" class="btn small" data-action="overlay-move">Move overlay</button>` : ''}
              ${s.overlayPosition ? `<button type="button" class="btn small" data-action="overlay-reset">Back to the corner</button>` : ''}
              ${toggle({ action: 'game-overlay', checked: !!s.gameOverlay, labelledBy: 'overlay-l' })}
            </span>
          </div>
          <h2 id="app-h" style="padding-top:14px;border-top:1px solid var(--line)">Running in the background</h2>
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="tray-l">Keep running in the tray when the window is closed</span>
              <span class="muted small">${info.tray === false
                ? "Your desktop has no tray, so closing the window quits FreeTheInput."
                : 'Buttons, keys and game switching keep working. Quit from the tray icon.'}</span>
            </div>
            ${toggle({ action: 'tray', checked: s.closeToTray, labelledBy: 'tray-l' })}
          </div>
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="boot-l">Start with my computer</span>
              <span class="muted small">Starts in the tray when you log in.${info.portable ? ' For the portable version, keep it in the same folder.' : ''}</span>
            </div>
            ${toggle({ action: 'boot', checked: s.startWithComputer, labelledBy: 'boot-l' })}
          </div>
          <div class="setting-row">
            <div class="stack gap-4">
              <span class="label" id="notify-l">Notify me when the profile changes</span>
              <span class="muted small">Shows a notification like “Profile 2 profile now active” when the active profile changes, from the tray, a game starting or this window. Nothing showing up? Send a test one. If it doesn't appear, check Windows Settings → System → Notifications (FreeTheInput, and Do not disturb).</span>
            </div>
            <span class="row gap-12" style="align-items:center">
              <button type="button" class="btn small" data-action="notify-test">Send a test notification</button>
              ${toggle({ action: 'notify', checked: s.notifyProfileChange, labelledBy: 'notify-l' })}
            </span>
          </div>
          <h2 id="upd-h" style="padding-top:14px;border-top:1px solid var(--line)">Updates</h2>
          ${updateRows(ctx)}
          <div class="setting-row" style="padding-top:14px;border-top:1px solid var(--line)">
            <span class="label">Start over</span>
            <button type="button" class="btn danger ${confirmReset ? 'confirm' : ''}" data-action="reset">${confirmReset ? 'Click again to erase everything' : 'Reset all profiles'}</button>
          </div>
        </section>
      </div>`;
  },

  actions: {
    async 'update-check'(_el, ctx) {
      if (updateBusy) return;
      updateBusy = 'check';
      ctx.rerender();
      try {
        update = await api.updateStatus(true);
      } catch (err) {
        toast(String(err), 'error');
      }
      updateBusy = '';
      ctx.rerender();
    },
    async 'update-install'(_el, ctx) {
      if (updateBusy) return;
      updateBusy = 'install';
      ctx.rerender();
      try {
        // Returns only if it failed: otherwise FreeTheInput restarts.
        await api.updateInstall();
      } catch (err) {
        toast(String(err), 'error');
        update = await api.updateStatus(false).catch(() => update);
      }
      updateBusy = '';
      ctx.rerender();
    },
    'tester-open'(_el, ctx) {
      testerBox.open = true;
      testerBox.code = '';
      ctx.rerender();
      const box = document.getElementById('tester-code');
      if (box) box.focus();
    },
    'tester-close'(_el, ctx) {
      testerBox.open = false;
      testerBox.code = '';
      ctx.rerender();
    },
    'tester-typed'(el) {
      testerBox.code = el instanceof HTMLInputElement ? el.value : '';
    },
    async 'tester-unlock'(_el, ctx) {
      if (!(await isTesterCode(testerBox.code))) {
        toast("That code isn't right.", 'error');
        return;
      }
      testerBox.open = false;
      testerBox.code = '';
      ctx.store.settings.tester = true;
      await ctx.commit();
      toast('Test builds unlocked.');
    },
    async 'tester-forget'(_el, ctx) {
      ctx.store.settings.tester = false;
      ctx.store.settings.testChannel = null;
      update = null;
      await ctx.commit();
    },
    async 'test-branch'(el, ctx) {
      // Typing a branch and pressing Enter follows it.
      const input = /** @type {HTMLInputElement} */ (el);
      if (!input.value.trim()) return;
      await followBranch(ctx, input.value);
    },
    async 'test-follow'(_el, ctx) {
      const input = /** @type {HTMLInputElement|null} */ (document.getElementById('test-branch'));
      await followBranch(ctx, input ? input.value : '');
    },
    async 'test-stop'(_el, ctx) {
      ctx.store.settings.testChannel = null;
      await ctx.commit();
      update = await api.updateStatus(false).catch(() => update);
      ctx.rerender();
    },
    'fkeys-explain'(_el, ctx) {
      fkeysExplain = !fkeysExplain;
      ctx.rerender();
    },
    async 'update-auto-check'(_el, ctx) {
      ctx.store.settings.checkUpdates = ctx.store.settings.checkUpdates === false;
      await ctx.commit();
    },
    async 'update-auto-install'(_el, ctx) {
      ctx.store.settings.installUpdates = !ctx.store.settings.installUpdates;
      await ctx.commit();
    },
    async logitech(_el, ctx) {
      ctx.store.settings.logitechEnabled = !ctx.store.settings.logitechEnabled;
      await ctx.commit();
      await ctx.rescan(true);
    },
    async diagnose(_el, ctx) {
      if (busy) return;
      busy = 'diagnose';
      ctx.rerender();
      try {
        addToReport(await api.logitechDiagnostics());
      } catch (err) {
        addToReport(`Diagnostics failed: ${err}`);
      }
      busy = '';
      ctx.rerender();
    },
    'recipe-open'(_el, ctx) {
      recipeOpen = !recipeOpen;
      ctx.rerender();
    },
    'recipe-text'(el) {
      if (el instanceof HTMLTextAreaElement) recipe = el.value;
    },
    'reset-recipe'(_el, ctx) {
      recipe = GKEYS_RECIPE;
      ctx.rerender();
    },
    async 'run-recipe'(_el, ctx) {
      if (busy) return;
      busy = 'recipe';
      recipeLeft = recipeSeconds(recipe);
      ctx.rerender();
      const timer = setInterval(() => {
        recipeLeft = Math.max(0, recipeLeft - 1);
        const button = document.querySelector('[data-action="run-recipe"]');
        if (button) button.textContent = recipeLabel();
      }, 1000);
      try {
        addToReport(await api.logitechRecipe(recipe));
        toast('Test finished. The result is at the bottom of the report.');
      } catch (err) {
        addToReport(`Test failed: ${err}`);
      }
      clearInterval(timer);
      busy = '';
      ctx.rerender();
      const area = document.getElementById('diag');
      if (area) area.scrollTop = area.scrollHeight;
    },
    'listen-length'(el) {
      if (el instanceof HTMLSelectElement) listenSeconds = Number(el.value) || 20;
    },
    async listen(_el, ctx) {
      if (busy) return;
      busy = 'listen';
      listenLeft = listenSeconds;
      ctx.rerender();
      // Updates the button in place (the page may have been redrawn).
      const timer = setInterval(() => {
        listenLeft = Math.max(0, listenLeft - 1);
        const button = document.querySelector('[data-action="listen"]');
        if (button) button.textContent = listenLabel();
      }, 1000);
      try {
        addToReport(await api.logitechListen(listenSeconds));
        toast('Listening finished. The result is at the bottom of the report.');
      } catch (err) {
        addToReport(`Listening failed: ${err}`);
      }
      clearInterval(timer);
      busy = '';
      ctx.rerender();
      const area = document.getElementById('diag');
      if (area) area.scrollTop = area.scrollHeight;
    },
    'clear-diag'(_el, ctx) {
      diagnostics = '';
      ctx.rerender();
    },
    async 'copy-diag'() {
      try {
        await navigator.clipboard.writeText(diagnostics);
        toast('Report copied. Paste it into the chat.');
      } catch {
        const area = document.getElementById('diag');
        if (area instanceof HTMLTextAreaElement) area.select();
        toast('Select the report and copy it with Ctrl+C.');
      }
    },
    async 'add-games'(_el, ctx) {
      ctx.store.settings.autoAddGames = !ctx.store.settings.autoAddGames;
      await ctx.commit();
    },
    async tray(_el, ctx) {
      ctx.store.settings.closeToTray = !ctx.store.settings.closeToTray;
      await ctx.commit();
    },
    async 'lookup-online'(_el, ctx) {
      const state = serviceState(ctx);
      ctx.store.settings.lookupOnline = state === 'notice' || ctx.store.settings.lookupOnline === false;
      // The text beside the switch says what's sent, as the notice does.
      if (state !== 'none') ctx.store.settings.lookupNoticeSeen = true;
      await ctx.commit();
      if (ctx.store.settings.lookupOnline) await ctx.rescan();
    },
    async 'gkey-fkeys'(_el, ctx) {
      ctx.store.settings.gkeysOff = !ctx.store.settings.gkeysOff;
      await ctx.commit();
    },
    async 'notify-test'() {
      try {
        await api.notifyTest();
        toast('Test notification sent. If it didn’t appear, check Windows notification settings for FreeTheInput.', 'info', 7000);
      } catch (e) {
        toast(`Couldn't show a notification: ${e instanceof Error ? e.message : String(e)}`, 'error');
      }
    },
    async 'always-dpi'(_el, ctx) {
      ctx.store.settings.alwaysDpi = ctx.store.settings.alwaysDpi !== true;
      if (!ctx.store.settings.alwaysDpiValue) ctx.store.settings.alwaysDpiValue = 800;
      await ctx.commit();
    },
    async 'always-dpi-value'(el, ctx) {
      const raw = /** @type {HTMLInputElement} */ (el).value.trim().replace(/[,\s]/g, '');
      const n = Number(raw);
      if (raw === '' || !Number.isFinite(n)) return ctx.rerender();
      ctx.store.settings.alwaysDpiValue = Math.min(MAX_DPI, Math.max(MIN_DPI, Math.floor(n / 50) * 50));
      await ctx.commit();
    },
    async 'overlay-move'() {
      try {
        await api.overlayEdit(true);
      } catch {
        toast("Couldn't show the overlay to move it.", 'error');
      }
    },
    async 'overlay-reset'(_el, ctx) {
      ctx.store.settings.overlayPosition = null;
      await ctx.commit();
    },
    async 'game-overlay'(_el, ctx) {
      ctx.store.settings.gameOverlay = !ctx.store.settings.gameOverlay;
      await ctx.commit();
    },
    async notify(_el, ctx) {
      ctx.store.settings.notifyProfileChange = !ctx.store.settings.notifyProfileChange;
      await ctx.commit();
    },
    async boot(_el, ctx) {
      const want = !ctx.store.settings.startWithComputer;
      ctx.store.settings.startWithComputer = want;
      await ctx.commit();
      if (api.isDesktop && ctx.store.settings.startWithComputer !== want) {
        toast("Couldn't change starting with the computer.", 'error');
      }
    },
    async demo(_el, ctx) {
      ctx.store.settings.demoDevices = !ctx.store.settings.demoDevices;
      await ctx.commit();
      await ctx.rescan();
    },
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
