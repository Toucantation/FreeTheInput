# FreeTheInput sketch service

When someone connects a mouse FreeTheInput has no drawing of, FreeTheInput
makes a sketch from a photo found online, the users with that mouse vote on
it, and Toucantation reviews the ones that are wrong or missing. Nothing
reaches everyone without 3 "Looks good" votes from different users or
Toucantation's approval.

Two Cloudflare Workers share one D1 database:

| | |
|---|---|
| `fti-lookup` (`worker.js` here) | **Public**: the app talks to it. Logs devices, keeps one shared draft per device, counts votes, searches for photos (Brave image search; the key stays here) and passes them straight to the app. |
| `fti-review` (`../review-worker/worker.js`) | **Private** review page: one list of every device, with Approve, Replace, Reject, Merge and Export. Only members of the Cloudflare account get in (Cloudflare Access), and it checks Access's token itself as well. |
| `fti-sketches` (D1, `schema.sql`) | Devices, their names and USB IDs, users' answers, sketches, votes, keyboard shapes, search notes and request counts. |

Approved sketches are also added to the repo (`ui/assets/mice`, listed in
`own.json`) before each release, from **Export approved**, so they ship in
FreeTheInput and work offline. Drafts and votes never go in the repo.

## What is stored

Device name, USB ID, what FreeTheInput can change on it, each user's answer
and reason, sketches, our own search notes (no good photo, rejected, the
day's searches ran out), and FreeTheInput's **random install ID** (made by FreeTheInput, not based on the
PC or the person: it only counts each user once). Never the Windows user
name, serial numbers, profiles, macros or key presses.

**Search results are never stored**, here or in the app: Brave's terms only
allow keeping them briefly. Photos and their addresses go straight to the
app, which keeps them in memory while it traces and then drops them. Only
the sketch FreeTheInput draws is kept.

Addresses (IPs) are only used to limit requests, as a hash salted with a
secret and the day, deleted the day after. Votes and flags use the install
ID.

## Setting it up

The database `fti-sketches` and both workers already exist on
Toucantation's Cloudflare account, each with the database connected as `DB`,
and Access is on for `fti-review` only. What's left:

### 1. The database's tables

Cloudflare dashboard → **Storage & Databases** → **D1** → `fti-sketches` →
**Console**: paste all of `schema-console.sql` (one line, no comments) and
**Execute**. (Safe to run again.) Don't paste `schema.sql` there: the
Console joins it into one line, so its first `--` comment hides the rest
("No SQL statements detected").

If an earlier `schema.sql` was already run there (one with a `photo_cache`
table), run this in the Console first, to remove the stored search results;
it's safe while the database has no sketches:

```sql
DROP TABLE IF EXISTS photo_cache;
DROP TABLE IF EXISTS votes;
DROP TABLE IF EXISTS sketches;
```

### 2. fti-lookup (public)

1. **Workers & Pages** → `fti-lookup` → **Edit code**: replace everything
   with `worker.js` from this folder → **Deploy**.
2. **Settings** → **Variables and Secrets** → add two **Secrets**:
   - `BRAVE_API_KEY`: the Brave Search API key (free plan of Search, at
     <https://brave.com/search/api/>; it asks for a card; set a spending
     limit if it offers one).
   - `IP_SALT`: any long random text (it keeps address hashes unguessable).
3. **Never** turn on Access for `fti-lookup` or for all workers in the
   account: the app must reach it without signing in.

### 3. fti-review (private)

1. **Workers & Pages** → `fti-review` → **Edit code**: replace everything
   with `../review-worker/worker.js` → **Deploy**.
2. **Settings** → **Variables and Secrets** → add two **Text** variables,
   from the Access application's page (**Zero Trust** → **Access** →
   **Applications** → the one for fti-review):
   - `ACCESS_TEAM`: your team domain, like `toucantation.cloudflareaccess.com`
   - `ACCESS_AUD`: the application's **Audience (AUD) tag**
   Without these the page lets nobody in, even through Access.
