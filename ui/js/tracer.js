// Finds a mouse's outline in a photo, for "Make a drawing of your mouse".
// No libraries: the photo is read from a canvas and worked on as plain
// arrays, at most WORK pixels on its long side.
//
// 1. Background: the colours around the photo's edge (or outside the box
//    the user drew), so white, dark, gradient and checkered backgrounds all
//    work.
// 2. Every pixel gets its distance to the nearest background colour; above
//    a threshold (picked from the photo, moved by the sensitivity slider)
//    it may be mouse.
// 3. Small gaps along the mouse's edge are closed, then the background is
//    filled in from the edges: whatever it can't reach is mouse, so holes
//    (a mesh shell) are filled too.
// 4. The biggest piece is kept, the cable is cut off, the user's brush
//    strokes are added or taken away, and the edge is smoothed.
// 5. The edge is walked into a line, which is then moved onto the photo's
//    real edge, to a fraction of a pixel (refine), and its wobble taken out
//    while real corners and curves stay (steady). A mouse that is a mirror
//    image left to right is drawn as one.

/** Long side of the working copy, in pixels. */
export const WORK = 560;

/**
 * @typedef {{
 *   sensitivity?: number,            // 0–100, 50 picks the photo's own threshold
 *   box?: [number, number, number, number] | null,  // in working pixels
 *   strokes?: {x: number, y: number, r: number, add: boolean}[],  // in working pixels
 * }} TraceOptions
 * cropped: the mouse runs off the photo. sharp: how suddenly the photo
 * changes along the outline (higher: a real edge, not a soft shadow's).
 * @typedef {{w: number, h: number, mask: Uint8Array, outline: [number, number][], bounds: [number, number, number, number], cropped: boolean, sharp: number}} Trace
 */

/**
 * A working copy of an image: its pixels at most WORK on the long side.
 * @param {HTMLImageElement | HTMLCanvasElement | ImageBitmap} img
 * @returns {{w: number, h: number, rgb: Uint8ClampedArray, scale: number}}
 */
export function workingCopy(img) {
  const iw = 'naturalWidth' in img ? img.naturalWidth : img.width;
  const ih = 'naturalHeight' in img ? img.naturalHeight : img.height;
  const scale = Math.min(1, WORK / Math.max(iw, ih));
  const w = Math.max(1, Math.round(iw * scale));
  const h = Math.max(1, Math.round(ih * scale));
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const g = /** @type {CanvasRenderingContext2D} */ (c.getContext('2d', { willReadFrequently: true }));
  // Transparent parts of a PNG count as white background.
  g.fillStyle = '#fff';
  g.fillRect(0, 0, w, h);
  g.drawImage(img, 0, 0, w, h);
  return { w, h, rgb: g.getImageData(0, 0, w, h).data, scale };
}

/**
 * Median of each channel over a sliding window along a line of colours,
 * so a cable or the mouse touching the edge doesn't count as background.
 * @param {number[][]} line
 * @param {number} win
 */
function medianLine(line, win) {
  const n = line.length;
  return line.map((_, i) => {
    const part = line.slice(Math.max(0, i - win), Math.min(n, i + win + 1));
    return [0, 1, 2].map((c) => {
      const v = part.map((p) => p[c]).sort((x, y) => x - y);
      return v[v.length >> 1];
    });
  });
}

/**
 * What the background would look like behind every pixel: the colours along
 * the four edges of the photo (or box), cleaned up, and blended across the
 * middle (a Coons patch), so gradient and vignetted backgrounds work.
 * @param {Uint8ClampedArray} px  RGBA
 * @param {number} w
 * @param {number} h
 * @param {[number, number, number, number]} box
 * @returns {Float32Array} RGB per pixel
 */
function backgroundModel(px, w, h, box) {
  const [x0, y0, x1, y1] = box;
  const bw = x1 - x0, bh = y1 - y0;
  const band = Math.max(2, Math.round(Math.max(bw, bh) / 150));
  const at = (/** @type {number} */ x, /** @type {number} */ y) => {
    const i = (Math.min(h - 1, Math.max(0, y)) * w + Math.min(w - 1, Math.max(0, x))) * 4;
    return [px[i], px[i + 1], px[i + 2]];
  };
  const mean = (/** @type {number[][]} */ cs) => [0, 1, 2].map((c) => cs.reduce((t, p) => t + p[c], 0) / cs.length);
  /** @param {(k: number, j: number) => number[]} get @param {number} len */
  const line = (get, len) => {
    const out = [];
    for (let k = 0; k < len; k++) {
      const cs = [];
      for (let j = 0; j < band; j++) cs.push(get(k, j));
      out.push(mean(cs));
    }
    return medianLine(out, Math.max(3, Math.round(len * 0.12)));
  };
  const top = line((k, j) => at(x0 + k, y0 + j), bw);
  const bot = line((k, j) => at(x0 + k, y1 - 1 - j), bw);
  const left = line((k, j) => at(x0 + j, y0 + k), bh);
  const right = line((k, j) => at(x1 - 1 - j, y0 + k), bh);
  const c00 = top[0], c10 = top[bw - 1], c01 = bot[0], c11 = bot[bw - 1];
  const out = new Float32Array(w * h * 3);
  for (let y = 0; y < h; y++) {
    const yy = Math.min(bh - 1, Math.max(0, y - y0));
    const v = bh > 1 ? yy / (bh - 1) : 0;
    for (let x = 0; x < w; x++) {
      const xx = Math.min(bw - 1, Math.max(0, x - x0));
      const u = bw > 1 ? xx / (bw - 1) : 0;
      const o = (y * w + x) * 3;
      for (let c = 0; c < 3; c++) {
        out[o + c] =
          (1 - v) * top[xx][c] + v * bot[xx][c] + (1 - u) * left[yy][c] + u * right[yy][c] -
          ((1 - u) * (1 - v) * c00[c] + u * (1 - v) * c10[c] + (1 - u) * v * c01[c] + u * v * c11[c]);
      }
    }
  }
  return out;
}

/**
 * Otsu's threshold on a distance map: the value that best splits it in two.
 * @param {Float32Array} d
 */
