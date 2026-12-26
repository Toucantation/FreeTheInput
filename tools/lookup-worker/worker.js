// FreeTheInput's lookup service: a Cloudflare Worker (free plan) that lets
// FreeTheInput draw a mouse it has no drawing of, with nothing for the user
// to do. See README.md here for setting it up.
//
//   GET  /outline?name=…        a drawing someone's FreeTheInput already made
//   GET  /photos?name=…         addresses of top-down photos to trace (Brave
//                               image search; the key stays here)
//   POST /outline {name, svg, photo}   share a drawing FreeTheInput made
//   POST /report  {name}        "This isn't my mouse": 3 reports take it down
//                               and the photo it came from isn't offered again
//
// Only names and drawings are stored: no photos, nothing about the user (IP
// addresses are only hashed, for a day, to limit how often each one asks).
//
// Bindings (wrangler.toml): KV namespace FTI; secret BRAVE_API_KEY.

/** Searches anyone may make a day, and all together (the free search plan). */
const PER_IP_DAY = { photos: 20, outline: 30, report: 20 };
const ALL_PHOTOS_DAY = 30;
/** How long search results are kept, so a mouse is only searched once. */
const PHOTOS_TTL = 60 * 60 * 24 * 30;
const MAX_SVG = 64 * 1024;

export default {
  /** @param {Request} req @param {{FTI: KVNamespace, BRAVE_API_KEY: string}} env */
  async fetch(req, env) {
    try {
      const url = new URL(req.url);
      const ip = req.headers.get('CF-Connecting-IP') || 'unknown';
      if (req.method === 'GET' && url.pathname === '/outline') return await getOutline(env, url);
      if (req.method === 'GET' && url.pathname === '/photos') return await getPhotos(env, url, ip);
      if (req.method === 'POST' && url.pathname === '/outline') return await putOutline(env, req, ip);
      if (req.method === 'POST' && url.pathname === '/report') return await report(env, req, ip);
      if (url.pathname === '/') return json({ service: 'FreeTheInput lookup', ok: true });
      return json({ error: 'Not found' }, 404);
    } catch (err) {
      return json({ error: String(err && err.message ? err.message : err) }, 500);
    }
  },
};

/** @param {unknown} body @param {number} [status] */
function json(body, status = 200) {
  return new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json', 'cache-control': 'no-store' } });
}

/**
 * A mouse's name as a key: lower case, letters and digits joined by dashes,
 * without words that don't tell mice apart.
 * @param {string | null} name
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

/** A day-long counter per caller; false once over the limit. */
async function allowed(env, kind, who, limit) {
  const day = new Date().toISOString().slice(0, 10);
  const key = `rate:${kind}:${day}:${await hash(who)}`;
  const n = Number((await env.FTI.get(key)) || 0);
  if (n >= limit) return false;
  await env.FTI.put(key, String(n + 1), { expirationTtl: 60 * 60 * 26 });
  return true;
}

/** @param {string} s */
async function hash(s) {
  const d = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s));
  return [...new Uint8Array(d)].slice(0, 12).map((b) => b.toString(16).padStart(2, '0')).join('');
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

/** How many buttons a drawing has placed (labelled). @param {string} svg */
function buttonCount(svg) {
  return (svg.match(/id="button\d+-leader"/g) || []).length;
}

/** @param {{FTI: KVNamespace}} env @param {URL} url */
async function getOutline(env, url) {
  const key = slug(url.searchParams.get('name'));
  if (!specific(key)) return json({ found: false });
  const svg = await env.FTI.get(`outline:${key}`);
  return json(svg ? { found: true, svg } : { found: false });
}

