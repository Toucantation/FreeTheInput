# FreeTheInput (FTI)

**Open-source control for your mice and keyboards.** One app for profiles, DPI, button mapping, macros and lighting, as a free alternative to vendor apps like Logitech G Hub, Razer Synapse and Corsair iCUE. Runs on **Windows and Linux**.

> **Status: early development.** Every screen works and saves your settings. **Lighting on real devices works [directly for Logitech](#logitech-devices-direct) (including wireless) and [through OpenRGB](#real-devices-openrgb) for other brands. DPI and polling rate work on Logitech mice.** Button mapping and macros are saved and used by the demo devices, and are next on the [roadmap](#roadmap) for real hardware.

## What works today

- **Devices & Profiles**: see connected devices, create, duplicate, delete and switch profiles, link a profile to a game
- **Manage DPI**: up to 5 DPI stages, sniper mode, polling rate, lift-off distance, angle snapping, and a test area
- **Map Keybinds**: remap any mouse button or keyboard key to a keystroke (with Ctrl/Shift/Alt), mouse function, macro, media control or program launch, or disable it
- **Manage Macros**: record keys and clicks live, edit steps, set delay and what a press does (**Play once**, **Repeat while held**, **Repeat on/off**, or **Hold on/off**: the first press holds the macro's keys and mouse buttons down without repeating, the next press lets them go, e.g. to keep walking), and **Share to profile** to pick which profiles a macro is in
- **Manage Lighting**: effects, colors, brightness and speed for mouse, keyboard or both, with a live preview
- **Settings**: export and import all profiles as one JSON file, reset everything
- **Macro overlay in games** (Settings → Games, off at first): while you play a game that has its own profile, a small list on the screen the game is on shows which buttons and keys run a macro and the macros' names (12 at most, then "+N more"). It sits in the top-right corner until you move it: **Move overlay** shows it with a bar to drag it by, and **Done** saves the spot (as a share of the screen, so it's in the same place on any screen size; near the bottom it grows upwards). **Back to the corner** undoes that. That's the spot for every game; a game can have **its own spot**: **Move overlay** on the game's profile page, and **Use the default spot** there to go back to the one in Settings. A game profile without macro buttons shows nothing. It's see-through, clicks go through it to the game, and it never takes focus, so the game keeps the keyboard and mouse. It shows over games in borderless or windowed fullscreen, not in exclusive fullscreen (that would mean drawing inside the game, which anti-cheat can flag). On Windows it hides when you switch away from the game; on Linux it shows while the game runs.

## Corsair Commander (fans)

A Corsair **Commander Core XT** (also Commander Core and Commander ST) gets a card on the **Fans & Lighting** page (in the sidebar). It shows each fan port's speed and lighting LEDs, the temperature sensors and the firmware; several of the same model are numbered. It's read once when the page opens and again with **Refresh**, because reading a Commander that's running its own lighting means waking it, which makes the lights blink for a moment (one that can be read without waking isn't woken). **Fan speed per profile:** on each Commander's card, switch on *Fan speed in the … profile* and pick Quiet (35 %), Balanced (50 %), Performance (75 %), Full (100 %) or any speed from 25 % up (never lower, so fans keep turning). It's written into the Commander's own settings (all its fan ports at that fixed speed; a pump port is never changed), so the Commander keeps running it without FreeTheInput, and it's only written when it changes, e.g. when a game's profile switches on. Before FreeTheInput first changes a Commander, its own speed settings (modes, fixed speeds, curves) are saved to `corsair-fan-settings.txt` in the settings folder; a profile with the switch off puts them back, also after a restart. The protocol is the one [liquidctl](https://github.com/liquidctl/liquidctl) documents; the report size (96, 384 on the Core XT, 64 or 1024) is found by trying, so firmware 1.x and 2.x both work. Commands go to the controller's ff42:0001 part; if Windows has that part disabled in Device Manager, the card says so. Nothing is read while iCUE is running, so close iCUE from its tray icon. 