function otsu(d) {
  const bins = 256;
  let max = 0;
  for (const v of d) if (v > max) max = v;
  if (!max) return 1;
  const hist = new Float64Array(bins);
  for (const v of d) hist[Math.min(bins - 1, Math.floor((v / max) * bins))]++;
  const total = d.length;
  let sum = 0;
  for (let i = 0; i < bins; i++) sum += i * hist[i];
  let sumB = 0, wB = 0, best = 0, at = 0;
  for (let i = 0; i < bins; i++) {
    wB += hist[i];
    if (!wB) continue;
    const wF = total - wB;
    if (!wF) break;
    sumB += i * hist[i];
    const mB = sumB / wB, mF = (sum - sumB) / wF;
    const between = wB * wF * (mB - mF) * (mB - mF);
    if (between > best) {
      best = between;
      at = i;
    }
  }
  return ((at + 0.5) / bins) * max;
}

/**
 * Square dilate (grow) or erode (shrink) of a 0/1 mask by r pixels, with a
 * summed-area table so it's quick at any size.
 * @param {Uint8Array} m
 * @param {number} w
 * @param {number} h
 * @param {number} r
 * @param {boolean} grow
 */
function morph(m, w, h, r, grow) {
  if (r < 1) return m;
  const s = new Int32Array((w + 1) * (h + 1));
  for (let y = 0; y < h; y++) {
    let row = 0;
    for (let x = 0; x < w; x++) {
      row += m[y * w + x];
      s[(y + 1) * (w + 1) + x + 1] = s[y * (w + 1) + x + 1] + row;
    }
  }
  const out = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) {
    const ya = Math.max(0, y - r), yb = Math.min(h, y + r + 1);
    for (let x = 0; x < w; x++) {
      const xa = Math.max(0, x - r), xb = Math.min(w, x + r + 1);
      const n = s[yb * (w + 1) + xb] - s[ya * (w + 1) + xb] - s[yb * (w + 1) + xa] + s[ya * (w + 1) + xa];
      out[y * w + x] = grow ? (n > 0 ? 1 : 0) : (n === (yb - ya) * (xb - xa) ? 1 : 0);
    }
  }
  return out;
}

/**
 * Each pixel becomes what most of the pixels within r of it are (a box),
 * which rounds off spikes and fills notches along the edge without moving
 * the edge itself.
 * @param {Uint8Array} m
 * @param {number} w
 * @param {number} h
 * @param {number} r
 */
function majority(m, w, h, r) {
  if (r < 1) return m;
  const s = new Int32Array((w + 1) * (h + 1));
  for (let y = 0; y < h; y++) {
    let row = 0;
    for (let x = 0; x < w; x++) {
      row += m[y * w + x];
      s[(y + 1) * (w + 1) + x + 1] = s[y * (w + 1) + x + 1] + row;
    }
  }
  const out = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) {
    const ya = Math.max(0, y - r), yb = Math.min(h, y + r + 1);
    for (let x = 0; x < w; x++) {
      const xa = Math.max(0, x - r), xb = Math.min(w, x + r + 1);
      const n = s[yb * (w + 1) + xb] - s[ya * (w + 1) + xb] - s[yb * (w + 1) + xa] + s[ya * (w + 1) + xa];
      out[y * w + x] = 2 * n > (yb - ya) * (xb - xa) ? 1 : 0;
    }
  }
  return out;
}

/**
 * Keeps the biggest connected piece of a mask.
 * @param {Uint8Array} m
 * @param {number} w
 * @param {number} h
 */
function biggest(m, w, h) {
  const label = new Int32Array(w * h);
  const stack = new Int32Array(w * h);
  let best = 0, bestSize = 0, next = 0;
  for (let i = 0; i < w * h; i++) {
    if (!m[i] || label[i]) continue;
    next++;
    let top = 0, size = 0;
    stack[top++] = i;
    label[i] = next;
    while (top) {
      const p = stack[--top];
      size++;
      const x = p % w, y = (p - x) / w;
      if (x > 0 && m[p - 1] && !label[p - 1]) { label[p - 1] = next; stack[top++] = p - 1; }
      if (x < w - 1 && m[p + 1] && !label[p + 1]) { label[p + 1] = next; stack[top++] = p + 1; }
      if (y > 0 && m[p - w] && !label[p - w]) { label[p - w] = next; stack[top++] = p - w; }
      if (y < h - 1 && m[p + w] && !label[p + w]) { label[p + w] = next; stack[top++] = p + w; }
    }
    if (size > bestSize) {
      bestSize = size;
      best = next;
    }
  }
  const out = new Uint8Array(w * h);
  for (let i = 0; i < w * h; i++) out[i] = label[i] === best && best ? 1 : 0;
  return out;
}

/**
 * Cuts a cable off the top or bottom: rows much narrower than the mouse.
 * @param {Uint8Array} m
 * @param {number} w
 * @param {number} h
 */
function cutCable(m, w, h) {
  const widths = new Int32Array(h);
  let max = 0;
  for (let y = 0; y < h; y++) {
    let n = 0;
    for (let x = 0; x < w; x++) n += m[y * w + x];
    widths[y] = n;
    if (n > max) max = n;
  }
  const limit = 0.12 * max;
  for (const dir of [1, -1]) {
    let y = dir > 0 ? 0 : h - 1;
    while (y >= 0 && y < h && widths[y] === 0) y += dir;
    while (y >= 0 && y < h && widths[y] > 0 && widths[y] < limit) {
      m.fill(0, y * w, y * w + w);
      y += dir;
    }
  }
}

/**
 * The edge of a mask as a closed line (Moore neighbour tracing), from its
 * top-left pixel round clockwise.
 * @param {Uint8Array} m
 * @param {number} w
 * @param {number} h
 * @returns {[number, number][]}
 */
export function edge(m, w, h) {
  let start = -1;
  for (let i = 0; i < w * h; i++) if (m[i]) { start = i; break; }
  if (start < 0) return [];
  const at = (/** @type {number} */ x, /** @type {number} */ y) => x >= 0 && y >= 0 && x < w && y < h && m[y * w + x] === 1;
  // Neighbours clockwise from west.
  const dx = [-1, -1, 0, 1, 1, 1, 0, -1];
  const dy = [0, -1, -1, -1, 0, 1, 1, 1];
  const dirOf = (/** @type {number} */ ox, /** @type {number} */ oy) => {
    for (let k = 0; k < 8; k++) if (dx[k] === ox && dy[k] === oy) return k;
    return 0;
  };
  let x = start % w, y = (start - x) / w;
  const sx = x, sy = y;
  // The pixel we came from (background): west of the first one.
  let bx = x - 1, by = y;
  /** @type {[number, number][]} */
  const out = [[x, y]];
  for (let steps = 0; steps < w * h * 4; steps++) {
    const bd = dirOf(bx - x, by - y);
    let moved = false;
    for (let k = 1; k <= 8; k++) {
      const d = (bd + k) % 8;
      const nx = x + dx[d], ny = y + dy[d];
      if (at(nx, ny)) {
        // The neighbour checked just before is background: the next backtrack.
        const pd = (d + 7) % 8;
        bx = x + dx[pd];
        by = y + dy[pd];
        x = nx;
        y = ny;
        moved = true;
        break;
      }
    }
    if (!moved || (x === sx && y === sy)) break;
    out.push([x, y]);
  }
  return out;
}