/** @param {{FTI: KVNamespace, BRAVE_API_KEY: string}} env @param {URL} url @param {string} ip */
async function getPhotos(env, url, ip) {
  const name = String(url.searchParams.get('name') || '').slice(0, 100);
  const key = slug(name);
  if (!specific(key)) return json({ photos: [], note: 'name too general' });
  const rejected = new Set(JSON.parse((await env.FTI.get(`rejected:${key}`)) || '[]'));
  const cached = await env.FTI.get(`photos:${key}`);
  /** @type {string[]} */
  let photos;
  if (cached) {
    photos = JSON.parse(cached);
  } else {
    if (!(await allowed(env, 'photos', ip, PER_IP_DAY.photos))) return json({ error: 'Too many searches today' }, 429);
    if (!(await allowed(env, 'photos-all', 'all', ALL_PHOTOS_DAY))) return json({ error: 'Search limit reached for today' }, 429);
    const q = new URL('https://api.search.brave.com/res/v1/images/search');
    q.searchParams.set('q', `${name} mouse top view`);
    q.searchParams.set('count', '20');
    q.searchParams.set('safesearch', 'strict');
    const r = await fetch(q, { headers: { Accept: 'application/json', 'X-Subscription-Token': env.BRAVE_API_KEY } });
    if (!r.ok) return json({ error: `Search failed (${r.status})` }, 502);
    const data = /** @type {{results?: {thumbnail?: {src?: string}, properties?: {url?: string}}[]}} */ (await r.json());
    // Brave's own copy (about 500 px) first: it always loads; the original
    // as a spare.
    photos = (data.results || [])
      .map((x) => [x.thumbnail && x.thumbnail.src, x.properties && x.properties.url].filter((u) => typeof u === 'string' && /^https:\/\//.test(u)))
      .filter((p) => p.length)
      .map((p) => p.join(' '))
      .slice(0, 12);
    await env.FTI.put(`photos:${key}`, JSON.stringify(photos), { expirationTtl: PHOTOS_TTL });
  }
  return json({ photos: photos.filter((p) => !rejected.has(p.split(' ')[0])).map((p) => p.split(' ')) });
}

/** @param {{FTI: KVNamespace}} env @param {Request} req @param {string} ip */
async function putOutline(env, req, ip) {
  const body = await req.json().catch(() => ({}));
  const key = slug(body.name);
  if (!specific(key)) return json({ error: 'Name too general' }, 400);
  if (!safeDrawing(body.svg)) return json({ error: 'Not a drawing FreeTheInput made' }, 400);
  if (!(await allowed(env, 'outline', ip, PER_IP_DAY.outline))) return json({ error: 'Too many today' }, 429);
  // The first one stays (until reported), so one person can't swap a good
  // drawing for another, unless the new one has more buttons placed (the
  // same mouse, finished).
  const have = await env.FTI.get(`outline:${key}`);
  if (have && buttonCount(body.svg) <= buttonCount(have)) return json({ stored: false, note: 'already have one' });
  await env.FTI.put(`outline:${key}`, body.svg);
  if (typeof body.photo === 'string') await env.FTI.put(`photo-of:${key}`, body.photo.slice(0, 2000));
  return json({ stored: true });
}

/** @param {{FTI: KVNamespace}} env @param {Request} req @param {string} ip */
async function report(env, req, ip) {
  const body = await req.json().catch(() => ({}));
  const key = slug(body.name);
  if (!specific(key)) return json({ error: 'Name too general' }, 400);
  if (!(await allowed(env, 'report', ip, PER_IP_DAY.report))) return json({ error: 'Too many today' }, 429);
  const who = await hash(ip);
  const reports = new Set(JSON.parse((await env.FTI.get(`reports:${key}`)) || '[]'));
  reports.add(who);
  // The photo the reporter's own drawing came from isn't offered again.
  const rejected = new Set(JSON.parse((await env.FTI.get(`rejected:${key}`)) || '[]'));
  if (typeof body.photo === 'string') rejected.add(body.photo.slice(0, 2000));
  let removed = false;
  if (reports.size >= 3) {
    const from = await env.FTI.get(`photo-of:${key}`);
    if (from) rejected.add(from);
    await env.FTI.delete(`outline:${key}`);
    await env.FTI.delete(`photo-of:${key}`);
    reports.clear();
    removed = true;
  }
  await env.FTI.put(`reports:${key}`, JSON.stringify([...reports]));
  await env.FTI.put(`rejected:${key}`, JSON.stringify([...rejected].slice(-50)));
  return json({ removed });
}
