#!/usr/bin/env python3
"""Draws a mouse for FreeTheInput from a top-down photo, in the format of
Piper's drawings (see ui/assets/mice/README.md).

    python3 tools/mice/trace.py tools/mice/specs/<mouse>.json <photo>

The photo is only read, never copied: the outline comes from the mouse's
silhouette against a plain background, and the buttons are marked by hand
in the spec (in the photo's pixels). The result is a plain line drawing,
with no logos, lighting or surface detail.

A spec:
  name, file          the mouse's name and the drawing's file name
  resize              optional: the coordinates are for the photo scaled by this
  crop                optional [x0, y0, x1, y1] of the photo to use
  ignore              optional rectangles left out of the outline (a cable)
  fill                optional polygons that are mouse though the photo shows
                      them nearly white (a bright reflection)
  grabcut             optional [x0, y0, x1, y1]: for a dark mouse on a dark
                      background, find it inside this box instead
  cable               optional true: drops the cable at the top
  open                optional: strips bits thinner than this many pixels off
                      the outline (a cable)
  dark, close         optional: only pixels darker than "dark" are mouse (for
                      RGB glow around it), holes up to "close" px are closed
  seam                optional: the line between the left/right buttons
                      [x_left, x_right] (the gap in the middle, e.g. the
                      wheel channel), and "split": [[x, y], ...] the bottom
                      edge of the two buttons, left to right
  clip_left           optional polyline: the left button stays right of it
                      (e.g. where a thumb grid or the side panel starts)
  clip_right          the same for the right button (it stays left of it)
  room_left           optional: photo pixels of room left of the mouse, for
                      shapes beside it (side keys a top view can't show)
  parts               shapes drawn but not buttons: {"rect": [x0,y0,x1,y1],
                      "rx": r} or {"poly": [[x,y],...]} or {"line": [...]}
  buttons             {"n": N, "label": "...", "rect"/"poly": ...}; the left
                      and right buttons (0, 1) can be "auto" (cut from the
                      outline with seam/split)
"""

import json
import sys

import cv2
import numpy as np

STROKE = "#e7eaf0"
FILL = "#151a24"
LINE = "#3a4356"
BODY_H = 420.0  # the mouse's height in the drawing
SIDE = 120.0  # room either side for the label lines
SPACING = 40.0  # least room between two labels on one side


def silhouette(img, spec=None):
    """The mouse as a filled mask: everything that isn't the white
    background, with holes filled. With "dark" in the spec, only pixels at
    least that dark count (a black mouse with RGB glow around it); with
    "ignore", those rectangles (a cable, say) are left out."""
    spec = spec or {}
    if "grabcut" in spec:
        # A dark mouse on a dark background: let GrabCut find it inside the
        # given box, then fill it in as below.
        m = np.zeros(img.shape[:2], np.uint8)
        bg, fg = np.zeros((1, 65), np.float64), np.zeros((1, 65), np.float64)
        x0, y0, x1, y1 = spec["grabcut"]
        cv2.grabCut(img, m, (x0, y0, x1 - x0, y1 - y0), bg, fg, 6, cv2.GC_INIT_WITH_RECT)
        mask = np.where((m == cv2.GC_FGD) | (m == cv2.GC_PR_FGD), 255, 0).astype(np.uint8)
        mask = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, np.ones((15, 15), np.uint8))
        mask = cv2.morphologyEx(mask, cv2.MORPH_OPEN, np.ones((9, 9), np.uint8))
        for poly in spec.get("fill", []):
            cv2.fillPoly(mask, [np.array(poly, np.int32)], 255)
        for x0, y0, x1, y1 in spec.get("ignore", []):
            mask[y0:y1, x0:x1] = 0
        n, labels, stats, _ = cv2.connectedComponentsWithStats(mask)
        biggest = 1 + int(np.argmax(stats[1:, cv2.CC_STAT_AREA]))
        mask = (labels == biggest).astype(np.uint8) * 255
        flood = cv2.copyMakeBorder(mask, 1, 1, 1, 1, cv2.BORDER_CONSTANT, value=0)
        h, w = flood.shape
        cv2.floodFill(flood, np.zeros((h + 2, w + 2), np.uint8), (0, 0), 255)
        return mask | cv2.bitwise_not(flood)[1:-1, 1:-1]
    gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
    # Not white (with a little room for compression and soft shadows).
    mask = (gray < spec.get("dark", 236)).astype(np.uint8) * 255
    for x0, y0, x1, y1 in spec.get("ignore", []):
        mask[y0:y1, x0:x1] = 0
    # Parts of the mouse the photo shows nearly white (a bright reflection).
    for poly in spec.get("fill", []):
        cv2.fillPoly(mask, [np.array(poly, np.int32)], 255)
    close = spec.get("close", 9)
    mask = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, np.ones((close, close), np.uint8))
    mask = cv2.copyMakeBorder(mask, 2, 2, 2, 2, cv2.BORDER_CONSTANT, value=0)
    # Fill holes: whatever the background can't reach is mouse.
    flood = mask.copy()
    h, w = flood.shape
    cv2.floodFill(flood, np.zeros((h + 2, w + 2), np.uint8), (0, 0), 255)
    mask = mask | cv2.bitwise_not(flood)
    mask = mask[2:-2, 2:-2]
    n, labels, stats, _ = cv2.connectedComponentsWithStats(mask)
    biggest = 1 + int(np.argmax(stats[1:, cv2.CC_STAT_AREA]))
    return (labels == biggest).astype(np.uint8) * 255


