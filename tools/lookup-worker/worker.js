// FreeTheInput's lookup service ("fti-lookup", a Cloudflare Worker on the
// free plan, with the D1 database "fti-sketches" as DB). FreeTheInput asks
// it about a mouse it has no drawing of; sketches reach everyone only after
// 3 users vote "Looks good" or Toucantation approves them on the private
// review page (tools/review-worker). See README.md here.
//
//   POST /device  {install, name, usb, can}   logs the device for this user;
//                 answers with its sketch (approved or draft) and status
//   POST /answer  {install, device, answer, sketch?, svg?, reason?}
//                 the user's answer to the prompt: shown / good / wrong / not_now
//   POST /layout  {install, device, shape}  the shape a user says their
//                 keyboard has; /device answers with the agreed one
//   GET  /photos?name=…   top-down photos to trace (Brave image search; the
//                 key stays here), until someone's FreeTheInput has drawn it
//   POST /note    {install, name, note: 'no_good_photo'}  none of the photos
//                 was good enough, so the mouse isn't searched for again
//
// Search results are never stored (Brave's terms allow only brief keeping):
// they go straight to the app, which keeps them in memory while it traces.
// Only our own notes are kept (search_notes: no good photo, rejected, the
// day's searches ran out).
//
// Stored: device names, USB IDs, what FreeTheInput can change on them,
// answers, sketches, search notes and FreeTheInput's random install ID.
// Nothing else about the user. Addresses only count requests: a salted
// hash that changes every day, deleted the day after.
//
// Bindings: D1 database DB; secrets BRAVE_API_KEY and IP_SALT.

/** Requests one address may make a day, and new searches in all (the free search plan). */
const PER_IP_DAY = { device: 200, answer: 100, photos: 20, note: 50, layout: 50 };
const ALL_PHOTOS_DAY = 30;
const MAX_SVG = 64 * 1024;
/** "Looks good" votes from different users that approve a draft. */
const VOTES_TO_APPROVE = 3;
/** "Something's wrong" from different users that take an approved sketch down. */
const FLAGS_TO_REMOVE = 3;
/** The shapes a keyboard can have (ui/js/keyboard-layout.js SHAPES), and users who must agree. */
const SHAPES = ['full', 'compact', '75', '65', '60'];
const VOTES_FOR_LAYOUT = 3;
const REASONS = new Set(['wrong_mouse', 'bad_outline', 'buttons', 'other']);

export default {
  /** @param {Request} req @param {{DB: D1Database, BRAVE_API_KEY?: string, IP_SALT?: string}} env */
  async fetch(req, env) {
    try {
      const url = new URL(req.url);
      const ip = req.headers.get('CF-Connecting-IP') || 'unknown';
      if (req.method === 'POST' && url.pathname === '/device') return await device(env, await body(req), ip);
      if (req.method === 'POST' && url.pathname === '/answer') return await answer(env, await body(req), ip);
      if (req.method === 'POST' && url.pathname === '/layout') return await layout(env, await body(req), ip);
      if (req.method === 'GET' && url.pathname === '/photos') return await photos(env, url, ip);
      if (req.method === 'POST' && url.pathname === '/note') return await note(env, await body(req), ip);
      if (url.pathname === '/') return json({ service: 'FreeTheInput lookup', ok: true });
      return json({ error: 'Not found' }, 404);
    } catch (err) {
      return json({ error: String(err && err.message ? err.message : err) }, 500);
    }
  },
};

/** @param {unknown} data @param {number} [status] */
function json(data, status = 200) {
  return new Response(JSON.stringify(data), { status, headers: { 'content-type': 'application/json', 'cache-control': 'no-store' } });
}

/** @param {Request} req */
async function body(req) {
  const text = await req.text();
  if (text.length > MAX_SVG + 4096) throw new Error('Too big');
  try {
    return JSON.parse(text) || {};
  } catch {
    return {};
  }
}

const now = () => Math.floor(Date.now() / 1000);
const today = () => new Date().toISOString().slice(0, 10);

/**
 * A mouse's name as a key: lower case, letters and digits joined by dashes,
 * without words that don't tell mice apart.
 * @param {unknown} name
 */
function slug(name) {
  const noise = new Set(['gaming', 'mouse', 'wireless', 'wired', 'usb', 'receiver', 'with', 'w', 'the', 'edition', 'optical']);
  const words = String(name || '').toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, ' ').split(' ').filter((x) => x && !noise.has(x));
  return words.join('-').slice(0, 80);
}