/**
 * Smooths a closed line (moving average over k points each side) and keeps
 * only the points that matter (Ramer–Douglas–Peucker, within eps).
 * @param {[number, number][]} pts
 * @param {number} k
 * @param {number} eps
 * @returns {[number, number][]}
 */
export function smoothLine(pts, k, eps) {
  const n = pts.length;
  if (n < 8) return pts;
  /** @type {[number, number][]} */
  const s = [];
  for (let i = 0; i < n; i++) {
    let x = 0, y = 0;
    for (let j = -k; j <= k; j++) {
      const p = pts[(i + j + n) % n];
      x += p[0];
      y += p[1];
    }
    s.push([x / (2 * k + 1), y / (2 * k + 1)]);
  }
  return simple(s, eps);
}

/**
 * Only the points of a closed line that matter (Ramer–Douglas–Peucker,
 * within eps).
 * @param {[number, number][]} s
 * @param {number} eps
 * @returns {[number, number][]}
 */
function simple(s, eps) {
  const n = s.length;
  if (n < 8) return s;
  /** @param {number} a @param {number} b @param {boolean[]} keep */
  const rdp = (a, b, keep) => {
    const [ax, ay] = s[a], [bx, by] = s[b];
    const len = Math.hypot(bx - ax, by - ay) || 1;
    let far = -1, worst = 0;
    for (let i = a + 1; i < b; i++) {
      const d = Math.abs((bx - ax) * (ay - s[i][1]) - (ax - s[i][0]) * (by - ay)) / len;
      if (d > worst) {
        worst = d;
        far = i;
      }
    }
    if (worst > eps && far > 0) {
      keep[far] = true;
      rdp(a, far, keep);
      rdp(far, b, keep);
    }
  };
  const keep = new Array(n).fill(false);
  const half = Math.floor(n / 2);
  keep[0] = keep[half] = keep[n - 1] = true;
  rdp(0, half, keep);
  rdp(half, n - 1, keep);
  return s.filter((_, i) => keep[i]);
}

/** @typedef {[number, number][]} Line */

/**
 * A closed line as n points the same distance apart.
 * @param {Line} pts
 * @param {number} n
 * @returns {Line}
 */
function evenly(pts, n) {
  const at = [0];
  for (let i = 1; i <= pts.length; i++) {
    const a = pts[i - 1], b = pts[i % pts.length];
    at.push(at[i - 1] + Math.hypot(b[0] - a[0], b[1] - a[1]));
  }
  const total = at[pts.length];
  /** @type {Line} */
  const out = [];
  let k = 0;
  for (let i = 0; i < n; i++) {
    const want = (i / n) * total;
    while (k < pts.length - 1 && at[k + 1] < want) k++;
    const a = pts[k], b = pts[(k + 1) % pts.length];
    const f = (want - at[k]) / (at[k + 1] - at[k] || 1);
    out.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
  }
  return out;
}

/** @param {Line} pts */
function lengthOf(pts) {
  return pts.reduce((t, p, i) => t + Math.hypot(p[0] - pts[(i + 1) % pts.length][0], p[1] - pts[(i + 1) % pts.length][1]), 0);
}

/**
 * Numbers round a closed line, blurred (Gaussian, sigma in points).
 * @param {number[]} v
 * @param {number} sigma
 */
function blurRound(v, sigma) {
  const n = v.length, k = Math.min(Math.floor((n - 1) / 2), Math.ceil(sigma * 3));
  const g = [];
  let sum = 0;
  for (let j = -k; j <= k; j++) {
    g.push(Math.exp(-(j * j) / (2 * sigma * sigma)));
    sum += g[j + k];
  }
  return v.map((_, i) => {
    let t = 0;
    for (let j = -k; j <= k; j++) t += g[j + k] * v[(i + j + n) % n];
    return t / sum;
  });
}

/**
 * A closed line, blurred without shrinking: what the blur took off is
 * blurred and put back, so curves keep their size.
 * @param {Line} pts
 * @param {number} sigma
 * @returns {Line}
 */
function blurLine(pts, sigma) {
  const [x, y] = [0, 1].map((c) => {
    const v = pts.map((p) => p[c]);
    const b = blurRound(v, sigma);
    const back = blurRound(v.map((q, i) => q - b[i]), sigma);
    return b.map((q, i) => q + back[i]);
  });
  return x.map((q, i) => [q, y[i]]);
}

/**
 * Moves a rough outline onto the photo's own edge. At each point the line
 * looks a little in and out for where the photo changes most sharply from
 * mouse to background; the best way round that doesn't jump about is taken
 * (dynamic programming), so glare, a shadow or a faint stretch doesn't pull
 * it off.
 * @param {Line} rough  Evenly spaced.
 * @param {Float32Array} d  Each pixel's distance to the background colour.
 * @param {number} w
 * @param {number} h
 * @param {number} reach  How far to look, in pixels.
 * @param {(p: [number, number]) => boolean} fixed  Points to leave alone.
 * @returns {Line}
 */
