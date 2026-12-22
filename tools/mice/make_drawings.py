#!/usr/bin/env python3
"""Draws FreeTheInput's own mouse drawings (ui/assets/mice) in the format
of Piper's: a "Device" layer with buttonN shapes and a "Buttons" layer with
buttonN-path leader lines ending in a 1x1 buttonN-leader (see
ui/assets/mice/README.md). Only buttons FreeTheInput can change get a
leader (0 left, 1 right, 2 wheel, 3 back, 4 forward); the rest are drawn.

Shapes are traced by hand as simple outlines, not copied from any maker's
pictures. Run: python3 tools/mice/make_drawings.py
"""

import json
import os

W, H = 420, 440
ROOT = os.path.join(os.path.dirname(__file__), "..", "..", "ui", "assets", "mice")
BODY = "fill:#151a24;stroke:#e7eaf0;stroke-width:4"
PART = "fill:#151a24;stroke:#e7eaf0;stroke-width:3"
LINE = "fill:none;stroke:#3a4356;stroke-width:1"


def grid(x, y, cols, rows, size=15, gap=5, rx=3):
    """Small keys in a block (an MMO mouse's thumb grid), not labelled."""
    out = []
    for r in range(rows):
        for c in range(cols):
            out.append(
                f'<rect x="{x + c * (size + gap)}" y="{y + r * (size + gap)}" width="{size}" height="{size}" rx="{rx}" style="{PART}"/>'
            )
    return "\n    ".join(out)


def leaders(anchors):
    """Leader lines: anchors = {n: (x, y, side)}; side "l" or "r". Lines on a
    side are at least 44 apart, as close to their buttons as that allows."""
    out = []
    for side in "lr":
        mine = sorted(((a[1], n, a[0]) for n, a in anchors.items() if a[2] == side))
        last = -1e9
        for y, n, x in mine:
            ly = max(y, last + 44)
            last = ly
            edge = 0 if side == "l" else W
            sx = x - 3.5
            bend = x - 30 if side == "l" else x + 30
            d = f"M{x} {y} L {bend} {ly} H {edge}" if abs(ly - y) > 1 else f"M{x} {y} H {edge}"
            lx = 0 if side == "l" else W - 1
            align = "end" if side == "l" else "start"
            out.append(
                f"""<g id="button{n}-path">
      <rect x="{sx}" y="{y - 3.5}" width="7" height="7" style="fill:#3a4356"/>
      <path d="{d}" style="{LINE}"/>
      <rect id="button{n}-leader" x="{lx}" y="{ly - 0.5}" width="1" height="1" style="fill:none;text-align:{align}"/>
    </g>"""
            )
    return "\n    ".join(out)


def svg(name, body, parts, anchors, extra=""):
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!-- {name}: drawn for FreeTheInput in the format of Piper's drawings
     (tools/mice/make_drawings.py). GPL-3.0-or-later. -->
<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
  <g id="Device">
    <path id="body" d="{body}" style="{BODY}"/>
    {parts}
    {extra}
  </g>
  <g id="Buttons">
    {leaders(anchors)}
  </g>
