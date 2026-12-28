// @ts-check
// The prompt for a mouse's draft sketch ("We have a draft for this
// device!"), one at a time, on the Devices page, never over a game; and the
// notice about the sketch service, shown before anything is sent.

import { openWindow } from './dialogs.js';
import { asksSideButtons, done, laidOut, queue, sendAnswer, serviceBuiltIn } from './autodraw.js';
import { placeLabels } from './mouseart.js';
import { plateOn, platesOf, setPlate } from './plates.js';
import { bar, esc, toast } from './ui.js';

/** @typedef {import('./main.js').Ctx} Ctx */
/** @typedef {import('./autodraw.js').PromptItem} PromptItem */

let open = false;

const REASONS = /** @type {[string, string][]} */ ([
  ['wrong_mouse', 'Wrong mouse'],
  ['bad_outline', 'Bad outline'],
  ['buttons', 'Buttons in the wrong place'],
  ['other', 'Other'],
]);

/**
 * Shows the next waiting prompt, if any, while the Devices page is open.
 * @param {Ctx} ctx
 */
export function showNextPrompt(ctx) {
  if (open || document.querySelector('.modal-backdrop') || !queue.length || !/^#\/devices$|^#?$|^#\/$/.test(location.hash)) return;
  showPrompt(ctx, queue[0]);
}

/**
 * The prompt for one sketch.
 * @param {Ctx} ctx
 * @param {PromptItem} item
 * @param {boolean} [wrongFirst]  Opened from "Something's wrong" on the device page.
 */
export function showPrompt(ctx, item, wrongFirst = false) {
  open = true;
  let answered = false;
  /** @type {string} */
  let reason = '';
  const finish = async (/** @type {'good' | 'wrong' | 'not_now'} */ kind) => {
    answered = true;
    // Off the list before the window closes: closing it shows the next one
    // waiting, and the answer below can take a while to arrive.
    done(item.key);
    win.close();
    try {
      // "Saw it" first, so it can't arrive after the answer and undo it.
      await seen;
      const next = await sendAnswer(ctx, item, kind, kind === 'wrong' ? reason || undefined : undefined);
      if (next) queue.unshift(next);
      toast(kind === 'good' ? 'Thanks! Your vote is in, and the sketch is on.' : kind === 'wrong' ? 'Thanks: sent to FreeTheInput for review.' : 'OK: the standard picture for now.');
      if (next) showNextPrompt(ctx);
    } catch {
      toast("Couldn't reach FreeTheInput's sketch service. It will ask again later.", 'error');
    }
    ctx.rerender();
  };
  const asks = asksSideButtons(item);
  /** How many side buttons they said it has. @type {number | null} */
  let side = null;
  const plain = item;
  const plates = platesOf(item.device);
  // Already said which plate is on: shown with it.
  const known = asks && !wrongFirst ? plateOn(ctx.store.settings, item.device) : null;
  if (known !== null && !item.plateOnly) {
    side = known;
    item = laidOut(plain, known);
  }
  const plateChoice = () => `
    <div class="stack gap-4">
      <span class="eyebrow">${esc(item.device.name)}</span>
      <h2 id="sp-h" style="margin:0">Which side plate is on your mouse?</h2>
    </div>
    <p class="muted" style="margin:0">This mouse can't tell FreeTheInput which plate it has. Pick the one that's on now, and its picture will match. You can change it any time on the mouse's page.</p>
    <div class="bar-list">
      ${plates.map((n) => bar({ action: 'sp-sides', value: String(n), icon: 'close', tile: String(n), title: `${n} buttons`, sub: n > 3 ? 'Shown as a grid beside the mouse' : 'Back and forward' })).join('')}
    </div>`;
  const sides = () => `
    <div class="stack gap-4">
      <span class="eyebrow">${esc(item.device.name)}</span>
      <h2 id="sp-h" style="margin:0">How many buttons are on its left side?</h2>
    </div>
    <p class="muted" style="margin:0">We made a draft for this device, but can't tell where its buttons are. Count the ones where your thumb goes.</p>
    <div class="bar-list">
      ${/** @type {[number, string, string][]} */ ([[0, 'None', 'Leave them off the sketch'], [2, '2 buttons', 'Back and forward, on most mice'], [3, '3 buttons', 'Drawn along its side'], [6, '6 buttons', 'Drawn as a grid beside the mouse'], [12, '12 buttons', 'Drawn as a grid beside the mouse']])
        .map(([n, title, sub]) => bar({ action: 'sp-sides', value: String(n), icon: 'close', tile: n ? String(n) : undefined, title, sub })).join('')}
    </div>
    <form class="row gap-8" data-sp-count style="align-items:center">
      <label class="label" for="sp-count">Another number</label>
      <input id="sp-count" class="input" type="number" inputmode="numeric" min="0" max="20" step="1" required style="width:84px">
      <button type="submit" class="btn">Use it</button>
    </form>`;
  const pick = () => (plates.length ? plateChoice() : sides());
  const first = () => `
    <div class="stack gap-4">
      <span class="eyebrow">${esc(item.device.name)}</span>
      <h2 id="sp-h" style="margin:0">${item.made ? 'We made a draft for this device!' : 'We have a draft for this device!'}</h2>
    </div>
    <div class="mouse-art view-only sketch-prompt-art">${item.svg}</div>
    <p class="muted" style="margin:0">It still needs a few votes to pass FreeTheInput's quality check${item.made ? '' : ` (${item.votes} of 3 so far)`}. You can help by casting yours!</p>
    ${side === null ? '' : `<div class="row gap-8" style="align-items:center"><span class="muted small">Left side: ${side === 0 ? 'no buttons' : side === 1 ? '1 button' : `${side} buttons`}</span><button type="button" class="btn small" data-action="sp-recount">Change</button></div>`}
    <div class="bar-list">
      ${bar({ action: 'sp-good', icon: 'check', kind: 'primary', title: 'Looks good', sub: 'Use this sketch and add your vote' })}
      ${bar({ action: 'sp-wrong', icon: 'close', title: "Something's wrong", sub: 'Send it to FreeTheInput for review' })}
      ${bar({ action: 'sp-later', icon: 'bell', title: 'Not now', sub: 'Use the standard picture for now' })}
    </div>`;
  const wrong = () => `
    <div class="stack gap-4">
      <span class="eyebrow">${esc(item.device.name)}</span>
      <h2 id="sp-h" style="margin:0">What's wrong with it?</h2>
    </div>
    <p class="muted" style="margin:0">Optional: pick one, or just send it. FreeTheInput stops using this sketch and checks it.</p>
    <div class="bar-list" role="radiogroup" aria-label="What's wrong">
      ${REASONS.map(([id, label]) => `<button type="button" class="option bar" role="radio" aria-checked="${reason === id}" data-action="sp-reason" data-value="${id}"><span class="grow"><span class="title">${label}</span></span></button>`).join('')}
    </div>
    <div class="bar-list">
      ${bar({ action: 'sp-send', icon: 'check', kind: 'primary', title: 'Send for review', sub: 'Use the standard picture meanwhile' })}
      ${bar({ action: 'sp-back', icon: 'back', title: 'Back', sub: wrongFirst ? 'Keep the sketch' : 'To the sketch' })}
    </div>`;
  const win = openWindow(`<div class="stack gap-16" data-sp>${wrongFirst ? wrong() : item.plateOnly ? plateChoice() : asks && side === null ? pick() : first()}</div>`, {
    labelledBy: 'sp-h',
    onClose: () => {
      open = false;
      if (!answered) {
        // Closed without an answer: no vote (it was counted as seen when it
        // opened); asked again in a week.
        done(item.key);
        ctx.rerender();
      }
      // The next one, if several mice need it.
      setTimeout(() => showNextPrompt(ctx), 400);
    },
  });
  const body = /** @type {HTMLElement} */ (win.box.querySelector('[data-sp]'));
  const fit = () => placeLabels(body);
  fit();
  // Seen: counted as "saw it" until answered.
  const seen = wrongFirst || item.plateOnly ? Promise.resolve() : sendAnswer(ctx, item, 'shown').catch(() => {});
  const count = (/** @type {number} */ n) => {
    if (plates.length) {
      // This PC's plate, whatever the vote.
      setPlate(ctx.store.settings, item.device, n);
      ctx.commit();
    }
    if (item.plateOnly) {
      win.close();
      return;
    }
    side = n;
    item = laidOut(plain, n);
    body.innerHTML = first();
    fit();
  };
  body.addEventListener('submit', (e) => {
    e.preventDefault();
    const n = Math.round(Number(/** @type {HTMLInputElement} */ (body.querySelector('#sp-count')).value));
    if (n >= 0 && n <= 20) count(n);
  });
  body.addEventListener('click', (e) => {
    const t = e.target instanceof Element ? e.target.closest('[data-action]') : null;
    if (!(t instanceof HTMLElement)) return;
    const a = t.dataset.action;
    if (a === 'sp-good') finish('good');
    else if (a === 'sp-later') finish('not_now');
    else if (a === 'sp-sides') count(Number(t.dataset.value));
    else if (a === 'sp-recount') body.innerHTML = pick();
    else if (a === 'sp-wrong') body.innerHTML = wrong();
    else if (a === 'sp-reason') {
      reason = reason === t.dataset.value ? '' : t.dataset.value || '';
      body.innerHTML = wrong();
    } else if (a === 'sp-send') finish('wrong');
    else if (a === 'sp-back') {
      if (wrongFirst) {
        answered = true;
        win.close();
      } else {
        body.innerHTML = first();
        fit();
      }
    }
  });
}

/**
 * The notice about the sketch service: what it does and sends, with its
 * off switch right there. Shown once (also to people who update) before
 * anything is sent; only in builds that have the service.
 * @param {Ctx} ctx
 * @param {() => void} [after]
 */
/** Whether the G-key question is open, or was closed without an answer. */
let gkeysAskedNow = false;

/**
 * Asks once about a Logitech keyboard whose G-keys were set up in G HUB:
 * they send numbers that can change after a restart. Switching them to
 * F13–F21 (read as G1–G9) changes a setting on the keyboard, so only on a
 * yes. Not while another window is open.
 * @param {Ctx} ctx
 */
export function askGkeys(ctx) {
  const s = ctx.store.settings;
  const kb = ctx.devices.find((d) => d.kind === 'keyboard' && d.gkeysNumbered);
  if (!kb || gkeysAskedNow || s.gkeysAsked || s.gkeysAsFkeys || s.gkeysOff || document.querySelector('.modal-backdrop')) return;
  gkeysAskedNow = true;
  const win = openWindow(
    `<div class="stack gap-16">
      <div class="stack gap-4"><span class="eyebrow">${esc(kb.name)}</span><h2 id="gk-h" style="margin:0">Let FreeTheInput handle your G-keys?</h2></div>
      <p style="margin:0">Your G-keys were set up in G HUB. That way they send numbers that can change after a restart, so FreeTheInput may mix them up. It can switch them to G1–G${kb.gkeys || 9} for good.</p>
      <div class="notice small" style="line-height:1.6"><b style="color:#fff">What changes:</b> the keyboard's key customization is turned off, so what G HUB set on these keys stops working. Turning it on again in G HUB undoes it.</div>
      <div class="bar-list">
        ${bar({ action: 'gk-yes', icon: 'check', kind: 'primary', title: 'Yes, use G1–G9', sub: 'They stay right after every restart' })}
        ${bar({ action: 'gk-no', icon: 'close', title: 'No, leave them', sub: 'You can still do it later in Map Keybinds → Keyboard' })}
      </div>
    </div>`,
    { labelledBy: 'gk-h' },
  );
  win.box.addEventListener('click', async (e) => {
    const t = e.target instanceof Element ? e.target.closest('[data-action]') : null;
    const what = t instanceof HTMLElement ? t.dataset.action : '';
    if (what !== 'gk-yes' && what !== 'gk-no') return;
    win.close();
    ctx.store.settings.gkeysAsked = true;
    if (what === 'gk-yes') ctx.store.settings.gkeysAsFkeys = true;
    await ctx.commit();
    if (what === 'gk-yes') window.setTimeout(() => ctx.rescan(), 1500);
  });
}

export async function showLookupNotice(ctx, after) {
  if (ctx.store.settings.lookupNoticeSeen || !(await serviceBuiltIn())) return;
  const choose = async (/** @type {boolean} */ on) => {
    ctx.store.settings.lookupNoticeSeen = true;
    ctx.store.settings.lookupOnline = on;
    await ctx.commit();
    if (on && after) after();
  };
  let chosen = false;
  const win = openWindow(
    `<div class="stack gap-16">
      <div class="stack gap-4"><span class="eyebrow">New</span><h2 id="ln-h" style="margin:0">Pictures of devices FreeTheInput doesn't know</h2></div>
      <p style="margin:0">When you connect a mouse FreeTheInput has no picture of, it can make a sketch of it from a photo found online. People with the same mouse vote on it, and FreeTheInput checks the ones that are wrong, so everyone gets a good picture. For a keyboard it doesn't know, the shape you pick (full size, 75%…) helps the next person with the same one.</p>
      <div class="notice small" style="line-height:1.6">
        <b style="color:#fff">What's sent:</b> the device's name and USB ID, what FreeTheInput can change on it, your answer and reason, the sketch or keyboard shape, and a random ID made by FreeTheInput (not from your PC or you) so each person counts once.<br>
        <b style="color:#fff">Never:</b> your Windows user name, serial numbers, profiles, macros or key presses.
      </div>
      <p class="muted small" style="margin:0">You can turn it on or off any time in Settings → Devices.</p>
      <div class="bar-list">
        ${bar({ action: 'ln-on', icon: 'check', kind: 'primary', title: 'Keep it on', sub: 'Find and vote on pictures of new devices' })}
        ${bar({ action: 'ln-off', icon: 'close', title: 'Turn it off', sub: 'Nothing is sent; new mice get the standard picture, and it asks for your keyboard\'s shape' })}
      </div>
    </div>`,
    {
      labelledBy: 'ln-h',
      onClose: () => {
        // Closed without choosing: asked again next time, nothing sent.
        if (!chosen) return;
      },
    },
  );
  win.box.addEventListener('click', (e) => {
    const t = e.target instanceof Element ? e.target.closest('[data-action]') : null;
    if (!(t instanceof HTMLElement)) return;
    if (t.dataset.action === 'ln-on' || t.dataset.action === 'ln-off') {
      chosen = true;
      win.close();
      choose(t.dataset.action === 'ln-on');
    }
  });
}