function refine(rough, d, w, h, reach, fixed) {
  const n = rough.length;
  const STEP = 0.5;
  const half = Math.round(reach / STEP), K = 2 * half + 1;
  const at = (/** @type {number} */ x, /** @type {number} */ y) => {
    const cx = Math.min(w - 1.001, Math.max(0, x)), cy = Math.min(h - 1.001, Math.max(0, y));
    const ix = Math.floor(cx), iy = Math.floor(cy), fx = cx - ix, fy = cy - iy, i = iy * w + ix;
    return (d[i] * (1 - fx) + d[i + 1] * fx) * (1 - fy) + (d[i + w] * (1 - fx) + d[i + w + 1] * fx) * fy;
  };
  // Outwards at each point (the line runs clockwise on screen).
  const out = rough.map((_, i) => {
    const a = rough[(i - 3 + n) % n], b = rough[(i + 3) % n];
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    return [(b[1] - a[1]) / len, -(b[0] - a[0]) / len];
  });
  const drop = new Float32Array(n * K);
  /** @type {number[]} */
  const peaks = [];
  for (let i = 0; i < n; i++) {
    const [x, y] = rough[i], [nx, ny] = out[i];
    /** @type {number[]} */
    const v = [];
    for (let k = -2; k < K + 2; k++) {
      const o = (k - half) * STEP;
      v.push(at(x + nx * o, y + ny * o));
    }
    let peak = 0;
    for (let k = 0; k < K; k++) {
      const s = Math.max(0, v[k] + v[k + 1] - v[k + 3] - v[k + 4]);
      drop[i * K + k] = s;
      if (s > peak) peak = s;
    }
    peaks.push(peak);
  }
  // A stretch with hardly any edge has little say; the rest is measured
  // against its own strongest edge.
  const usual = [...peaks].sort((a, b) => a - b)[n >> 1] || 1;
  const cost = new Float32Array(n * K);
  for (let i = 0; i < n; i++) {
    const keep = fixed(rough[i]);
    const by = Math.max(peaks[i], usual * 0.35);
    for (let k = 0; k < K; k++) {
      const o = (k - half) / half;
      cost[i * K + k] = keep ? (k === half ? 0 : 1e6) : 0.25 * o * o - drop[i * K + k] / by;
    }
  }
  // Twice round, so the start and the end meet; the middle is used.
  const N = 2 * n;
  const from = new Int8Array(N * K);
  let prev = new Float64Array(K), next = new Float64Array(K);
  for (let i = 0; i < N; i++) {
    for (let k = 0; k < K; k++) {
      let best = Infinity, move = 0;
      for (let j = -1; j <= 1; j++) {
        if (k + j < 0 || k + j >= K) continue;
        const c = prev[k + j] + (j ? 0.12 : 0);
        if (c < best) {
          best = c;
          move = j;
        }
      }
      next[k] = best + cost[(i % n) * K + k];
      from[i * K + k] = move;
    }
    [prev, next] = [next, prev];
  }
  let k = 0;
  for (let j = 1; j < K; j++) if (prev[j] < prev[k]) k = j;
  const shift = new Array(n).fill(0);
  for (let i = N - 1; i >= 0; i--) {
    if (i >= n / 2 && i < n / 2 + n) shift[i % n] = (k - half) * STEP;
    k += from[i * K + k];
  }
  return rough.map((p, i) => [p[0] + out[i][0] * shift[i], p[1] + out[i][1] * shift[i]]);
}

/**
 * Takes the wobble out of an outline. It's smoothed a little and a lot:
 * where the two agree to within `slack` pixels the difference is only
 * wobble, so the very smooth one is used; where they don't there's a real
 * corner or step, and the closer one stays.
 * @param {Line} pts  Evenly spaced.
 * @param {number} little  In points.
 * @param {number} lot  In points.
 * @param {number} slack
 * @returns {Line}
 */
function steady(pts, little, lot, slack) {
  const a = blurLine(pts, little), b = blurLine(pts, lot);
  const real = a.map((p, i) => {
    const f = Math.min(1, Math.max(0, Math.hypot(p[0] - b[i][0], p[1] - b[i][1]) / slack - 1));
    return f * f * (3 - 2 * f);
  });
  const mix = blurRound(real, lot / 2);
  return a.map((p, i) => [b[i][0] + (p[0] - b[i][0]) * mix[i], b[i][1] + (p[1] - b[i][1]) * mix[i]]);
}

/**
 * An outline that's a mirror image of itself left to right, give or take
 * `slack` pixels anywhere, made exactly one (each side the mean of both).
 * Any other is returned as it is.
 * @param {Line} pts  Evenly spaced.
 * @param {number} slack
 * @returns {Line}
 */
function evenSides(pts, slack) {
  const n = pts.length;
  const xs = pts.map((p) => p[0]);
  const mid = (Math.min(...xs) + Math.max(...xs)) / 2;
  const flipped = pts.map((p) => /** @type {[number, number]} */ ([2 * mid - p[0], p[1]])).reverse();
  // Which point of the flipped line goes with which: the turn that fits best.
  let best = Infinity, turn = 0;
  for (let t = 0; t < n; t++) {
    let sum = 0;
    for (let i = 0; i < n && sum < best; i += 8) {
      const q = flipped[(i + t) % n];
      sum += (pts[i][0] - q[0]) ** 2 + (pts[i][1] - q[1]) ** 2;
    }
    if (sum < best) {
      best = sum;
      turn = t;
    }
  }
  for (let i = 0; i < n; i++) {
    // Nearest point close by, as points can sit differently along the line.
    let near = Infinity;
    for (let j = -12; j <= 12; j++) {
      const q = flipped[(i + turn + j + n) % n];
      near = Math.min(near, Math.hypot(pts[i][0] - q[0], pts[i][1] - q[1]));
    }
    if (near > slack) return pts;
  }
  return pts.map((p, i) => {
    const q = flipped[(i + turn) % n];
    return [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];
  });
}

/**
 * The part of a closed line on one side of an upright or level line.
 * @param {Line} pts
 * @param {0 | 1} c  0: x, 1: y
 * @param {number} at
 * @param {1 | -1} keep  1: the greater side, -1: the lesser
 * @returns {Line}
 */
function cut(pts, c, at, keep) {
  /** @type {Line} */
  const out = [];
  pts.forEach((p, i) => {
    const q = pts[(i + 1) % pts.length];
    const a = (p[c] - at) * keep, b = (q[c] - at) * keep;
    if (a >= 0) out.push(p);
    if (a >= 0 !== b >= 0) {
      const f = a / (a - b);
      out.push([p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f]);
    }
  });
  return out;
}

/**
 * The pixels inside a closed line.
 * @param {Line} pts
 * @param {number} w
 * @param {number} h
 */
function filled(pts, w, h) {
  const m = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) {
    /** @type {number[]} */
    const xs = [];
    pts.forEach((p, i) => {
      const q = pts[(i + 1) % pts.length];
      if (p[1] <= y !== q[1] <= y) xs.push(p[0] + ((y - p[1]) / (q[1] - p[1])) * (q[0] - p[0]));
    });
    xs.sort((a, b) => a - b);
    for (let k = 0; k + 1 < xs.length; k += 2) {
      for (let x = Math.max(0, Math.ceil(xs[k])); x <= Math.min(w - 1, Math.floor(xs[k + 1])); x++) m[y * w + x] = 1;
    }
  }
  return m;
}

