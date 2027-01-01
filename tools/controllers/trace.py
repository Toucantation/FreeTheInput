#!/usr/bin/env python3
"""Draws FreeTheInput's controllers: ui/js/controller-drawings.js.

    python3 tools/controllers/trace.py <folder with the cut-outs>

Each controller's outline comes from a cut-out of a front-on reference photo
(<name>.npy, 1 = controller), made even on both sides and fitted with smooth
curves. Its buttons and sticks are placed below, in the photo's pixels.
Outlines and button positions only: no logos or surface detail, and the
photos aren't part of FreeTheInput. Needs numpy and OpenCV.
"""
import json
import sys
from pathlib import Path

import cv2
import numpy as np

WIDE = 300.0  # every drawing is this wide
PAD = 6.0


# --- curves -----------------------------------------------------------------
def bez(c, t):
    t = np.asarray(t)[:, None]
    return (1 - t) ** 3 * c[0] + 3 * (1 - t) ** 2 * t * c[1] + 3 * (1 - t) * t**2 * c[2] + t**3 * c[3]


def unit(v):
    n = np.hypot(*v)
    return v / n if n else v


def fit(p, t1, t2, tol):
    """Cubic curves through points (Schneider's method)."""
    if len(p) < 3:
        d = np.hypot(*(p[-1] - p[0])) / 3
        return [np.array([p[0], p[0] + t1 * d, p[-1] + t2 * d, p[-1]])]
    u = np.r_[0, np.cumsum(np.hypot(*np.diff(p, axis=0).T))]
    u /= u[-1]
    for _ in range(6):
        b1, b2 = 3 * (1 - u) ** 2 * u, 3 * (1 - u) * u**2
        a1, a2 = b1[:, None] * t1, b2[:, None] * t2
        rest = p - (((1 - u) ** 3 + b1)[:, None] * p[0] + (b2 + u**3)[:, None] * p[-1])
        m = np.array([[(a1 * a1).sum(), (a1 * a2).sum()], [(a1 * a2).sum(), (a2 * a2).sum()]])
        y = np.array([(a1 * rest).sum(), (a2 * rest).sum()])
        chord = np.hypot(*(p[-1] - p[0]))
        try:
            l1, l2 = np.linalg.solve(m, y)
        except np.linalg.LinAlgError:
            l1 = l2 = chord / 3
        if l1 < chord * 0.02 or l2 < chord * 0.02:
            l1 = l2 = chord / 3
        c = np.array([p[0], p[0] + t1 * l1, p[-1] + t2 * l2, p[-1]])
        q = bez(c, u)
        err = np.hypot(*(q - p).T)
        k = int(err.argmax())
        if err[k] < tol:
            return [c]
        d1 = 3 * ((1 - u) ** 2)[:, None] * (c[1] - c[0]) + 6 * ((1 - u) * u)[:, None] * (c[2] - c[1]) + 3 * (u**2)[:, None] * (c[3] - c[2])
        d2 = 6 * (1 - u)[:, None] * (c[2] - 2 * c[1] + c[0]) + 6 * u[:, None] * (c[3] - 2 * c[2] + c[1])
        den = (d1 * d1).sum(1) + ((q - p) * d2).sum(1)
        u = np.clip(u - ((q - p) * d1).sum(1) / np.where(abs(den) < 1e-9, 1e-9, den), 0, 1)
        u = np.maximum.accumulate(u)
    k = min(max(k, 2), len(p) - 3)
    w = min(6, k, len(p) - 1 - k)
    t = unit(p[k - w] - p[k + w])
    return fit(p[: k + 1], t1, t, tol) + fit(p[k:], -t, t2, tol)


def smooth(p, s):
    """Evens out a line, its ends kept."""
    n = int(s * 3)
    if len(p) < 2 * n + 3:
        return p
    g = np.exp(-0.5 * (np.arange(-n, n + 1) / s) ** 2)
    g /= g.sum()
    a = np.r_[2 * p[0] - p[n:0:-1], p, 2 * p[-1] - p[-2 : -n - 2 : -1]]
    q = np.c_[np.convolve(a[:, 0], g, "valid"), np.convolve(a[:, 1], g, "valid")]
    q[0], q[-1] = p[0], p[-1]
    return q