def cut_cable(mask):
    """Drops the cable: rows from the top (and bottom) that are much
    narrower than the mouse."""
    widths = (mask > 0).sum(1)
    top = int(np.argmax(widths > 0))
    limit = 0.12 * widths.max()
    y = top
    while y < len(widths) and 0 < widths[y] < limit:
        mask[y] = 0
        y += 1
    n, labels, stats, _ = cv2.connectedComponentsWithStats(mask)
    return (labels == 1 + int(np.argmax(stats[1:, cv2.CC_STAT_AREA]))).astype(np.uint8) * 255


def outline(mask, eps=1.0):
    contours, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    c = max(contours, key=cv2.contourArea)
    # A light smoothing so the pixel steps don't show, then fewer points.
    pts = c[:, 0, :].astype(np.float32)
    k = 9
    padded = np.concatenate([pts[-k:], pts, pts[:k]])
    kernel = np.ones(2 * k + 1) / (2 * k + 1)
    smooth = np.stack([np.convolve(padded[:, i], kernel, "valid") for i in (0, 1)], 1)
    approx = cv2.approxPolyDP(smooth.astype(np.float32).reshape(-1, 1, 2), eps, True)
    return approx[:, 0, :]


def path_d(pts, tf, closed=True):
    p = [tf(x, y) for x, y in pts]
    d = "M" + " L".join(f"{x:.1f} {y:.1f}" for x, y in p)
    return d + ("Z" if closed else "")


def poly_mask(shape, poly):
    m = np.zeros(shape, np.uint8)
    cv2.fillPoly(m, [np.array(poly, np.int32)], 255)
    return m


