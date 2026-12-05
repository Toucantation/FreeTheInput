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

1. Set the new version (for example `0.2.0`) in both
   `src-tauri/tauri.conf.json` (`"version"`) and `src-tauri/Cargo.toml`
   (`version = ...`), and merge that to `main`. Updates only install a
   version higher than the one running.
2. Tag it and push the tag:

   ```
   git tag v0.2.0
   git push origin v0.2.0
   ```

   The **Release** workflow checks that the tag matches the version, builds
   the installers and the portable zip, and attaches them to a **draft**
   release. With the key set up it also attaches the signed update files and
   `latest.json` (the log says "Updates: on").
3. Review the draft on GitHub (Releases), write what's new in its notes
   (installed copies show the first part of them in Settings), and
   **Publish release**. Leave "Set as a pre-release" unticked: installed
   copies look at the newest full release.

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
