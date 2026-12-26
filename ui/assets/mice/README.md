# Mouse drawings

Line drawings of mice, one per model, with a leader line from each button
(`buttonN`, `buttonN-leader`) used by Map Keybinds to label the buttons.

They come from **Piper** (https://github.com/libratbag/piper, `data/svgs`,
commit dfc32be, 2026-12-07), the libratbag project's mouse app, and are licensed
under the **GNU General Public License, version 2 or (at your option) any
later version**; FreeTheInput uses them under version 3 or later, like the
rest of the program. Copyright the Piper contributors.

`generic.svg`, a general mouse for mice without a drawing, is FreeTheInput's
own, in the same format (GPL-3.0-or-later). Piper's `fallback.svg` isn't
included.

`index.json` (made from Piper's `svg-lookup.ini`) says which drawing goes
with which mouse, by USB id (`vendor:product`) and by name.

Its `mice` list (name, drawing, USB ids) is what **Browse mice** shows.

`own.json` does the same for mice Piper doesn't have (Razer, Corsair, newer Logitech and SteelSeries). Its mice are matched by USB id, then by name.
The Piper update leaves it, and the drawings it lists, alone. A mouse in both
gets Piper's drawing. Those drawings are:

- `corsair-m65.svg`, `corsair-sabre.svg`, `corsair-katar.svg`: converted from
  Project Aurora (https://github.com/antonpup/Aurora), MIT license.
- `razer-basilisk-v3.svg`, `razer-mamba.svg`, `razer-mamba-elite.svg`:
  converted from Polychromatic
  (https://github.com/polychromatic/polychromatic), GPL-3.0.
- Traced drawings (FreeTheInput's own, GPL-3.0-or-later): `logitech-g-pro-x-superlight-2.svg`, `logitech-pro-x2-superstrike.svg`,
  `razer-viper-v3-pro.svg`, `razer-viper-v4-pro.svg`,
  `razer-deathadder-v4-pro.svg`, `razer-basilisk-v3-pro.svg`, `razer-naga-v2-pro.svg`,
  `corsair-scimitar-elite-wireless.svg` (its thumb keys, which a top view can't show, in a panel beside it),
  `corsair-dark-core-rgb-pro.svg`, `corsair-m75-wireless.svg`, `corsair-sabre-v2-pro.svg`,
  `corsair-harpoon.svg`, `steelseries-rival-3-gen-2.svg`,
  `steelseries-aerox-3.svg`, `steelseries-aerox-5.svg`, `steelseries-rival-5.svg`. Also `corsair-glaive-rgb.svg`, `corsair-glaive-rgb-pro.svg`,
  `corsair-ironclaw-rgb.svg`, `corsair-katar-pro.svg`, `corsair-m55-rgb-pro.svg`,
  `corsair-nightsword-rgb.svg`, `corsair-nightsword-v2.svg`,
  `corsair-vengeance-m95.svg`, `razer-cobra-pro.svg`, `razer-deathadder-v3.svg`,
  `razer-orochi-v2.svg`. Made by
  `tools/mice/trace.py` from the mouse's outline in a top-down reference photo
  (outline only: no logos, lighting or surface detail; the photos aren't part
  of FreeTheInput). Where the buttons are is in `tools/mice/specs/`.
- `generic-*.svg`: FreeTheInput's own (GPL-3.0-or-later). General layouts with
  the right buttons, shared by several mice; not drawings of one model.

Side buttons that can't be seen from above are in a box beside the mouse. A
leader's `data-label` names a button FreeTheInput can't change yet.

Drawings for mice Piper doesn't have yet follow its format
(see Piper's `data/svgs/README.md`).

To update: `python3 tools/mice/update_from_piper.py <piper checkout> <commit> <date>`.
The *Mouse drawings from Piper* workflow (`.github/workflows/mice.yml`) does
this every Monday and opens a pull request when Piper has new drawings.