def half_outline(mask, spec):
    """The right half of the outline, top middle to bottom middle, in drawing units; and the photo-to-drawing step."""
    h, w = mask.shape
    if spec.get("turn"):
        r = cv2.getRotationMatrix2D((w / 2, h / 2), spec["turn"], 1)
        mask = cv2.warpAffine(mask.astype(np.float32), r, (w, h))
        mask = (mask > 0.5).astype(np.uint8)
    else:
        r = np.array([[1.0, 0, 0], [0, 1.0, 0]])
    mask = cv2.copyMakeBorder(mask, 60, 60, 60, 60, cv2.BORDER_CONSTANT)
    xs = np.where(mask.any(0))[0]
    mid = spec.get("axis", (xs[0] + xs[-1]) / 2 - 60) + 60
    scale = WIDE / (xs[-1] - xs[0])
    sdf = cv2.distanceTransform(mask, cv2.DIST_L2, 5) - cv2.distanceTransform(1 - mask, cv2.DIST_L2, 5)
    flip = cv2.warpAffine(sdf, np.array([[-1.0, 0, 2 * mid], [0, 1.0, 0]]), (sdf.shape[1], sdf.shape[0]), borderValue=-99)
    both = {"both": (sdf + flip) / 2, "right": sdf, "left": flip}[spec.get("side", "both")]
    up = 4
    big = cv2.resize(cv2.GaussianBlur(both, (0, 0), 1.2), None, fx=up, fy=up, interpolation=cv2.INTER_CUBIC)
    cs, _ = cv2.findContours((big > 0).astype(np.uint8), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    c = max(cs, key=cv2.contourArea)[:, 0].astype(float) / up
    top = c[:, 1].min()
    c = np.c_[(c[:, 0] - mid) * scale, (c[:, 1] - top) * scale]
    # Round from the top middle, through the right, to the bottom middle.
    near = np.where(abs(c[:, 0]) < 0.3)[0]
    start = near[c[near, 1].argmin()]
    c = np.roll(c, -start, axis=0)
    if c[len(c) // 8, 0] < 0:
        c = np.roll(c[::-1], 1, axis=0)
    near = np.where(abs(c[:, 0]) < 0.3)[0]
    end = near[c[near, 1].argmax()]
    c = c[: end + 1]
    step = np.r_[0, np.cumsum(np.hypot(*np.diff(c, axis=0).T))]
    even = np.arange(0, step[-1], 0.4)
    c = np.c_[np.interp(even, step, c[:, 0]), np.interp(even, step, c[:, 1])]
    c[0, 0] = c[-1, 0] = 0

    def to(x, y):
        x, y = r @ np.array([x, y, 1.0])
        return (x + 60 - mid) * scale, (y + 60 - top) * scale

    return c, to, scale


def outline(c, tol):
    """Smooth curves for half an outline, with its real corners kept."""
    s = smooth(c, 3)
    k = 9
    a, b = s[k:-k] - s[: -2 * k], s[2 * k :] - s[k:-k]
    turn = np.degrees(abs(np.arctan2(a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0], (a * b).sum(1))))
    corners = []
    for i in np.argsort(-turn):
        if turn[i] < 42:
            break
        if all(abs(i - j) > 2 * k for j in corners):
            corners.append(i)
    cuts = [0, *sorted(i + k for i in corners), len(c) - 1]
    out = []
    for i, (x, y) in enumerate(zip(cuts, cuts[1:])):
        p = smooth(c[x : y + 1], 6)
        n = min(6, len(p) - 1)
        t1 = np.array([1.0, 0]) if i == 0 else unit(p[n] - p[0])
        t2 = np.array([1.0, 0]) if y == cuts[-1] else unit(p[-1 - n] - p[-1])
        out += fit(p, t1, t2, tol)
    return out


# --- drawing ----------------------------------------------------------------
def f(v):
    s = f"{v:.1f}"
    return s[:-2] if s.endswith(".0") else s


class Drawing:
    def __init__(self, mask, spec):
        c, self.to, self.scale = half_outline(mask, spec)
        self.curves = outline(c, 0.28)
        self.off = WIDE / 2 + PAD
        self.high = max(q[:, 1].max() for q in self.curves) + 2 * PAD
        self.parts = []

    def xy(self, x, y):
        x, y = self.to(x, y)
        return x + self.off, y + PAD

    def body(self):
        one = self.curves
        pt = lambda p: f"{f(p[0] + self.off)} {f(p[1] + PAD)}"
        flip = lambda p: np.array([-p[0], p[1]])
        d = "M" + pt(one[0][0]) + "".join(f"C{pt(c[1])} {pt(c[2])} {pt(c[3])}" for c in one)
        d += "".join(f"C{pt(flip(c[2]))} {pt(flip(c[1]))} {pt(flip(c[0]))}" for c in reversed(one)) + "Z"
        return d

    def path(self, d, pad=None, both=False, cls="d", close=False):
        """A line in photo pixels ("M x y C …"), and its mirror image."""
        words = d.replace(",", " ").split()
        for side in (0, 1) if both else (0,):
            out, nums = "", []
            for w in words:
                if w.isalpha():
                    out += w
                else:
                    nums.append(float(w))
                    if len(nums) == 2:
                        x, y = self.xy(*nums)
                        out += f"{f(2 * self.off - x if side else x)} {f(y)} "
                        nums = []
            name = pad[side] if isinstance(pad, (tuple, list)) else pad
            self.add(f'<path class="{cls}" d="{out.strip().replace(" Z", "Z")}{"Z" if close else ""}"/>', name)

    def add(self, mark, pad=None):
        self.parts.append(f'<g data-pad="{pad}">{mark}</g>' if pad else mark)

    def circle(self, x, y, r, pad=None, cls="d"):
        x, y = self.xy(x, y)
        self.add(f'<circle class="{cls}" cx="{f(x)}" cy="{f(y)}" r="{f(r * self.scale)}"/>', pad)

    def box(self, x, y, w, h, r=None, pad=None, cls="d"):
        x, y = self.xy(x, y)
        w, h = w * self.scale, h * self.scale
        r = min(w, h) / 2 if r is None else r * self.scale
        self.add(f'<rect class="{cls}" x="{f(x - w / 2)}" y="{f(y - h / 2)}" width="{f(w)}" height="{f(h)}" rx="{f(r)}"/>', pad)

    def stick(self, x, y, outer, cap, pad):
        x, y = self.xy(x, y)
        s = self.scale
        self.add(f'<circle class="d" cx="{f(x)}" cy="{f(y)}" r="{f(outer * s)}"/><circle class="b" cx="{f(x)}" cy="{f(y)}" r="{f(cap * s)}"/>', pad)

    def face(self, x, y, r, sign, pad):
        x, y = self.xy(x, y)
        r *= self.scale
        k = r * 0.46
        marks = {
            "triangle": f'<path class="s" d="M{f(x)} {f(y - k * 1.1)}L{f(x + k)} {f(y + k * 0.65)}H{f(x - k)}Z"/>',
            "square": f'<rect class="s" x="{f(x - k * 0.8)}" y="{f(y - k * 0.8)}" width="{f(k * 1.6)}" height="{f(k * 1.6)}"/>',
            "round": f'<circle class="s" cx="{f(x)}" cy="{f(y)}" r="{f(k)}"/>',
            "cross": f'<path class="s" d="M{f(x - k * 0.8)} {f(y - k * 0.8)}L{f(x + k * 0.8)} {f(y + k * 0.8)}M{f(x + k * 0.8)} {f(y - k * 0.8)}L{f(x - k * 0.8)} {f(y + k * 0.8)}"/>',
        }
        mark = marks.get(sign) or f'<text x="{f(x)}" y="{f(y + r * 0.43)}" font-size="{f(r * 1.2)}">{sign}</text>'
        self.add(f'<circle class="b" cx="{f(x)}" cy="{f(y)}" r="{f(r)}"/>{mark}', pad)

    def petals(self, x, y, out, half, shoulder, tip):
        """A D-pad of four separate keys, pointed towards the middle."""
        for pad, (ux, uy) in {"up": (0, -1), "down": (0, 1), "left": (-1, 0), "right": (1, 0)}.items():
            at = lambda a, b: " ".join(f(v) for v in self.xy(x + ux * a - uy * b, y + uy * a + ux * b))
            c = half * 0.35
            d = (f"M{at(tip, 0)}L{at(shoulder, half)}L{at(out - c, half)}Q{at(out, half)} {at(out, half - c)}"
                 f"L{at(out, c - half)}Q{at(out, -half)} {at(out - c, -half)}L{at(shoulder, -half)}Z")
            self.add(f'<path class="b" d="{d}"/>', pad)

    def cross(self, x, y, out, half):
        """A one-piece D-pad; each arm can be marked."""
        at = lambda a, b: " ".join(f(v) for v in self.xy(x + a, y + b))
        o, h = out, half
        for pad, pts in {
            "up": [(-h, -h), (-h, -o), (h, -o), (h, -h)], "right": [(h, -h), (o, -h), (o, h), (h, h)],
            "down": [(h, h), (h, o), (-h, o), (-h, h)], "left": [(-h, h), (-o, h), (-o, -h), (-h, -h)],
        }.items():
            self.add(f'<path class="b" d="M{"L".join(at(*p) for p in pts)}"/>', pad)


def elite(g):
    g.path("M 272 104 C 330 74 395 54 440 55 C 475 57 495 69 514 70", ("lb", "rb"), True)
    g.path("M 514 70 L 684 70", None, True)
    g.path("M 514 70 L 514 50", None, True)
    g.path("M 458 62 C 490 92 515 145 540 177 C 552 192 565 197 590 197 L 684 197", None, True)
    g.path("M 176 318 C 180 350 200 372 232 408 L 392 596 C 412 620 418 636 415 656", None, True)
    g.stick(346, 255, 96, 74, "ls")
    g.stick(860, 462, 99, 75, "rs")
    g.circle(505, 476, 109)
    for pad, x, y, w, h in (("up", 505, 404, 76, 66), ("down", 505, 548, 76, 66), ("left", 433, 476, 66, 76), ("right", 577, 476, 66, 76)):
        g.box(x, y, w, h, 8, pad, "b")
    g.circle(685, 133, 49, None, "l")
    g.circle(589, 262, 29, "back", "b")
    g.circle(778, 263, 29, "start", "b")
    g.box(683, 330, 62, 31)
    for y in (450, 472, 494):
        g.box(682, y, 32, 9, None, None, "t")
    for s, x, y in (("Y", 1018, 180), ("X", 930, 265), ("B", 1101, 272), ("A", 1019, 355)):
        g.face(x, y, 45, s, s.lower())


def elite_back(g):
    g.path("M 216 180 C 226 140 245 100 262 70 C 275 48 295 44 320 46 C 345 49 354 62 355 88 L 360 150 C 330 180 280 186 216 180 Z", ("rt", "lt"), True)
    g.path("M 405 78 L 405 108 L 690 108", None, True)
    g.path("M 492 66 L 492 108", None, True)
    g.path("M 202 184 L 200 296 C 201 318 212 328 235 335 L 346 368 C 358 372 362 380 362 392 L 362 466 C 362 476 368 482 380 483", None, True)
    g.path("M 430 606 L 430 690", None, True)
    g.box(691, 75, 76, 14, None, None, "t")
    for x in (402, 980):
        g.box(x, 420, 42, 92)
        g.box(x, 400, 24, 30, None, None, "t")
    for w, x, y in ((48, 596, 440), (48, 786, 440), (62, 690, 560)):
        g.box(x, y, w, 12, None, None, "t")
    g.path("M 395 480 L 514 480 C 523 480 527 485 527 493 L 527 524 C 527 533 523 537 514 537 L 440 537 C 415 539 402 548 391 560 C 378 574 364 570 360 556 C 354 530 358 508 367 496 C 374 485 383 480 395 480 Z", None, True, "b")
    g.path("M 440 550 L 514 550 C 523 550 527 555 527 563 L 527 591 C 527 600 523 604 514 604 L 450 604 C 430 606 422 618 417 636 L 389 736 C 383 754 368 759 355 754 C 342 749 338 737 342 720 L 371 600 C 381 563 400 552 440 550 Z", None, True, "b")
    for s, x, y in (("P1", 576, 509), ("P2", 576, 577), ("P3", 806, 509), ("P4", 806, 577), ("RT", 285, 222), ("LT", 1095, 222)):
        label(g, s, x, y)


def label(g, s, x, y):
    x, y = g.xy(x, y)
    g.add(f'<text x="{f(x)}" y="{f(y + 3)}" font-size="11">{s}</text>')


def one(g):
    g.path("M 254 126 C 322 86 392 62 442 62 C 476 62 502 74 530 74", ("lb", "rb"), True)
    g.path("M 530 74 L 713 74", None, True)
    g.path("M 530 74 L 530 52", None, True)
    g.path("M 466 66 C 502 106 540 166 578 196 C 592 207 608 210 632 210 L 713 210", None, True)
    g.stick(365, 277, 96, 75, "ls")
    g.stick(893, 482, 97, 75, "rs")
    g.circle(535, 500, 113)
    g.cross(535, 500, 97, 33)
    g.circle(713, 143, 53, None, "l")
    g.circle(614, 279, 31, "back", "b")
    g.circle(812, 279, 31, "start", "b")
    for s, x, y in (("Y", 1064, 190), ("X", 970, 280), ("B", 1157, 285), ("A", 1064, 372)):
        g.face(x, y, 47, s, s.lower())


def one_back(g):
    g.path("M 555 294 C 562 266 580 224 596 207 C 611 196 645 196 655 207 C 662 234 662 262 657 284 C 626 293 590 298 555 294 Z", ("rt", "lt"), True)
    g.path("M 530 312 C 590 326 690 302 714 250", None, True)
    g.path("M 697 222 L 697 241 L 916 241", None, True)
    g.path("M 766 208 L 766 241", None, True)
    g.box(916, 213, 52, 10, None, None, "t")
    g.path("M 730 241 L 733 494 C 733 508 740 514 753 514 L 916 514", None, True)
    g.box(916, 583, 48, 9, None, None, "t")
    g.path("M 639 318 C 636 400 622 490 600 562 C 574 650 536 780 504 886", None, True)
    label(g, "RT", 588, 350)
    label(g, "LT", 1244, 350)


def x360(g):
    g.path("M 114 72 C 157 42 203 26 238 31", ("lb", "rb"), True)
    g.path("M 238 31 C 290 46 330 80 415 81", None, True)
    g.stick(181, 140, 72, 50, "ls")
    g.stick(527, 281, 76, 53, "rs")
    g.circle(295, 278, 82)
    g.cross(295, 278, 61, 23)
    g.circle(415, 149, 38, None, "l")
    g.box(328, 149, 45, 31, None, "back", "b")
    g.box(502, 149, 45, 31, None, "start", "b")
    for s, x, y in (("Y", 645, 81), ("X", 583, 143), ("B", 707, 143), ("A", 646, 206)):
        g.face(x, y, 27, s, s.lower())


def ds4(g):
    g.path("M 205 51 C 260 44 335 44 390 48", ("lb", "rb"), True)
    g.path("M 505 66 L 505 306 C 505 332 517 345 543 345 L 754 345", None, True)
    g.path("M 548 109 L 754 109", None, True, "l")
    g.path("M 11 760 C 60 830 150 856 232 851 C 275 848 300 838 318 820", None, True)
    for x in (284, 1225):
        g.circle(x, 292, 176)
    g.petals(284, 292, 128, 41, 66, 25)
    g.stick(513, 498, 134, 92, "ls")
    g.stick(995, 498, 134, 92, "rs")
    g.box(447, 144, 48, 86, None, "back", "b")
    g.box(1061, 144, 48, 86, None, "start", "b")
    g.circle(754, 504, 41)
    for y, xs in ((383, (700, 727, 754, 781, 808)), (402, (713, 740, 767, 794)), (421, (727, 754, 781))):
        for x in xs:
            g.circle(x, y, 5.5, None, "t")
    for s, pad, x, y in (("triangle", "y", 1225, 183), ("square", "x", 1115, 293), ("round", "b", 1336, 293), ("cross", "a", 1225, 402)):
        g.face(x, y, 53, s, pad)


def dualsense(g):
    g.path("M 160 143 C 200 133 240 128 272 129", ("lb", "rb"), True)
    g.path("M 306 142 C 380 122 430 117 480 117", None, True)
    g.path("M 306 142 C 304 152 305 160 307 170 L 326 268 C 331 289 341 298 362 298", None, True, "l")
    g.path("M 362 298 L 480 298", None, True)
    g.path("M 330 284 C 308 328 268 352 243 398 C 205 470 172 590 124 658", None, True)
    g.petals(217, 269, 70, 23, 39, 15)
    g.stick(345, 385, 53, 38, "ls")
    g.stick(615, 385, 53, 38, "rs")
    g.box(283, 176, 23, 39, None, "back", "b")
    g.box(677, 176, 23, 39, None, "start", "b")
    g.circle(480, 381, 19)
    g.box(480, 431, 41, 10)
    for y, xs in ((324, (449, 464.5, 480, 495.5, 511)), (337, (457, 472, 488, 503))):
        for x in xs:
            g.circle(x, y, 3.4, None, "t")
    for s, pad, x, y in (("triangle", "y", 743, 207), ("square", "x", 681, 269), ("round", "b", 805, 269), ("cross", "a", 743, 331)):
        g.face(x, y, 28, s, pad)


def switch2(g):
    g.path("M 158 124 C 142 160 142 214 149 262 C 160 332 206 398 252 442 C 268 457 284 463 308 463 L 497 463", None, True)
    g.path("M 170 134 C 214 101 265 88 330 84", ("lb", "rb"), True, "h")
    g.stick(262, 233, 70, 54, "ls")
    g.stick(604, 357, 70, 54, "rs")
    g.cross(371, 356, 68, 22)
    g.circle(392, 166, 21, "back", "b")
    g.circle(602, 166, 21, "start", "b")
    g.path("M 383 166 L 401 166", "back", False, "s")
    g.path("M 593 166 L 611 166 M 602 157 L 602 175", "start", False, "s")
    g.box(444, 233, 36, 36, 7)
    g.circle(444, 233, 10)
    g.circle(550, 234, 23)
    g.box(497, 423, 36, 36, 7)
    x, y = g.xy(497, 423)
    g.add(f'<text x="{f(x)}" y="{f(y + 3.2)}" font-size="9">C</text>')
    for s, x, y in (("X", 722, 173), ("Y", 652, 233), ("A", 792, 233), ("B", 722, 294)):
        g.face(x, y, 35, s, s.lower())


def steam(g):
    g.path("M 254 89 C 290 69 330 62 372 59", ("lb", "rb"), True)
    g.path("M 242 650 C 232 560 240 430 262 340 C 274 280 295 258 335 257 L 384 257", None, True)
    g.path("M 490 257 L 558 257", None, True)
    g.cross(296, 172, 64, 23)
    g.stick(435, 232, 56, 42, "ls")
    g.stick(681, 232, 56, 42, "rs")
    g.path("M 340 300 L 474 320 C 490 323 497 333 496 348 L 482 472 C 480 488 470 496 455 494 L 320 475 C 304 472 296 462 298 446 L 313 322 C 315 306 325 298 340 300 Z", None, True, "b")
    g.box(407, 111, 54, 26, None, "back", "b")
    g.box(709, 111, 54, 26, None, "start", "b")
    g.circle(558, 171, 29, None, "l")
    g.circle(558, 111, 4, None, "t")
    g.box(558, 400, 72, 32)
    for x in (544, 558, 572):
        g.circle(x, 400, 3.6, None, "t")
    for s, x, y in (("Y", 820, 124), ("X", 771, 172), ("B", 870, 173), ("A", 821, 222)):
        g.face(x, y, 26, s, s.lower())


def steam_back(g):
    # Where things are was measured on a diagram of its back 541 wide, its
    # middle at 1035.5; the outline is the front's.
    at = lambda x, y: (558.5 + (x - 1035.5) * 1.558, 45 + (y - 147) * 1.558)

    def line(d, *rest):
        out, nums = [], []
        for w in d.split():
            if w.isalpha():
                out.append(w)
            else:
                nums.append(float(w))
                if len(nums) == 2:
                    out += [str(v) for v in at(*nums)]
                    nums = []
        g.path(" ".join(out), *rest)

    line("M 838 183 C 850 163 880 153 905 153 C 916 153 920 158 920 166 L 919 176", ("rb", "lb"), True)
    line("M 836 191 C 850 174 885 169 908 171 C 917 172 920 176 919 184 C 914 214 882 228 852 227 C 834 226 829 220 829 211 C 829 202 831 196 836 191 Z", ("rt", "lt"), True)
    line("M 921 161 L 1035.5 161", None, True)
    line("M 916 208 L 929 199 C 932 196 935 195 940 195 L 1035.5 195", None, True)
    for x, y in ((965, 211), (829, 281), (808, 492)):
        for side in (x, 2071 - x):
            g.circle(*at(side, y), 9)
    g.box(*at(1035.5, 161), 38, 8, None, None, "t")
    g.box(*at(1035.5, 211), 98, 29)
    for x in (1013, 1035.5, 1058):
        g.circle(*at(x, 211), 6, None, "t")
    line("M 894 331 C 908 331 916 343 914 358 C 911 373 898 387 890 389 C 880 388 874 374 875 358 C 876 342 882 331 894 331 Z", None, True, "b")
    line("M 874 407 C 883 408 888 421 886 437 C 884 453 877 464 868 463 C 859 462 854 449 856 433 C 858 417 865 406 874 407 Z", None, True, "b")
    for s, x, y in (("R4", 934, 362), ("L4", 1137, 362), ("R5", 906, 438), ("L5", 1165, 438), ("R2", 872, 246), ("L2", 1199, 246)):
        label(g, s, *at(x, y))


DRAW = {
    "xbox-elite": ("elite", elite, {"turn": 0.7, "side": "right"}),
    "xbox-elite-back": ("eliteback", elite_back, {}),
    "xbox-one": ("one", one, {}),
    "xbox-one-back": ("oneback", one_back, {}),
    "xbox-360": ("x360", x360, {"side": "left"}),
    "dualshock-4": ("ds4", ds4, {}),
    "dualsense": ("dualsense", dualsense, {}),
    "switch-2-pro": ("switch2", switch2, {}),
    "steam-controller": ("steam", steam, {}),
    "steam-controller-back": ("steam", steam_back, {}),
}


def main():
    src = Path(sys.argv[1])
    out = {}
    for name, (photo, draw, spec) in DRAW.items():
        g = Drawing(np.load(src / f"{photo}.npy"), spec)
        draw(g)
        out[name] = {"w": WIDE + 2 * PAD, "h": round(g.high, 1), "body": g.body(), "parts": "".join(g.parts)}
        print(name, len(g.curves), "curves per half", len(out[name]["body"]) + len(out[name]["parts"]), "bytes")
    lines = ",\n".join(f"  {json.dumps(k)}: {json.dumps(v)}" for k, v in out.items())
    to = Path(__file__).resolve().parents[2] / "ui/js/controller-drawings.js"
    to.write_text(
        "// @ts-check\n// Controllers' outlines and where their buttons are. Made by\n"
        "// tools/controllers/trace.py: change that and run it again, not this.\n"
        "// data-pad says which button a part is (gamepad.rs).\n\n"
        "/** @type {Record<string, {w: number, h: number, body: string, parts: string}>} */\n"
        f"export const CONTROLLER_DRAWINGS = {{\n{lines},\n}};\n", encoding="utf-8")


if __name__ == "__main__":
    main()