**Run the fans from FreeTheInput** (Fans & Lighting page): while FreeTheInput is open it runs each Commander Core XT in software mode, as [OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub) does: the color endpoint stays open and every LED's color is sent by FreeTheInput (the profile's *Fan lighting*: Static, Breathing, Spectrum wave, Color cycle, Swirl (2–4 colors going round each fan, blending: red and blue is "Police"), Alternate (fans switching between the colors) or Off, with colors, brightness and speed, drawn about 25 times a second when it moves), the fan speeds are set in software (the profile's speed, or the controller's own settings worked out from its fixed speeds and curves), and speeds and temperatures are read every second, so nothing blinks and the Fans & Lighting page shows them live. When FreeTheInput closes (or this is switched off) the Commanders go back to their own lighting and fan settings, and they do so on their own if FreeTheInput stops sending. Commanders with a pump (Commander Core, ST) aren't run this way yet. The diagnostics report lists every Commander and what it reports.

**Fans that follow the graphics card:** while FreeTheInput runs the fans, each Commander's fan speed in a profile can be the controller's own settings, a fixed speed, or *Follow the GPU*. Following the GPU, the fans run at a quiet speed up to a temperature (30 % up to 50 °C at first), then rise in a straight line to a full speed at a higher one (100 % from 80 °C), so they stay quiet in menus and on the desktop and speed up as the card heats up in a game. Each profile has its own curve, set with four sliders on the Fans & Lighting page, which also draws it and shows where the card is now. The temperature is that of the hottest NVIDIA card, read every 2 seconds through NVML (`nvml.dll`, installed with NVIDIA's driver; nothing extra is needed), and the fans only change when it has moved 3 °C (or reached either end of the curve), so they don't rise and fall with every degree. If the card can't be read (no NVIDIA card or driver), those fans keep the controller's own settings. The pump is never changed. AMD and Intel graphics cards aren't read yet.

## Any keyboard or mouse

Every keyboard and mouse plugged in (USB or Bluetooth, any make) gets a card on **Connected Devices**, found through the system's HID keyboard and mouse collections. A USB device that reports no name, or only a generic one ("USB Receiver", "Gaming Keyboard"), is named from the [USB ID Repository](http://www.linux-usb.org/usb-ids.html) list, and its maker too (so a card says "Unifying Receiver" by Logitech rather than "USB keyboard"); Bluetooth devices keep the name they report. Mice and keyboards in [libratbag](https://github.com/libratbag/libratbag)'s device list (gaming mice from ASUS, SteelSeries, Roccat, Glorious and other Sinowealth-based makes, G.Skill, Logitech and more) are recognized by model: the card shows the model's name and what it has, e.g. "ASUS protocol · 5 buttons · 3 lighting zones · 100–16,000 DPI · wireless", and the DPI page uses its real DPI range. **SteelSeries mice: DPI and polling rate per profile.** For 76 SteelSeries mice (Rival, Sensei, Prime, Aerox, Kana, Kinzu…), a profile's DPI stages (the active one selected, so the mouse's own DPI button cycles through them) and polling rate are sent when the profile is applied, so each game gets its DPI. How each mouse takes them comes from [rivalcfg](https://github.com/flozz/rivalcfg)'s device descriptions (WTFPL): `src-tauri/data/steelseries.txt`, made by `src-tauri/data/make_steelseries.py` with rivalcfg's own encoding. Nothing is saved to the mouse's memory, so unplugging it brings back its own settings. "Always use one DPI" applies to them too. FreeTheInput can't control these (other than Logitech) yet; this is the groundwork. Razer keyboards and mice are recognized the same way from [OpenRazer](https://github.com/openrazer/openrazer)'s list (about 250 models: name, keyboard or mouse, max DPI). **Razer BlackWidow M1–M5:** on the BlackWidow (Ultimate) 2012 and 2013, the macro keys send nothing until the keyboard is told to (Razer's Synapse does that); FreeTheInput sends that command when it finds the keyboard, and M1–M5 then type F13–F17, so they can be changed in Map Keybinds like any key (they're drawn down the left of the keyboard). Newer Razer keyboards report their macro keys in Razer's own format, which isn't read yet. Cards come and go within a few seconds of plugging in and unplugging. A device that's also controlled directly (Logitech) or through OpenRGB is shown once. Software devices (virtual keyboards and mice from remote-control apps and drivers, anything not on USB or Bluetooth) aren't shown; the diagnostics report lists them as "not shown". Click a card to open Map Keybinds for that keyboard or mouse. Edit Profile shows a column for every connected mouse and keyboard. With more than one keyboard, Map Keybinds has a picker, and each keyboard has its own layout (size and **Edit layout**). Changed keyboard keys work on any keyboard on Windows, and on every keyboard at once: Windows doesn't say which keyboard a key came from. For other makes' mice, FreeTheInput only shows that they're there for now. The diagnostics report lists every keyboard and mouse found.

## Logitech devices (direct)

FreeTheInput talks to Logitech mice and keyboards itself, over USB or through their wireless receiver (Lightspeed, Unifying, Bolt), using Logitech's HID++ protocol. That's how a wireless mouse like the G903 gets lighting effects without a cable, which OpenRGB can't do.

- Works with devices that have HID++ **Color LED Effects** (0x8070) or the newer **RGB Effects** (0x8071): mice such as the G903 HERO and keyboards such as the **G915 X** (static color, breathing, color cycle, color wave and off, on the keys and the logo). OpenRGB isn't needed for these; a device FreeTheInput controls directly isn't also controlled through OpenRGB. **Reactive** and **Spectrum wave** on keyboards with per-key lighting (0x8081, e.g. the G915 X) are drawn by FreeTheInput, since the keyboard's own versions don't run under software control. Spectrum wave is a rainbow scrolling left to right (Speed: one pass every 10 s to every 1 s). Reactive: keys glow softly, and each key you press lights up and sends a ripple across the keyboard (Windows; the keyboard's own ripple doesn't run under software control). Lighting is re-sent every 30 s in case a device goes back to its own.
- Lighting is written to the device's **RAM only**, never its built-in memory, so nothing wears out. The profile is sent again whenever needed.
- **Close Logitech G Hub** while using FreeTheInput, or the two will fight over the lights.
- **Control from FreeTheInput** (on every time FreeTheInput starts): you can turn it off for a while under **Manage DPI** or **Map Keybinds** in a profile. The mouse leaves its built-in profile for computer control (Onboard Profiles 0x8100), and FreeTheInput sets:
  - **DPI and polling rate** (Adjustable DPI 0x2201, Report Rate 0x8060): the active stage and polling rate.
  - **Buttons and macros** (Mouse Button Spy 0x8110), for mice with built-in profiles like the G903. A button you change stops sending its normal click, and FreeTheInput does what you picked: a keystroke, a mouse function (including DPI up/down/cycle), a media key, a program, a macro, or nothing. Buttons left on Default keep working normally. The left button can't be changed, so you can always click. With control on, pressing a button on the mouse selects it in Map Keybinds.
  - **Sniper mode**: hold its button for the sniper DPI.
  - **Each profile keeps its last DPI:** change the DPI in a game (with the mouse's DPI buttons, FreeTheInput's or its own), click out to the desktop (another profile, another DPI), and clicking back into the game puts the mouse back at the DPI it was at, not the profile's starting one. When a profile is left, FreeTheInput reads the DPI the mouse is actually at and remembers it (per mouse, while FreeTheInput runs); DPI buttons also continue from that profile's last stage. Changing the profile's DPI stages starts it over from its starting stage.
  - **Always use one DPI** (Settings): the mouse stays at that DPI in every profile; the profiles' DPI stages and the DPI up/down/cycle buttons are left out. Sniper mode still works while its button is held. It wins over the above: with it on, the mouse is always at that DPI.
  - Turning control off, turning off Logitech devices in Settings, or closing FreeTheInput gives the mouse its own buttons and built-in profile back. In host mode the mouse's own DPI button does nothing until you set it, for example to **DPI cycle**.
  - Keys and clicks are sent like a real keyboard (SendInput on Windows; a virtual input device through `/dev/uinput` on Linux, which the udev rule allows). Windows doesn't let them reach programs running as administrator unless FreeTheInput also runs as administrator.
- **Battery:** wireless mice and keyboards show their battery on the device cards: the charge left, a lightning bolt while it gets power (cable or POWERPLAY pad: "Charging", "Plugged in" when topped up, "Full"), and the percentage. It's read every 10 seconds through Unified Battery (0x1004), Battery Status (0x1000) or Battery Voltage (0x1001). The G903 reports a voltage, and the percentage is worked out from it the way G HUB does, so it's close but not exact. A device that's asleep keeps its last reading.
- When a wireless device wakes up or reconnects, FreeTheInput sends it the active profile again. A mouse under control is also checked every 15 seconds. If a device still looks stuck, move it and click **Refresh**.
- If a device is controlled directly, FreeTheInput doesn't also control it through OpenRGB.
- **Keep lights on** (Settings, off by default): Logitech mice and keyboards normally dim and then turn their lights off when you're idle. With this on, FreeTheInput takes over their lights' power modes (RGB Effects 0x8071) and keeps them at full, checking again every 20 seconds. That works even for a keyboard whose colours come from OpenRGB. Wireless devices use more battery. Turning it off gives the power modes back.
- **Linux:** the .deb and .rpm packages install a udev rule so this works without root. For the AppImage or portable version, copy `70-freetheinput.rules` (included in the portable archive, also in `packaging/linux/`) to `/etc/udev/rules.d/`, then run `sudo udevadm control --reload && sudo udevadm trigger`.

Something not working? Go to **Settings → Devices → Run Logitech diagnostics** and include the report in an issue. It only reads from your devices.

## Changing keyboard keys

**Mouse buttons on any mouse (Windows):** the right button, wheel click and both side buttons (back, forward) reach Windows the same way on every mouse, so a profile's changes to them work on any brand: a low-level mouse hook swallows a changed button and does its new action; every other button and every move goes through untouched. The left button is never taken, so you can always click. A controlled Logitech mouse hands its changed buttons to FreeTheInput directly, so they're not handled twice. Buttons beyond these five need support for the mouse (Logitech today).

**Extra keys on any keyboard:** press a key on the Map Keybinds keyboard screen that isn't on the drawing (F13–F24, media keys, a brand's extra keys such as macro keys) and FreeTheInput offers to add it: **Add it** puts it in a row under the keyboard, selected, ready to change like any other key (move it with **Edit layout**). Keys already on the drawing do nothing there, so Tab, Enter and the arrows still move around the screen.

**Map Keybinds → Keyboard** changes what a key does: another key or combination, a mouse function (including DPI up/down/cycle for a controlled mouse), a media key, a program, a macro, or nothing. Every other key works as normal.

- **Keystrokes:** press the key to send, or pick it from the list under it: every key FreeTheInput can send (letters, numbers, F1–F24, arrows, modifiers, media keys…), with a search box. Type "f24" and F24 is marked; press Enter or click it. Ctrl, Shift and Alt can be added either way. The same list is there for mouse buttons.

- **Your keyboard's layout:** the first time, Map Keybinds → Keyboard asks whether it's a full-size keyboard (with a number pad) or compact, and draws it to match (with G-keys when the keyboard has them). **Edit layout** lets you make the drawing match your keyboard: drag keys to where they are, drag a key's corner (or type a width and height) to resize it, make it round, change its label, **Add key** and press the key on your keyboard (G-keys too), or remove keys. Arrow keys nudge the selected key. Zoom the grid with −/+, the slider or Ctrl + scroll (50–300 %), and **Fit** to go back. **Start over** asks for the size again. The layout is saved in the settings.

- **Windows:** works with any keyboard, in every program, while FreeTheInput is running (a low-level keyboard hook). Programs running as administrator only see the change if FreeTheInput runs as administrator too.
- **Linux:** not yet. Changes are saved in the profile.
- **G-keys** (G1–G5 on the G915 and similar): change them on the keyboard drawing, or press one. Once any G-key is changed, FreeTheInput takes over the keyboard's G-keys (HID++ G-keys 0x8010) and handles them, on Windows and Linux. With none changed, they're handed back to the keyboard.
  - **G915 X:** it has no 0x8010, and has nine G-keys (G1–G5 down the left, G6–G9 along the top). Out of the box they type F13–F21. While a G915 X is connected, FreeTheInput reads F13–F21 as G1–G9 (Windows, keyboard hook): a changed G-key does its new action, and an unchanged one still types its F-key. This is off by default: turn on **Settings → Read F13–F21 as G-keys** to use it (leave it off to use F13–F21 as their own keys). With it on, FreeTheInput also keeps the keyboard in that mode: if its key customization (HID++ 0x1B05) is on, now or at power-up, it's switched off, and switched off again if Fn+1 turns it back on. That's the dependable way: the G-keys stay right after every restart. Once G HUB has set them up, they send numbers instead: it reports them through 0x1B05 as key numbers, after G HUB has set each G-key to a software action once (the keyboard remembers that). G HUB hands out the numbers as it sets the keys, so they differ from keyboard to keyboard. So: in G HUB, give G1–G9 any macro, quit G HUB (you can uninstall it), then in **Map Keybinds → Keyboard** click **Set up G-keys** and press G1 to G9 in order. FreeTheInput remembers which number is which. It always listens to them, so pressing one (also in **Change a key**) selects it. The diagnostics report shows the numbers heard and the ones in use.

## Game profiles

In a profile, **Link a game** and pick it from your installed **Steam games**, from the **programs open right now**, or type its program name.

- **Picture:** Steam games get the picture Steam keeps on your computer (nothing is downloaded). Other programs get their icon on Windows. **Change picture** uses any image you like. The picture shows on the profile's tile.
- **Switch automatically** (on when you link a game):
  - Windows: the game's profile is used while the game is in front. Otherwise your **everyday profile** is used: the last profile you picked that isn't a game's (the first one in the list if you haven't).
  - Picking a profile yourself never turns automatic switching off: your pick stays while the program you went to stays in front (so you can try a game's profile on the desktop), and switching to another program hands back to automatic switching.
  - Linux: while the game is running (Proton games included). Wayland doesn't let programs see which window is in front.
  - A program counts as the game when it's inside the game's folder, is the linked program, or has the linked program name. FreeTheInput checks every 1.5 seconds, and only while some profile switches automatically.

### New games get a profile by themselves

When a **Steam game** starts and no profile is linked to it, FreeTheInput adds one. The new profile is a copy of the profile you're using, so your buttons, DPI and lighting come along. It's named after the game, gets its picture, and is used while you play. Only Steam games are added this way, because FreeTheInput can tell they're games. Link anything else yourself. If you delete a game's profile, it comes back the next time you play that game. To stop adding profiles, use **Settings → Games**.

## Running in the background

- **Tray:** closing the window keeps FreeTheInput running in the tray, so buttons, keys, lighting and game switching keep working. The tray menu switches profiles, opens the window, or quits. Quitting gives Logitech mice their own settings back. This is on by default on Windows and off on Linux, where many desktops have no tray. Change it in **Settings → Running in the background**.
- **Start with my computer:** starts FreeTheInput in the tray when you log in. On Windows this uses the Run key; on Linux, `~/.config/autostart`.
- **Profile notifications:** a notification like "Profile 2 profile now active" whenever the active profile changes (from the tray, a game starting, or the window). On by default; turn it off in **Settings → Running in the background**.
- **One copy at a time:** starting FreeTheInput again just shows the window of the copy already running. Two copies would fight over the devices.

## Finding devices automatically

FreeTheInput keeps an eye out for devices without constantly polling them. The demo mouse and keyboard hide themselves while a real mouse or keyboard is connected. It stays connected to OpenRGB and waits for OpenRGB to announce changes. It takes a quick look at which Logitech USB devices are plugged in every few seconds. It also checks again when you come back to the window. **Refresh** asks every device again and tells OpenRGB to look for hardware again, which helps when a wireless device wakes up.

## Real devices (OpenRGB)

FreeTheInput controls lighting on real mice and keyboards through [OpenRGB](https://openrgb.org), which supports hundreds of devices from many brands.

1. Install OpenRGB and open it. Check that your devices show up there.
2. Start its SDK server: open the **SDK Server** tab (inside **Settings** in newer versions) and click **Start Server** (port 6742), or run `openrgb --server`.
3. In FreeTheInput, open **Settings → Devices** and click **Reconnect**. Your devices appear on the home screen.

The **active** profile's lighting is sent to your devices whenever you change it: mouse lighting to every mouse, keyboard lighting to every keyboard. Effects are matched to each device's own modes (Breathing, Rainbow Wave, Spectrum Cycle, ...). A device that lacks an effect shows the color steadily instead. The demo mouse and keyboard can be turned off in Settings.

Profiles are saved to `profiles.json` in your user config folder, or next to the app in [portable mode](#portable-version). Settings shows the exact location:
- Windows: `%APPDATA%\io.github.jwolf1199.freetheinput\`
- Linux: `~/.config/io.github.jwolf1199.freetheinput/`

## Run it

### Download

**[Get the latest build →](https://github.com/jwolf1199/FreeTheInput/releases/tag/latest-build)** It updates automatically every time new code lands on `main`. Each file downloads on its own, with no extra zip and no GitHub account needed:

| | Install it | Run without installing |
|---|---|---|
| **Windows** | `FreeTheInput_…_x64-setup.exe` (or the `.msi`) | `FreeTheInput-portable-windows-x64.zip` |
| **Linux** | `.deb` (Debian/Ubuntu), `.rpm` (Fedora/openSUSE) | `.AppImage`, or `FreeTheInput-portable-linux-x86_64.tar.gz` |

Tagged versions (like `v0.1.0`) are published under **Releases**. Installed copies of a published version can update themselves (Settings → **Updates**: check automatically, install automatically, or *Update and restart*); every update is signed and checked against the key built into the app. The portable version and the test builds don't update themselves. How releases are made, and the one-time signing key setup that switches updates on, is in [docs/RELEASING.md](docs/RELEASING.md). Builds of pull requests appear on each run's page under **Actions**, also as single files.

### Portable version

No installer, and nothing written to your user profile. Download `FreeTheInput-portable-windows-x64.zip` or `FreeTheInput-portable-linux-x86_64.tar.gz`, unpack it anywhere, such as a USB stick, and run `FreeTheInput.exe` or `FreeTheInput.AppImage`.

The app runs in portable mode whenever a `portable.txt` file or a `FreeTheInput-data` folder sits next to it. All profiles, and the window's web cache, are then kept in `FreeTheInput-data/`. Settings shows which mode you're in. A new portable copy with no settings yet (for example a newer version unzipped into another folder) starts with a copy of the settings of the FreeTheInput used last, or of the installed one. To make that possible, every copy leaves a one-line note, `last-data-folder.txt`, in the usual settings folder. On Windows, every copy also registers FreeTheInput's app id (name and icon) under `HKCU\Software\Classes\AppUserModelId`, because Windows only shows notifications from apps it knows, and the portable copy has no Start menu shortcut. On Windows the portable version needs the WebView2 runtime, which Windows 10 and 11 already include.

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

`src-tauri/Cargo.lock` is committed, so every build uses the same Rust crate versions; CI checks with `--locked`. Dependabot opens weekly pull requests to update Rust crates, npm packages and GitHub Actions (minor and patch updates grouped together).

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
  src/devices.rs       Device sources (Logitech, OpenRGB, demo devices): scan and apply
  src/openrgb.rs       OpenRGB SDK client (std only, with a fake-server test suite)
  src/hidpp.rs         Logitech HID++ protocol (std only, tested with a pretend device)
  src/logitech.rs      Logitech receivers and devices over USB (hidapi): lighting, host mode, button capture, diagnostics
  src/watcher.rs       Notices devices coming and going, and wireless devices waking up
  src/actions.rs       What captured buttons do: keystrokes, mouse functions, macros, DPI
  src/keys.rs          Key names to Windows and Linux key codes
  src/inject.rs        Sends keys and clicks (SendInput on Windows, uinput on Linux)
  src/kbhook.rs        Changed keyboard keys (low-level keyboard hook on Windows)
  src/games.rs         Steam games and pictures, open programs, program icons
  src/switcher.rs      Switches to a game's profile while it's played
  src/tray.rs          Tray icon and menu
  src/notify.rs        "Profile now active" notifications
  src/autostart.rs     Start with the computer
  src/single.rs        One copy at a time
  src/portable.rs      Portable mode
  src/commands.rs      Functions the UI can call
```

The UI and Rust share one JSON format. `ui/js/model.js` and `src-tauri/src/model.rs` must stay in step. A Rust test loads `src-tauri/tests/fixtures/ui-store.json`, a file saved by the real UI, to catch drift.

## Roadmap

1. **Real hardware**
   - ✅ lighting through the [OpenRGB](https://openrgb.org) SDK server
   - ✅ lighting for Logitech devices directly over HID++, including wireless (Color LED Effects, and RGB Effects for mice)
   - ✅ DPI and polling rate for Logitech mice
   - ✅ button mapping, macros and sniper mode for Logitech mice with built-in profiles (G903 and similar)
   - ✅ changing keyboard keys on Windows (any keyboard)
   - changing keyboard keys on Linux (evdev)
   - Logitech keyboard RGB effects and per-key lighting
   - DPI and buttons for mice through [libratbag](https://github.com/libratbag/libratbag) on Linux
   - direct USB HID for popular models
2. **Input remapping and macros on the computer side** for devices that can't store them on-board (✅ Logitech mouse buttons; ✅ keyboard keys on Windows; Linux keyboards next)
3. ✅ **Automatic profile switching** when a linked game is played, with game pictures
4. ✅ Start with the system and run quietly in the tray

Contributions are very welcome. Device protocol knowledge is especially valuable. Please open an issue to discuss bigger changes first.

## Supporting FreeTheInput

FreeTheInput is free and stays free. Donations are welcome as a thank-you: they're gifts, not a purchase. They don't buy features, priority support, a warranty or any say over the project, and every feature is in the free download for everyone.

## No warranty

FreeTheInput is provided as is, without warranty of any kind (see sections 15 and 16 of the [license](LICENSE)). It changes settings on your devices (DPI, polling rate, lighting, fan speeds, macro keys); it keeps them in the device's working memory rather than its saved memory where it can, keeps fans at 25 % or more and never changes a pump, but you use it at your own risk.

## Privacy

FreeTheInput has no accounts, no ads and no tracking, and doesn't collect or send anything about you or your PC. Everything stays on your computer: your profiles and settings, and game pictures, which come from your own Steam folder or the game's icon. The only things it reaches over the network:
- **Updates** (installed copies of published versions, if you leave the setting on): it asks GitHub whether there's a newer version, like a browser opening a web page.
- **OpenRGB**, if you use it: the OpenRGB server on your own PC (or one you point it at).
- Links you click (GitHub, OpenRGB) open in your browser.

## Trademarks

FreeTheInput isn't affiliated with, endorsed by or sponsored by Logitech, Corsair, Razer, SteelSeries, ASUS, NVIDIA, Valve or any other company whose products it works with. Their names are used only to say which devices and programs FreeTheInput works with, and belong to their owners. FreeTheInput doesn't contain any of their software, drivers or logos.

## License

[GPL-3.0-or-later](LICENSE). FreeTheInput is free software: you can use, study, share and change it. If you distribute a modified version, it must stay under the same license.

The libraries and data FreeTheInput is built with, and their licenses, are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (generated by [cargo-about](https://github.com/EmbarkStudios/cargo-about)), which also comes with every download and is shown on the About page. All of them can be included in a GPL-3.0-or-later program.

`src-tauri/data/usb.ids` is a trimmed copy of the USB ID Repository's list as packaged by [hwdata](https://github.com/vcrhonek/hwdata), licensed under the GNU General Public License, version 2 or later, or the XFree86 1.0 license; FreeTheInput uses it under GPL-2.0-or-later, which is compatible with GPL-3.0-or-later. `src-tauri/data/openrazer.txt` is made from OpenRazer's daemon device classes (GPL-2.0-or-later, used under that license) by `src-tauri/data/make_openrazer.py`. `src-tauri/data/ratbag.txt` is made from libratbag's device files (MIT license; its copyright and permission notice are at the top of that file) by `src-tauri/data/make_ratbag.py`.