/** Whether a name says which mouse it is (not "USB Optical Mouse"). @param {string} s */
function specific(s) {
  const words = s.split('-').filter(Boolean);
  return words.length >= 2 || words.some((x) => /\d/.test(x) && /[a-z]/.test(x));
}

/** A USB ID as vvvv:pppp, or ''. @param {unknown} u */
function usbId(u) {
  const m = /^([0-9a-f]{4}):([0-9a-f]{4})$/i.exec(String(u || '').trim());
  return m ? `${m[1]}:${m[2]}`.toLowerCase() : '';
}

/** FreeTheInput's random install ID, checked. @param {unknown} s */
function installId(s) {
  const v = String(s || '');
  return /^[a-z0-9-]{16,64}$/.test(v) ? v : '';
}

/**
 * Whether a drawing is a plain FreeTheInput drawing: the same rules as the
 * app's own check (model.rs is_safe_drawing), and its parts are there.
 * @param {unknown} svg
 */
function safeDrawing(svg) {
  if (typeof svg !== 'string' || svg.length > MAX_SVG) return false;
  const lower = svg.toLowerCase();
  if (!lower.startsWith('<svg') || !lower.trimEnd().endsWith('</svg>')) return false;
  if (['<script', '<image', '<foreignobject', 'href', 'url(', '<!', 'javascript:'].some((b) => lower.includes(b))) return false;
  if (lower.split(/\s+/).some((w) => w.startsWith('on') && w.includes('='))) return false;
  return lower.includes('id="device"') && lower.includes('id="body"');
}

/** @param {string} s */
async function hash(s) {
  const d = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s));
  return [...new Uint8Array(d)].slice(0, 12).map((b) => b.toString(16).padStart(2, '0')).join('');
}

/**
 * Counts a request; false once over the day's limit. Per address, the
 * address is hashed with a secret salt and the day, so it can't be linked
 * across days; earlier days' rows are deleted now and then.
 * @param {{DB: D1Database, IP_SALT?: string}} env @param {string} kind @param {string} ip @param {number} limit
 */
async function allowed(env, kind, ip, limit) {
  const day = today();
  const who = ip === 'all' ? 'all' : await hash(`${day}|${env.IP_SALT || 'fti'}|${ip}`);
  const row = await env.DB.prepare(
    'INSERT INTO rate_limits (bucket, day, n) VALUES (?1, ?2, 1) ON CONFLICT (bucket, day) DO UPDATE SET n = n + 1 RETURNING n',
  ).bind(`${kind}:${who}`, day).first();
  if (Math.random() < 0.02) await env.DB.prepare('DELETE FROM rate_limits WHERE day < ?1').bind(day).run();
  return Number(row && row.n) <= limit;
}

/**
 * The device known by this USB ID and name, made if it's new. Matched on
 * both: a USB ID alone isn't proof (a receiver can share one between
 * mice); a name alone isn't either. Toucantation merges look-alikes.
 * @param {{DB: D1Database}} env @param {{name: string, usb: string, kind: string, can: {dpi?: boolean, buttons?: boolean, macros?: boolean}}} d
 */
async function deviceFor(env, d) {
  const key = slug(d.name);
  const found = await env.DB.prepare('SELECT device_id FROM device_ids WHERE usb_id = ?1 AND name_slug = ?2').bind(d.usb, key).first();
  if (found) return Number(found.device_id);
  const made = await env.DB.prepare(
    'INSERT INTO devices (kind, name, first_seen, can_dpi, can_buttons, can_macros) VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING id',
  ).bind(d.kind, d.name, now(), d.can.dpi ? 1 : 0, d.can.buttons ? 1 : 0, d.can.macros ? 1 : 0).first();
  const id = Number(made && made.id);
  // Two at once: the first saved wins; an unused extra row is removed.
  await env.DB.prepare('INSERT OR IGNORE INTO device_ids (usb_id, name_slug, device_id) VALUES (?1, ?2, ?3)').bind(d.usb, key, id).run();
  const row = await env.DB.prepare('SELECT device_id FROM device_ids WHERE usb_id = ?1 AND name_slug = ?2').bind(d.usb, key).first();
  const winner = Number(row && row.device_id);
  if (winner !== id) await env.DB.prepare('DELETE FROM devices WHERE id = ?1').bind(id).run();
  return winner;
}

/** Whether a device's sketch was rejected on the review page (and it wasn't asked for again). @param {{DB: D1Database}} env @param {number} deviceId */
async function rejected(env, deviceId) {
  return !!(await env.DB.prepare("SELECT 1 FROM search_notes WHERE note = 'rejected' AND name_slug IN (SELECT name_slug FROM device_ids WHERE device_id = ?1)").bind(deviceId).first());
}

