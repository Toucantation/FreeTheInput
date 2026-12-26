# FreeTheInput lookup service

When someone plugs in a mouse FreeTheInput has no drawing of, FreeTheInput
draws it by itself: it asks this service for top-down photos of the mouse,
traces the best one on the user's PC (the photo is thrown away; only the
outline is kept) and sends the outline back here, so the next person with
that mouse gets it straight away.

This service is a small Cloudflare Worker (`worker.js`). It exists because a
search key can't be kept secret inside a public app: here it stays hidden,
each user can only search so often, and the whole project stays inside the
free search allowance. It stores only mouse names, drawings and photo
addresses: no photos, nothing about users (addresses are hashed, for a day,
only to count searches).

Until it's set up, FreeTheInput works as before (a general picture for a
mouse it doesn't know, and "Make your own from a photo").

## Setting it up (once, about 15 minutes, all in the browser)

You need: a Brave Search API account and a Cloudflare account (both free;
Brave asks for a card but the free monthly credit covers this).

### 1. Brave Search key

1. Go to <https://brave.com/search/api/> and sign up.
2. Subscribe to the free plan of **Search** (it includes image search).
3. In the dashboard, open **API Keys** and create a key. Copy it: you'll
   paste it into Cloudflare in step 3. Don't put it anywhere else.

### 2. The worker

1. Sign up at <https://dash.cloudflare.com/sign-up> (free plan).
2. In the dashboard: **Workers & Pages** → **Create** → **Create Worker**.
   Name it `fti-lookup` and click **Deploy** (it deploys a hello-world).
3. Click **Edit code**, delete what's there, paste all of `worker.js` from
   this folder, and click **Deploy**.

### 3. Storage and the key

1. **Storage & Databases** → **KV** → **Create** a namespace called `FTI`.
2. Back in the worker: **Settings** → **Bindings** → **Add** →
   **KV namespace**. Variable name `FTI`, namespace `FTI`. Save.
3. **Settings** → **Variables and Secrets** → **Add** → type **Secret**,
   name `BRAVE_API_KEY`, value: the Brave key from step 1. Save (it
   redeploys).

### 4. Check it

Open the worker's address (shown at the top of its page, like
`https://fti-lookup.<your-name>.workers.dev`) in a browser. It should show
`{"service":"FreeTheInput lookup","ok":true}`.

Then try `…workers.dev/photos?name=Razer Viper V3 Pro`: it should list
photo addresses.

### 5. Tell FreeTheInput's builds where it is

On GitHub: the repo → **Settings** → **Secrets and variables** →
**Actions** → **Variables** tab → **New repository variable**:
name `FTI_LOOKUP_URL`, value the worker's address (no slash at the end).

The next test build and release have it built in. That's all.

## Limits (change them at the top of `worker.js`)

- Each user: 20 searches, 30 shared drawings and 20 reports a day.
- Everyone together: 30 new searches a day (about 900 a month, inside the
  free credit). A mouse is only searched once: the results are kept for 30
  days, and once one person's FreeTheInput has drawn it, nobody searches it
  again.
- Names that don't say which mouse it is ("USB Optical Mouse") are never
  searched.
- The first drawing of a mouse stays. If three different people choose
  "This isn't my mouse", it's taken down and the photo it came from isn't
  used again.

## Testing

`node tools/lookup-worker/test.mjs` runs the worker against an in-memory
store and a pretend Brave (CI runs it too).
