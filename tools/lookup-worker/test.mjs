// Tests the lookup service and the review page (node tools/lookup-worker/test.mjs):
// both workers against a real SQLite database made from schema.sql (D1 is
// SQLite), through a small stand-in for D1's interface, and a pretend Brave.
import fs from 'fs';
import os from 'os';
import path from 'path';
import url from 'url';
import { DatabaseSync } from 'node:sqlite';

const here = path.dirname(url.fileURLToPath(import.meta.url));
/** A worker with its helpers exported too (Cloudflare only gets the default one). */
async function load(file, names) {
  const src = fs.readFileSync(file, 'utf8') + `\nexport { ${names.join(', ')} };`;
  const tmp = path.join(os.tmpdir(), `fti-${path.basename(path.dirname(file))}-${process.pid}.mjs`);
  fs.writeFileSync(tmp, src);
  return import(url.pathToFileURL(tmp).href);
}
const lookup = await load(path.join(here, 'worker.js'), ['slug', 'specific', 'safeDrawing']);
const review = await load(path.join(here, '..', 'review-worker', 'worker.js'), ['list', 'act', 'exportZip', 'accessUser', 'fileName', 'alertText', 'page', 'pending', 'category', 'viewOf', 'BOARDS']);

/** D1's interface over node:sqlite. */
function d1(db) {
  const stmt = (sql, args = []) => ({
    bind: (...a) => stmt(sql, a),
    first: async () => db.prepare(sql).get(...args) ?? null,
    all: async () => ({ results: db.prepare(sql).all(...args) }),
    run: async () => (db.prepare(sql).run(...args), { success: true }),
  });
  return {
    prepare: (sql) => stmt(sql),
    batch: async (list) => {
      db.exec('BEGIN');
      try {
        const out = [];
        for (const s of list) out.push(await s.run());
        db.exec('COMMIT');
        return out;
      } catch (e) {
        db.exec('ROLLBACK');
        throw e;
      }
    },
  };
}
function freshDb() {
  const db = new DatabaseSync(':memory:');
  db.exec(fs.readFileSync(path.join(here, 'schema.sql'), 'utf8'));
  return db;
}

let db = freshDb();
let env = { DB: d1(db), BRAVE_API_KEY: 'k', IP_SALT: 'salt' };
let braveCalls = 0;
globalThis.fetch = async (u, o) => {
  // Access's signing keys (the review page): none match a forged token.
  if (String(u).endsWith('/cdn-cgi/access/certs')) return new Response(JSON.stringify({ keys: [] }));
  braveCalls++;
  if (o.headers['X-Subscription-Token'] !== 'k') throw new Error('no key');
  if (String(u).includes('Nothing')) return new Response(JSON.stringify({ results: [] }));
  return new Response(JSON.stringify({ results: [{ thumbnail: { src: 'https://imgs.search.brave.com/a' }, properties: { url: 'https://site.example/a.jpg' } }, { thumbnail: { src: 'https://imgs.search.brave.com/b' } }, { thumbnail: { src: 'http://insecure/c' } }] }));
};
let ipN = 0;
const call = async (method, p, body, ip = `10.0.0.${++ipN % 250}`) => {
  const r = await lookup.default.fetch(new Request('https://x' + p, { method, body: body ? JSON.stringify(body) : undefined, headers: { 'CF-Connecting-IP': ip } }), env);
  return [r.status, await r.json()];
};
let fails = 0;
const ok = (c, m) => {
  if (!c) {
    fails++;
    console.error('FAIL', m);
  } else console.log('ok  ', m);
};
const SVG = '<svg xmlns="http://www.w3.org/2000/svg"><g id="Device"><path id="body" d="M0 0Z"/></g></svg>';
const user = (n) => `install-${String(n).padStart(4, '0')}-abcdefgh`;
const see = (n, name = 'Razer Viper V3 Pro', usb = '1532:00c0') => call('POST', '/device', { install: user(n), name, usb, can: { dpi: false, buttons: true } });
const vote = (n, deviceId, answer, extra = {}) => call('POST', '/answer', { install: user(n), device: deviceId, answer, ...extra });

