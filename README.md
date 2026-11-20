# FreeTheInput (FTI)

**Open-source control for your mice and keyboards.** One app for profiles, DPI, button mapping, macros and lighting, as a free alternative to vendor apps like Logitech G Hub, Razer Synapse and Corsair iCUE. Runs on **Windows and Linux**.

> **Status: early development (v0.1).** Every screen works and saves your settings, but the app currently talks to **pretend "demo" devices**, not real hardware. Real device support is the next big piece of work. See the [roadmap](#roadmap).

## What works today

- **Devices & Profiles**: see connected devices, create, duplicate, delete and switch profiles, link a profile to a game
- **Manage DPI**: up to 5 DPI stages, sniper mode, polling rate, lift-off distance, angle snapping, and a test area
- **Map Keybinds**: remap any mouse button or keyboard key to a keystroke (with Ctrl/Shift/Alt), mouse function, macro, media control or program launch, or disable it
- **Manage Macros**: record keys and clicks live, edit steps, set delay and repeat behavior, and **Share Across Profiles**
- **Manage Lighting**: effects, colors, brightness and speed for mouse, keyboard or both, with a live preview
- **Settings**: export and import all profiles as one JSON file, reset everything

Profiles are saved to `profiles.json` in your user config folder, or next to the app in [portable mode](#portable-version). Settings shows the exact location:
- Windows: `%APPDATA%\io.github.jwolf1199.freetheinput\`
- Linux: `~/.config/io.github.jwolf1199.freetheinput/`

## Run it

### Download

Installers for Windows (`.msi`, `.exe`) and Linux (`.deb`, `.rpm`, `.AppImage`) are built by GitHub Actions on every change. Open the latest run under the **Actions** tab and download the **FreeTheInput-Windows** or **FreeTheInput-Linux** artifact. Tagged versions are published under **Releases**.

### Portable version

No installer, and nothing written to your user profile. Download **FreeTheInput-portable-Windows** (a `.zip`) or **FreeTheInput-portable-Linux** (a `.tar.gz` with the AppImage), unpack it anywhere, such as a USB stick, and run `FreeTheInput.exe` or `FreeTheInput.AppImage`.

The app runs in portable mode whenever a `portable.txt` file or a `FreeTheInput-data` folder sits next to it. All profiles, and the window's web cache, are then kept in `FreeTheInput-data/`. Settings shows which mode you're in. On Windows the portable version needs the WebView2 runtime, which Windows 10 and 11 already include.

### Build from source

You need [Rust](https://rustup.rs) (stable), [Node.js](https://nodejs.org) 20+, and on Linux the WebKitGTK libraries:

```bash
# Debian/Ubuntu only
sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf build-essential
```

Windows 10/11 already include WebView2. You also need the "Desktop development with C++" workload from the Visual Studio Build Tools.

```bash
npm install        # installs the Tauri CLI
npm run dev        # run the app with live reload
npm run build      # make installers in src-tauri/target/release/bundle/
```

### Work on the UI in a browser

The UI is plain HTML, CSS and JavaScript modules with no build step. You can open it in any browser, where it saves to `localStorage` and uses the same demo devices:

```bash
npm run preview:ui      # or: python3 -m http.server -d ui 5173
```

## How it's put together

```
ui/                    The interface (no framework, no bundler)
  index.html           Window layout and sidebar
  styles.css           Dark theme with the lime accent
  js/main.js           Start-up, routing (#/profile/<id>/dpi …) and saving
  js/api.js            Calls into Rust, or localStorage in a browser
  js/model.js          The saved data's shape and helpers
  js/views/*.js        One file per screen
src-tauri/             The desktop app (Rust + Tauri 2)
  src/model.rs         Profiles, bindings, macros, lighting (serde, camelCase JSON)
  src/store.rs         Loading/saving profiles.json safely
  src/devices.rs       The Backend trait and the MockBackend demo devices
  src/commands.rs      Functions the UI can call
```

The UI and Rust share one JSON format. `ui/js/model.js` and `src-tauri/src/model.rs` must stay in step. A Rust test loads `src-tauri/tests/fixtures/ui-store.json`, a file saved by the real UI, to catch drift.

## Roadmap

1. **Real hardware**: implement `Backend` for real devices, likely starting with:
   - lighting through the [OpenRGB](https://openrgb.org) SDK server (covers hundreds of devices)
   - mice through [libratbag](https://github.com/libratbag/libratbag) on Linux
   - direct USB HID for popular models
2. **Input remapping and macros on the computer side** for devices that can't store them on-board
3. **Automatic profile switching** when a linked game starts
4. Start with the system and run quietly in the tray

Contributions are very welcome. Device protocol knowledge is especially valuable. Please open an issue to discuss bigger changes first.

## License

[GPL-3.0-or-later](LICENSE). FreeTheInput is free software: you can use, study, share and change it. If you distribute a modified version, it must stay under the same license.