/**
 * What the app needs about a device: its current sketch and this user's answer.
 * @param {{DB: D1Database}} env @param {number} deviceId @param {string} install
 */
async function state(env, deviceId, install) {
  const s = await env.DB.prepare(
    `SELECT id, status, svg, approved_by,
            (SELECT COUNT(*) FROM votes v WHERE v.sketch_id = s.id AND v.vote = 'good') AS good
       FROM sketches s WHERE device_id = ?1 AND status <> 'retired'`,
  ).bind(deviceId).first();
  const mine = await env.DB.prepare('SELECT answer FROM sightings WHERE device_id = ?1 AND install_id = ?2').bind(deviceId, install).first();
  const myVote = s ? await env.DB.prepare('SELECT vote FROM votes WHERE sketch_id = ?1 AND install_id = ?2').bind(s.id, install).first() : null;
  return {
    device: deviceId,
    answer: mine ? mine.answer : 'none',
    // A flagged sketch isn't offered (the general picture is used).
    sketch: s
      ? { id: Number(s.id), status: s.status, votes: Number(s.good), needed: VOTES_TO_APPROVE, approvedBy: s.approved_by || null, myVote: myVote ? myVote.vote : null, svg: s.status === 'flagged' ? null : s.svg }
      : null,
  };
}

/** POST /device: logs the device for this user; its state. */
async function device(env, b, ip) {
  const install = installId(b.install);
  const name = String(b.name || '').trim().slice(0, 100);
  if (!install || !name) return json({ error: 'install and name needed' }, 400);
  if (!(await allowed(env, 'device', ip, PER_IP_DAY.device))) return json({ error: 'Too many requests today' }, 429);
  const can = b.can && typeof b.can === 'object' ? b.can : {};
  const id = await deviceFor(env, { name, usb: usbId(b.usb), kind: b.kind === 'keyboard' || b.kind === 'controller' ? b.kind : 'mouse', can });
  // Logged as soon as it's connected, whatever the user does next.
  await env.DB.prepare('INSERT OR IGNORE INTO sightings (device_id, install_id, first_seen) VALUES (?1, ?2, ?3)').bind(id, install, now()).run();
  if (b.kind === 'keyboard') return json({ device: id, answer: 'none', sketch: null, layout: await layoutOf(env, id) });
  return json({ ...(await state(env, id, install)), searchable: specific(slug(name)), note: (await rejected(env, id)) ? 'rejected' : '' });
}

/**
 * A keyboard's shape: the one Toucantation set, or the one most users
 * picked if at least 3 did and no other has as many; '' otherwise.
 * @param {{DB: D1Database}} env @param {number} deviceId
 */
async function layoutOf(env, deviceId) {
  const set = await env.DB.prepare('SELECT shape FROM keyboard_layouts WHERE device_id = ?1').bind(deviceId).first();
  if (set) return String(set.shape);
  const { results } = await env.DB.prepare('SELECT shape, COUNT(*) AS n FROM layout_votes WHERE device_id = ?1 GROUP BY shape ORDER BY n DESC LIMIT 2').bind(deviceId).all();
  const [top, next] = results || [];
  return top && Number(top.n) >= VOTES_FOR_LAYOUT && !(next && Number(next.n) === Number(top.n)) ? String(top.shape) : '';
}

/** POST /layout: a user's keyboard's shape (a later pick replaces theirs). */
async function layout(env, b, ip) {
  const install = installId(b.install);
  const deviceId = Number(b.device);
  const shape = String(b.shape || '');
  if (!install || !Number.isInteger(deviceId) || !SHAPES.includes(shape)) return json({ error: 'install, device and shape needed' }, 400);
  if (!(await allowed(env, 'layout', ip, PER_IP_DAY.layout))) return json({ error: 'Too many requests today' }, 429);
  const known = await env.DB.prepare("SELECT id FROM devices WHERE id = ?1 AND kind = 'keyboard'").bind(deviceId).first();
  if (!known) return json({ error: 'Unknown keyboard' }, 404);
  await env.DB.prepare(
    `INSERT INTO layout_votes (device_id, install_id, shape, created_at) VALUES (?1, ?2, ?3, ?4)
     ON CONFLICT (device_id, install_id) DO UPDATE SET shape = excluded.shape, created_at = excluded.created_at`,
  ).bind(deviceId, install, shape, now()).run();
  return json({ device: deviceId, layout: await layoutOf(env, deviceId) });
}