/**
 * The mouse's outline in a working copy of a photo.
 * @param {{w: number, h: number, rgb: Uint8ClampedArray}} photo
 * @param {TraceOptions} [opts]
 * @returns {Trace}
 */
export function trace(photo, opts = {}) {
  const { w, h, rgb } = photo;
  const box = opts.box || [0, 0, w, h];
  const [bx0, by0, bx1, by1] = box.map((v, i) => Math.round(Math.max(0, Math.min(i % 2 ? h : w, v))));
  const bg = backgroundModel(rgb, w, h, [bx0, by0, bx1, by1]);
  // Distance to the background behind each pixel.
  const d = new Float32Array(w * h);
  for (let i = 0, p = 0; i < w * h; i++, p += 4) {
    const dr = rgb[p] - bg[i * 3], dg = rgb[p + 1] - bg[i * 3 + 1], db = rgb[p + 2] - bg[i * 3 + 2];
    d[i] = Math.sqrt(dr * dr + dg * dg + db * db);
  }
  // Threshold: the photo's own (Otsu), moved by the slider (50 = as is;
  // higher picks up fainter edges).
  const sens = opts.sensitivity ?? 50;
  const t = Math.max(6, otsu(d) * Math.pow(2, (50 - sens) / 35) * 0.6);
  // Edges: how sharply brightness changes (Sobel), so a dark mouse on a
  // dark background is still found by its rim.
  const lum = new Float32Array(w * h);
  for (let i = 0, p = 0; i < w * h; i++, p += 4) lum[i] = 0.299 * rgb[p] + 0.587 * rgb[p + 1] + 0.114 * rgb[p + 2];
  const grad = new Float32Array(w * h);
  for (let y = 1; y < h - 1; y++) {
    for (let x = 1; x < w - 1; x++) {
      const i = y * w + x;
      const gx = lum[i - w + 1] + 2 * lum[i + 1] + lum[i + w + 1] - lum[i - w - 1] - 2 * lum[i - 1] - lum[i + w - 1];
      const gy = lum[i + w - 1] + 2 * lum[i + w] + lum[i + w + 1] - lum[i - w - 1] - 2 * lum[i - w] - lum[i - w + 1];
      grad[i] = Math.hypot(gx, gy);
    }
  }
  // Edges only count well above the background's own grain (its 90th centile).
  let tg;
  {
    const ring = [];
    const m = Math.max(3, Math.round(Math.max(w, h) / 60));
    for (let y = Math.max(1, by0); y < Math.min(h - 1, by1); y++) {
      for (let x = Math.max(1, bx0); x < Math.min(w - 1, bx1); x++) {
        if (x - bx0 < m || bx1 - x <= m || y - by0 < m || by1 - y <= m) ring.push(grad[y * w + x]);
      }
    }
    ring.sort((a, b) => a - b);
    tg = Math.max(24, (ring[Math.floor(ring.length * 0.9)] || 0) * 2.5) * Math.pow(2, (50 - sens) / 35);
  }
  /** @type {Uint8Array} */
  let fg = new Uint8Array(w * h);
  for (let i = 0; i < w * h; i++) {
    const x = i % w, y = (i - x) / w;
    fg[i] = (d[i] > t || grad[i] > tg) && x >= bx0 && x < bx1 && y >= by0 && y < by1 ? 1 : 0;
  }
  // Close small gaps on the edge, so the fill can't leak in.
  const r = Math.max(2, Math.round(Math.max(w, h) / 110));
  fg = morph(fg, w, h, r, true);
  // Fill the background in from the edges of the box.
  const bgm = new Uint8Array(w * h);
  const stack = new Int32Array(w * h);
  let top = 0;
  const push = (/** @type {number} */ i) => {
    if (!bgm[i] && !fg[i]) {
      bgm[i] = 1;
      stack[top++] = i;
    }
  };
  for (let x = 0; x < w; x++) { push(x); push((h - 1) * w + x); }
  for (let y = 0; y < h; y++) { push(y * w); push(y * w + w - 1); }
  for (let i = 0; i < w * h; i++) {
    const x = i % w, y = (i - x) / w;
    if (x < bx0 || x >= bx1 || y < by0 || y >= by1) push(i);
  }
  while (top) {
    const p = stack[--top];
    const x = p % w, y = (p - x) / w;
    if (x > 0) push(p - 1);
    if (x < w - 1) push(p + 1);
    if (y > 0) push(p - w);
    if (y < h - 1) push(p + w);
  }
  /** @type {Uint8Array} */
  let m = new Uint8Array(w * h);
  for (let i = 0; i < w * h; i++) m[i] = bgm[i] ? 0 : 1;
  m = morph(m, w, h, r, false);
  m = biggest(m, w, h);
  cutCable(m, w, h);
  {
    // Round off spikes and notches (glare, texture, a grainy background).
    const r0 = Math.max(2, Math.round(Math.max(w, h) / 55));
    m = majority(majority(m, w, h, r0), w, h, r0);
    m = biggest(m, w, h);
  }
  for (const s of opts.strokes || []) {
    const rr = s.r * s.r;
    for (let y = Math.max(0, Math.floor(s.y - s.r)); y <= Math.min(h - 1, Math.ceil(s.y + s.r)); y++) {
      for (let x = Math.max(0, Math.floor(s.x - s.r)); x <= Math.min(w - 1, Math.ceil(s.x + s.r)); x++) {
        if ((x - s.x) ** 2 + (y - s.y) ** 2 <= rr) m[y * w + x] = s.add ? 1 : 0;
      }
    }
  }
  // Smooth the brush's edges a little too.
  if ((opts.strokes || []).length) m = majority(m, w, h, 2);
  m = biggest(m, w, h);
  // Before the line is moved: a mouse cut off by the photo's edge.
  let cropped = false;
  for (let i = 0; i < w * h && !cropped; i++) {
    const x = i % w, y = (i - x) / w;
    if (m[i] && (x <= 1 || y <= 1 || x >= w - 2 || y >= h - 2)) cropped = true;
  }
  /** @type {Line} */
  let outline = edge(m, w, h);
  let sharp = 0;
  if (outline.length >= 40) {
    const ys = outline.map((p) => p[1]);
    const tall = Math.max(...ys) - Math.min(...ys);
    // About a point a pixel, never fewer than a small photo needs.
    const n = Math.max(400, Math.round(lengthOf(outline)));
    const per = n / lengthOf(outline);
    const strokes = opts.strokes || [];
    const reach = Math.max(3, tall * 0.03);
    const rough = evenly(blurLine(evenly(outline, n), Math.max(2, tall * 0.012 * per)), n);
    // What the user brushed stays where they put it.
    const fixed = (/** @type {[number, number]} */ p) => strokes.some((q) => Math.hypot(p[0] - q.x, p[1] - q.y) < q.r + 2);
    outline = evenly(refine(rough, d, w, h, reach, fixed), n);
    outline = evenly(steady(outline, Math.max(2, tall * 0.01 * per), tall * 0.05 * per, tall * 0.006), n);
    if (!strokes.length) outline = evenly(evenSides(outline, tall * 0.02), n);
    m = filled(outline, w, h);
    const near = (/** @type {number} */ x, /** @type {number} */ y) => d[Math.min(h - 1, Math.max(0, Math.round(y))) * w + Math.min(w - 1, Math.max(0, Math.round(x)))];
    const o = 2;
    sharp = outline.reduce((sum, p, i) => {
      const a = outline[(i - 3 + n) % n], b = outline[(i + 3) % n];
      const len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
      const nx = (b[1] - a[1]) / len, ny = -(b[0] - a[0]) / len;
      return sum + Math.max(0, near(p[0] - nx * o, p[1] - ny * o) - near(p[0] + nx * o, p[1] + ny * o));
    }, 0) / n;
  }
  let x0 = w, y0 = h, x1 = 0, y1 = 0;
  for (let i = 0; i < w * h; i++) {
    if (!m[i]) continue;
    const x = i % w, y = (i - x) / w;
    if (x < x0) x0 = x;
    if (x > x1) x1 = x;
    if (y < y0) y0 = y;
    if (y > y1) y1 = y;
  }
  return { w, h, mask: m, outline: simple(outline, 0.12), bounds: [x0, y0, x1, y1], cropped, sharp };
}

