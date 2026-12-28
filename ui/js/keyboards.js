// @ts-check
// Which shape a keyboard has: for well-known models, by name (built in, so
// it's right straight away and offline); for the rest, what the people who
// have one said (the sketch service, tools/lookup-worker): the shape 3 of
// them picked, or one Toucantation set. Otherwise Map Keybinds asks, and
// that answer is sent as this user's vote.

import { lookupDevice, lookupLayout } from './api.js';
import { installId, isReceiver, serviceOn, specificName } from './autodraw.js';
import { SHAPES } from './keyboard-layout.js';
import { pickKey } from './mouseart.js';

/** @typedef {import('./main.js').Ctx} Ctx */
/** @typedef {import('./model.js').Device} Device */

/**
 * Models by name ("maker name", lower case), first match wins. Only ones
 * sold in a single shape under that name.
 * @type {[RegExp, string][]}
 */
const MODELS = [
  [/\b60\s?%/, '60'], [/\b65\s?%/, '65'], [/\b75\s?%/, '75'],
  // Razer
  [/huntsman.*\bmini\b/, '60'], [/blackwidow.*\bmini\b/, '65'], [/blackwidow v4 75/, '75'],
  [/(blackwidow|huntsman).*(tournament|\bte\b|\blite\b)/, 'compact'],
  // Corsair
  [/corsair.*k65 plus/, '75'], [/corsair.*k(65|70).*\bmini\b/, '60'], [/corsair.*k(63|65)\b/, 'compact'],
  // SteelSeries, HyperX, Wooting, Logitech
  [/apex.*\bmini\b/, '60'], [/alloy origins 60/, '60'], [/alloy origins 65/, '65'], [/alloy (origins core|fps pro)/, 'compact'], [/alloy rise 75/, '75'],
  [/wooting.*60\s?he/, '60'], [/\bpro x 60\b/, '60'], [/\bg71[35]\b/, 'compact'],
  // Any maker
  [/\b(tkl|tenkeyless|ten keyless)\b/, 'compact'],
  [/keychron.*\b(k2|k3|q1|v1)\b/, '75'], [/keychron.*\b(k6|k7|q2|v2)\b/, '65'], [/keychron.*\b(k12|q4|v4)\b/, '60'],
  [/keychron.*\b(k8|q3|v3)\b/, 'compact'], [/keychron.*\b(k5|k10|q6|v6)\b/, 'full'],
  // The rest of these families have a number pad.
  [/\bg(213|413|512|513|610|613|810|815|910|915)\b/, 'full'], [/mx keys(?!.*mini)/, 'full'], [/logi.*\bk120\b/, 'full'],
  [/razer.*(blackwidow|huntsman|ornata|cynosa|deathstalker)/, 'full'],
  [/corsair.*k(55|57|60|68|70|95|100)\b/, 'full'],
  [/steelseries.*apex (3|5|7|pro|100|150)\b/, 'full'], [/alloy (origins|elite)/, 'full'],
];

/** The shape of a well-known model, or ''. @param {Device} d */
export function knownShape(d) {
  const name = `${d.vendor || ''} ${d.name}`.toLowerCase().replace(/[^a-z0-9%]+/g, ' ');
  const hit = MODELS.find(([re]) => re.test(name));
  return hit ? hit[1] : '';
}

const DAY = 24 * 3600;
const now = () => Math.round(Date.now() / 1000);
const promptKey = (/** @type {Device} */ d) => `kb:${pickKey(d)}`;

/** @param {Ctx} ctx @param {Device} d @param {Partial<import('./model.js').SketchPrompt>} change */
function note(ctx, d, change) {
  const s = ctx.store.settings;
  const k = promptKey(d);
  const was = (s.sketchPrompts || {})[k] || { device: 0, sketch: 0, status: '', votes: 0, answer: '', answered: 0, checked: 0, svg: '' };
  s.sketchPrompts = { ...(s.sketchPrompts || {}), [k]: { ...was, ...change } };
}

/** The layout saved for a keyboard, if any. @param {Ctx} ctx @param {Device} d */
function layoutOf(ctx, d) {
  const s = ctx.store.settings;
  return (s.keyboardLayouts || {})[d.id] || (d.source === 'logitech' ? s.keyboardLayout : null);
}

/** Whether the service can be asked about a keyboard: its name says which one it is. @param {Device} d */
const askable = (d) => !d.simulated && !isReceiver(d) && specificName(d.name);

/** Logs a keyboard with the service; its answer. @param {Ctx} ctx @param {Device} d */
async function ask(ctx, d) {
  if (!ctx.store.settings.installId) {
    // Saved before it's used, so this PC keeps the same one.
    installId(ctx);
    await ctx.commit();
  }
  return lookupDevice({
    install: installId(ctx), name: d.name, usb: d.usbId || null, kind: 'keyboard',
    dpi: false, buttons: !!d.supportsButtons, macros: !!d.supportsMacros,
  });
}

let busy = false;

/**
 * Gives connected keyboards without a layout the right one, if it's known.
 * One whose layout was thrown away ("Start over") is left for the user.
 * @param {Ctx} ctx
 */
export async function autolayout(ctx) {
  if (busy) return;
  busy = true;
  try {
    for (const d of ctx.devices.filter((x) => x.kind === 'keyboard' && !x.simulated && !layoutOf(ctx, x))) {
      const was = (ctx.store.settings.sketchPrompts || {})[promptKey(d)];
      if (was && now() - was.checked < DAY) continue;
      let size = was ? '' : knownShape(d);
      if (!size) {
        if (knownShape(d) || !askable(d) || !(await serviceOn(ctx))) continue;
        try {
          const st = await ask(ctx, d);
          note(ctx, d, { device: st.device });
          size = st.layout || '';
        } catch {
          // No internet, or the service is down: Map Keybinds asks instead.
        }
      }
      note(ctx, d, { checked: now() });
      // They may have picked one meanwhile.
      if (SHAPES.some((x) => x.id === size) && !layoutOf(ctx, d)) {
        ctx.store.settings.keyboardLayouts = { ...(ctx.store.settings.keyboardLayouts || {}), [d.id]: { size, keys: null } };
      }
      await ctx.commit();
    }
  } finally {
    busy = false;
  }
}

/**
 * Sends the shape the user picked as their vote. Not for a model that's
 * already known to have it.
 * @param {Ctx} ctx
 * @param {Device | undefined} d
 * @param {string} shape
 */
export async function voteShape(ctx, d, shape) {
  if (!d || !askable(d) || knownShape(d) === shape || !(await serviceOn(ctx))) return;
  try {
    const was = (ctx.store.settings.sketchPrompts || {})[promptKey(d)];
    const device = (was && was.device) || (await ask(ctx, d)).device;
    await lookupLayout(installId(ctx), device, shape);
    note(ctx, d, { device, answer: 'good', answered: now(), checked: now() });
    await ctx.commit();
  } catch {
    // Not sent: their own layout is saved either way.
  }
}