// Names
ok(lookup.slug('Razer Viper V3 Pro Wireless Gaming Mouse') === 'razer-viper-v3-pro', 'names lose words that don\'t tell mice apart');
ok(!lookup.specific(lookup.slug('USB Optical Mouse')) && lookup.specific(lookup.slug('G903')), 'vague names are told apart from real ones');

// 3 accepts from different users approve a draft; 1 and 2 don't.
let [, s] = await see(1);
const dev = s.device;
ok(s.sketch === null && s.answer === 'none' && s.searchable, 'a new device is logged with no sketch');
[, s] = await vote(1, dev, 'good', { svg: SVG });
ok(s.sketch && s.sketch.status === 'draft' && s.sketch.votes === 1, 'the first accept uploads the sketch as the draft, with 1 vote');
const draft = s.sketch.id;
[, s] = await see(2);
ok(s.sketch && s.sketch.id === draft && s.sketch.svg === SVG, 'the next user gets that draft (no second sketch)');
[, s] = await vote(2, dev, 'good', { sketch: draft });
ok(s.sketch.status === 'draft' && s.sketch.votes === 2, '2 accepts: still a draft');
// The same user voting 3 times counts once.
for (let i = 0; i < 3; i++) [, s] = await vote(2, dev, 'good', { sketch: draft });
ok(s.sketch.votes === 2 && s.sketch.status === 'draft', 'the same user voting 3 times counts once');
[, s] = await vote(3, dev, 'good', { sketch: draft });
ok(s.sketch.status === 'approved' && s.sketch.approvedBy === 'votes', 'the 3rd different user approves it');

// 1 or 2 flags leave an approved sketch live; the 3rd takes it down.
[, s] = await vote(4, dev, 'wrong', { sketch: draft, reason: 'bad_outline' });
ok(s.sketch.status === 'approved', '1 flag leaves an approved sketch live');
[, s] = await vote(5, dev, 'wrong', { sketch: draft });
ok(s.sketch.status === 'approved', '2 flags leave it live');
[, s] = await vote(6, dev, 'wrong', { sketch: draft, reason: 'nonsense' });
ok(s.sketch.status === 'flagged' && s.sketch.svg === null, 'the 3rd flag takes it down (no longer offered)');
const r6 = db.prepare('SELECT reason FROM votes WHERE install_id = ?').get(user(6));
ok(r6.reason === null, 'an unknown reason is stored as none (submitting without one works)');

// One "Something's wrong" stops a draft; later accepts don't approve it.
[, s] = await see(1, 'Acme Phantom X9', '1234:abcd');
const dev2 = s.device;
[, s] = await vote(1, dev2, 'good', { svg: SVG });
const d2 = s.sketch.id;
[, s] = await vote(2, dev2, 'wrong', { sketch: d2, reason: 'wrong_mouse' });
ok(s.sketch.status === 'flagged', 'one "Something\'s wrong" stops a draft');
await vote(3, dev2, 'good', { sketch: d2 });
[, s] = await vote(4, dev2, 'good', { sketch: d2 });
ok(s.sketch.status === 'flagged', 'later accepts don\'t approve a stopped draft');

// Two uploads at the same time leave one draft.
[, s] = await see(1, 'Acme Twin 2', '1234:2222');
const dev3 = s.device;
const [ra, rb] = await Promise.all([vote(1, dev3, 'good', { svg: SVG }), vote(2, dev3, 'good', { svg: SVG.replace('M0 0Z', 'M1 1Z') })]);
const drafts = db.prepare("SELECT COUNT(*) n FROM sketches WHERE device_id = ? AND status <> 'retired'").get(dev3).n;
ok(drafts === 1 && (ra[1].conflict || rb[1].conflict), 'two uploads at the same time leave one draft (the second is asked about it)');
const late = ra[1].conflict ? ra[1] : rb[1];
ok(late.sketch.votes === 1 && late.sketch.myVote === null, 'the second person\'s accept isn\'t counted for a sketch they didn\'t see');

