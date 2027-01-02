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


def front_fits(g, axis, low, front_axis, front_low, k):
    """For a back drawn on its front's outline: reads its photo's pixels, where
    its middle and lowest point are at axis and low, as the front photo's."""
    to = g.to
    g.to = lambda x, y: to(front_axis + (x - axis) * k, front_low + (y - low) * k)
    g.scale *= k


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


def series(g):
    g.path("M 216 150 C 248 130 292 115 350 112", ("lb", "rb"), True)
    g.stick(281, 236, 46, 34, "ls")
    g.stick(565, 346, 46, 34, "rs")
    g.circle(373, 354, 57)
    for pad, x, y, w, h in (("up", 373, 318, 40, 34), ("down", 373, 390, 40, 34), ("left", 337, 354, 34, 38), ("right", 409, 354, 34, 38)):
        g.box(x, y, w, h, 4, pad, "b")
    g.circle(468, 161, 28, None, "l")
    g.circle(415, 234, 17, "back", "b")
    g.circle(521, 234, 17, "start", "b")
    g.box(468, 274, 41, 25)
    for s, x, y in (("Y", 656, 187), ("X", 606, 236), ("B", 705, 238), ("A", 656, 286)):
        g.face(x, y, 25, s, s.lower())


def series_back(g):
    g.path("M 228 120 C 234 104 252 88 280 82 C 312 80 344 84 356 92 C 361 102 354 130 340 148 C 324 168 300 181 270 184 C 246 186 230 181 225 168 C 220 150 222 134 228 120 Z", ("rt", "lt"), True)
    g.path("M 217 146 C 214 176 224 195 262 193 C 318 190 352 152 364 94", None, True)
    g.path("M 364 94 L 558 94", None, True)
    g.path("M 433 52 L 433 94", None, True)
    g.box(558, 72, 54, 12, None, None, "t")
    g.path("M 388 96 L 390 330 C 390 342 396 346 406 346 L 558 346", None, True)
    g.box(558, 404, 38, 7, None, None, "t")
    g.path("M 273 194 C 276 262 272 312 258 362 C 235 442 206 580 188 674", None, True)
    label(g, "RT", 241, 226)
    label(g, "LT", 875, 226)


def switch1(g):
    g.path("M 190 104 C 250 68 334 48 428 41", ("lb", "rb"), True)
    g.path("M 428 41 L 580 41", None, True)
    g.path("M 137 241 C 200 330 268 420 334 510", None, True)
    g.stick(304, 228, 77, 57, "ls")
    g.stick(712, 364, 77, 57, "rs")
    g.cross(425, 364, 73, 25)
    g.circle(456, 150, 24, "back", "b")
    g.circle(703, 150, 24, "start", "b")
    g.path("M 445 150 L 467 150", "back", False, "s")
    g.path("M 692 150 L 714 150 M 703 139 L 703 161", "start", False, "s")
    g.box(509, 226, 40, 40, 6)
    g.circle(509, 226, 12)
    g.circle(651, 226, 27)
    for s, x, y in (("X", 844, 158), ("Y", 766, 226), ("A", 922, 226), ("B", 844, 294)):
        g.face(x, y, 37, s, s.lower())


def switch1_back(g):
    g.path("M 168 160 C 220 122 310 108 408 122", ("rb", "lb"), True)
    g.path("M 163 180 C 205 152 300 136 388 140 L 350 236 C 290 242 216 240 186 216 C 171 202 163 192 163 180 Z", ("rt", "lt"), True)
    g.path("M 440 86 C 408 130 372 180 350 236 L 617 236", None, True)
    g.box(617, 112, 66, 15, None, None, "t")
    g.circle(692, 110, 13)
    g.path("M 104 350 C 142 372 202 386 250 406 C 308 430 338 480 342 574", None, True)
    label(g, "ZR", 238, 282)
    label(g, "ZL", 996, 282)


def switch2_back(g):
    front_fits(g, 726.5, 687, 496.5, 665, 0.949)
    g.path("M 372 119 C 420 113 478 108 522 102 C 530 90 538 82 548 76", ("rt", "lt"), True)
    g.path("M 522 102 C 600 96 660 95 726.5 95", None, True)
    g.path("M 428 320 C 440 315 456 318 465 329 C 486 353 505 385 508 415 C 508 440 500 462 491 469 C 483 474 476 469 470 458 C 458 435 441 421 420 405 C 408 393 406 378 411 362 Z", None, True, "b")
    g.circle(726.5, 470, 9)
    for s, x, y in (("GR", 548, 392), ("GL", 905, 392), ("ZR", 440, 146), ("ZL", 1013, 146)):
        label(g, s, x, y)


