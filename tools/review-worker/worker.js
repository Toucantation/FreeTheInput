// FreeTheInput's sketch review page ("fti-review", a Cloudflare Worker with
// the D1 database "fti-sketches" as DB). Private: Cloudflare Access lets
// only the account's members in, and this checks Access's token itself too,
// so it stays private if Access is ever switched off by mistake.
//
// Every device FreeTheInput has met without a drawing, in categories
// (Pending approval, Review was rejected, Recently approved, Recently
// rejected, Waiting) and by kind (mouse, keyboard, controller): its names
// and USB IDs, how many users have it (and new this week), its
// sketch's status, how people answered, and what FreeTheInput can change on
// it. Actions: Approve, Replace, Reject, Delete, Merge, Export approved.
//
// Everything users sent (names, reasons, sketches) is untrusted: text is
// escaped, and sketches are shown as images (served as SVG files with
// nothing allowed to run), never put into the page.
//
// Bindings: D1 database DB; variables ACCESS_TEAM ("<team>.cloudflareaccess.com")
// and ACCESS_AUD (the Access application's audience tag). See
// tools/lookup-worker/README.md.
//
// Daily Discord alert: a Cron Trigger runs scheduled(), which posts how many
// sketches are pending to a Discord channel (secret DISCORD_WEBHOOK_URL), or
// nothing when none are. Keyboards users disagree about count too.

/** The shapes a keyboard can have (ui/js/keyboard-layout.js SHAPES), and users who must agree (as worker.js). */
const SHAPES = { full: 'Full size', compact: 'Tenkeyless (TKL)', 75: '75%', 65: '65%', 60: '60%' };
const VOTES_FOR_LAYOUT = 3;
/** Users with a device that has no approved sketch that mark it "Needs a sketch". */
const NEEDS_SKETCH_AT = 3;
const VOTES_TO_APPROVE = 3;
const MAX_SVG = 64 * 1024;
const WEEK = 7 * 24 * 3600;

export default {
  /** @param {Request} req @param {{DB: D1Database, ACCESS_TEAM?: string, ACCESS_AUD?: string}} env */
  async fetch(req, env) {
    try {
      const who = await accessUser(req, env);
      if (!who) return new Response('Not allowed.', { status: 403, headers: { 'content-type': 'text/plain' } });
      const url = new URL(req.url);
      if (req.method === 'POST') {
        // Only from this page (a form elsewhere can't post here as you).
        if (req.headers.get('Origin') !== url.origin) return new Response('Not allowed.', { status: 403 });
        const done = await act(env, await req.formData());
        // Back to the category it was done in.
        const v = viewOf(url);
        return Response.redirect(`${url.origin}/?tab=${v.tab}&kind=${v.kind}&done=${encodeURIComponent(done)}`, 303);
      }
      const svg = /^\/sketch\/(\d+)\.svg$/.exec(url.pathname);
      if (svg) return await sketchFile(env, Number(svg[1]), url.searchParams.get('download'));
      if (url.pathname === '/export.zip') return await exportZip(env);
      if (url.pathname === '/') return page(await list(env), who, url.searchParams.get('done') || '', viewOf(url));
      return new Response('Not found', { status: 404 });
    } catch (err) {
      return new Response(`Error: ${String(err && err.message ? err.message : err)}`, { status: 500, headers: { 'content-type': 'text/plain' } });
    }
  },
  /** The daily alert (Cron Trigger). A failure shows in the worker's logs. */
  async scheduled(event, env) {
    await sendAlert(env, false, event.scheduledTime || Date.now());
  },
};

/** The time in Arizona, like "8:00AM". @param {number} ms */
function clock(ms) {
  return new Date(ms).toLocaleTimeString('en-US', { timeZone: 'America/Phoenix', hour: 'numeric', minute: '2-digit' }).replace(/\s/g, '');
}

/** The categories, in order: [id, name, what's in it]. */
const TABS = [
  ['pending', 'Pending approval', 'Needs you: a draft to check, no good photo found, or users who disagree about a keyboard.'],
  ['flagged', 'Review was rejected', "Users said something's wrong with the sketch, so it's on hold."],
  ['approved', 'Recently approved', 'Live for everyone, newest first.'],
  ['rejected', 'Recently rejected', 'You rejected the sketch, newest first. They have none, and are not sketched again by themselves.'],
  ['waiting', 'Waiting', 'New devices: nothing to do yet. FreeTheInput sketches a mouse by itself, and keyboards wait for 3 users to pick the same shape.'],
  ['all', 'All', 'Every device, most urgent first.'],
];
const KINDS = [['all', 'All devices'], ['mouse', 'Mice'], ['keyboard', 'Keyboards'], ['controller', 'Controllers']];

/** The category and kind asked for in the page's address. @param {URL} url */
function viewOf(url) {
  const tab = url.searchParams.get('tab') || '';
  const kind = url.searchParams.get('kind') || '';
  return { tab: TABS.some(([id]) => id === tab) ? tab : 'pending', kind: KINDS.some(([id]) => id === kind) ? kind : 'all' };
}

/** Which category a device is in. @param {any} r from list() */
function category(r) {
  if (r.status === 'approved') return 'approved';
  if (r.kind === 'keyboard') return r.needs ? 'pending' : 'waiting';
  if (r.status === 'flagged') return 'flagged';
  if (!r.status && String(r.notes || '').split(',').includes('rejected')) return 'rejected';
  return r.rank === 0 || r.status === 'draft' ? 'pending' : 'waiting';
}

/**
 * How many are pending: flagged, needing a sketch, no good photo, and drafts
 * waiting for votes. New devices FreeTheInput can still sketch itself
 * aren't, nor ones rejected here.
 * @param {any[]} rows from list()
 */
function pending(rows) {
  return rows.filter((r) => ['pending', 'flagged'].includes(category(r))).length;
}

/** The Discord message: only a time and a number, nothing users sent. @param {number} n @param {number} ms */
function alertText(n, ms) {
  return `${clock(ms)}\n**IMPORTANT**-- There ${n === 1 ? 'is currently 1 sketch that is' : `are currently ${n} sketches that are`} pending review.`;
}

/**
 * Posts the alert to Discord. With `test`, posts even when nothing is pending.
 * @param {{DB: D1Database, DISCORD_WEBHOOK_URL?: string}} env @param {boolean} test @param {number} ms
 */
async function sendAlert(env, test, ms) {
  const n = pending(await list(env));
  if (!n && !test) return;
  const hook = String(env.DISCORD_WEBHOOK_URL || '').trim();
  if (!/^https:\/\/((ptb|canary)\.)?discord(app)?\.com\/api\/webhooks\/\d+\/[\w-]+$/.test(hook)) throw new Error('DISCORD_WEBHOOK_URL is missing or is not a Discord webhook address');
  const res = await fetch(hook, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ username: 'FTI sketch review', content: alertText(n, ms), allowed_mentions: { parse: [] } }),
  });
  // Never the address itself: anyone who has it can post to the channel.
  if (!res.ok) throw new Error(`Discord answered ${res.status}`);
}

/** @param {unknown} s */
function esc(s) {
  return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c] || c);
}

/** @param {string} s */
function b64url(s) {
  const b = atob(s.replace(/-/g, '+').replace(/_/g, '/') + '==='.slice((s.length + 3) % 4));
  return Uint8Array.from(b, (c) => c.charCodeAt(0));
}

/** Access's signing keys, kept for an hour. @type {{at: number, keys: any[]} | null} */
let certs = null;

/**
 * The signed-in user's email, from Cloudflare Access's token (checked: its
 * signature, audience, issuer and expiry), or null. Without ACCESS_TEAM and
 * ACCESS_AUD set, nobody gets in.
 * @param {Request} req @param {{ACCESS_TEAM?: string, ACCESS_AUD?: string}} env
 */
