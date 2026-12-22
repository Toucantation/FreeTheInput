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

Drawings for mice Piper doesn't have yet follow its format
(see Piper's `data/svgs/README.md`).

To update: `python3 tools/mice/update_from_piper.py <piper checkout> <commit> <date>`.
The *Mouse drawings from Piper* workflow (`.github/workflows/mice.yml`) does
this every Monday and opens a pull request when Piper has new drawings.