def main():
    spec = json.load(open(sys.argv[1]))
    img = cv2.imread(sys.argv[2], cv2.IMREAD_COLOR)
    if img is None:
        sys.exit(f"Can't read {sys.argv[2]}")
    if "resize" in spec:
        # The spec's coordinates are for the photo scaled by this much.
        img = cv2.resize(img, None, fx=spec["resize"], fy=spec["resize"], interpolation=cv2.INTER_AREA)
    if "crop" in spec:
        x0, y0, x1, y1 = spec["crop"]
        img = img[y0:y1, x0:x1]
    sil = silhouette(img, spec)
    if spec.get("cable"):
        sil = cut_cable(sil)
    if spec.get("open"):
        # Strips thin bits off the outline (a cable), keeping the mouse.
        k = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (spec["open"], spec["open"]))
        sil = cv2.morphologyEx(sil, cv2.MORPH_OPEN, k)
        n, labels, stats, _ = cv2.connectedComponentsWithStats(sil)
        sil = (labels == 1 + int(np.argmax(stats[1:, cv2.CC_STAT_AREA]))).astype(np.uint8) * 255
    H, W = sil.shape
    ys, xs = np.nonzero(sil)
    bx0, bx1, by0, by1 = xs.min(), xs.max(), ys.min(), ys.max()
    s = BODY_H / (by1 - by0)
    # Room on the left for shapes beside the mouse (a thumb-key panel), in
    # the photo's pixels: such shapes have x below the mouse's left edge.
    extra = spec.get("room_left", 0)
    cw = (bx1 - bx0 + extra) * s + 2 * SIDE

    def tf(x, y):
        return (SIDE + (x - bx0 + extra) * s, 20 + (y - by0) * s)

    shapes, leaders = [], []
    body = outline(sil, 1.6)
    shapes.append(f'<path id="body" d="{path_d(body, tf)}" style="fill:{FILL};stroke:{STROKE};stroke-width:3.2;stroke-linejoin:round"/>')

    def region_d(m):
        m = cv2.morphologyEx(m, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
        if m.max() == 0:
            return None
        return path_d(outline(m, 1.0), tf)

    seam = spec.get("seam")
    auto = {}
    if seam:
        split = np.array(spec["split"], np.float32)
        xl, xr = seam
        # Above the split line, left and right of the middle gap.
        top = [[0, 0], [W, 0]] + [[W, split[-1][1]]] + split[::-1].tolist() + [[0, split[0][1]]]
        above = poly_mask(sil.shape, top) & sil
        left = above & poly_mask(sil.shape, [[0, 0], [xl, 0], [xl, H], [0, H]])
        # The limits run on straight down to the bottom (the split line
        # decides where the buttons end).
        if "clip_left" in spec:
            cl = [[spec["clip_left"][0][0], 0]] + spec["clip_left"]
            left &= poly_mask(sil.shape, cl + [[cl[-1][0], H], [W, H], [W, 0]])
        right = above & poly_mask(sil.shape, [[xr, 0], [W, 0], [W, H], [xr, H]])
        if "clip_right" in spec:
            cr = [[spec["clip_right"][0][0], 0]] + spec["clip_right"]
            right &= poly_mask(sil.shape, cr + [[cr[-1][0], H], [0, H], [0, 0]])
        auto = {0: region_d(left), 1: region_d(right)}

    def shape_svg(item, ident=None):
        idattr = f' id="{ident}"' if ident else ""
        st = f'style="fill:{FILL};stroke:{STROKE};stroke-width:2.4;stroke-linejoin:round"'
        if "rect" in item:
            x0, y0, x1, y1 = item["rect"]
            (a, b), (c, d) = tf(x0, y0), tf(x1, y1)
            rx = item.get("rx", 4) * s
            return f'<rect{idattr} x="{a:.1f}" y="{b:.1f}" width="{c - a:.1f}" height="{d - b:.1f}" rx="{rx:.1f}" {st}/>', ((a + c) / 2, (b + d) / 2)
        if "poly" in item:
            pts = item["poly"]
            d = path_d(pts, tf)
            cx = sum(tf(*p)[0] for p in pts) / len(pts)
            cy = sum(tf(*p)[1] for p in pts) / len(pts)
            return f'<path{idattr} d="{d}" {st}/>', (cx, cy)
        if "line" in item:
            d = path_d(item["line"], tf, closed=False)
            return f'<path{idattr} class="line" d="{d}" style="fill:none;stroke:{STROKE};stroke-width:2"/>', None
        raise ValueError(item)

    for part in spec.get("parts", []):
        shapes.append(shape_svg(part)[0])

    anchors = []
    for b in spec["buttons"]:
        ident = f"button{b['n']}"
        if b.get("auto"):
            d = auto.get(b["n"])
            if not d:
                continue
            shapes.insert(1, f'<path id="{ident}" d="{d}" style="fill:{FILL};stroke:{STROKE};stroke-width:2.4;stroke-linejoin:round"/>')
            ax, ay = tf(*b["anchor"])
        else:
            svg, centre = shape_svg(b, ident)
            shapes.append(svg)
            ax, ay = tf(*b["anchor"]) if "anchor" in b else centre
        side = b.get("side") or ("l" if ax < cw / 2 else "r")
        anchors.append((b["n"], ax, ay, side, b["label"]))

    # Label lines: each side sorted top to bottom, at least SPACING apart.
    bottom = 20 + BODY_H
    for side in "lr":
        mine = [a for a in anchors if a[3] == side]
        if not mine:
            continue
        # Crowded (a thumb grid): spread evenly from the top, in the spec's
        # order (key 1, 2, 3...), so the lines don't pile up below the mouse
        # and the keys read in order. The app scales a wide drawing down
        # more, so the gap grows with the width. Otherwise each label sits
        # beside its button, top to bottom.
        crowded = (len(mine) - 1) * SPACING > 0.75 * (bottom - 20)
        gap = max(SPACING, SPACING * cw / 470)
        if not crowded:
            mine.sort(key=lambda a: a[2])
        last = -1e9
        for i, (n, ax, ay, _, label) in enumerate(mine):
            ly = 20 + i * gap if crowded else max(ay, last + gap)
            last = ly
            edge = 0 if side == "l" else cw
            bend = SIDE - 18 if side == "l" else cw - SIDE + 18
            d = f"M{ax:.1f} {ay:.1f}L{bend:.1f} {ly:.1f}H{edge:.1f}"
            lx = 0 if side == "l" else cw - 1
            align = "end" if side == "l" else "start"
            leaders.append(
                f'<g id="button{n}-path"><rect x="{ax - 3.5:.1f}" y="{ay - 3.5:.1f}" width="7" height="7" style="fill:{LINE}"/>'
                f'<path d="{d}" style="fill:none;stroke:{LINE};stroke-width:1"/>'
                f'<rect id="button{n}-leader" x="{lx:.1f}" y="{ly - 0.5:.1f}" width="1" height="1" style="fill:none;text-align:{align}" data-label="{label}"/></g>'
            )
            bottom = max(bottom, ly + 20)

    ch = bottom + 10
    out = f'''<svg xmlns="http://www.w3.org/2000/svg" width="{cw:.0f}" height="{ch:.0f}" viewBox="0 0 {cw:.1f} {ch:.1f}">
 <!-- {spec["name"]}: traced for FreeTheInput from a top-down photo (outline only, no logos), in the format of Piper's drawings (tools/mice/trace.py). GPL-3.0-or-later. -->
 <g id="Device">
  {chr(10).join("  " + x for x in shapes).strip()}
 </g>
 <g id="Buttons">
  {chr(10).join("  " + x for x in leaders).strip()}
 </g>
</svg>
'''
    dest = spec["file"]
    with open(dest, "w") as f:
        f.write(out)
    print(f"{dest}: {len(spec['buttons'])} buttons, {len(leaders)} labels, {cw:.0f}x{ch:.0f}")


if __name__ == "__main__":
    main()