// "Not now" and closing the prompt add no vote but still log the device.
[, s] = await see(7, 'Acme Quiet 3', '1234:3333');
const dev4 = s.device;
await vote(7, dev4, 'not_now');
await see(8, 'Acme Quiet 3', '1234:3333');
await vote(8, dev4, 'shown');
const quiet = db.prepare('SELECT answer FROM sightings WHERE device_id = ? ORDER BY install_id').all(dev4).map((x) => x.answer);
ok(quiet.join() === 'not_now,shown' && db.prepare('SELECT COUNT(*) n FROM votes v JOIN sketches s ON s.id = v.sketch_id WHERE s.device_id = ?').get(dev4).n === 0, '"Not now" and closing the prompt add no vote but still log the device');

// An unsafe SVG is refused.
[, s] = await see(9, 'Acme Bad 4', '1234:4444');
let [st] = await vote(9, s.device, 'good', { svg: '<svg><g id="Device"><path id="body"/><script>x</script></g></svg>' });
ok(st === 400 && !db.prepare('SELECT COUNT(*) n FROM sketches WHERE device_id = ?').get(s.device).n, 'an unsafe SVG is refused');

// Matching: USB ID and name together.
[, s] = await see(10, 'Razer Viper V3 Pro', '046d:c547');
ok(s.device !== dev, 'the same name with another USB ID is kept separate (merged by hand)');
[, s] = await see(10, 'razer viper v3 pro wireless', '1532:00C0');
ok(s.device === dev, 'the same USB ID and name (written differently) is the same device');

// "Needs a sketch": the 3rd user on a device with no approved sketch, not the 2nd.
[, s] = await see(11, 'Acme Popular 5', '1234:5555');
const dev5 = s.device;
await see(12, 'Acme Popular 5', '1234:5555');
let rows = await review.list(env);
ok(!rows.find((r) => r.id === dev5).needs, '2 users: not "Needs a sketch" yet');
await see(13, 'Acme Popular 5', '1234:5555');
rows = await review.list(env);
ok(rows.find((r) => r.id === dev5).needs && rows[0].rank === 0, 'the 3rd user marks it "Needs a sketch", at the top');