def dualsense_back(g):
    front_fits(g, 431, 619, 479.5, 669, 1.063)
    g.path("M 137 124 C 168 110 210 107 240 114 L 241 150 C 238 171 222 180 190 180 C 155 180 140 168 133 146 Z", ("rt", "lt"), True)
    g.path("M 241 130 C 310 113 370 109 431 109", None, True)
    g.box(431, 119, 52, 8, None, None, "t")
    g.circle(484, 353, 6)
    g.path("M 54 566 C 76 553 110 560 122 580 C 129 594 132 604 136 614", None, True)
    label(g, "R2", 190, 214)
    label(g, "L2", 672, 214)


def ds4_back(g):
    g.path("M 207 64 C 250 74 346 76 389 62 L 382 122 C 375 165 340 187 295 187 C 250 187 218 165 212 128 Z", ("rt", "lt"), True)
    g.path("M 500 56 C 500 70 512 76 530 76 L 730 76", None, True)
    g.path("M 730 98 L 516 98 C 496 98 489 115 504 125 C 560 141 650 159 730 159", None, True, "l")
    g.box(730, 198, 98, 40, 8)
    g.box(730, 201, 62, 13, None, None, "t")
    for x, y in ((389, 216), (1070, 216), (139, 805), (1321, 805)):
        g.circle(x, y, 20)
    g.circle(1017, 232, 9, None, "t")
    g.box(730, 452, 626, 100, 14)
    label(g, "R2", 295, 234)
    label(g, "L2", 1165, 234)


def x360_back(g):
    front_fits(g, 571.5, 673, 415, 552, 0.9376)
    g.path("M 284 136 C 320 114 362 106 404 108", ("rb", "lb"), True)
    g.path("M 404 108 C 440 124 480 138 520 140 L 571.5 140", None, True)
    g.path("M 332 114 C 346 110 364 111 377 116 L 372 150 C 369 161 360 165 346 164 C 332 163 324 160 323 150 Z", ("rt", "lt"), True)
    g.path("M 571.5 152 L 492 152 C 478 152 470 160 470 172 L 470 470 C 470 492 478 501 492 501 L 571.5 501", None, True, "b")
    g.path("M 471 474 L 571.5 474", None, True)
    g.box(571.5, 169, 88, 11, None, None, "t")
    for x, y, r in ((452, 181, 9), (247, 370, 16), (201, 628, 15)):
        g.circle(x, y, r)
        g.circle(1143 - x, y, r)
    label(g, "RT", 345, 196)
    label(g, "LT", 798, 196)


def edge(g):
    g.path("M 226 187 C 260 178 292 174 320 173", ("lb", "rb"), True)
    g.path("M 345 174 C 390 163 450 159 500 159", None, True)
    g.path("M 346 174 C 350 212 365 258 366 286 C 366 302 362 311 356 318", None, True, "l")
    g.path("M 368 296 C 376 316 394 320 415 320 L 500 320", None, True)
    g.path("M 356 320 C 338 330 322 348 308 376 C 286 428 244 510 212 630", None, True)
    g.petals(273, 290, 60, 20, 33, 13)
    g.stick(389, 388, 52, 35, "ls")
    g.stick(611, 388, 52, 35, "rs")
    g.box(332, 211, 19, 35, None, "back", "b")
    g.box(668, 211, 19, 35, None, "start", "b")
    g.circle(500, 386, 17)
    g.box(500, 429, 38, 9)
    for y, xs in ((336, (474, 487, 500, 513, 526)), (348, (480.5, 493.5, 506.5, 519.5))):
        for x in xs:
            g.circle(x, y, 3.2, None, "t")
    g.path("M 356 471 C 374 464 396 464 415 471", None, True)
    for s, pad, x, y in (("triangle", "y", 727, 235), ("square", "x", 674, 289), ("round", "b", 780, 289), ("cross", "a", 727, 343)):
        g.face(x, y, 24, s, pad)