async function accessUser(req, env) {
  if (!env.ACCESS_TEAM || !env.ACCESS_AUD) return null;
  const token = req.headers.get('Cf-Access-Jwt-Assertion') || '';
  const [h, p, sig] = token.split('.');
  if (!h || !p || !sig) return null;
  const header = JSON.parse(new TextDecoder().decode(b64url(h)));
  const claims = JSON.parse(new TextDecoder().decode(b64url(p)));
  const team = `https://${env.ACCESS_TEAM.replace(/^https?:\/\//, '').replace(/\/$/, '')}`;
  if (!certs || Date.now() - certs.at > 3600e3) {
    const r = await fetch(`${team}/cdn-cgi/access/certs`);
    certs = { at: Date.now(), keys: (await r.json()).keys || [] };
  }
  const jwk = certs.keys.find((k) => k.kid === header.kid);
  if (!jwk || header.alg !== 'RS256') return null;
  const key = await crypto.subtle.importKey('jwk', jwk, { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' }, false, ['verify']);
  const ok = await crypto.subtle.verify('RSASSA-PKCS1-v1_5', key, b64url(sig), new TextEncoder().encode(`${h}.${p}`));
  const aud = Array.isArray(claims.aud) ? claims.aud : [claims.aud];
  if (!ok || claims.iss !== team || !aud.includes(env.ACCESS_AUD) || !(claims.exp * 1000 > Date.now())) return null;
  return String(claims.email || 'signed in');
}

/**
 * Every device with its numbers, most urgent first: flagged and "Needs a
 * sketch", then no sketch, then drafts, then approved; most users first.
 * @param {{DB: D1Database}} env
 */
async function list(env) {
  const since = Math.floor(Date.now() / 1000) - WEEK;
  const { results } = await env.DB.prepare(
    `SELECT d.id, d.name, d.kind, d.can_dpi, d.can_buttons, d.can_macros,
            (SELECT group_concat(CASE WHEN usb_id = '' THEN '(no USB ID)' ELSE usb_id END || ' · ' || name_slug, '\n') FROM device_ids WHERE device_id = d.id) AS ids,
            (SELECT COUNT(*) FROM sightings WHERE device_id = d.id) AS users,
            (SELECT COUNT(*) FROM sightings WHERE device_id = d.id AND first_seen > ?1) AS new7,
            (SELECT COUNT(*) FROM sightings WHERE device_id = d.id AND answer = 'good') AS a_good,
            (SELECT COUNT(*) FROM sightings WHERE device_id = d.id AND answer = 'wrong') AS a_wrong,
            (SELECT COUNT(*) FROM sightings WHERE device_id = d.id AND answer = 'not_now') AS a_notnow,
            (SELECT COUNT(*) FROM sightings WHERE device_id = d.id AND answer = 'shown') AS a_shown,
            (SELECT COUNT(*) FROM sightings WHERE device_id = d.id AND answer = 'none') AS a_none,
            s.id AS sketch, s.status, s.approved_by,
            max(coalesce(s.created_at, 0), coalesce((SELECT MAX(created_at) FROM votes WHERE sketch_id = s.id), 0)) AS sketched_at,
            (SELECT MAX(id) FROM sketches WHERE device_id = d.id AND status = 'retired') AS old_sketch,
            (SELECT MAX(n.updated_at) FROM search_notes n JOIN device_ids i ON i.name_slug = n.name_slug WHERE i.device_id = d.id AND n.note = 'rejected') AS rejected_at,
            (SELECT group_concat(DISTINCT n.note) FROM search_notes n JOIN device_ids i ON i.name_slug = n.name_slug WHERE i.device_id = d.id) AS notes,
            (SELECT COUNT(*) FROM votes WHERE sketch_id = s.id AND vote = 'good') AS good,
            (SELECT COUNT(*) FROM votes WHERE sketch_id = s.id AND vote = 'wrong') AS wrong,
            (SELECT group_concat(reason, ', ') FROM votes WHERE sketch_id = s.id AND vote = 'wrong' AND reason IS NOT NULL) AS reasons
       FROM devices d LEFT JOIN sketches s ON s.device_id = d.id AND s.status <> 'retired'`,
  ).bind(since).all();
  const votes = (await env.DB.prepare('SELECT device_id, shape, COUNT(*) AS n, MAX(created_at) AS at FROM layout_votes GROUP BY device_id, shape ORDER BY n DESC').all()).results || [];
  const set = (await env.DB.prepare('SELECT device_id, shape, set_at FROM keyboard_layouts').all()).results || [];
  const rows = (results || []).map((r) => {
    if (r.kind === 'keyboard') return keyboardRow(r, votes.filter((v) => v.device_id === r.id), set.find((x) => x.device_id === r.id));
    const users = Number(r.users);
    const needs = users >= NEEDS_SKETCH_AT && r.status !== 'approved';
    // No good photo, a rejected sketch or the day's searches running out:
    // FreeTheInput can't make one by itself, so it's on the list to do.
    const stuck = !!r.notes && r.status !== 'approved';
    const rank = r.status === 'flagged' || needs || stuck ? 0 : !r.status ? 1 : r.status === 'draft' ? 2 : 3;
    return { ...r, users, needs, rank, at: Number(r.status === 'approved' ? r.sketched_at : r.rejected_at) || 0 };
  });
  rows.sort((a, b) => a.rank - b.rank || b.users - a.users || Number(a.id) - Number(b.id));
  return rows;
}

/**
 * A keyboard in the list: no sketch, but a shape. It needs a look when
 * enough people answered and still don't agree.
 * @param {any} r @param {any[]} votes  Most first. @param {any} [set]
 */
function keyboardRow(r, votes, set) {
  const [top, next] = votes;
  const agreed = top && Number(top.n) >= VOTES_FOR_LAYOUT && !(next && Number(next.n) === Number(top.n)) ? String(top.shape) : '';
  const shape = set ? String(set.shape) : agreed;
  const needs = !shape && votes.reduce((t, v) => t + Number(v.n), 0) >= VOTES_FOR_LAYOUT;
  return { ...r, users: Number(r.users), shape, byYou: !!set, votes, needs, status: shape ? 'approved' : null, at: Number(set ? set.set_at : Math.max(0, ...votes.map((v) => Number(v.at)))) || 0, rank: shape ? 3 : needs ? 0 : 1 };
}

/** Whether a drawing is a plain FreeTheInput drawing (as worker.js / model.rs). @param {unknown} svg */
function safeDrawing(svg) {
  if (typeof svg !== 'string' || svg.length > MAX_SVG) return false;
  const lower = svg.toLowerCase();
  if (!lower.startsWith('<svg') || !lower.trimEnd().endsWith('</svg>')) return false;
  if (['<script', '<image', '<foreignobject', 'href', 'url(', '<!', 'javascript:'].some((b) => lower.includes(b))) return false;
  if (lower.split(/\s+/).some((w) => w.startsWith('on') && w.includes('='))) return false;
  return lower.includes('id="device"') && lower.includes('id="body"');
}

/**
 * Does an action from the page; what was done, for the page to say.
 * @param {{DB: D1Database}} env @param {FormData} f
 */
async function act(env, f) {
  const action = String(f.get('action') || '');
  const now = Math.floor(Date.now() / 1000);
  const sketch = Number(f.get('sketch'));
  const device = Number(f.get('device'));
  if (action === 'test-alert') {
    try {
      await sendAlert(env, true, Date.now());
      return 'Test alert sent: check Discord.';
    } catch (err) {
      return `The test alert didn't send: ${err instanceof Error ? err.message : 'unknown problem'}.`;
    }
  }
  if (action === 'layout') {
    // For everyone right away; "votes" gives it back to the votes.
    const shape = String(f.get('shape') || '');
    if (shape === 'votes') {
      await env.DB.prepare('DELETE FROM keyboard_layouts WHERE device_id = ?1').bind(device).run();
      return 'Back to what users pick.';
    }
    if (!Object.hasOwn(SHAPES, shape)) return 'Pick a shape.';
    const kb = await env.DB.prepare("SELECT id FROM devices WHERE id = ?1 AND kind = 'keyboard'").bind(device).first();
    if (!kb) return 'No keyboard with that number.';
    await env.DB.prepare('INSERT INTO keyboard_layouts (device_id, shape, set_at) VALUES (?1, ?2, ?3) ON CONFLICT (device_id) DO UPDATE SET shape = excluded.shape, set_at = excluded.set_at').bind(device, shape, now).run();
    return `Set to ${SHAPES[shape]}: live right away.`;
  }
  if (action === 'approve') {
    // Live for everyone right away, even with fewer than 3 votes.
    await env.DB.prepare("UPDATE sketches SET status = 'approved', approved_by = 'reviewer', created_at = ?2 WHERE id = ?1 AND status IN ('draft','flagged')").bind(sketch, now).run();
    return 'Approved.';
  }
  if (action === 'replace') {
    const file = f.get('svg');
    const raw = file && typeof file === 'object' && 'text' in file ? await /** @type {File} */ (file).text() : String(file || '');
    // Drawings from tools/mice/trace.py start with a licence comment:
    // comments are harmless and taken out (a DOCTYPE or ENTITY still isn't
    // allowed), and an XML declaration before it too.
    const svg = raw.replace(/<!--[\s\S]*?-->/g, '').replace(/^\s*<\?xml[^>]*\?>/i, '').trim();
    if (!safeDrawing(svg)) return "That file isn't a plain FreeTheInput drawing.";
    // The old one retired and the new one approved in one batch: a new
    // sketch with its own id, so votes start again at 0.
    await env.DB.batch([
      env.DB.prepare("UPDATE sketches SET status = 'retired' WHERE device_id = ?1 AND status <> 'retired'").bind(device),
      env.DB.prepare("INSERT INTO sketches (device_id, svg, status, approved_by, created_at) VALUES (?1, ?2, 'approved', 'reviewer', ?3)").bind(device, svg, now),
    ]);
    return 'Replaced: the new sketch is live.';
  }
  if (action === 'reject') {
    // Gone; the device is back to No sketch, and isn't searched for again
    // (a new search would likely find the same photo): a note, by name.
    const s = await env.DB.prepare('SELECT device_id FROM sketches WHERE id = ?1').bind(sketch).first();
    if (!s) return 'Already gone.';
    await env.DB.batch([
      env.DB.prepare("UPDATE sketches SET status = 'retired' WHERE id = ?1").bind(sketch),
      env.DB.prepare(
        `INSERT INTO search_notes (name_slug, note, updated_at) SELECT name_slug, 'rejected', ?2 FROM device_ids WHERE device_id = ?1
         ON CONFLICT (name_slug) DO UPDATE SET note = excluded.note, updated_at = excluded.updated_at`,
      ).bind(s.device_id, now),
    ]);
    return 'Rejected: back to No sketch, and not searched for again.';
  }
  if (action === 'delete-sketch') {
    // Erased for good, with its votes; the device stays. A current sketch
    // that's deleted also clears the answers, so a new one can be made.
    const s = await env.DB.prepare('SELECT device_id, status FROM sketches WHERE id = ?1').bind(sketch).first();
    if (!s) return 'Already gone.';
    const steps = [
      env.DB.prepare('DELETE FROM votes WHERE sketch_id = ?1').bind(sketch),
      env.DB.prepare('DELETE FROM sketches WHERE id = ?1').bind(sketch),
    ];
    if (s.status !== 'retired') steps.push(env.DB.prepare("UPDATE sightings SET answer = 'none' WHERE device_id = ?1").bind(s.device_id));
    await env.DB.batch(steps);
    return 'Sketch deleted.';
  }
  if (action === 'delete-device') {
    // Everything about it. It comes back if someone with it opens FreeTheInput.
    const there = await env.DB.prepare('SELECT name FROM devices WHERE id = ?1').bind(device).first();
    if (!there) return 'Already gone.';
    await env.DB.batch([
      env.DB.prepare('DELETE FROM votes WHERE sketch_id IN (SELECT id FROM sketches WHERE device_id = ?1)').bind(device),
      env.DB.prepare('DELETE FROM sketches WHERE device_id = ?1').bind(device),
      env.DB.prepare('DELETE FROM layout_votes WHERE device_id = ?1').bind(device),
      env.DB.prepare('DELETE FROM keyboard_layouts WHERE device_id = ?1').bind(device),
      // Notes are by name: kept if another device goes by the same one.
      env.DB.prepare('DELETE FROM search_notes WHERE name_slug IN (SELECT name_slug FROM device_ids WHERE device_id = ?1) AND name_slug NOT IN (SELECT name_slug FROM device_ids WHERE device_id <> ?1)').bind(device),
      env.DB.prepare('DELETE FROM sightings WHERE device_id = ?1').bind(device),
      env.DB.prepare('DELETE FROM device_ids WHERE device_id = ?1').bind(device),
      env.DB.prepare('DELETE FROM devices WHERE id = ?1').bind(device),
    ]);
    return `Deleted ${there.name}.`;
  }
  if (action === 'sketch-again') {
    // A fresh start: the sketch and any note go, and everyone's answers with
    // them, so the next FreeTheInput with this mouse makes a new one.
    await env.DB.batch([
      env.DB.prepare("UPDATE sketches SET status = 'retired' WHERE device_id = ?1 AND status <> 'retired'").bind(device),
      env.DB.prepare('DELETE FROM search_notes WHERE name_slug IN (SELECT name_slug FROM device_ids WHERE device_id = ?1)').bind(device),
      env.DB.prepare("UPDATE sightings SET answer = 'none' WHERE device_id = ?1").bind(device),
    ]);
    return 'It will be sketched again by the next FreeTheInput that checks this mouse (Refresh on the Devices page checks now).';
  }
  if (action === 'merge') {
    // One mouse under two names or USB IDs: everything of `device` moves to `into`.
    const into = Number(f.get('into'));
    if (!into || into === device) return 'Pick the other device to merge with.';
    const there = await env.DB.prepare('SELECT id, kind FROM devices WHERE id = ?1').bind(into).first();
    if (!there) return 'No device with that number.';
    const from = await env.DB.prepare('SELECT kind FROM devices WHERE id = ?1').bind(device).first();
    if (!from || from.kind !== there.kind) return 'Those are different kinds of device.';
    const keep = await env.DB.prepare("SELECT id FROM sketches WHERE device_id = ?1 AND status <> 'retired'").bind(into).first();
    await env.DB.batch([
      env.DB.prepare('UPDATE device_ids SET device_id = ?2 WHERE device_id = ?1').bind(device, into),
      env.DB.prepare('INSERT OR IGNORE INTO sightings (device_id, install_id, first_seen, answer) SELECT ?2, install_id, first_seen, answer FROM sightings WHERE device_id = ?1').bind(device, into),
      env.DB.prepare('DELETE FROM sightings WHERE device_id = ?1').bind(device),
      // The one merged into keeps its sketch, if it has one.
      keep
        ? env.DB.prepare("UPDATE sketches SET status = 'retired' WHERE device_id = ?1 AND status <> 'retired'").bind(device)
        : env.DB.prepare('SELECT 1').bind(),
      env.DB.prepare('UPDATE sketches SET device_id = ?2 WHERE device_id = ?1').bind(device, into),
      env.DB.prepare('INSERT OR IGNORE INTO layout_votes (device_id, install_id, shape, created_at) SELECT ?2, install_id, shape, created_at FROM layout_votes WHERE device_id = ?1').bind(device, into),
      env.DB.prepare('DELETE FROM layout_votes WHERE device_id = ?1').bind(device),
      env.DB.prepare('INSERT OR IGNORE INTO keyboard_layouts (device_id, shape, set_at) SELECT ?2, shape, set_at FROM keyboard_layouts WHERE device_id = ?1').bind(device, into),
      env.DB.prepare('DELETE FROM keyboard_layouts WHERE device_id = ?1').bind(device),
      env.DB.prepare('DELETE FROM devices WHERE id = ?1').bind(device),
    ]);
    return `Merged into #${into}.`;
  }
  return 'Nothing done.';
}

/** A sketch as an SVG file, served so nothing in it can run. */
async function sketchFile(env, id, download) {
  const s = await env.DB.prepare('SELECT s.svg, d.name FROM sketches s JOIN devices d ON d.id = s.device_id WHERE s.id = ?1').bind(id).first();
  if (!s) return new Response('Not found', { status: 404 });
  const headers = { 'content-type': 'image/svg+xml', 'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'", 'x-content-type-options': 'nosniff' };
  if (download !== null) headers['content-disposition'] = `attachment; filename="${fileName(String(s.name))}"`;
  return new Response(String(s.svg), { headers });
}

/** A file name for a mouse's drawing ("Razer Viper V3 Pro" → "razer-viper-v3-pro.svg"). @param {string} name */
function fileName(name) {
  const stem = name.toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 60);
  return `${stem || 'mouse'}.svg`;
}

/** CRC-32 (for the zip). @param {Uint8Array} b */
function crc32(b) {
  let c = ~0;
  for (let i = 0; i < b.length; i++) {
    c ^= b[i];
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return ~c >>> 0;
}

/**
 * Every approved sketch in one zip (stored, not compressed), named for its
 * mouse, with own-entries.json: the lines to add to ui/assets/mice/own.json.
 * @param {{DB: D1Database}} env
 */
async function exportZip(env) {
  const { results } = await env.DB.prepare(
    `SELECT s.svg, d.name, (SELECT group_concat(usb_id) FROM device_ids WHERE device_id = d.id AND usb_id <> '') AS usbs
       FROM sketches s JOIN devices d ON d.id = s.device_id WHERE s.status = 'approved' ORDER BY d.name`,
  ).all();
  const enc = new TextEncoder();
  /** @type {[string, Uint8Array][]} */
  const files = [];
  const used = new Set();
  const own = [];
  for (const r of results || []) {
    let name = fileName(String(r.name));
    for (let i = 2; used.has(name); i++) name = name.replace(/(-\d+)?\.svg$/, `-${i}.svg`);
    used.add(name);
    files.push([name, enc.encode(String(r.svg))]);
    own.push({ name: r.name, file: name, usbIds: r.usbs ? String(r.usbs).split(',') : [] });
  }
  files.push(['own-entries.json', enc.encode(JSON.stringify(own, null, 2))]);
  /** @type {Uint8Array[]} */
  const parts = [];
  const central = [];
  let offset = 0;
  for (const [name, data] of files) {
    const n = enc.encode(name);
    const crc = crc32(data);
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(4, 20, true);
    local.setUint32(14, crc, true);
    local.setUint32(18, data.length, true);
    local.setUint32(22, data.length, true);
    local.setUint16(26, n.length, true);
    parts.push(new Uint8Array(local.buffer), n, data);
    const c = new DataView(new ArrayBuffer(46));
    c.setUint32(0, 0x02014b50, true);
    c.setUint16(4, 20, true);
    c.setUint16(6, 20, true);
    c.setUint32(16, crc, true);
    c.setUint32(20, data.length, true);
    c.setUint32(24, data.length, true);
    c.setUint16(28, n.length, true);
    c.setUint32(42, offset, true);
    central.push(new Uint8Array(c.buffer), n);
    offset += 30 + n.length + data.length;
  }
  const size = central.reduce((t, x) => t + x.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, files.length, true);
  end.setUint16(10, files.length, true);
  end.setUint32(12, size, true);
  end.setUint32(16, offset, true);
  return new Response(new Blob([...parts, ...central, new Uint8Array(end.buffer)]), {
    headers: { 'content-type': 'application/zip', 'content-disposition': 'attachment; filename="fti-approved-sketches.zip"' },
  });
}

/**
 * A bar button (as in the app): an icon, a title and what it does. With
 * `ask`, it asks that first.
 */
function barBtn(action, title, sub, fields, kind = '', ask = '') {
  const hidden = Object.entries(fields).map(([k, v]) => `<input type="hidden" name="${esc(k)}" value="${esc(v)}">`).join('');
  return `<form method="post"${ask ? ` data-ask="${esc(ask)}"` : ''}>${hidden}<input type="hidden" name="action" value="${esc(action)}"><button class="bar ${kind}"><span class="tile">${action === 'layout' && BOARDS[fields.shape] ? board(fields.shape) : ICON[action] || '›'}</span><span class="grow"><b>${esc(title)}</b><small>${esc(sub)}</small></span></button></form>`;
}

const ICON = { approve: '✓', reject: '✕', replace: '↻', merge: '⇄', 'sketch-again': '⟳', 'test-alert': '!', layout: '↩', 'delete-sketch': '🗑\uFE0E', 'delete-device': '🗑\uFE0E' };
/** Shapes, largest first. */
const ORDER = ['full', 'compact', '75', '65', '60'];
/**
 * How each shape looks: width, height and its keys, drawn from the app's
 * ui/js/keyboard-layout.js (test.mjs checks they still match).
 * @type {Record<string, [number, number, string]>}
 */
const BOARDS = {
  60: [15, 5, 'M0.05 0.05h0.9v0.9h-0.9zM1.05 0.05h0.9v0.9h-0.9zM2.05 0.05h0.9v0.9h-0.9zM3.05 0.05h0.9v0.9h-0.9zM4.05 0.05h0.9v0.9h-0.9zM5.05 0.05h0.9v0.9h-0.9zM6.05 0.05h0.9v0.9h-0.9zM7.05 0.05h0.9v0.9h-0.9zM8.05 0.05h0.9v0.9h-0.9zM9.05 0.05h0.9v0.9h-0.9zM10.05 0.05h0.9v0.9h-0.9zM11.05 0.05h0.9v0.9h-0.9zM12.05 0.05h0.9v0.9h-0.9zM13.05 0.05h1.9v0.9h-1.9zM0.05 1.05h1.4v0.9h-1.4zM1.55 1.05h0.9v0.9h-0.9zM2.55 1.05h0.9v0.9h-0.9zM3.55 1.05h0.9v0.9h-0.9zM4.55 1.05h0.9v0.9h-0.9zM5.55 1.05h0.9v0.9h-0.9zM6.55 1.05h0.9v0.9h-0.9zM7.55 1.05h0.9v0.9h-0.9zM8.55 1.05h0.9v0.9h-0.9zM9.55 1.05h0.9v0.9h-0.9zM10.55 1.05h0.9v0.9h-0.9zM11.55 1.05h0.9v0.9h-0.9zM12.55 1.05h0.9v0.9h-0.9zM13.55 1.05h1.4v0.9h-1.4zM0.05 2.05h1.65v0.9h-1.65zM1.8 2.05h0.9v0.9h-0.9zM2.8 2.05h0.9v0.9h-0.9zM3.8 2.05h0.9v0.9h-0.9zM4.8 2.05h0.9v0.9h-0.9zM5.8 2.05h0.9v0.9h-0.9zM6.8 2.05h0.9v0.9h-0.9zM7.8 2.05h0.9v0.9h-0.9zM8.8 2.05h0.9v0.9h-0.9zM9.8 2.05h0.9v0.9h-0.9zM10.8 2.05h0.9v0.9h-0.9zM11.8 2.05h0.9v0.9h-0.9zM12.8 2.05h2.15v0.9h-2.15zM0.05 3.05h2.15v0.9h-2.15zM2.3 3.05h0.9v0.9h-0.9zM3.3 3.05h0.9v0.9h-0.9zM4.3 3.05h0.9v0.9h-0.9zM5.3 3.05h0.9v0.9h-0.9zM6.3 3.05h0.9v0.9h-0.9zM7.3 3.05h0.9v0.9h-0.9zM8.3 3.05h0.9v0.9h-0.9zM9.3 3.05h0.9v0.9h-0.9zM10.3 3.05h0.9v0.9h-0.9zM11.3 3.05h0.9v0.9h-0.9zM12.3 3.05h2.65v0.9h-2.65zM0.05 4.05h1.15v0.9h-1.15zM1.3 4.05h1.15v0.9h-1.15zM2.55 4.05h1.15v0.9h-1.15zM3.8 4.05h6.15v0.9h-6.15zM10.05 4.05h1.15v0.9h-1.15zM11.3 4.05h1.15v0.9h-1.15zM12.55 4.05h1.15v0.9h-1.15zM13.8 4.05h1.15v0.9h-1.15z'],
  65: [16, 5, 'M0.05 0.05h0.9v0.9h-0.9zM1.05 0.05h0.9v0.9h-0.9zM2.05 0.05h0.9v0.9h-0.9zM3.05 0.05h0.9v0.9h-0.9zM4.05 0.05h0.9v0.9h-0.9zM5.05 0.05h0.9v0.9h-0.9zM6.05 0.05h0.9v0.9h-0.9zM7.05 0.05h0.9v0.9h-0.9zM8.05 0.05h0.9v0.9h-0.9zM9.05 0.05h0.9v0.9h-0.9zM10.05 0.05h0.9v0.9h-0.9zM11.05 0.05h0.9v0.9h-0.9zM12.05 0.05h0.9v0.9h-0.9zM13.05 0.05h1.9v0.9h-1.9zM0.05 1.05h1.4v0.9h-1.4zM1.55 1.05h0.9v0.9h-0.9zM2.55 1.05h0.9v0.9h-0.9zM3.55 1.05h0.9v0.9h-0.9zM4.55 1.05h0.9v0.9h-0.9zM5.55 1.05h0.9v0.9h-0.9zM6.55 1.05h0.9v0.9h-0.9zM7.55 1.05h0.9v0.9h-0.9zM8.55 1.05h0.9v0.9h-0.9zM9.55 1.05h0.9v0.9h-0.9zM10.55 1.05h0.9v0.9h-0.9zM11.55 1.05h0.9v0.9h-0.9zM12.55 1.05h0.9v0.9h-0.9zM13.55 1.05h1.4v0.9h-1.4zM0.05 2.05h1.65v0.9h-1.65zM1.8 2.05h0.9v0.9h-0.9zM2.8 2.05h0.9v0.9h-0.9zM3.8 2.05h0.9v0.9h-0.9zM4.8 2.05h0.9v0.9h-0.9zM5.8 2.05h0.9v0.9h-0.9zM6.8 2.05h0.9v0.9h-0.9zM7.8 2.05h0.9v0.9h-0.9zM8.8 2.05h0.9v0.9h-0.9zM9.8 2.05h0.9v0.9h-0.9zM10.8 2.05h0.9v0.9h-0.9zM11.8 2.05h0.9v0.9h-0.9zM12.8 2.05h2.15v0.9h-2.15zM0.05 3.05h2.15v0.9h-2.15zM2.3 3.05h0.9v0.9h-0.9zM3.3 3.05h0.9v0.9h-0.9zM4.3 3.05h0.9v0.9h-0.9zM5.3 3.05h0.9v0.9h-0.9zM6.3 3.05h0.9v0.9h-0.9zM7.3 3.05h0.9v0.9h-0.9zM8.3 3.05h0.9v0.9h-0.9zM9.3 3.05h0.9v0.9h-0.9zM10.3 3.05h0.9v0.9h-0.9zM11.3 3.05h0.9v0.9h-0.9zM0.05 4.05h1.15v0.9h-1.15zM1.3 4.05h1.15v0.9h-1.15zM2.55 4.05h1.15v0.9h-1.15zM3.8 4.05h6.15v0.9h-6.15zM15.05 0.05h0.9v0.9h-0.9zM15.05 1.05h0.9v0.9h-0.9zM15.05 2.05h0.9v0.9h-0.9zM15.05 3.05h0.9v0.9h-0.9zM12.3 3.05h1.65v0.9h-1.65zM14.05 3.05h0.9v0.9h-0.9zM10.05 4.05h0.9v0.9h-0.9zM11.05 4.05h0.9v0.9h-0.9zM12.05 4.05h0.9v0.9h-0.9zM13.05 4.05h0.9v0.9h-0.9zM14.05 4.05h0.9v0.9h-0.9zM15.05 4.05h0.9v0.9h-0.9z'],
  75: [16, 6.25, 'M0.05 1.3h0.9v0.9h-0.9zM1.05 1.3h0.9v0.9h-0.9zM2.05 1.3h0.9v0.9h-0.9zM3.05 1.3h0.9v0.9h-0.9zM4.05 1.3h0.9v0.9h-0.9zM5.05 1.3h0.9v0.9h-0.9zM6.05 1.3h0.9v0.9h-0.9zM7.05 1.3h0.9v0.9h-0.9zM8.05 1.3h0.9v0.9h-0.9zM9.05 1.3h0.9v0.9h-0.9zM10.05 1.3h0.9v0.9h-0.9zM11.05 1.3h0.9v0.9h-0.9zM12.05 1.3h0.9v0.9h-0.9zM13.05 1.3h1.9v0.9h-1.9zM0.05 2.3h1.4v0.9h-1.4zM1.55 2.3h0.9v0.9h-0.9zM2.55 2.3h0.9v0.9h-0.9zM3.55 2.3h0.9v0.9h-0.9zM4.55 2.3h0.9v0.9h-0.9zM5.55 2.3h0.9v0.9h-0.9zM6.55 2.3h0.9v0.9h-0.9zM7.55 2.3h0.9v0.9h-0.9zM8.55 2.3h0.9v0.9h-0.9zM9.55 2.3h0.9v0.9h-0.9zM10.55 2.3h0.9v0.9h-0.9zM11.55 2.3h0.9v0.9h-0.9zM12.55 2.3h0.9v0.9h-0.9zM13.55 2.3h1.4v0.9h-1.4zM0.05 3.3h1.65v0.9h-1.65zM1.8 3.3h0.9v0.9h-0.9zM2.8 3.3h0.9v0.9h-0.9zM3.8 3.3h0.9v0.9h-0.9zM4.8 3.3h0.9v0.9h-0.9zM5.8 3.3h0.9v0.9h-0.9zM6.8 3.3h0.9v0.9h-0.9zM7.8 3.3h0.9v0.9h-0.9zM8.8 3.3h0.9v0.9h-0.9zM9.8 3.3h0.9v0.9h-0.9zM10.8 3.3h0.9v0.9h-0.9zM11.8 3.3h0.9v0.9h-0.9zM12.8 3.3h2.15v0.9h-2.15zM0.05 4.3h2.15v0.9h-2.15zM2.3 4.3h0.9v0.9h-0.9zM3.3 4.3h0.9v0.9h-0.9zM4.3 4.3h0.9v0.9h-0.9zM5.3 4.3h0.9v0.9h-0.9zM6.3 4.3h0.9v0.9h-0.9zM7.3 4.3h0.9v0.9h-0.9zM8.3 4.3h0.9v0.9h-0.9zM9.3 4.3h0.9v0.9h-0.9zM10.3 4.3h0.9v0.9h-0.9zM11.3 4.3h0.9v0.9h-0.9zM0.05 5.3h1.15v0.9h-1.15zM1.3 5.3h1.15v0.9h-1.15zM2.55 5.3h1.15v0.9h-1.15zM3.8 5.3h6.15v0.9h-6.15zM15.05 1.3h0.9v0.9h-0.9zM15.05 2.3h0.9v0.9h-0.9zM15.05 3.3h0.9v0.9h-0.9zM15.05 4.3h0.9v0.9h-0.9zM12.3 4.3h1.65v0.9h-1.65zM14.05 4.3h0.9v0.9h-0.9zM10.05 5.3h0.9v0.9h-0.9zM11.05 5.3h0.9v0.9h-0.9zM12.05 5.3h0.9v0.9h-0.9zM13.05 5.3h0.9v0.9h-0.9zM14.05 5.3h0.9v0.9h-0.9zM15.05 5.3h0.9v0.9h-0.9zM0.05 0.05h0.9v0.9h-0.9zM1.05 0.05h0.9v0.9h-0.9zM2.05 0.05h0.9v0.9h-0.9zM3.05 0.05h0.9v0.9h-0.9zM4.05 0.05h0.9v0.9h-0.9zM5.05 0.05h0.9v0.9h-0.9zM6.05 0.05h0.9v0.9h-0.9zM7.05 0.05h0.9v0.9h-0.9zM8.05 0.05h0.9v0.9h-0.9zM9.05 0.05h0.9v0.9h-0.9zM10.05 0.05h0.9v0.9h-0.9zM11.05 0.05h0.9v0.9h-0.9zM12.05 0.05h0.9v0.9h-0.9zM13.05 0.05h0.9v0.9h-0.9zM14.05 0.05h0.9v0.9h-0.9zM15.05 0.05h0.9v0.9h-0.9z'],
  full: [22.5, 6.5, 'M0.05 0.05h0.9v0.9h-0.9zM2.05 0.05h0.9v0.9h-0.9zM3.05 0.05h0.9v0.9h-0.9zM4.05 0.05h0.9v0.9h-0.9zM5.05 0.05h0.9v0.9h-0.9zM6.55 0.05h0.9v0.9h-0.9zM7.55 0.05h0.9v0.9h-0.9zM8.55 0.05h0.9v0.9h-0.9zM9.55 0.05h0.9v0.9h-0.9zM11.05 0.05h0.9v0.9h-0.9zM12.05 0.05h0.9v0.9h-0.9zM13.05 0.05h0.9v0.9h-0.9zM14.05 0.05h0.9v0.9h-0.9zM15.3 0.05h0.9v0.9h-0.9zM16.3 0.05h0.9v0.9h-0.9zM17.3 0.05h0.9v0.9h-0.9zM0.05 1.55h0.9v0.9h-0.9zM1.05 1.55h0.9v0.9h-0.9zM2.05 1.55h0.9v0.9h-0.9zM3.05 1.55h0.9v0.9h-0.9zM4.05 1.55h0.9v0.9h-0.9zM5.05 1.55h0.9v0.9h-0.9zM6.05 1.55h0.9v0.9h-0.9zM7.05 1.55h0.9v0.9h-0.9zM8.05 1.55h0.9v0.9h-0.9zM9.05 1.55h0.9v0.9h-0.9zM10.05 1.55h0.9v0.9h-0.9zM11.05 1.55h0.9v0.9h-0.9zM12.05 1.55h0.9v0.9h-0.9zM13.05 1.55h1.9v0.9h-1.9zM15.3 1.55h0.9v0.9h-0.9zM16.3 1.55h0.9v0.9h-0.9zM17.3 1.55h0.9v0.9h-0.9zM18.55 1.55h0.9v0.9h-0.9zM19.55 1.55h0.9v0.9h-0.9zM20.55 1.55h0.9v0.9h-0.9zM21.55 1.55h0.9v0.9h-0.9zM0.05 2.55h1.4v0.9h-1.4zM1.55 2.55h0.9v0.9h-0.9zM2.55 2.55h0.9v0.9h-0.9zM3.55 2.55h0.9v0.9h-0.9zM4.55 2.55h0.9v0.9h-0.9zM5.55 2.55h0.9v0.9h-0.9zM6.55 2.55h0.9v0.9h-0.9zM7.55 2.55h0.9v0.9h-0.9zM8.55 2.55h0.9v0.9h-0.9zM9.55 2.55h0.9v0.9h-0.9zM10.55 2.55h0.9v0.9h-0.9zM11.55 2.55h0.9v0.9h-0.9zM12.55 2.55h0.9v0.9h-0.9zM13.55 2.55h1.4v0.9h-1.4zM15.3 2.55h0.9v0.9h-0.9zM16.3 2.55h0.9v0.9h-0.9zM17.3 2.55h0.9v0.9h-0.9zM18.55 2.55h0.9v0.9h-0.9zM19.55 2.55h0.9v0.9h-0.9zM20.55 2.55h0.9v0.9h-0.9zM0.05 3.55h1.65v0.9h-1.65zM1.8 3.55h0.9v0.9h-0.9zM2.8 3.55h0.9v0.9h-0.9zM3.8 3.55h0.9v0.9h-0.9zM4.8 3.55h0.9v0.9h-0.9zM5.8 3.55h0.9v0.9h-0.9zM6.8 3.55h0.9v0.9h-0.9zM7.8 3.55h0.9v0.9h-0.9zM8.8 3.55h0.9v0.9h-0.9zM9.8 3.55h0.9v0.9h-0.9zM10.8 3.55h0.9v0.9h-0.9zM11.8 3.55h0.9v0.9h-0.9zM12.8 3.55h2.15v0.9h-2.15zM18.55 3.55h0.9v0.9h-0.9zM19.55 3.55h0.9v0.9h-0.9zM20.55 3.55h0.9v0.9h-0.9zM0.05 4.55h2.15v0.9h-2.15zM2.3 4.55h0.9v0.9h-0.9zM3.3 4.55h0.9v0.9h-0.9zM4.3 4.55h0.9v0.9h-0.9zM5.3 4.55h0.9v0.9h-0.9zM6.3 4.55h0.9v0.9h-0.9zM7.3 4.55h0.9v0.9h-0.9zM8.3 4.55h0.9v0.9h-0.9zM9.3 4.55h0.9v0.9h-0.9zM10.3 4.55h0.9v0.9h-0.9zM11.3 4.55h0.9v0.9h-0.9zM12.3 4.55h2.65v0.9h-2.65zM16.3 4.55h0.9v0.9h-0.9zM18.55 4.55h0.9v0.9h-0.9zM19.55 4.55h0.9v0.9h-0.9zM20.55 4.55h0.9v0.9h-0.9zM0.05 5.55h1.15v0.9h-1.15zM1.3 5.55h1.15v0.9h-1.15zM2.55 5.55h1.15v0.9h-1.15zM3.8 5.55h6.15v0.9h-6.15zM10.05 5.55h1.15v0.9h-1.15zM11.3 5.55h1.15v0.9h-1.15zM12.55 5.55h1.15v0.9h-1.15zM13.8 5.55h1.15v0.9h-1.15zM15.3 5.55h0.9v0.9h-0.9zM16.3 5.55h0.9v0.9h-0.9zM17.3 5.55h0.9v0.9h-0.9zM18.55 5.55h1.9v0.9h-1.9zM20.55 5.55h0.9v0.9h-0.9zM21.55 2.55h0.9v1.9h-0.9zM21.55 4.55h0.9v1.9h-0.9z'],
  compact: [18.25, 6.5, 'M0.05 0.05h0.9v0.9h-0.9zM2.05 0.05h0.9v0.9h-0.9zM3.05 0.05h0.9v0.9h-0.9zM4.05 0.05h0.9v0.9h-0.9zM5.05 0.05h0.9v0.9h-0.9zM6.55 0.05h0.9v0.9h-0.9zM7.55 0.05h0.9v0.9h-0.9zM8.55 0.05h0.9v0.9h-0.9zM9.55 0.05h0.9v0.9h-0.9zM11.05 0.05h0.9v0.9h-0.9zM12.05 0.05h0.9v0.9h-0.9zM13.05 0.05h0.9v0.9h-0.9zM14.05 0.05h0.9v0.9h-0.9zM15.3 0.05h0.9v0.9h-0.9zM16.3 0.05h0.9v0.9h-0.9zM17.3 0.05h0.9v0.9h-0.9zM0.05 1.55h0.9v0.9h-0.9zM1.05 1.55h0.9v0.9h-0.9zM2.05 1.55h0.9v0.9h-0.9zM3.05 1.55h0.9v0.9h-0.9zM4.05 1.55h0.9v0.9h-0.9zM5.05 1.55h0.9v0.9h-0.9zM6.05 1.55h0.9v0.9h-0.9zM7.05 1.55h0.9v0.9h-0.9zM8.05 1.55h0.9v0.9h-0.9zM9.05 1.55h0.9v0.9h-0.9zM10.05 1.55h0.9v0.9h-0.9zM11.05 1.55h0.9v0.9h-0.9zM12.05 1.55h0.9v0.9h-0.9zM13.05 1.55h1.9v0.9h-1.9zM15.3 1.55h0.9v0.9h-0.9zM16.3 1.55h0.9v0.9h-0.9zM17.3 1.55h0.9v0.9h-0.9zM0.05 2.55h1.4v0.9h-1.4zM1.55 2.55h0.9v0.9h-0.9zM2.55 2.55h0.9v0.9h-0.9zM3.55 2.55h0.9v0.9h-0.9zM4.55 2.55h0.9v0.9h-0.9zM5.55 2.55h0.9v0.9h-0.9zM6.55 2.55h0.9v0.9h-0.9zM7.55 2.55h0.9v0.9h-0.9zM8.55 2.55h0.9v0.9h-0.9zM9.55 2.55h0.9v0.9h-0.9zM10.55 2.55h0.9v0.9h-0.9zM11.55 2.55h0.9v0.9h-0.9zM12.55 2.55h0.9v0.9h-0.9zM13.55 2.55h1.4v0.9h-1.4zM15.3 2.55h0.9v0.9h-0.9zM16.3 2.55h0.9v0.9h-0.9zM17.3 2.55h0.9v0.9h-0.9zM0.05 3.55h1.65v0.9h-1.65zM1.8 3.55h0.9v0.9h-0.9zM2.8 3.55h0.9v0.9h-0.9zM3.8 3.55h0.9v0.9h-0.9zM4.8 3.55h0.9v0.9h-0.9zM5.8 3.55h0.9v0.9h-0.9zM6.8 3.55h0.9v0.9h-0.9zM7.8 3.55h0.9v0.9h-0.9zM8.8 3.55h0.9v0.9h-0.9zM9.8 3.55h0.9v0.9h-0.9zM10.8 3.55h0.9v0.9h-0.9zM11.8 3.55h0.9v0.9h-0.9zM12.8 3.55h2.15v0.9h-2.15zM0.05 4.55h2.15v0.9h-2.15zM2.3 4.55h0.9v0.9h-0.9zM3.3 4.55h0.9v0.9h-0.9zM4.3 4.55h0.9v0.9h-0.9zM5.3 4.55h0.9v0.9h-0.9zM6.3 4.55h0.9v0.9h-0.9zM7.3 4.55h0.9v0.9h-0.9zM8.3 4.55h0.9v0.9h-0.9zM9.3 4.55h0.9v0.9h-0.9zM10.3 4.55h0.9v0.9h-0.9zM11.3 4.55h0.9v0.9h-0.9zM12.3 4.55h2.65v0.9h-2.65zM16.3 4.55h0.9v0.9h-0.9zM0.05 5.55h1.15v0.9h-1.15zM1.3 5.55h1.15v0.9h-1.15zM2.55 5.55h1.15v0.9h-1.15zM3.8 5.55h6.15v0.9h-6.15zM10.05 5.55h1.15v0.9h-1.15zM11.3 5.55h1.15v0.9h-1.15zM12.55 5.55h1.15v0.9h-1.15zM13.8 5.55h1.15v0.9h-1.15zM15.3 5.55h0.9v0.9h-0.9zM16.3 5.55h0.9v0.9h-0.9zM17.3 5.55h0.9v0.9h-0.9z'],
};

/** A shape's drawing. @param {string} shape */
function board(shape) {
  const [w, h, d] = BOARDS[shape];
  return `<svg class="board" viewBox="-.4 -.4 ${w + 0.8} ${h + 0.8}" role="img" aria-label="${esc(SHAPES[shape])}"><rect x="-.35" y="-.35" width="${w + 0.7}" height="${h + 0.7}" rx=".35"/><path d="${d}"/></svg>`;
}

/** A day, like "Dec 28". @param {number} s  Seconds since 1970. */
function day(s) {
  return new Date(s * 1000).toLocaleDateString('en-US', { timeZone: 'America/Phoenix', month: 'short', day: 'numeric' });
}

const NOTE = { no_good_photo: 'No good photo found', rejected: 'Sketch rejected: not searched again', limit_reached: "Search limit reached: searched another day" };
const REASON = { wrong_mouse: 'Wrong mouse', bad_outline: 'Bad outline', buttons: 'Buttons in the wrong place', other: 'Other' };

/** The Merge form. @param {number} id @param {string} what */
function mergeForm(id, what) {
  return `<form method="post" class="bar-form merge"><input type="hidden" name="action" value="merge"><input type="hidden" name="device" value="${id}"><span class="bar"><span class="tile">⇄</span><span class="grow"><b>Merge with another</b><small>The same ${what} as #</small></span><input name="into" inputmode="numeric" pattern="[0-9]+" placeholder="#" required><button>Merge</button></span></form>`;
}

/** The Delete device bar. @param {any} r */
function deleteDevice(r) {
  return barBtn('delete-device', 'Delete this device', 'Erase everything about it, for tests and mistakes', { device: r.id }, 'danger', `Delete ${r.name} and everything about it? This can't be undone.`);
}

/** A keyboard's card: what users picked, and the shape to use. @param {any} r from keyboardRow() */
function keyboardCard(r) {
  const id = Number(r.id);
  const picks = r.votes.map((v) => `${esc(SHAPES[v.shape] || v.shape)} <b>${Number(v.n)}</b>`).join(' · ') || 'Nobody has picked a shape yet';
  const state = r.shape ? `${SHAPES[r.shape]} (${r.byYou ? 'set by you' : 'votes'})` : r.needs ? 'Users disagree' : 'Waiting for picks';
  return `<article class="card ${r.needs ? 'needs' : ''}">
        <div class="pic">${r.shape ? `${board(r.shape)}<span class="muted">${esc(SHAPES[r.shape])}</span>` : '<span class="none">No shape yet</span>'}</div>
        <div class="info">
          <div class="head"><h2>${esc(r.name)}</h2><span class="tag">#${id} · keyboard</span>${r.needs ? '<span class="pill">Needs a shape</span>' : ''}<span class="pill st">${esc(state)}${r.shape && r.at ? ` · ${day(r.at)}` : ''}</span></div>
          <pre class="ids">${esc(r.ids || '')}</pre>
          <p><b>${r.users}</b> ${r.users === 1 ? 'user' : 'users'} · <b>${Number(r.new7)}</b> new this week</p>
          <p class="clicks">${picks}</p>
          <div class="bars">
            ${Object.keys(SHAPES).sort((a, b) => ORDER.indexOf(a) - ORDER.indexOf(b)).map((s) => barBtn('layout', SHAPES[s], r.byYou && r.shape === s ? 'Set by you' : 'Use for everyone right away', { device: id, shape: s }, r.shape === s ? 'primary' : '')).join('')}
            ${r.byYou ? barBtn('layout', 'Back to votes', 'Use what users pick instead', { device: id, shape: 'votes' }) : ''}
            ${mergeForm(id, 'keyboard')}
            ${deleteDevice(r)}
          </div>
        </div>
      </article>`;
}

/** The page. */
function page(every, who, done, view = { tab: 'all', kind: 'all' }) {
  const ofKind = every.filter((r) => view.kind === 'all' || r.kind === view.kind);
  const rows = ofKind.filter((r) => view.tab === 'all' || category(r) === view.tab);
  if (['approved', 'rejected'].includes(view.tab)) rows.sort((a, b) => b.at - a.at);
  const to = (tab, kind) => `/?tab=${tab}&amp;kind=${kind}`;
  // The light: anything to do, of any kind.
  const tabs = TABS.map(([id, name]) => {
    const n = id === 'all' ? ofKind.length : ofKind.filter((r) => category(r) === id).length;
    const lit = ['pending', 'flagged'].includes(id) && every.some((r) => category(r) === id);
    return `<a class="tab ${lit ? 'lit' : ''}" href="${to(id, view.kind)}"${view.tab === id ? ' aria-current="page"' : ''}>${['pending', 'flagged'].includes(id) ? `<i class="light" title="${lit ? 'Something to review' : 'Nothing to review'}"></i>` : ''}${esc(name)}<b>${n}</b></a>`;
  }).join('');
  const kinds = KINDS.map(([id, name]) => {
    const n = every.filter((r) => (id === 'all' || r.kind === id) && (view.tab === 'all' || category(r) === view.tab)).length;
    return `<a class="kind" href="${to(view.tab, id)}"${view.kind === id ? ' aria-current="page"' : ''}>${esc(name)} <b>${n}</b></a>`;
  }).join('');
  const about = (TABS.find(([id]) => id === view.tab) || TABS[0])[2];
  const status = (r) =>
    !r.status ? 'No sketch'
      : r.status === 'draft' ? `Draft (${r.good} of ${VOTES_TO_APPROVE})`
        : r.status === 'flagged' ? `Flagged${r.reasons ? ` (${String(r.reasons).split(', ').map((x) => REASON[x] || x).join(', ')})` : ''}`
          : `Approved${r.approved_by === 'reviewer' ? ' (by you)' : ' (votes)'}`;
  const cards = rows
    .map((r) => {
      if (r.kind === 'keyboard') return keyboardCard(r);
      // A rejected device still shows what was rejected.
      const shown = Number(r.sketch) || (category(r) === 'rejected' && Number(r.old_sketch)) || 0;
      const can = [r.can_dpi && 'DPI', r.can_buttons && 'buttons', r.can_macros && 'macros'].filter(Boolean).join(', ') || 'standard buttons only';
      return `<article class="card ${r.needs ? 'needs' : ''} s-${esc(r.status || 'none')}">
        <div class="pic ${r.sketch ? '' : 'old'}">${shown ? `<img src="/sketch/${shown}.svg" alt="${r.sketch ? 'Sketch' : 'The rejected sketch'}">${r.sketch ? '' : '<span class="muted">Rejected</span>'}` : '<span class="none">No sketch</span>'}</div>
        <div class="info">
          <div class="head"><h2>${esc(r.name)}</h2><span class="tag">#${Number(r.id)} · ${esc(r.kind)}</span>${r.needs ? '<span class="pill">Needs a sketch</span>' : ''}${r.notes ? String(r.notes).split(',').map((n) => `<span class="pill">${esc(NOTE[n] || n)}</span>`).join('') : ''}<span class="pill st">${esc(status(r))}${r.at && ['approved', 'rejected'].includes(category(r)) ? ` · ${day(r.at)}` : ''}</span></div>
          <pre class="ids">${esc(r.ids || '')}</pre>
          <p><b>${r.users}</b> ${r.users === 1 ? 'user' : 'users'} · <b>${Number(r.new7)}</b> new this week · FreeTheInput can change: ${esc(can)}</p>
          <p class="clicks">Looks good <b>${Number(r.a_good)}</b> · Something's wrong <b>${Number(r.a_wrong)}</b> · Not now <b>${Number(r.a_notnow)}</b> · Saw it, didn't answer <b>${Number(r.a_shown)}</b> · Never saw it <b>${Number(r.a_none)}</b></p>
          <div class="bars">
            ${r.sketch && r.status !== 'approved' ? barBtn('approve', 'Approve', 'Live for everyone right away', { sketch: r.sketch }, 'primary') : ''}
            <form method="post" enctype="multipart/form-data" class="bar-form"><input type="hidden" name="action" value="replace"><input type="hidden" name="device" value="${Number(r.id)}"><label class="bar"><span class="tile">↻</span><span class="grow"><b>Replace</b><small>Upload a corrected SVG: live right away</small></span><input type="file" name="svg" accept=".svg,image/svg+xml" required onchange="this.form.submit()"></label></form>
            ${r.sketch ? barBtn('reject', 'Reject', 'Remove it and never sketch this mouse again', { sketch: r.sketch }, 'danger') : ''}
            ${(r.sketch && r.status !== 'approved') || r.notes ? barBtn('sketch-again', 'Sketch again', 'Drop this one; FreeTheInput makes a new one', { device: r.id }) : ''}
            ${mergeForm(Number(r.id), 'mouse')}
            ${shown ? barBtn('delete-sketch', 'Delete this sketch', 'Erase it and its votes for good', { sketch: shown }, 'danger', `Delete this sketch of ${r.name} for good? This can't be undone.`) : ''}
            ${deleteDevice(r)}
            ${r.sketch ? `<a class="bar" href="/sketch/${Number(r.sketch)}.svg?download"><span class="tile">↓</span><span class="grow"><b>Download SVG</b><small>To check or trace over</small></span></a>` : ''}
          </div>
        </div>
      </article>`;
    })
    .join('');
  const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${pending(every) ? `(${pending(every)}) ` : ''}FTI device review</title><style>
:root{--bg:#0D0F14;--panel:#141821;--inset:#0F131B;--line:#232A38;--text:#E7EAF0;--muted:#8A93A6;--accent:#C6F432;--danger:#FF5C7A}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--text);font:14px/1.45 system-ui,-apple-system,Segoe UI,sans-serif}
header{display:flex;flex-wrap:wrap;gap:12px;align-items:center;justify-content:space-between;padding:20px 28px;border-bottom:1px solid var(--line)}
h1{margin:0;font-size:24px}.tools{display:flex;flex-wrap:wrap;gap:8px}main{padding:20px 28px;display:flex;flex-direction:column;gap:14px;max-width:1200px}
.card{display:grid;grid-template-columns:200px 1fr;gap:18px;background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:16px}
.card.needs,.card.s-flagged{border-color:#6b5a1a}.pic{background:var(--inset);border-radius:10px;display:flex;align-items:center;justify-content:center;min-height:180px}
.pic img{max-width:100%;max-height:220px}.none{color:var(--muted)}.pic{flex-direction:column;gap:8px;padding:10px}.pic.old img{opacity:.45}
.board{width:100%;display:block}.board rect{fill:#0B0E14;stroke:#2B3447;stroke-width:.08}.board path{fill:#2B3447}.pic .board path{fill:#5B6780}
.tile:has(.board){width:58px;padding:4px}.tile .board path{fill:var(--accent)}.bar.primary .tile .board path{fill:#0d0f14}.bar.primary .tile .board rect{fill:none;stroke:#0d0f14}
nav{padding:16px 28px 0;max-width:1200px}.tabs,.kinds{display:flex;flex-wrap:wrap;gap:8px}.kinds{margin-top:10px}nav p{margin:12px 0 0}
.tab,.kind{display:inline-flex;align-items:center;gap:8px;color:var(--text);text-decoration:none;border:1px solid var(--line);background:var(--inset)}
.tab{min-height:46px;padding:0 14px;border-radius:12px;font-weight:600}.tab b,.kind b{color:var(--muted);font-weight:600}.kind{min-height:34px;padding:0 12px;border-radius:99px;font-size:13px}
.tab:hover,.kind:hover{border-color:#3a4356}.tab[aria-current],.kind[aria-current]{border-color:var(--accent);background:#1B2130}
.light{width:10px;height:10px;border-radius:50%;background:#2B3447}.lit .light{background:var(--accent);box-shadow:0 0 0 3px rgba(198,244,50,.18),0 0 12px var(--accent);animation:glow 1.8s ease-in-out infinite}.lit b{color:var(--accent)}
@keyframes glow{50%{box-shadow:0 0 0 5px rgba(198,244,50,.08),0 0 20px var(--accent)}}@media(prefers-reduced-motion:reduce){.lit .light{animation:none}}
.empty{color:var(--muted);border:1px dashed var(--line);border-radius:14px;padding:40px;text-align:center}h2{margin:0;font-size:17px}.head{display:flex;flex-wrap:wrap;gap:8px;align-items:center}
.tag{color:var(--muted);font-size:12px}.pill{border:1px solid #6b5a1a;color:#ffd36b;border-radius:99px;padding:1px 9px;font-size:12px}.pill.st{border-color:var(--line);color:var(--text)}
.ids{margin:6px 0;color:var(--muted);font:12px ui-monospace,monospace;white-space:pre-wrap}p{margin:4px 0}.clicks{color:var(--muted)}.clicks b{color:var(--text)}
.bars{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:8px;margin-top:10px}form{margin:0}
.bar{display:flex;align-items:center;gap:10px;width:100%;min-height:50px;padding:7px 12px;border-radius:12px;border:1px solid var(--line);background:var(--inset);color:var(--text);text-align:left;text-decoration:none;font:inherit;cursor:pointer}
.bar:hover{border-color:#3a4356}.tile{width:34px;height:34px;border-radius:9px;background:#1B2130;color:var(--accent);display:flex;align-items:center;justify-content:center;font-weight:700;flex-shrink:0}
.grow{display:flex;flex-direction:column;flex:1}.grow small{color:var(--muted)}.bar.primary{border-color:var(--accent)}.bar.primary .tile{background:var(--accent);color:#0d0f14}
.bar.danger .tile{color:var(--danger);background:#2A1218}.bar.danger b{color:var(--danger)}.bar input[type=file]{display:none}
.merge input{width:54px;background:var(--bg);border:1px solid var(--line);color:var(--text);border-radius:8px;padding:6px}.merge button{background:#1B2130;border:1px solid var(--line);color:var(--text);border-radius:8px;padding:6px 10px;cursor:pointer}
.done{background:#1B2130;border:1px solid var(--accent);border-radius:10px;padding:8px 12px}.muted{color:var(--muted)}
@media(max-width:700px){.card{grid-template-columns:1fr}}
</style></head><body>
<header><div><h1>Device review</h1><span class="muted">${every.length} ${every.length === 1 ? 'device' : 'devices'} · signed in as ${esc(who)}</span></div>
<div class="tools">${barBtn('test-alert', 'Send test alert', 'Post the pending count to Discord now', {})}<a class="bar" style="width:auto" href="/export.zip"><span class="tile">↓</span><span class="grow"><b>Export approved</b><small>All approved sketches as SVGs, to add to the repo</small></span></a></div></header>
<nav aria-label="Categories"><div class="tabs">${tabs}</div><div class="kinds" aria-label="Kind of device">${kinds}</div><p class="muted">${esc(about)}</p></nav>
<main>${done ? `<div class="done">${esc(done)}</div>` : ''}${cards || `<p class="empty">${every.length ? 'Nothing here right now.' : 'No devices yet.'}</p>`}</main><script>document.addEventListener('submit',function(e){var q=e.target.getAttribute('data-ask');if(q&&!confirm(q))e.preventDefault()})</script></body></html>`;
  return new Response(html, {
    headers: { 'content-type': 'text/html; charset=utf-8', 'content-security-policy': "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'", 'cache-control': 'no-store' },
  });
}
