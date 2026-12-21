# Releasing FreeTheInput (and turning on updates)

Installed copies of FreeTheInput can update themselves from this repo's
GitHub Releases. Every update is signed, and the app installs only updates
whose signature matches the public key built into it. Nothing is switched on
until the one-time setup below is done, so releases made before it simply
have no updates.

Updates need **the repo to be public**: installed copies download
`latest.json` and the installer from the releases without signing in.

## Before sharing downloads with anyone

FreeTheInput is under the GPL, and it's built with others' GPL work (the
OpenRazer and USB ID lists, and what it learned from liquidctl,
OpenLinkHub and others). So whoever gets the program must be able to get its
source code: **make the repo public before sharing downloads** with people
outside the project (GitHub releases then come with the source code too).

Every download also carries `LICENSE.txt` and `THIRD-PARTY-NOTICES.md`
(the licenses of the libraries and data built in, which their licenses ask
to be shipped with the program). The Release workflow regenerates
`THIRD-PARTY-NOTICES.md` with cargo-about, so it matches the release; it
stops if a library with a license not accepted in `src-tauri/about.toml`
has crept in, so it can be checked before it ships. To refresh the copy in
the repo after changing libraries:

```
cargo install cargo-about --locked --features cli
cd src-tauri && cargo about generate --locked about.hbs -o ../THIRD-PARTY-NOTICES.md
```

## One-time setup: the signing key

1. On your PC, in the FreeTheInput folder, make a key pair:

   ```
   npx tauri signer generate -w "%USERPROFILE%\.tauri\freetheinput.key"
   ```

   It asks for a password (use one, and keep it). This makes two files in
   `%USERPROFILE%\.tauri\`: `freetheinput.key` (private) and
   `freetheinput.key.pub` (public).

2. **Back up the private key and its password** somewhere safe (a password
   manager). If it's lost, installed copies can never be updated again: they
   only trust updates signed with this key, and people would have to
   reinstall by hand.

3. In GitHub: the repo → Settings → Secrets and variables → Actions → New
   repository secret:
   - `TAURI_SIGNING_PRIVATE_KEY`: the whole contents of `freetheinput.key`
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password

4. Open `src-tauri/tauri.updater.conf.json` and replace
   `PASTE-THE-PUBLIC-KEY-HERE` with the whole contents of
   `freetheinput.key.pub`. Commit that (the public key isn't secret).

Never commit the private key or put it anywhere but the secret.

## Making a release

1. Set the new version (for example `0.2.0`) in `src-tauri/tauri.conf.json`
   (`"version"`), `src-tauri/Cargo.toml` (`version = ...`), `package.json`,
   `src-tauri/Cargo.lock` and `ui/js/api.js` (the browser preview's version), and write what's new in `release-notes.md`
   (its title has to name the version, e.g. `# FreeTheInput v0.2.0`;
   installed copies show the first part of it in Settings). Updates only
   install a version higher than the one running.
2. Merge that to `main`. The **Release** workflow sees a version with no
   release yet and builds the installers and the portable zip into a
   **draft** release, with `release-notes.md` as its notes and
   `SHA256SUMS.txt`. With the key set up it also attaches the signed update
   files and `latest.json` (the log says "Updates: on"). It stops early if
   `release-notes.md` doesn't name the version. No tag to push: pushing one
   yourself (`git push origin v0.2.0`) still works, though.
3. **Test the draft.** A draft isn't public: only the repo's owners see it on
   GitHub (Releases), and installed copies don't (they read the newest
   published release). Download its installer or portable zip and try it.
   Something wrong? Delete the draft, fix it on `main` and re-run the
   Release workflow (Actions → Release → Run again), which builds it again.
4. **Publish release** when it's good. That makes it public and makes the
   `v0.2.0` tag on the commit it was built from. Leave "Set as a
   pre-release" unticked: installed copies look at the newest full release.

From then on, installed copies with *Check for updates automatically* on
(Settings → Updates; on unless switched off) see it within a day, or at
their next start, and show a notification. With *Install updates
automatically* on, they install it and restart by themselves; otherwise
**Update and restart** in Settings does it.

## What doesn't update itself

- The **portable** version: Settings says there's a new version and links
  to the release; replace the folder's `FreeTheInput.exe` with the new one
  (settings stay in `FreeTheInput-data`).
- **Test builds** of pull requests and the **Latest build** from `main`:
  they're built without the updater and say so in Settings.

## Test builds for testers

Every branch's pull request (and `main`) gets a test build, published as a
pre-release: `test-<branch>`, or **Latest build** for `main`. With the
signing key set up, CI also numbers it as a test of the next version
(`0.1.2-57`: the next version, a dash and the CI run number; MSI installers
only take digits after the dash), signs it, and adds a `latest.json`, so
installed copies can update to it.

A copy only looks at test builds once they're unlocked: **Settings →
Updates → Tester code** (the small button at the bottom), then type a
branch under **Test builds** (`routinist`, or `main`). It then checks that
branch's test builds as well as releases and installs whichever is newer,
the same way as releases (automatically too, if that's on). **Stop** goes
back to releases only; the next release replaces a test build (`0.1.2` is
newer than `0.1.2-57`). **Lock** hides it all again.

The code keeps regular users away from test builds; it isn't real
security: the builds are public downloads. The app only has the code's
SHA-256 (`TESTER_HASH` in `ui/js/views/settings.js`), of the code in upper
case without spaces. To change the code, put the new one's SHA-256 there
(`printf %s 'NEW-CODE' | sha256sum`).

Pull requests from forks get no signing key, so their test builds can't
update themselves.

## Patch notes

Every update carries patch notes, which installed copies show in
**Settings → Updates** when it's offered, and once more in a **What's new**
window after it's installed.

- **Releases:** `release-notes.md` (without its title line) goes into the
  release's `latest.json` and onto its page. Write it plainly, for players:
  `## ` headings, `- ` bullet points and `**bold**` show as such in the app.
- **Test builds:** CI writes them: the first line of each commit since the
  branch's previous test build (or, the first time, all of the branch's
  commits; for main, everything since the last release). So commit
  messages' first lines double as patch notes.