/**
 * After a vote: a "Something's wrong" stops a draft, 3 different "Looks
 * good" approve it, 3 "Something's wrong" take an approved one down. In
 * this order, in one batch, so a flag wins over a third vote with it.
 * @param {{DB: D1Database}} env @param {number} sketchId
 */
function settle(env, sketchId) {
  return env.DB.batch([
    env.DB.prepare(
      `UPDATE sketches SET status = 'flagged'
        WHERE id = ?1 AND status = 'draft'
          AND EXISTS (SELECT 1 FROM votes WHERE sketch_id = ?1 AND vote = 'wrong')`,
    ).bind(sketchId),
    env.DB.prepare(
      `UPDATE sketches SET status = 'approved', approved_by = 'votes'
        WHERE id = ?1 AND status = 'draft'
          AND (SELECT COUNT(*) FROM votes WHERE sketch_id = ?1 AND vote = 'good') >= ?2`,
    ).bind(sketchId, VOTES_TO_APPROVE),
    env.DB.prepare(
      `UPDATE sketches SET status = 'flagged'
        WHERE id = ?1 AND status = 'approved'
          AND (SELECT COUNT(*) FROM votes WHERE sketch_id = ?1 AND vote = 'wrong') >= ?2`,
    ).bind(sketchId, FLAGS_TO_REMOVE),
  ]);
}

/**
 * Saves a sketch this user's FreeTheInput made as the device's current one
 * (a draft, or flagged when they said something's wrong). Null if the
 * device already has one: the first saved wins.
 * @param {{DB: D1Database}} env @param {number} deviceId @param {string} svg @param {'draft'|'flagged'} status
 */
async function newSketch(env, deviceId, svg, status) {
  try {
    const row = await env.DB.prepare(
      'INSERT INTO sketches (device_id, svg, status, created_at) VALUES (?1, ?2, ?3, ?4) RETURNING id',
    ).bind(deviceId, svg, status, now()).first();
    return row ? Number(row.id) : null;
  } catch {
    // one_current_sketch: someone else's was saved first.
    return null;
  }
}

/** POST /answer: the user's answer to the prompt. */
async function answer(env, b, ip) {
  const install = installId(b.install);
  const deviceId = Number(b.device);
  const kind = String(b.answer || '');
  if (!install || !Number.isInteger(deviceId) || !['shown', 'good', 'wrong', 'not_now'].includes(kind)) return json({ error: 'install, device and answer needed' }, 400);
  if (!(await allowed(env, 'answer', ip, PER_IP_DAY.answer))) return json({ error: 'Too many requests today' }, 429);
  const known = await env.DB.prepare('SELECT id FROM devices WHERE id = ?1').bind(deviceId).first();
  if (!known) return json({ error: 'Unknown device' }, 404);
  await env.DB.prepare('INSERT OR IGNORE INTO sightings (device_id, install_id, first_seen) VALUES (?1, ?2, ?3)').bind(deviceId, install, now()).run();
  const setAnswer = (/** @type {string} */ a, /** @type {string[]} */ over) =>
    env.DB.prepare(`UPDATE sightings SET answer = ?3 WHERE device_id = ?1 AND install_id = ?2 AND answer IN (${over.map((x) => `'${x}'`).join(',')})`).bind(deviceId, install, a).run();

  if (kind === 'shown') {
    await setAnswer('shown', ['none']);
    return json(await state(env, deviceId, install));
  }
  if (kind === 'not_now') {
    // Not a vote, and not a "something's wrong".
    await setAnswer('not_now', ['none', 'shown']);
    return json(await state(env, deviceId, install));
  }

  const current = await env.DB.prepare("SELECT id, status FROM sketches WHERE device_id = ?1 AND status <> 'retired'").bind(deviceId).first();
  let sketchId = current ? Number(current.id) : null;
  const saw = b.sketch === undefined || b.sketch === null ? null : Number(b.sketch);
  if (saw !== sketchId) {
    // The sketch they saw was replaced, or (answering about one their own
    // FreeTheInput just made) someone else's was saved first: ask them
    // about the current one instead. Never a vote for one they didn't see.
    return json({ ...(await state(env, deviceId, install)), conflict: true });
  }
  if (!sketchId) {
    // The first answer about a sketch this user's FreeTheInput just made:
    // it becomes the shared one (a draft with their vote, or flagged).
    if (!safeDrawing(b.svg)) return json({ error: 'Not a drawing FreeTheInput made' }, 400);
    // One kept on a PC from before its sketch was rejected isn't taken.
    if (await rejected(env, deviceId)) return json(await state(env, deviceId, install));
    sketchId = await newSketch(env, deviceId, b.svg, kind === 'good' ? 'draft' : 'flagged');
    if (!sketchId) return json({ ...(await state(env, deviceId, install)), conflict: true });
  } else if (current && current.status === 'flagged' && kind === 'good') {
    // Stopped for review: no more votes.
    await setAnswer('good', ['none', 'shown', 'not_now']);
    return json(await state(env, deviceId, install));
  } else if (current && current.status === 'approved' && kind === 'good') {
    // Already approved: nothing to vote on.
    await setAnswer('good', ['none', 'shown', 'not_now']);
    return json(await state(env, deviceId, install));
  }
  const reason = REASONS.has(String(b.reason)) ? String(b.reason) : null;
  // One vote per user per sketch (a later answer replaces theirs).
  await env.DB.prepare(
    `INSERT INTO votes (sketch_id, install_id, vote, reason, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
     ON CONFLICT (sketch_id, install_id) DO UPDATE SET vote = excluded.vote, reason = excluded.reason`,
  ).bind(sketchId, install, kind, kind === 'wrong' ? reason : null, now()).run();
  await settle(env, sketchId);
  await setAnswer(kind, ['none', 'shown', 'not_now', 'good', 'wrong']);
  return json(await state(env, deviceId, install));
}