def edge_back(g):
    g.path("M 887 224 C 890 208 905 200 926 199 C 950 199 965 206 968 216 L 967 240 C 962 257 945 262 925 262 C 900 262 890 250 886 238 Z", ("rt", "lt"), True)
    g.box(1000, 260, 18, 54)
    g.box(1000, 252, 10, 18, None, None, "t")
    g.box(1225, 260, 18, 54)
    g.box(1225, 252, 10, 18, None, None, "t")
    g.path("M 866 594 C 894 500 924 420 945 358 C 958 326 980 314 1012 313 L 1112.5 313", None, True)
    g.path("M 976 358 C 966 396 962 424 961 460", None, True)
    g.path("M 998 351 C 1003 346 1010 347 1017 355 C 1029 369 1037 388 1041 400 C 1041 409 1031 408 1023 399 C 1010 384 1000 368 998 351 Z", None, True, "b")
    g.box(1112.5, 434, 32, 14)
    g.circle(1112.5, 373, 3, None, "t")
    for s, x, y in (("RB", 1008, 424), ("LB", 1217, 424), ("R2", 922, 284), ("L2", 1303, 284)):
        label(g, s, x, y)


def steam15(g):
    g.path("M 205 124 C 232 106 262 98 310 95", ("lb", "rb"), True, "h")
    g.path("M 222 112 C 300 101 400 103 481 103", None, True)
    g.path("M 349 143 L 481 143", None, True)
    g.path("M 158 232 C 150 320 176 470 250 601", None, True)
    g.path("M 274 330 L 340 410 C 350 424 362 433 382 434 L 481 434", None, True)
    g.circle(266, 228, 99, None, "b")
    g.cross(266, 228, 80, 15)
    g.circle(697, 228, 99, "rs", "b")
    g.stick(391, 341, 63, 46, "ls")
    g.circle(481, 210, 31, None, "l")
    g.box(415, 221, 44, 25, None, "back", "b")
    g.box(547, 221, 44, 25, None, "start", "b")
    for s, x, y in (("Y", 575, 297), ("X", 531, 341), ("B", 619, 342), ("A", 575, 386)):
        g.face(x, y, 21, s, s.lower())


def steam15_back(g):
    g.path("M 268 156 C 272 140 290 126 330 113 C 360 108 394 113 406 108 L 428 86", ("rb", "lb"), True)
    g.path("M 283 140 C 320 128 380 128 404 141 C 411 160 405 185 390 200 C 360 217 315 217 297 200 C 284 185 281 160 283 140 Z", ("rt", "lt"), True)
    g.path("M 404 150 L 452 113 C 460 109 468 108 476 108 L 581 108", None, True)
    g.path("M 581 178 L 475 180 C 445 184 435 210 425 232 C 410 262 380 262 350 290 C 332 305 328 330 326 400 C 324 470 330 492 350 492 C 385 492 405 440 432 422 L 581 422", None, True, "b")
    g.path("M 424 290 C 420 350 432 380 428 420", None, True)
    g.box(581, 97, 64, 12, None, None, "t")
    g.box(581, 437, 60, 8, None, None, "t")
    for x, y in ((245, 297), (230, 516)):
        g.circle(x, y, 10)
        g.circle(1162 - x, y, 10)
    for s, x, y in (("RG", 376, 370), ("LG", 786, 370), ("RT", 322, 246), ("LT", 840, 246)):
        label(g, s, x, y)


DRAW = {
    "xbox-series": ("series", series, {}),
    "xbox-series-back": ("seriesback", series_back, {}),
    "xbox-one": ("one", one, {}),
    "xbox-one-back": ("oneback", one_back, {}),
    "xbox-elite": ("elite", elite, {"turn": 0.7, "side": "right"}),
    "xbox-elite-back": ("eliteback", elite_back, {}),
    "xbox-360": ("x360", x360, {"side": "left"}),
    "xbox-360-back": ("x360", x360_back, {"side": "left"}),
    "dualshock-4": ("ds4", ds4, {}),
    "dualshock-4-back": ("ds4back", ds4_back, {}),
    "dualsense": ("dualsense", dualsense, {}),
    "dualsense-back": ("dualsense", dualsense_back, {}),
    "dualsense-edge": ("edge", edge, {"side": "left", "axis": 500}),
    "dualsense-edge-back": ("edgeback", edge_back, {"side": "right", "axis": 1112.5}),
    "switch-pro": ("switch1", switch1, {}),
    "switch-pro-back": ("switch1back", switch1_back, {}),
    "switch-2-pro": ("switch2", switch2, {}),
    "switch-2-pro-back": ("switch2", switch2_back, {}),
    "steam-controller": ("steam", steam, {}),
    "steam-controller-back": ("steam", steam_back, {}),
    "steam-controller-2015": ("steam15", steam15, {}),
    "steam-controller-2015-back": ("steam15back", steam15_back, {}),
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