// Replace starts its votes at 0, and is live at once.
const form = (o) => {
  const f = new FormData();
  for (const [k, v] of Object.entries(o)) f.set(k, String(v));
  return f;
};
await review.act(env, form({ action: 'replace', device: dev, svg: SVG.replace('M0 0Z', 'M2 2Z') }));
[, s] = await see(1);
ok(s.sketch.status === 'approved' && s.sketch.approvedBy === 'reviewer' && s.sketch.votes === 0 && s.sketch.id !== draft, 'Replace is live at once, a new sketch whose votes start at 0');
ok(db.prepare("SELECT status FROM sketches WHERE id = ?").get(draft).status === 'retired', 'the replaced sketch is retired');
// User votes can never overwrite a sketch Toucantation approved.
for (let n = 20; n < 23; n++) await vote(n, dev, 'good', { sketch: s.sketch.id });
[, s] = await see(1);
ok(s.sketch.approvedBy === 'reviewer', 'user votes don\'t change a sketch Toucantation approved');
const bad = await review.act(env, form({ action: 'replace', device: dev, svg: '<svg onload="x()"><g id="Device"><path id="body"/></g></svg>' }));
ok(/isn't/.test(bad), 'Replace refuses an unsafe file');
const entity = await review.act(env, form({ action: 'replace', device: dev, svg: '<!DOCTYPE svg [<!ENTITY x "y">]><svg><g id="Device"><path id="body"/></g></svg>' }));
ok(/isn't/.test(entity), 'Replace refuses a DOCTYPE or ENTITY');
const traced = fs.readFileSync(path.join(here, '..', '..', 'ui', 'assets', 'mice', 'corsair-nightsword-rgb.svg'), 'utf8');
const ok2 = await review.act(env, form({ action: 'replace', device: dev, svg: traced }));
const stored = db.prepare("SELECT svg FROM sketches WHERE device_id = ? AND status = 'approved'").get(dev).svg;
ok(/Replaced/.test(ok2) && !stored.includes('<!--') && stored.startsWith('<svg'), 'Replace takes a trace.py drawing (its licence comment taken out)');

// Approve, Reject (photo not used again), Merge.
await review.act(env, form({ action: 'approve', sketch: d2 }));
[, s] = await see(1, 'Acme Phantom X9', '1234:abcd');
ok(s.sketch.status === 'approved' && s.sketch.approvedBy === 'reviewer', 'Approve makes a flagged draft live');
[, s] = await see(30, 'Acme Photo 6', '1234:6666');
const dev6 = s.device;
let [, ph] = await call('GET', '/photos?name=Acme%20Photo%206');
ok(ph.photos.length === 2 && ph.photos[0][0] === 'https://imgs.search.brave.com/a' && ph.photos[0][1] === 'https://site.example/a.jpg', 'photos: Brave\'s copy first, the original as a spare, http dropped');
// Brave's terms: search results are passed on, never stored.
const everything = () => db.prepare("SELECT name FROM sqlite_master WHERE type = 'table'").all()
  .map((t) => JSON.stringify(db.prepare(`SELECT * FROM "${t.name}"`).all())).join('');
ok(!/brave\.com|site\.example/.test(everything()), 'no search result (photo or address) is stored anywhere');
let calls = braveCalls;
await call('GET', '/photos?name=Acme%20Photo%206');
ok(braveCalls === calls + 1, 'with no note, a mouse is searched again (nothing kept from the last search)');
[, s] = await vote(30, dev6, 'good', { svg: SVG, photo: 'https://imgs.search.brave.com/a' });
ok(!/brave\.com/.test(everything()), 'a photo address sent with a sketch isn\'t stored');
const rejected = await review.act(env, form({ action: 'reject', sketch: s.sketch.id }));
[, s] = await see(30, 'Acme Photo 6', '1234:6666');
calls = braveCalls;
[, ph] = await call('GET', '/photos?name=Acme%20Photo%206');
ok(/not searched/.test(rejected) && s.sketch === null && ph.photos.length === 0 && ph.note === 'rejected' && braveCalls === calls, 'Reject: back to No sketch, and not searched for again');
rows = await review.list(env);
const rej = rows.find((r) => r.id === dev6);
ok(rej && rej.rank === 0 && /rejected/.test(rej.notes), 'a rejected mouse is at the top of the review list');
let [, told] = await see(31, 'Acme Photo 6', '1234:6666');
[, s] = await vote(31, dev6, 'good', { svg: SVG });
ok(told.note === 'rejected' && s.sketch === null, 'a sketch kept on a PC from before isn\'t taken once it was rejected');
await review.act(env, form({ action: 'sketch-again', device: dev6 }));
await call('GET', '/photos?name=Acme%20Photo%206');
[, told] = await see(30, 'Acme Photo 6', '1234:6666');
ok(braveCalls === calls + 1 && told.note === '' && told.answer === 'none', 'Sketch again: searched for again, and answers start over');
[, s] = await vote(30, dev6, 'wrong', { svg: SVG, reason: 'buttons' });
await review.act(env, form({ action: 'sketch-again', device: dev6 }));
[, told] = await see(30, 'Acme Photo 6', '1234:6666');
[, s] = await vote(30, dev6, 'good', { svg: SVG });
ok(told.sketch === null && s.sketch.status === 'draft' && s.sketch.votes === 1, 'Sketch again on a flagged sketch: the same user can make and accept a new one');
// No good photo: noted (by the service when there are no results, by the app when none scores well).
calls = braveCalls;
[, ph] = await call('GET', '/photos?name=Nothing%20Mouse%20Z1');
const [, again] = await call('GET', '/photos?name=Nothing%20Mouse%20Z1');
ok(ph.photos.length === 0 && again.note === 'no_good_photo' && braveCalls === calls + 1, 'no results: noted "no good photo" and not searched again');
let [code] = await call('POST', '/note', { install: user(30), name: 'Acme Photo 6', note: 'no_good_photo' });
[, ph] = await call('GET', '/photos?name=acme%20photo%206%20wireless');
ok(code === 200 && ph.note === 'no_good_photo' && braveCalls === calls + 1, 'the app\'s "none good enough" is noted, so nobody searches again');
[code] = await call('POST', '/note', { install: user(30), name: 'Acme Photo 6', note: 'https://imgs.search.brave.com/a' });
ok(code === 400, 'only our own notes are taken, never anything else');
[, ph] = await call('GET', '/photos?name=USB%20Optical%20Mouse');
ok(ph.photos.length === 0 && braveCalls === calls + 1, 'vague names are never searched');
await review.act(env, form({ action: 'merge', device: dev5, into: dev6 }));
[, s] = await see(11, 'Acme Popular 5', '1234:5555');
ok(s.device === dev6 && db.prepare('SELECT COUNT(*) n FROM sightings WHERE device_id = ?').get(dev6).n === 5, 'Merge moves names, IDs and users to the other device');

// Export: a zip with the approved sketches and own.json lines.
const zip = new Uint8Array(await (await review.exportZip(env)).arrayBuffer());
const text = new TextDecoder().decode(zip);
ok(zip[0] === 0x50 && zip[1] === 0x4b && text.includes('razer-viper-v3-pro.svg') && text.includes('own-entries.json'), 'Export approved: a zip of SVGs named for their mice, with own.json lines');

// Limits: per address, and searches in all.
db = freshDb();
env = { DB: d1(db), BRAVE_API_KEY: 'k', IP_SALT: 'salt' };
let last;
for (let i = 0; i < 25; i++) [last] = await call('GET', `/photos?name=Mouse%20Model%20${i}X`, null, '9.9.9.9');
ok(last === 429, 'one address can only search so often');
// 30 searches a day for everyone together; past that, the mouse goes on the review list.
for (let i = 0; i < 40; i++) [, last] = await call('GET', `/photos?name=Other%20Model%20${i}Q`, null, `8.8.${i}.1`);
const searched = db.prepare("SELECT n FROM rate_limits WHERE bucket LIKE 'photos-all%'").get();
ok(last.note === 'limit_reached' && last.photos.length === 0, 'past 30 searches a day in all, no more searching');
const seenLate = await see(31, 'Other Model 39Q', '1234:3939');
rows = await review.list(env);
const missed = rows.find((r) => r.id === seenLate[1].device);
ok(missed && missed.rank === 0 && /limit_reached/.test(missed.notes), 'a mouse the day\'s searches missed is on the review list');
ok(!/brave\.com|site\.example/.test(everything()), 'still nothing from the searches stored');
void searched;
const hashes = db.prepare('SELECT bucket FROM rate_limits').all().map((r) => r.bucket);
ok(hashes.every((b) => !b.includes('9.9.9.9')), 'addresses are stored only as salted hashes');

// Keyboards: a shape, agreed by 3 users or set on the review page.
{
  const kdb = freshDb();
  const kenv = { DB: d1(kdb), IP_SALT: 'salt' };
  const send = async (p, b) => {
    const r = await lookup.default.fetch(new Request(`https://l${p}`, { method: 'POST', body: JSON.stringify(b), headers: { 'CF-Connecting-IP': '4.4.4.4' } }), kenv);
    return [r.status, await r.json()];
  };
  const kb = (n, name = 'Acme Board 87', usb = '1234:8787') => send('/device', { install: user(n), name, usb, kind: 'keyboard', can: {} });
  const pick = (n, device, shape) => send('/layout', { install: user(n), device, shape });
  const [, a] = await kb(1);
  ok(a.device > 0 && a.layout === '' && a.sketch === null, 'a new keyboard: logged, no shape yet');
  await pick(1, a.device, 'compact');
  await pick(1, a.device, 'compact');
  await pick(2, a.device, 'compact');
  ok((await kb(4))[1].layout === '', '2 users (one answering twice) are not enough');
  await pick(3, a.device, 'compact');
  ok((await kb(4))[1].layout === 'compact', '3 different users agree: everyone gets it');
  await pick(3, a.device, '75');
  const kpage = async () => (await review.list(kenv)).find((r) => r.id === a.device);
  let row = await kpage();
  ok((await kb(4))[1].layout === '' && row.needs && row.rank === 0 && review.pending([row]) === 1, 'users disagree: no shape, on the review list and in the alert');
  await review.act(kenv, form({ action: 'layout', device: a.device, shape: '75' }));
  row = await kpage();
  ok((await kb(4))[1].layout === '75' && row.byYou && review.pending([row]) === 0, 'set on the review page: counts over the votes');
  await review.act(kenv, form({ action: 'layout', device: a.device, shape: 'votes' }));
  ok((await kb(4))[1].layout === '', 'Back to votes');
  ok((await pick(5, a.device, '<svg>'))[0] === 400 && (await pick(5, 999, 'full'))[0] === 404, 'only known shapes, for known keyboards');
  const [, m] = await send('/device', { install: user(1), name: 'Acme Mouse 5', usb: '1234:5555', kind: 'mouse', can: {} });
  ok((await pick(1, m.device, 'full'))[0] === 404 && m.layout === undefined, 'a mouse has no shape');
  ok(/different kinds/.test(await review.act(kenv, form({ action: 'merge', device: a.device, into: m.device }))), 'a keyboard is not merged into a mouse');
  const [, b] = await kb(6, 'Acme Board 87 v2', '1234:8788');
  await pick(6, b.device, 'compact');
  await review.act(kenv, form({ action: 'merge', device: b.device, into: a.device }));
  ok((await kb(4))[1].layout === 'compact', 'merging moves the picks along');
  await kb(7, '<b>Evil</b> Board 9', '6666:6666');
  await review.act(kenv, form({ action: 'layout', device: a.device, shape: 'compact' }));
  const html = await review.page(await review.list(kenv), 'me', '').text();
  ok(html.includes('Tenkeyless (TKL) (set by you)') && !html.includes('<b>Evil') && html.includes('Use for everyone right away'), 'the page shows keyboards, with names escaped');
}

// The review page's categories, filters and deleting.
{
  const cdb = freshDb();
  const cenv = { DB: d1(cdb) };
  const add = (id, kind, name, status, note) => {
    cdb.exec(`INSERT INTO devices (id, kind, name, first_seen) VALUES (${id}, '${kind}', '${name}', 1); INSERT INTO device_ids VALUES ('1:${id}', 'n-${id}', ${id}); INSERT INTO sightings (device_id, install_id, first_seen, answer) VALUES (${id}, 'u', 1, 'good')`);
    if (status) cdb.exec(`INSERT INTO sketches (id, device_id, svg, status, created_at) VALUES (${id}, ${id}, '<svg/>', '${status}', ${id}); INSERT INTO votes VALUES (${id}, 'u', 'good', NULL, ${id})`);
    if (note) cdb.exec(`INSERT INTO search_notes VALUES ('n-${id}', '${note}', ${id})`);
  };
  add(1, 'mouse', 'Draft Mouse', 'draft');
  add(2, 'mouse', 'Flagged Mouse', 'flagged');
  add(3, 'mouse', 'Old Approved', 'approved');
  add(4, 'mouse', 'New Approved', 'approved');
  add(5, 'mouse', 'Rejected Mouse', 'retired', 'rejected');
  add(6, 'mouse', 'Photoless Mouse', '', 'no_good_photo');
  add(7, 'mouse', 'Fresh Mouse', '');
  add(8, 'keyboard', 'Fresh Board', '');
  const all = async () => review.list(cenv);
  const cats = Object.fromEntries((await all()).map((r) => [r.name, review.category(r)]));
  ok(JSON.stringify(cats, Object.keys(cats).sort()) === JSON.stringify({ 'Draft Mouse': 'pending', 'Flagged Mouse': 'flagged', 'Fresh Board': 'waiting', 'Fresh Mouse': 'waiting', 'New Approved': 'approved', 'Old Approved': 'approved', 'Photoless Mouse': 'pending', 'Rejected Mouse': 'rejected' }), 'every device is in its category');
  ok(review.pending(await all()) === 3, 'the alert counts pending and flagged, not ones rejected here');
  const show = async (q) => review.page(await all(), 'me', '', review.viewOf(new URL(`https://r/?${q}`))).text();
  const first = await show('');
  ok(first.includes('<h2>Draft Mouse') && !first.includes('<h2>Fresh Mouse') && first.includes('class="tab lit"'), 'opens on Pending approval, lit up');
  const done = await show('tab=approved&kind=mouse');
  ok(done.indexOf('<h2>New Approved') > 0 && done.indexOf('<h2>New Approved') < done.indexOf('<h2>Old Approved'), 'approved: newest first');
  const boards = await show('tab=waiting&kind=keyboard');
  ok(boards.includes('<h2>Fresh Board') && !boards.includes('<h2>Fresh Mouse'), 'filtered by kind');
  ok((await show('tab=<script>&kind=x')).includes('<h2>Draft Mouse') && (await show('tab=rejected')).includes('/sketch/5.svg'), 'an odd address is ignored; a rejected device shows its sketch');
  await review.act(cenv, form({ action: 'delete-sketch', sketch: 3 }));
  ok(!cdb.prepare('SELECT 1 FROM sketches WHERE id = 3').get() && !cdb.prepare('SELECT 1 FROM votes WHERE sketch_id = 3').get() && !!cdb.prepare('SELECT 1 FROM devices WHERE id = 3').get(), 'Delete this sketch: it and its votes go, the device stays');
  for (const id of [1, 5, 8]) await review.act(cenv, form({ action: 'delete-device', device: id }));
  const left = ['devices', 'device_ids', 'sightings'].map((x) => cdb.prepare(`SELECT COUNT(*) AS n FROM ${x}`).get().n);
  ok(left.join() === '5,5,5' && !cdb.prepare("SELECT 1 FROM search_notes WHERE name_slug = 'n-5'").get(), 'Delete this device: nothing of it is left, the others stay');
  // The keyboards drawn are the app's.
  const app = await import(`data:text/javascript,${encodeURIComponent(fs.readFileSync(new URL('../../ui/js/keyboard-layout.js', import.meta.url), 'utf8'))}`);
  ok(app.SHAPES.every((x) => { const k = app.defaultLayout(x.id, 0); const z = app.layoutSize(k); const b = review.BOARDS[x.id]; return b[0] === z.w && b[1] === z.h && b[2].split('M').length - 1 === k.length; }), 'keyboard drawings match the app');
}

// The review page lets nobody in without a valid Access token.
const noConfig = await review.accessUser(new Request('https://r/'), {});
const noToken = await review.accessUser(new Request('https://r/'), { ACCESS_TEAM: 'team.cloudflareaccess.com', ACCESS_AUD: 'aud' });
ok(noConfig === null && noToken === null, 'the review page refuses without Access set up or without its token');
const forged = await review.default.fetch(new Request('https://r/', { headers: { 'Cf-Access-Jwt-Assertion': 'eyJhbGciOiJub25lIn0.eyJlbWFpbCI6InhAeS56In0.' } }), { DB: env.DB, ACCESS_TEAM: 'team.cloudflareaccess.com', ACCESS_AUD: 'aud' });
ok(forged.status === 403, 'a forged token is refused');
ok(review.fileName('Razer Viper V3 Pro') === 'razer-viper-v3-pro.svg', 'exported files get plain names');

// The daily Discord alert.
{
  const realFetch = globalThis.fetch;
  const HOOK = 'https://discord.com/api/webhooks/123/abc_DEF-9';
  let posts = [];
  let answer = 204;
  globalThis.fetch = async (u, init) => { posts.push([String(u), JSON.parse(init.body)]); return new Response(null, { status: answer }); };
  const adb = new DatabaseSync(':memory:');
  adb.exec(fs.readFileSync(path.join(here, 'schema.sql'), 'utf8'));
  const aenv = { DB: d1(adb), DISCORD_WEBHOOK_URL: HOOK };
  let nid = 0;
  const add = (name, users, status, votes = []) => {
    const id = ++nid;
    adb.prepare('INSERT INTO devices (id, name, first_seen) VALUES (?, ?, 1)').run(id, name);
    adb.prepare('INSERT INTO device_ids (usb_id, name_slug, device_id) VALUES (?, ?, ?)').run(`1:${id}`, `slug-${id}`, id);
    for (let i = 0; i < users; i++) adb.prepare('INSERT INTO sightings (device_id, install_id, first_seen) VALUES (?, ?, 1)').run(id, `u${i}`);
    if (status) {
      adb.prepare("INSERT INTO sketches (id, device_id, svg, status, created_at) VALUES (?, ?, 'x', ?, 1)").run(id, id, status);
      votes.forEach(([v, why], i) => adb.prepare('INSERT INTO votes (sketch_id, install_id, vote, reason, created_at) VALUES (?, ?, ?, ?, 1)').run(id, `u${i}`, v, why));
    }
    return id;
  };
  await review.default.scheduled({ scheduledTime: Date.UTC(2026, 11, 28, 15, 0) }, aenv);
  ok(posts.length === 0, 'no alert when there are no devices');
  add('Approved Mouse', 9, 'approved');
  add('New Mouse', 2, null);
  await review.default.scheduled({ scheduledTime: Date.UTC(2026, 11, 28, 15, 0) }, aenv);
  ok(posts.length === 0, 'no alert for approved mice, or new ones FreeTheInput can still sketch');
  add('Draft @everyone', 2, 'draft', [['good', null], ['good', null]]);
  const at8 = { scheduledTime: Date.UTC(2026, 11, 28, 15, 0) };
  await review.default.scheduled(at8, aenv);
  ok(posts.length === 1 && posts[0][0] === HOOK && posts[0][1].content === '8:00AM\n**IMPORTANT**-- There is currently 1 sketch that is pending review.', 'one pending: the message is a time and a count');
  add('Popular Mouse', 3, null);
  add('Flagged Mouse', 1, 'flagged', [['wrong', 'wrong_mouse']]);
  const stuckId = add('Stuck Mouse', 1, null);
  adb.prepare("INSERT INTO search_notes VALUES (?, 'no_good_photo', 1)").run(`slug-${stuckId}`);
  posts = [];
  await review.default.scheduled(at8, aenv);
  ok(posts[0][1].content === '8:00AM\n**IMPORTANT**-- There are currently 4 sketches that are pending review.', 'drafts, flagged, needed and no-photo mice all count');
  ok(posts[0][1].allowed_mentions.parse.length === 0, 'the alert mentions nobody');
  answer = 404;
  const failed = await review.act(aenv, form({ action: 'test-alert' }));
  ok(failed.includes('404') && !failed.includes('abc_DEF'), 'a failed test says why, without the secret address');
  answer = 204;
  posts = [];
  const none = await review.act({ DB: aenv.DB }, form({ action: 'test-alert' }));
  const elsewhere = await review.act({ DB: aenv.DB, DISCORD_WEBHOOK_URL: 'https://evil.example/api/webhooks/1/a' }, form({ action: 'test-alert' }));
  ok(none.includes('missing') && elsewhere.includes('missing') && posts.length === 0, 'nothing is sent without a Discord webhook address');
  adb.exec('DELETE FROM votes; DELETE FROM sketches; DELETE FROM sightings; DELETE FROM device_ids; DELETE FROM devices');
  const sent = await review.act(aenv, form({ action: 'test-alert' }));
  ok(sent.includes('sent') && posts[0][1].content.includes('currently 0 sketches'), 'a test posts even with nothing pending');
  ok((await review.page([], 'me', '').text()).includes('Send test alert'), 'the page has the test bar');
  globalThis.fetch = realFetch;
}

// The Console copy of the schema makes exactly the same tables.
{
  const { DatabaseSync } = await import('node:sqlite');
  const tables = (file) => { const d = new DatabaseSync(':memory:'); d.exec(fs.readFileSync(path.join(here, file), 'utf8')); return JSON.stringify(d.prepare("SELECT name, sql FROM sqlite_master ORDER BY name").all().map((r) => [r.name, String(r.sql).replace(/--[^\n]*/g, '').replace(/\s+/g, ' ').replace(/\( /g, '(').replace(/ \)/g, ')')])); };
  ok(tables('schema-console.sql') === tables('schema.sql'), 'schema-console.sql matches schema.sql');
}

if (fails) {
  console.error(`${fails} failed`);
  process.exit(1);
}