// The drawing, in the same style and format as the drawings that come with
// FreeTheInput (tools/mice/trace.py, after Piper's): the body, the left and
// right buttons cut from the outline above a split line, the other buttons
// where they were placed, and a labelled line to each button.

/** In every drawing's description; changed when outlines get better, so drafts nobody has voted on are made again. */
export const TRACER = 'tracer 2';
const STROKE = '#e7eaf0';
const FILL = '#151a24';
const LINE = '#3a4356';
/** The mouse's height in the drawing. */
const BODY_H = 420;
/** Room either side for the label lines. */
const SIDE = 120;
/** Least room between two labels on one side. */
const SPACING = 40;

/**
 * @typedef {{n: number, label: string, rect: [number, number, number, number], shape?: 'box' | 'oval' | 'path', pts?: [number, number][], rot?: number, panel?: boolean}} PlacedButton  A button placed on the photo (working pixels): a box, an oval in the box, or a shape drawn round it.
 * @typedef {{
 *   name: string,
 *   split: number,          // where the left and right buttons end, 0–1 down the mouse
 *   gap?: [number, number] | null,  // the gap between them (x from–to); default: the wheel, else the middle
 *   leftLabel: string,
 *   rightLabel: string,
 *   placed: PlacedButton[],
 * }} DrawingOptions
 */

/** @param {string} s */
function attr(s) {
  return s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c] || c);
}

/**
 * Where the left and right buttons end and the gap between them, in
 * working pixels.
 * @param {Trace} t
 * @param {DrawingOptions} o
 */
export function buttonLines(t, o) {
  const [x0, y0, x1, y1] = t.bounds;
  const wheel = o.placed.find((b) => b.n === 2);
  const gap = o.gap || (wheel ? [wheel.rect[0], wheel.rect[2]] : [(x0 + x1) / 2 - (x1 - x0) * 0.03, (x0 + x1) / 2 + (x1 - x0) * 0.03]);
  return { splitY: y0 + o.split * (y1 - y0), gap: /** @type {[number, number]} */ (gap) };
}

/**
 * The drawing's SVG.
 * @param {Trace} t
 * @param {DrawingOptions} o
 */