3. The daily Discord alert (optional): add the **Secret**
   `DISCORD_WEBHOOK_URL` (Discord: the server's Settings → Integrations →
   Webhooks → Copy Webhook URL), then **Settings** → **Triggers** → **Cron
   Triggers** → `0 15 * * *` (8:00 AM in Arizona). It posts only on days when
   sketches are pending. **Send test alert** on the page tries it at once.

If you deploy with wrangler instead, fill in the `database_id` (and the
review page's two variables) in each folder's `wrangler.toml` first: a
deploy without the `DB` binding there removes the one made in the dashboard.

### 4. Check it

- `https://fti-lookup.toucantation.workers.dev/` shows
  `{"service":"FreeTheInput lookup","ok":true}`.
- `https://fti-review.toucantation.workers.dev/` asks you to sign in, then
  shows "Sketch review" with no devices yet.

### 5. Only then: tell FreeTheInput's builds where it is

When both work, and the app side has been tested with them: GitHub → the
repo → **Settings** → **Secrets and variables** → **Actions** →
**Variables** → `FTI_LOOKUP_URL` = `https://fti-lookup.toucantation.workers.dev`
(no slash at the end). The next build has it built in. Until then the app
never contacts the service.

## The review page's categories

**Pending approval** (drafts to check, no good photo, keyboards users disagree
about), **Review was rejected** (users said something's wrong), **Recently
approved**, **Recently rejected** (on this page), **Waiting** (nothing to do)
and **All**, each for mice, keyboards or controllers. The first two light up
while there's something in them, and are what the daily alert counts.
**Delete this sketch** erases a sketch and its votes; **Delete this device**
erases everything about it (it comes back if someone with it opens the app).

## Keyboards

Keyboards need no sketch, only a shape: full size, tenkeyless, 75%, 65% or
60%. Well-known models are built into the app (`ui/js/keyboards.js`) and
never reach the service. For the rest, users pick the shape once and that's
their vote: the shape at least 3 picked, with no other tied with it, is used
for everyone. When 3 or more answered and don't agree, the keyboard is at the
top of the review page (and counts in the daily alert); a shape set there
counts over any votes. Tables: `layout_votes`, `keyboard_layouts`.

To add this to a service set up before it: paste `schema-console.sql` in the
database's Console first, then deploy both workers' code.

## The rules (worker.js)

- **One shared draft per device.** The first user whose FreeTheInput makes
  a sketch and answers "Looks good" uploads it as the draft, with their
  vote. Everyone after them is asked about that draft; if two arrive at
  once, the first saved wins and the second is asked about it.
- **3 "Looks good" from 3 different users** (the first counts) approve it
  for everyone. One vote per user per sketch.
- **One "Something's wrong"** stops a draft at once: no more votes, it goes
  to the review list, and no replacement is made.
- An **approved** sketch stays live when flagged; **3 different users**
  flagging it take it down.
- **Replace** (review page) retires the sketch and makes a new, approved
  one: a new sketch, so votes start again at 0. User votes never overwrite
  a sketch Toucantation approved.
- **Reject** removes the sketch; the device is back to No sketch and is
  noted "rejected", so it isn't searched for again (a new search would
  likely find the same photo). **Sketch again** drops the sketch
  and the note and clears everyone's answers, so the next FreeTheInput with
  that mouse makes a new one.
- **Needs a sketch**: once 3 different users have a device with no approved
  sketch, it's marked and moved to the top of the review list.
- Devices are matched on **USB ID and name together**. When unsure they're
  kept apart: **Merge** joins them.
- Vague names ("USB Optical Mouse") are logged but never searched.
- Limits per address a day: 200 device checks, 100 answers, 20 searches;
  **30 searches a day for everyone together**. Past that, no more searches
  that day: the mouse is noted "search limit reached" and goes on the
  review list, and is searched for on a later day (the app checks daily).
- No results, or photos but none good enough (the app says so): noted
  "no good photo"; not searched again, and on the review list to draw.
- Sketches must pass the same safety check as in the app (no scripts,
  images, links or styles that load anything).

## Testing

`node --no-warnings tools/lookup-worker/test.mjs` runs both workers against
a real SQLite database made from `schema.sql`, through a stand-in for D1,
with a pretend Brave. CI runs it too.