</svg>
"""


def two_buttons(split_y, left_edge, right_edge, top=44, mid=210):
    """Left and right main buttons as shapes from the top to split_y."""
    b0 = f'<path id="button0" d="M{mid - 4} {top} C {mid - 50} {top + 4} {left_edge + 6} {top + 50} {left_edge + 2} {split_y - 30} L {left_edge + 2} {split_y} C {left_edge + 30} {split_y + 10} {mid - 40} {split_y + 14} {mid - 4} {split_y + 14} Z" style="{PART}"/>'
    b1 = f'<path id="button1" d="M{mid + 4} {top} C {mid + 50} {top + 4} {right_edge - 6} {top + 50} {right_edge - 2} {split_y - 30} L {right_edge - 2} {split_y} C {right_edge - 30} {split_y + 10} {mid + 40} {split_y + 14} {mid + 4} {split_y + 14} Z" style="{PART}"/>'
    return b0 + "\n    " + b1


MICE = {
    # Razer DeathAdder: right-handed, the right side fuller towards the back.
    "razer-deathadder.svg": dict(
        names=["razer deathadder"],
        body="M206 36 C 150 36 128 82 126 160 C 124 200 112 236 116 300 C 120 382 164 424 214 424 C 270 424 312 386 314 304 C 316 240 304 196 300 160 C 296 82 262 36 206 36 Z",
        parts=two_buttons(200, 128, 300)
        + '\n    <rect id="button2" x="199" y="80" width="18" height="46" rx="9" style="' + PART + '"/>'
        + '\n    <rect id="dpi" x="201" y="140" width="14" height="18" rx="4" style="' + PART + '"/>'
        + '\n    <path id="button4" d="M114 212 C 110 228 110 244 112 256 L 120 255 C 119 243 119 229 122 213 Z" style="' + PART + '"/>'
        + '\n    <path id="button3" d="M112 264 C 112 282 113 298 116 312 L 124 310 C 121 296 120 281 121 263 Z" style="' + PART + '"/>',
        anchors={0: (165, 120, "l"), 1: (258, 120, "r"), 2: (208, 96, "r"), 4: (116, 234, "l"), 3: (117, 287, "l")},
    ),
    # Razer Basilisk: right-handed with a thumb rest flaring out at the
    # bottom left, and a clutch paddle in front of the side buttons.
    "razer-basilisk.svg": dict(
        names=["razer basilisk"],
        body="M210 34 C 154 34 128 80 126 156 C 124 196 116 226 104 262 C 92 300 92 352 120 392 C 146 424 190 428 222 424 C 276 418 310 380 312 300 C 314 236 302 196 298 156 C 294 80 266 34 210 34 Z",
        parts=two_buttons(196, 128, 298)
        + '\n    <rect id="button2" x="201" y="78" width="18" height="46" rx="9" style="' + PART + '"/>'
        + '\n    <path d="M193 98 l -8 5 l 8 5 Z M227 98 l 8 5 l -8 5 Z" style="' + PART + '"/>'
        + '\n    <rect id="dpiup" x="203" y="136" width="14" height="14" rx="3" style="' + PART + '"/>'
        + '\n    <rect id="dpidown" x="203" y="154" width="14" height="14" rx="3" style="' + PART + '"/>'
        + '\n    <path id="clutch" d="M120 196 L 106 204 L 106 214 L 120 210 Z" style="' + PART + '"/>'
        + '\n    <path id="button4" d="M112 222 C 108 236 106 248 106 258 L 114 258 C 114 248 116 236 119 223 Z" style="' + PART + '"/>'
        + '\n    <path id="button3" d="M104 266 C 101 280 100 292 100 304 L 108 304 C 108 292 109 280 112 267 Z" style="' + PART + '"/>',
        anchors={0: (166, 118, "l"), 1: (256, 118, "r"), 2: (210, 92, "r"), 4: (112, 240, "l"), 3: (105, 285, "l")},
    ),
    # Razer Viper: symmetrical, side buttons on both sides.
    "razer-viper.svg": dict(
        names=["razer viper"],
        body="M210 36 C 158 36 132 80 130 156 C 128 200 120 240 122 300 C 124 384 166 424 210 424 C 254 424 296 384 298 300 C 300 240 292 200 290 156 C 288 80 262 36 210 36 Z",
        parts=two_buttons(196, 132, 288)
        + '\n    <rect id="button2" x="201" y="80" width="18" height="46" rx="9" style="' + PART + '"/>'
        + '\n    <rect id="button4" x="117" y="208" width="10" height="40" rx="4" style="' + PART + '"/>'
        + '\n    <rect id="button3" x="117" y="254" width="10" height="40" rx="4" style="' + PART + '"/>'
        + '\n    <rect id="rside1" x="293" y="208" width="10" height="40" rx="4" style="' + PART + '"/>'
        + '\n    <rect id="rside2" x="293" y="254" width="10" height="40" rx="4" style="' + PART + '"/>',
        anchors={0: (168, 118, "l"), 1: (252, 118, "r"), 2: (210, 96, "r"), 4: (122, 228, "l"), 3: (122, 274, "l")},
    ),
    # Razer Naga: right-handed with a 12-key thumb grid on the left side.
    "razer-naga.svg": dict(
        names=["razer naga"],
        body="M214 34 C 160 34 134 80 132 156 C 130 186 118 204 112 236 C 106 270 106 326 128 376 C 150 416 192 428 226 424 C 278 418 312 380 314 300 C 316 236 304 196 300 156 C 296 80 268 34 214 34 Z",
        parts=two_buttons(196, 134, 300, mid=214)
        + '\n    <rect id="button2" x="205" y="78" width="18" height="46" rx="9" style="' + PART + '"/>'
        + '\n    <rect id="top1" x="207" y="136" width="14" height="14" rx="3" style="' + PART + '"/>'
        + '\n    <rect id="top2" x="207" y="154" width="14" height="14" rx="3" style="' + PART + '"/>'
        + '\n    <g id="grid">' + grid(116, 228, 3, 4) + "</g>",
        anchors={0: (172, 118, "l"), 1: (258, 118, "r"), 2: (214, 92, "r")},
    ),
    # Corsair Scimitar: right-handed with a 12-key thumb grid in two columns
    # of six along the left side.
    "corsair-scimitar.svg": dict(
        names=["corsair scimitar", "scimitar"],
        body="M212 34 C 158 34 132 80 130 156 C 128 192 116 214 110 250 C 104 290 106 342 128 384 C 150 420 194 428 226 424 C 278 418 312 380 314 300 C 316 236 304 196 300 156 C 296 80 266 34 212 34 Z",
        parts=two_buttons(196, 132, 300, mid=212)
        + '\n    <rect id="button2" x="203" y="78" width="18" height="46" rx="9" style="' + PART + '"/>'
        + '\n    <rect id="dpiup" x="205" y="136" width="14" height="14" rx="3" style="' + PART + '"/>'
        + '\n    <rect id="dpidown" x="205" y="154" width="14" height="14" rx="3" style="' + PART + '"/>'
        + '\n    <g id="grid">' + grid(116, 214, 2, 6, size=16, gap=4) + "</g>",
        anchors={0: (170, 118, "l"), 1: (258, 118, "r"), 2: (212, 92, "r")},
    ),
    # Corsair M65: angular, with a sniper button on the left side ahead of
    # the two side buttons.
    "corsair-m65.svg": dict(
        names=["corsair m65", "m65"],
        body="M210 36 L 168 44 L 134 92 L 128 170 L 116 214 L 116 318 L 140 392 L 186 424 L 236 424 L 282 392 L 304 318 L 304 214 L 292 170 L 286 92 L 252 44 Z",
        parts='<path id="button0" d="M206 40 L 170 48 L 138 94 L 132 168 L 132 194 L 206 208 Z" style="' + PART + '"/>'
        + '\n    <path id="button1" d="M214 40 L 250 48 L 282 94 L 288 168 L 288 194 L 214 208 Z" style="' + PART + '"/>'
        + '\n    <rect id="button2" x="201" y="78" width="18" height="46" rx="9" style="' + PART + '"/>'
        + '\n    <rect id="dpiup" x="226" y="140" width="14" height="12" rx="3" style="' + PART + '"/>'
        + '\n    <rect id="dpidown" x="226" y="156" width="14" height="12" rx="3" style="' + PART + '"/>'
        + '\n    <path id="sniper" d="M116 218 L 104 222 L 104 246 L 116 248 Z" style="' + PART + '"/>'
        + '\n    <rect id="button4" x="108" y="256" width="11" height="34" rx="4" style="' + PART + '"/>'
        + '\n    <rect id="button3" x="108" y="296" width="11" height="34" rx="4" style="' + PART + '"/>',
        anchors={0: (166, 118, "l"), 1: (254, 118, "r"), 2: (210, 96, "r"), 4: (113, 273, "l"), 3: (113, 313, "l")},
    ),
}


def main():
    index_path = os.path.join(ROOT, "index.json")
    index = json.load(open(index_path))
    for file, m in MICE.items():
        title = file[:-4].replace("-", " ").title()
        with open(os.path.join(ROOT, file), "w") as f:
            f.write(svg(title, m["body"], m["parts"], m["anchors"]))
        for n in m["names"]:
            index["byName"][n] = file
    index["byName"] = dict(sorted(index["byName"].items()))
    with open(index_path, "w") as f:
        json.dump(index, f, indent=1)
        f.write("\n")
    print("drew", ", ".join(MICE))


if __name__ == "__main__":
    main()