export function buildDrawing(t, o) {
  const { w, h, mask, outline } = t;
  const [bx0, by0, bx1, by1] = t.bounds;
  const s = BODY_H / Math.max(1, by1 - by0);
  // Buttons placed out beside the mouse (a thumb panel) widen the drawing.
  const minX = Math.min(bx0, ...o.placed.map((b) => b.rect[0]));
  const maxX = Math.max(bx1, ...o.placed.map((b) => b.rect[2]));
  const cw = (maxX - minX) * s + 2 * SIDE;
  const tf = (/** @type {number} */ x, /** @type {number} */ y) => [SIDE + (x - minX) * s, 20 + (y - by0) * s];
  const pathD = (/** @type {[number, number][]} */ pts) =>
    pts.map((p, i) => {
      const [x, y] = tf(p[0], p[1]);
      return `${i ? 'L' : 'M'}${x.toFixed(1)} ${y.toFixed(1)}`;
    }).join('') + 'Z';
  const st = `style="fill:${FILL};stroke:${STROKE};stroke-width:2.4;stroke-linejoin:round"`;
  const shapes = [`<path id="body" d="${pathD(outline)}" style="fill:${FILL};stroke:${STROKE};stroke-width:3.2;stroke-linejoin:round"/>`];
  /** @type {[number, number, number, string][]} n, x, y, label */
  const anchors = [];

  // Left and right: the body above the split line, either side of the gap.
  const { splitY, gap } = buttonLines(t, o);
  for (const [n, label, inside] of /** @type {[number, string, (x: number) => boolean][]} */ ([
    [0, o.leftLabel, (x) => x < gap[0]],
    [1, o.rightLabel, (x) => x > gap[1]],
  ])) {
    let sx = 0, sy = 0, count = 0;
    for (let y = 0; y < Math.min(h, splitY); y++) {
      for (let x = 0; x < w; x++) {
        if (mask[y * w + x] && inside(x)) {
          sx += x;
          sy += y;
          count++;
        }
      }
    }
    if (count < 30) continue;
    // Cut from the outline itself, so it lies exactly on the body's edge.
    const line = cut(cut(outline, 1, splitY, -1), 0, n ? gap[1] : gap[0], n ? 1 : -1);
    if (line.length < 3) continue;
    shapes.splice(1, 0, `<path id="button${n}" d="${pathD(line)}" ${st}/>`);
    const [ax, ay] = tf(sx / count, sy / count);
    anchors.push([n, ax, ay, label]);
  }

  // Keys in a panel beside the mouse: the panel's frame, behind them, and
  // a line from it to the mouse's side.
  const inPanel = o.placed.filter((b) => b.panel);
  if (inPanel.length) {
    const px0 = Math.min(...inPanel.map((b) => b.rect[0])), py0 = Math.min(...inPanel.map((b) => b.rect[1]));
    const px1 = Math.max(...inPanel.map((b) => b.rect[2])), py1 = Math.max(...inPanel.map((b) => b.rect[3]));
    const pad = (px1 - px0) * 0.06;
    const [a, c] = tf(px0 - pad, py0 - pad);
    const [e, f] = tf(px1 + pad, py1 + pad);
    shapes.push(`<rect x="${a.toFixed(1)}" y="${c.toFixed(1)}" width="${(e - a).toFixed(1)}" height="${(f - c).toFixed(1)}" rx="${((e - a) * 0.08).toFixed(1)}" style="fill:${FILL};stroke:${STROKE};stroke-width:2.4"/>`);
    // Where the mouse's side is, level with the panel's middle.
    const my = Math.round((py0 + py1) / 2);
    let mx = bx0;
    for (let x = bx0; x <= bx1; x++) {
      if (mask[my * w + x]) {
        mx = x;
        break;
      }
    }
    const [lx, ly] = tf(mx, my);
    shapes.push(`<path class="line" d="M${e.toFixed(1)} ${ly.toFixed(1)}H${lx.toFixed(1)}" style="fill:none;stroke:${STROKE};stroke-width:2"/>`);
  }
  for (const b of o.placed) {
    const [a, c] = tf(b.rect[0], b.rect[1]);
    const [e, f] = tf(b.rect[2], b.rect[3]);
    // Turned (rot, radians) round its middle.
    const turn = b.rot ? ` transform="rotate(${((b.rot * 180) / Math.PI).toFixed(1)} ${((a + e) / 2).toFixed(1)} ${((c + f) / 2).toFixed(1)})"` : '';
    if (b.shape === 'oval') {
      shapes.push(`<ellipse id="button${b.n}" cx="${((a + e) / 2).toFixed(1)}" cy="${((c + f) / 2).toFixed(1)}" rx="${((e - a) / 2).toFixed(1)}" ry="${((f - c) / 2).toFixed(1)}"${turn} ${st}/>`);
    } else if (b.shape === 'path' && b.pts && b.pts.length > 5) {
      shapes.push(`<path id="button${b.n}" d="${pathD(smoothLine(b.pts, 2, 0.6))}"${turn} ${st}/>`);
    } else {
      const rx = Math.min(e - a, f - c) * 0.3;
      shapes.push(`<rect id="button${b.n}" x="${a.toFixed(1)}" y="${c.toFixed(1)}" width="${(e - a).toFixed(1)}" height="${(f - c).toFixed(1)}" rx="${rx.toFixed(1)}"${turn} ${st}/>`);
    }
    anchors.push([b.n, (a + e) / 2, (c + f) / 2, b.label]);
  }

  const mouseMid = SIDE + ((bx0 + bx1) / 2 - minX) * s;
  const panelKeys = new Set(o.placed.filter((b) => b.panel).map((b) => b.n));
  // Label lines, as trace.py draws them: each side top to bottom, at least
  // SPACING apart; a crowded side is spread evenly from the top.
  /** @type {string[]} */
  const leaders = [];
  let bottom = 20 + BODY_H;
  const gapY = Math.max(SPACING, (SPACING * cw) / 470);
  for (const side of ['l', 'r']) {
    // Left or right of the mouse's middle (not the picture's: a panel
    // beside the mouse widens the picture); panel keys always left.
    // The wheel's label is always right, as on the built-in drawings.
    const mine = anchors.filter((a) => (panelKeys.has(a[0]) || (a[0] !== 2 && a[1] < mouseMid)) === (side === 'l'));
    if (!mine.length) continue;
    const crowded = (mine.length - 1) * SPACING > 0.75 * BODY_H;
    mine.sort((p, q) => (crowded ? p[0] - q[0] : p[2] - q[2]));
    let last = -1e9;
    mine.forEach(([n, ax, ay, label], i) => {
      const ly = crowded ? 20 + i * gapY : Math.max(ay, last + gapY);
      last = ly;
      const end = side === 'l' ? 0 : cw;
      const bend = side === 'l' ? SIDE - 18 : cw - SIDE + 18;
      const lx = side === 'l' ? 0 : cw - 1;
      leaders.push(
        `<g id="button${n}-path"><rect x="${(ax - 3.5).toFixed(1)}" y="${(ay - 3.5).toFixed(1)}" width="7" height="7" style="fill:${LINE}"/>` +
          `<path d="M${ax.toFixed(1)} ${ay.toFixed(1)}L${bend.toFixed(1)} ${ly.toFixed(1)}H${end.toFixed(1)}" style="fill:none;stroke:${LINE};stroke-width:1"/>` +
          `<rect id="button${n}-leader" x="${lx.toFixed(1)}" y="${(ly - 0.5).toFixed(1)}" width="1" height="1" style="fill:none;text-align:${side === 'l' ? 'end' : 'start'}" data-label="${attr(label)}"/></g>`,
      );
      bottom = Math.max(bottom, ly + 20);
    });
  }
  const ch = bottom + 10;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${cw.toFixed(0)}" height="${ch.toFixed(0)}" viewBox="0 0 ${cw.toFixed(1)} ${ch.toFixed(1)}">
 <desc>${attr(o.name)}: drawn in FreeTheInput from a photo (outline only, ${TRACER}). GPL-3.0-or-later.</desc>
 <g id="Device">
  ${shapes.join('\n  ')}
 </g>
 <g id="Buttons">
  ${leaders.join('\n  ')}
 </g>
</svg>
`;
}

/**
 * How good a photo is for a drawing, 0–1: one mouse seen from straight
 * above, whole, on a plain background. Top-down photos of mice are taller
 * than wide and close to mirror images left to right; side and angled shots
 * are wide or lopsided; a cropped mouse touches the photo's edge.
 * @param {Trace} t
 */
export function scorePhoto(t) {
  const { w, h, mask } = t;
  const [x0, y0, x1, y1] = t.bounds;
  const bw = x1 - x0 + 1, bh = y1 - y0 + 1;
  let area = 0;
  for (const v of mask) area += v;
  if (area < 200 || bw < 10 || bh < 10) return 0;
  // Mirror image: the mask against itself flipped about its middle.
  let both = 0, either = 0;
  for (let y = y0; y <= y1; y++) {
    for (let x = x0; x <= x1; x++) {
      const a = mask[y * w + x], b = mask[y * w + (x0 + x1 - x)];
      both += a & b;
      either += a | b;
    }
  }
  const mirror = either ? both / either : 0;
  // Taller than wide, about 1.4–2.2 times (or lying on its side).
  const ratio = Math.max(bh / bw, bw / bh);
  const shape = ratio < 1.15 ? 0 : ratio < 1.4 ? (ratio - 1.15) / 0.25 : ratio <= 2.3 ? 1 : Math.max(0, 1 - (ratio - 2.3) / 0.7);
  const upright = bh >= bw ? 1 : 0.6;
  // Touching the photo's edge: cut off.
  const edge = t.cropped ? 0 : 1;
  // Fills a fair part of the photo, and fills its own box (not a thin wisp).
  const frac = area / (w * h);
  const size = frac < 0.04 ? frac / 0.04 : frac > 0.8 ? 0 : 1;
  const solid = Math.min(1, area / (bw * bh) / 0.6);
  return Math.round(100 * (0.35 * mirror + 0.25 * shape * upright + 0.2 * edge + 0.1 * size + 0.1 * solid)) / 100;
}

/**
 * The outline of a mouse nobody is adjusting by hand. A soft shadow round
 * the mouse is taken for part of it at the usual sensitivity, so lower ones
 * are tried too, and the outline lying on the sharpest edge is used, as
 * long as it's still a whole mouse.
 * @param {{w: number, h: number, rgb: Uint8ClampedArray}} photo
 * @returns {Trace}
 */
export function traceBest(photo) {
  const size = (/** @type {Trace} */ t) => t.mask.reduce((a, v) => a + v, 0);
  const first = trace(photo);
  const least = scorePhoto(first) - 0.02, area = size(first);
  let best = first;
  for (const sensitivity of [32, 14, -4]) {
    const t = trace(photo, { sensitivity });
    if (t.sharp > best.sharp * 1.08 && scorePhoto(t) >= least && size(t) > area * 0.65) best = t;
  }
  return best;
}

/**
 * Every button a mouse has, where mice almost always have it, on its
 * outline: the wheel top-centre between the left and right buttons, back
 * and forward on the left side a third of the way down (forward the nearer
 * the front). Other buttons: a few (DPI, G-keys) in a line down the middle
 * behind the wheel, where most mice have their DPI buttons, then down the
 * left side; many (8 or more: an MMO mouse's thumb keys) in a grid where
 * the thumb rests, in key order. They
 * can be moved (the sketch screen's handles) where a mouse is different.
 * @param {Trace} t
 * @param {{id: string, n: number, label: string}[]} buttons  the mouse's buttons with their drawing numbers
 * @returns {PlacedButton[]}
 */
export function standardButtons(t, buttons) {
  const { w, mask } = t;
  const [x0, y0, x1, y1] = t.bounds;
  const bw = x1 - x0, bh = y1 - y0;
  /** The mouse's left edge and middle on a row. @param {number} y */
  const row = (y) => {
    const r = Math.round(y);
    let a = -1, b = -1;
    for (let x = x0; x <= x1; x++) {
      if (mask[r * w + x]) {
        if (a < 0) a = x;
        b = x;
      }
    }
    return a < 0 ? null : { left: a, mid: (a + b) / 2 };
  };
  /** @type {PlacedButton[]} */
  const out = [];
  const add = (/** @type {string} */ id, /** @type {(b: {n: number, label: string}) => PlacedButton | null} */ make) => {
    const b = buttons.find((x) => x.id === id);
    const p = b && make(b);
    if (p) out.push(p);
  };
  add('middle', (b) => {
    const r = row(y0 + bh * 0.17);
    if (!r) return null;
    const hw = bw * 0.045, hh = bh * 0.08;
    const cy = y0 + bh * 0.17;
    return { n: b.n, label: b.label, rect: [r.mid - hw, cy - hh, r.mid + hw, cy + hh], shape: 'box' };
  });
  for (const [id, at] of /** @type {[string, number][]} */ ([['side_front', 0.36], ['side_back', 0.49]])) {
    add(id, (b) => {
      const cy = y0 + bh * at;
      const r = row(cy);
      if (!r) return null;
      const x = r.left + bw * 0.015;
      return { n: b.n, label: b.label, rect: [x, cy - bh * 0.05, x + bw * 0.045, cy + bh * 0.05], shape: 'box' };
    });
  }
  const standard = new Set(['left', 'right', 'middle', 'side_front', 'side_back']);
  const extra = buttons.filter((b) => !standard.has(b.id)).sort((a, b) => a.n - b.n);
  if (extra.length >= 8) {
    // An MMO thumb grid: in a panel of its own beside the mouse (joined to
    // its side by a line), 3 across in key order, as drawings of these mice
    // show it, so the mouse itself stays clean.
    const cols = 3, rows = Math.ceil(extra.length / cols);
    const key = Math.min(bw * 0.15, (bh * 0.55) / rows);
    const right = x0 - bw * 0.2;
    const top = y0 + bh * 0.42 - (rows * key) / 2;
    extra.forEach((b, i) => {
      const c = i % cols, k = Math.floor(i / cols);
      const x = right - (cols - c) * key, y = top + k * key;
      out.push({ n: b.n, label: b.label, rect: [x + key * 0.08, y + key * 0.08, x + key * 0.92, y + key * 0.92], shape: 'box', panel: true });
    });
  } else {
    // Up to three down the middle behind the wheel (DPI buttons); more down
    // the left side below back and forward.
    extra.forEach((b, i) => {
      if (i < 3) {
        const cy = y0 + bh * (0.29 + i * 0.065);
        const r = row(cy);
        if (r) out.push({ n: b.n, label: b.label, rect: [r.mid - bw * 0.035, cy - bh * 0.025, r.mid + bw * 0.035, cy + bh * 0.025], shape: 'box' });
      } else {
        const cy = y0 + bh * (0.61 + (i - 3) * 0.11);
        const r = row(cy);
        if (r) out.push({ n: b.n, label: b.label, rect: [r.left + bw * 0.015, cy - bh * 0.045, r.left + bw * 0.06, cy + bh * 0.045], shape: 'box' });
      }
    });
  }
  return out;
}