/**
 * Saves one of our notes about searching for this name (never a search
 * result). @param {{DB: D1Database}} env @param {string} key @param {'no_good_photo'|'rejected'|'limit_reached'} note
 */
function setNote(env, key, note) {
  return env.DB.prepare(
    `INSERT INTO search_notes (name_slug, note, updated_at) VALUES (?1, ?2, ?3)
     ON CONFLICT (name_slug) DO UPDATE SET note = excluded.note, updated_at = excluded.updated_at`,
  ).bind(key, note, now()).run();
}

/**
 * GET /photos?name=…: photos to trace (Brave's copy first, the original as
 * a spare), searched for now and passed on, never stored. A name with a
 * note of no good photo, or a rejected sketch, isn't searched again; when
 * the day's 30 searches have run out the mouse goes on the review list.
 */
async function photos(env, url, ip) {
  const name = String(url.searchParams.get('name') || '').slice(0, 100);
  const key = slug(name);
  if (!specific(key)) return json({ photos: [], note: 'name too general' });
  const row = await env.DB.prepare('SELECT note FROM search_notes WHERE name_slug = ?1').bind(key).first();
  if (row && row.note !== 'limit_reached') return json({ photos: [], note: row.note });
  if (!env.BRAVE_API_KEY) return json({ photos: [], note: 'no search key' });
  if (!(await allowed(env, 'photos', ip, PER_IP_DAY.photos))) return json({ error: 'Too many searches today' }, 429);
  if (!(await allowed(env, 'photos-all', 'all', ALL_PHOTOS_DAY))) {
    // Searched again on a later day (the app checks daily); Toucantation
    // sees it on the review list meanwhile.
    await setNote(env, key, 'limit_reached');
    return json({ photos: [], note: 'limit_reached' });
  }
  const q = new URL('https://api.search.brave.com/res/v1/images/search');
  q.searchParams.set('q', `${name} mouse top view`);
  q.searchParams.set('count', '20');
  q.searchParams.set('safesearch', 'strict');
  const r = await fetch(q, { headers: { Accept: 'application/json', 'X-Subscription-Token': env.BRAVE_API_KEY } });
  if (!r.ok) return json({ error: `Search failed (${r.status})` }, 502);
  const data = /** @type {{results?: {thumbnail?: {src?: string}, properties?: {url?: string}}[]}} */ (await r.json());
  const list = (data.results || [])
    .map((x) => [x.thumbnail && x.thumbnail.src, x.properties && x.properties.url].filter((u) => typeof u === 'string' && /^https:\/\//.test(u)))
    .filter((p) => p.length)
    .slice(0, 12)
    .map((p) => /** @type {string[]} */ (p));
  if (list.length) await env.DB.prepare('DELETE FROM search_notes WHERE name_slug = ?1').bind(key).run();
  else await setNote(env, key, 'no_good_photo');
  return json({ photos: list });
}

/** POST /note: the app found none of the photos good enough to sketch. */
async function note(env, b, ip) {
  const install = installId(b.install);
  const key = slug(String(b.name || '').slice(0, 100));
  if (!install || !specific(key) || b.note !== 'no_good_photo') return json({ error: 'install, name and note needed' }, 400);
  if (!(await allowed(env, 'note', ip, PER_IP_DAY.note))) return json({ error: 'Too many requests today' }, 429);
  await setNote(env, key, 'no_good_photo');
  return json({ ok: true });
}
