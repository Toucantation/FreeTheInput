// Finds a mouse's outline in a photo and draws it. No libraries: the photo
// is read from a canvas and worked on as plain arrays.
//
// 1. Where the mouse is, roughly: found by cutout.rs, a small network that
//    marks the main thing in a photo whatever is behind it. Without it (the
//    browser preview), by how the colours differ from those round the
//    photo's edge.
// 2. The biggest piece is kept, the cable is cut off, and the edge is walked
//    into a line.
// 3. The line is moved onto the photo's real edge, to a fraction of a pixel
//    (refine).
// 4. It's redrawn as a few clean curves between its real corners (redraw),
//    so it can't wobble. A mouse that is a mirror image left to right is
//    drawn as one.

/** Long side of the working copy, in pixels. */
export const WORK = 1000;
/** The size cutout.rs takes and gives. */
export const CUT = 320;

/**
 * @typedef {{
 *   sensitivity?: number,            // 0–100, 50 picks the photo's own threshold
 *   found?: Uint8Array | null,       // cutout.rs's answer: CUT by CUT, 0–255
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
 * the four edges of the photo, cleaned up, and blended across the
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
 * looks a little in and out for where the photo changes most sharply; the
 * best way round that doesn't jump about is taken (dynamic programming), so
 * glare, a shadow or a faint stretch doesn't pull it off.
 * @param {Line} rough  Evenly spaced.
 * @param {Uint8ClampedArray} rgb  The photo, RGBA.
 * @param {Float32Array} sure  How much each pixel is mouse rather than
 *   background, any scale: only a change that goes the same way as this counts.
 * @param {number} w
 * @param {number} h
 * @param {number} reach  How far to look, in pixels.
 * @returns {Line}
 */
function refine(rough, rgb, sure, w, h, reach) {
  const n = rough.length;
  const STEP = 0.5;
  const half = Math.round(reach / STEP), K = 2 * half + 1;
  /** Red, green, blue and `sure` between pixels. @param {number} x @param {number} y */
  const at = (x, y) => {
    const cx = Math.min(w - 1.001, Math.max(0, x)), cy = Math.min(h - 1.001, Math.max(0, y));
    const ix = Math.floor(cx), iy = Math.floor(cy), fx = cx - ix, fy = cy - iy, i = iy * w + ix;
    const mix = (/** @type {ArrayLike<number>} */ a, /** @type {number} */ step, /** @type {number} */ c) =>
      (a[i * step + c] * (1 - fx) + a[(i + 1) * step + c] * fx) * (1 - fy) + (a[(i + w) * step + c] * (1 - fx) + a[(i + w + 1) * step + c] * fx) * fy;
    return [mix(rgb, 4, 0), mix(rgb, 4, 1), mix(rgb, 4, 2), mix(sure, 1, 0)];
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
    /** @type {number[][]} */
    const v = [];
    for (let k = -2; k < K + 2; k++) {
      const o = (k - half) * STEP;
      v.push(at(x + nx * o, y + ny * o));
    }
    const falls = [];
    let most = 1e-6;
    for (let k = 0; k < K; k++) {
      const f = Math.max(0, v[k][3] + v[k + 1][3] - v[k + 3][3] - v[k + 4][3]);
      falls.push(f);
      if (f > most) most = f;
    }
    let peak = 0;
    for (let k = 0; k < K; k++) {
      const c = Math.hypot(...[0, 1, 2].map((q) => v[k][q] + v[k + 1][q] - v[k + 3][q] - v[k + 4][q]));
      const s = c * (falls[k] / most);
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
    const by = Math.max(peaks[i], usual * 0.35);
    for (let k = 0; k < K; k++) {
      const o = (k - half) / half;
      cost[i * K + k] = 0.4 * o * o - drop[i * K + k] / by;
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
 * An outline that's a mirror image of itself left to right, give or take
 * `slack` pixels anywhere, made exactly one (each side the mean of both),
 * and its middle. Any other is returned as it is, with no middle.
 * @param {Line} pts  Evenly spaced.
 * @param {number} slack
 * @returns {{pts: Line, mid: number | null}}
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
    if (near > slack) return { pts, mid: null };
  }
  return {
    mid,
    pts: pts.map((p, i) => {
      const q = flipped[(i + turn) % n];
      return [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];
    }),
  };
}

/** @typedef {[number, number]} Pt */

/** @param {Pt} a */
function unit(a) {
  const l = Math.hypot(a[0], a[1]) || 1;
  return /** @type {Pt} */ ([a[0] / l, a[1] / l]);
}

/**
 * The fewest smooth curves (cubic Béziers) that stay within `slack` pixels
 * of a run of points, leaving and arriving in the given directions
 * (Schneider, "An algorithm for automatically fitting digitized curves").
 * Where one curve isn't enough it's split where it's furthest off, and both
 * halves go through that point in the same direction, so there's no kink.
 * @param {Line} p
 * @param {Pt} t0  Direction it leaves in.
 * @param {Pt} t1  Direction it arrives from (pointing back along it).
 * @param {number} slack
 * @param {number} span  Points either side that give the direction at a split.
 * @returns {[Pt, Pt, Pt, Pt][]}
 */
function fitCurves(p, t0, t1, slack, span) {
  const n = p.length, a = p[0], z = p[n - 1];
  const chord = Math.hypot(z[0] - a[0], z[1] - a[1]);
  const along = (/** @type {Pt} */ q, /** @type {Pt} */ t, /** @type {number} */ l) => /** @type {Pt} */ ([q[0] + t[0] * l, q[1] + t[1] * l]);
  if (n < 5) return [[a, along(a, t0, chord / 3), along(z, t1, chord / 3), z]];
  const u = [0];
  for (let i = 1; i < n; i++) u.push(u[i - 1] + Math.hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]));
  const total = u[n - 1] || 1;
  for (let i = 0; i < n; i++) u[i] /= total;
  /** @type {[Pt, Pt, Pt, Pt]} */
  let c = [a, a, z, z];
  const at = (/** @type {number} */ t) => {
    const v = 1 - t, b0 = v * v * v, b1 = 3 * t * v * v, b2 = 3 * t * t * v, b3 = t * t * t;
    return /** @type {Pt} */ ([0, 1].map((k) => b0 * c[0][k] + b1 * c[1][k] + b2 * c[2][k] + b3 * c[3][k]));
  };
  let worst = Infinity, far = n >> 1;
  for (let round = 0; round < 12; round++) {
    let c00 = 0, c01 = 0, c11 = 0, x0 = 0, x1 = 0;
    for (let i = 0; i < n; i++) {
      const t = u[i], v = 1 - t, b1 = 3 * t * v * v, b2 = 3 * t * t * v;
      const s0 = v * v * v + b1, s3 = b2 + t * t * t;
      const rx = p[i][0] - a[0] * s0 - z[0] * s3, ry = p[i][1] - a[1] * s0 - z[1] * s3;
      c00 += b1 * b1;
      c01 += b1 * b2 * (t0[0] * t1[0] + t0[1] * t1[1]);
      c11 += b2 * b2;
      x0 += b1 * (rx * t0[0] + ry * t0[1]);
      x1 += b2 * (rx * t1[0] + ry * t1[1]);
    }
    const det = c00 * c11 - c01 * c01;
    let l0 = det ? (x0 * c11 - x1 * c01) / det : 0, l1 = det ? (c00 * x1 - c01 * x0) / det : 0;
    if (!(l0 > chord * 0.02) || !(l1 > chord * 0.02) || l0 > total || l1 > total) l0 = l1 = chord / 3;
    c = [a, along(a, t0, l0), along(z, t1, l1), z];
    worst = 0;
    for (let i = 1; i < n - 1; i++) {
      const q = at(u[i]);
      const e = Math.hypot(q[0] - p[i][0], q[1] - p[i][1]);
      if (e > worst) {
        worst = e;
        far = i;
      }
    }
    if (worst <= slack * 0.5 || worst > slack * 12) break;
    // Better places along the curve for each point (Newton).
    for (let i = 1; i < n - 1; i++) {
      const t = u[i], v = 1 - t, q = at(t);
      const d1 = [0, 1].map((k) => 3 * (v * v * (c[1][k] - c[0][k]) + 2 * t * v * (c[2][k] - c[1][k]) + t * t * (c[3][k] - c[2][k])));
      const d2 = [0, 1].map((k) => 6 * (v * (c[2][k] - 2 * c[1][k] + c[0][k]) + t * (c[3][k] - 2 * c[2][k] + c[1][k])));
      const ex = q[0] - p[i][0], ey = q[1] - p[i][1];
      const den = d1[0] ** 2 + d1[1] ** 2 + ex * d2[0] + ey * d2[1];
      if (den) u[i] = Math.min(1, Math.max(0, t - (ex * d1[0] + ey * d1[1]) / den));
    }
  }
  if (worst <= slack) return [c];
  // Not too near an end: a tiny curve there would be a bump.
  const least = Math.min(n >> 1, Math.max(2, Math.floor(n * 0.15)));
  far = Math.min(n - 1 - least, Math.max(least, far));
  const k = Math.min(span, far, n - 1 - far);
  const dir = unit([p[far + k][0] - p[far - k][0], p[far + k][1] - p[far - k][1]]);
  return [...fitCurves(p.slice(0, far + 1), t0, [-dir[0], -dir[1]], slack, span), ...fitCurves(p.slice(far), dir, t1, slack, span)];
}

/**
 * An outline redrawn as a few smooth curves between its real corners, as
 * one would with a pen tool, so there's nothing in it to wobble.
 * @param {Line} pts  Evenly spaced.
 * @param {number | null} mid  The middle, if it's a mirror image: one half is drawn and flipped.
 * @param {number} span  Points the direction of the line is judged over.
 * @param {number} slack  How far off the points a curve may be, in pixels.
 * @returns {Line}
 */
function redraw(pts, mid, span, slack) {
  const n = pts.length;
  const get = (/** @type {number} */ i) => pts[((i % n) + n) % n];
  // Corners: where the line turns more than 38° within a short stretch.
  const turnAt = pts.map((p, i) => {
    const a = unit([p[0] - get(i - span)[0], p[1] - get(i - span)[1]]), b = unit([get(i + span)[0] - p[0], get(i + span)[1] - p[1]]);
    return Math.acos(Math.min(1, Math.max(-1, a[0] * b[0] + a[1] * b[1])));
  });
  /** @type {number[]} */
  let stops = [];
  for (let i = 0; i < n; i++) {
    if (turnAt[i] < 0.66) continue;
    let top = true;
    for (let j = -2 * span; j <= 2 * span && top; j++) if (j && (turnAt[(i + j + n) % n] > turnAt[i] || (turnAt[(i + j + n) % n] === turnAt[i] && j < 0))) top = false;
    if (top) stops.push(i);
  }
  const corner = new Set(stops);
  let from = 0, count = n;
  if (mid !== null) {
    // Top middle to bottom middle, down the right side.
    let up = 0, down = 0, hi = Infinity, lo = -Infinity;
    for (let i = 0; i < n; i++) {
      if (get(i)[0] <= mid && get(i + 1)[0] > mid && get(i)[1] < hi) { hi = get(i)[1]; up = i + 1; }
      if (get(i)[0] >= mid && get(i + 1)[0] < mid && get(i)[1] > lo) { lo = get(i)[1]; down = i; }
    }
    from = up % n;
    count = (down - from + n) % n;
    stops = [from, ...stops.map((i) => (i - from + n) % n).filter((i) => i > span && i < count - span).sort((a, b) => a - b).map((i) => (i + from) % n), (from + count) % n];
  } else {
    if (!stops.length) stops = [pts.reduce((b, p, i) => (p[1] > pts[b][1] ? i : b), 0)];
    stops.push(stops[0]);
  }
  /** @type {Line} */
  const out = [];
  for (let s = 0; s + 1 < stops.length; s++) {
    const a = stops[s];
    const len = (stops[s + 1] - a + n) % n || n;
    /** @type {Line} */
    const run = [];
    for (let i = 0; i <= len; i++) run.push([...get(a + i)]);
    const first = mid !== null && s === 0, last = mid !== null && s + 2 === stops.length;
    if (first && mid !== null) run[0][0] = mid;
    if (last && mid !== null) run[len][0] = mid;
    const k = Math.min(span, len >> 1);
    const smooth = (/** @type {number} */ i) => unit([get(i + k)[0] - get(i - k)[0], get(i + k)[1] - get(i - k)[1]]);
    const back = (/** @type {Pt} */ t) => /** @type {Pt} */ ([-t[0], -t[1]]);
    // Straight across at the middle of a mirror image; at a corner its own
    // direction on this side; else the same on both sides.
    const t0 = first ? /** @type {Pt} */ ([1, 0]) : corner.has(a) ? unit([run[k][0] - run[0][0], run[k][1] - run[0][1]]) : smooth(a);
    const t1 = last ? /** @type {Pt} */ ([1, 0]) : corner.has(stops[s + 1]) ? unit([run[len - k][0] - run[len][0], run[len - k][1] - run[len][1]]) : back(smooth(stops[s + 1]));
    for (const c of fitCurves(run, t0, t1, slack, span)) {
      for (let i = 0; i < 40; i++) {
        const t = i / 40, v = 1 - t;
        out.push(/** @type {Pt} */ ([0, 1].map((q) => v * v * v * c[0][q] + 3 * t * v * v * c[1][q] + 3 * t * t * v * c[2][q] + t * t * t * c[3][q])));
      }
    }
    if (last) out.push(run[len]);
  }
  if (mid !== null) for (let i = out.length - 2; i > 0; i--) out.push([2 * mid - out[i][0], out[i][1]]);
  return out;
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
 * Where the mouse is, by colour: what differs from the background or has a
 * sharp edge, with the holes filled.
 * @param {{w: number, h: number, rgb: Uint8ClampedArray}} photo
 * @param {Float32Array} d  Each pixel's distance to the background colour.
 * @param {number} sensitivity
 * @returns {Uint8Array}
 */
function byColour({ w, h, rgb }, d, sensitivity) {
  // Threshold: the photo's own (Otsu), moved by the slider (50 = as is;
  // higher picks up fainter edges).
  const sens = sensitivity;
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
    for (let y = 1; y < h - 1; y++) {
      for (let x = 1; x < w - 1; x++) {
        if (x < m || w - x <= m || y < m || h - y <= m) ring.push(grad[y * w + x]);
      }
    }
    ring.sort((a, b) => a - b);
    tg = Math.max(24, (ring[Math.floor(ring.length * 0.9)] || 0) * 2.5) * Math.pow(2, (50 - sens) / 35);
  }
  /** @type {Uint8Array} */
  let fg = new Uint8Array(w * h);
  for (let i = 0; i < w * h; i++) {
    fg[i] = d[i] > t || grad[i] > tg ? 1 : 0;
  }
  // Close small gaps on the edge, so the fill can't leak in.
  const r = Math.max(2, Math.round(Math.max(w, h) / 110));
  fg = morph(fg, w, h, r, true);
  // Fill the background in from the photo's edges.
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
  return m;
}

/**
 * cutout.rs's small answer, spread over the photo.
 * @param {Uint8Array} found
 * @param {number} w
 * @param {number} h
 */
function spread(found, w, h) {
  const m = new Float32Array(w * h);
  const place = (/** @type {number} */ i, /** @type {number} */ n) => {
    const p = Math.min(CUT - 1, Math.max(0, ((i + 0.5) * CUT) / n - 0.5)), a = Math.floor(p);
    return [a, Math.min(CUT - 1, a + 1), p - a];
  };
  for (let y = 0; y < h; y++) {
    const [y0, y1, fy] = place(y, h);
    for (let x = 0; x < w; x++) {
      const [x0, x1, fx] = place(x, w);
      const top = found[y0 * CUT + x0] * (1 - fx) + found[y0 * CUT + x1] * fx;
      const low = found[y1 * CUT + x0] * (1 - fx) + found[y1 * CUT + x1] * fx;
      m[y * w + x] = top * (1 - fy) + low * fy;
    }
  }
  return m;
}

/**
 * Takes off what's left of a cable at the top: anything there much thinner
 * than a button.
 * @param {Uint8Array} m
 * @param {number} w
 * @param {number} h
 */
function noStub(m, w, h) {
  let y0 = -1, y1 = 0;
  for (let i = 0; i < w * h; i++) {
    if (!m[i]) continue;
    y1 = Math.floor(i / w);
    if (y0 < 0) y0 = y1;
  }
  const tall = y1 - y0, r = Math.round(tall * 0.035);
  const open = morph(morph(m, w, h, r, false), w, h, r, true);
  return m.map((v, i) => (i < (y0 + tall * 0.2) * w ? open[i] : v));
}

/**
 * The mouse's outline in a working copy of a photo.
 * @param {{w: number, h: number, rgb: Uint8ClampedArray}} photo
 * @param {TraceOptions} [opts]
 * @returns {Trace}
 */
export function trace(photo, opts = {}) {
  const { w, h, rgb } = photo;
  const bg = backgroundModel(rgb, w, h, [0, 0, w, h]);
  // Distance to the background behind each pixel.
  const d = new Float32Array(w * h);
  for (let i = 0, p = 0; i < w * h; i++, p += 4) {
    const dr = rgb[p] - bg[i * 3], dg = rgb[p + 1] - bg[i * 3 + 1], db = rgb[p + 2] - bg[i * 3 + 2];
    d[i] = Math.sqrt(dr * dr + dg * dg + db * db);
  }
  const sure = opts.found ? spread(opts.found, w, h) : d;
  /** @type {Uint8Array} */
  let m = opts.found ? Uint8Array.from(sure, (v) => (v > 127 ? 1 : 0)) : byColour(photo, d, opts.sensitivity ?? 50);
  m = biggest(m, w, h);
  cutCable(m, w, h);
  {
    // Round off spikes and notches (glare, texture, a grainy background).
    const r0 = Math.max(2, Math.round(Math.max(w, h) / 110));
    m = majority(m, w, h, r0);
    m = biggest(m, w, h);
  }
  m = noStub(m, w, h);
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
    const reach = Math.max(3, tall * 0.03);
    const rough = evenly(blurLine(evenly(outline, n), Math.max(2, tall * 0.012 * per)), n);
    outline = evenly(refine(rough, rgb, sure, w, h, reach), n);
    outline = evenly(blurLine(outline, Math.max(2, tall * 0.006 * per)), n);
    const even = evenSides(outline, tall * 0.02);
    outline = evenly(redraw(even.pts, even.mid, Math.max(4, Math.round(tall * 0.03 * per)), tall * 0.006), n);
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
export const TRACER = 'tracer 4';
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
 *   split: number,          // where the left and right buttons end, 0–1 down the mouse, in the middle
 *   side?: number,          // how many buttons its left side has, when the user said
 *   slope?: number,         // how far that line drops per pixel outwards (0: level)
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
    const half = cut(outline, 0, n ? gap[1] : gap[0], n ? 1 : -1);
    // A slanting line is cut level on the shape sheared to match.
    const drop = (/** @type {number} */ x) => (o.slope || 0) * Math.abs(x - (bx0 + bx1) / 2);
    const line = cut(half.map((p) => /** @type {Pt} */ ([p[0], p[1] - drop(p[0])])), 1, splitY, -1).map((p) => /** @type {Pt} */ ([p[0], p[1] + drop(p[0])]));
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
    for (let x = Math.floor(bx0); x <= bx1; x++) {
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
    // Labels of the wheel and what's in the middle are always right, as on the built-in drawings.
    const mine = anchors.filter((a) => (panelKeys.has(a[0]) || (a[0] !== 2 && a[1] < mouseMid - (bx1 - bx0) * s * 0.06)) === (side === 'l'));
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
 <g id="Device" data-line="${o.split.toFixed(4)} ${(o.slope || 0).toFixed(4)}"${o.side === undefined ? '' : ` data-side="${o.side}"`}>
  ${shapes.join('\n  ')}
 </g>
 <g id="Buttons">
  ${leaders.join('\n  ')}
 </g>
</svg>
`;
}

/**
 * How deep the deepest bay in an outline goes, as a part of its height:
 * from the straight line across its mouth. Mice have shallow ones (the gap
 * by the wheel, a thumb rest); a deep one is where part of the mouse looked
 * like the background.
 * @param {Line} pts
 */
function deepestBay(pts) {
  // The outline's hull (Andrew's monotone chain).
  const p = [...pts].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const turn = (/** @type {Pt} */ o, /** @type {Pt} */ a, /** @type {Pt} */ b) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const half = (/** @type {Line} */ q) => {
    /** @type {Line} */
    const h = [];
    for (const x of q) {
      while (h.length > 1 && turn(h[h.length - 2], h[h.length - 1], x) <= 0) h.pop();
      h.push(x);
    }
    return h.slice(0, -1);
  };
  const hull = [...half(p), ...half(p.reverse())];
  const ys = pts.map((q) => q[1]);
  let deep = 0;
  for (const q of pts) {
    let near = Infinity;
    hull.forEach((a, i) => {
      const b = hull[(i + 1) % hull.length];
      near = Math.min(near, Math.abs(turn(a, b, q)) / (Math.hypot(b[0] - a[0], b[1] - a[1]) || 1));
    });
    if (near > deep) deep = near;
  }
  return deep / (Math.max(...ys) - Math.min(...ys) || 1);
}

/**
 * How alike two mice's outlines are, 0–1: the area they share when both are
 * made the same height and put on top of each other.
 * @param {Trace} a
 * @param {Trace} b
 */
export function alike(a, b) {
  const H = 120, W = 120;
  const small = (/** @type {Trace} */ t) => {
    const [x0, y0, x1, y1] = t.bounds;
    const s = (y1 - y0) / H, mid = (x0 + x1) / 2;
    const m = new Uint8Array(W * H);
    for (let y = 0; y < H; y++) {
      for (let x = 0; x < W; x++) {
        const px = Math.round(mid + (x - W / 2) * s), py = Math.round(y0 + (y + 0.5) * s);
        m[y * W + x] = px >= 0 && px < t.w && py < t.h ? t.mask[py * t.w + px] : 0;
      }
    }
    return m;
  };
  const p = small(a), q = small(b);
  let both = 0, either = 0;
  for (let i = 0; i < p.length; i++) {
    both += p[i] & q[i];
    either += p[i] | q[i];
  }
  return either ? both / either : 0;
}

/**
 * The line where the left and right buttons end, looked for in the photo:
 * a thin line across both halves, level or slanting the same way on each
 * (a V). Null when none stands out.
 * @param {{w: number, h: number, rgb: Uint8ClampedArray}} photo
 * @param {Trace} t
 * @returns {{split: number, slope: number} | null}  slope: how far it drops per pixel outwards.
 */
export function findSplit(photo, t) {
  const { w, h, rgb } = photo;
  const [x0, y0, x1, y1] = t.bounds;
  const bw = x1 - x0, bh = y1 - y0, mid = (x0 + x1) / 2;
  const lum = (/** @type {number} */ x, /** @type {number} */ y) => {
    const i = (Math.min(h - 1, Math.max(0, y)) * w + Math.min(w - 1, Math.max(0, x))) * 4;
    return 0.299 * rgb[i] + 0.587 * rgb[i + 1] + 0.114 * rgb[i + 2];
  };
  const r = Math.max(2, Math.round(bh / 130));
  // How much a pixel is a thin line, darker or lighter than above and below.
  const line = new Float32Array(w * h);
  for (let y = Math.round(y0 + bh * 0.2); y < y0 + bh * 0.75; y++) {
    for (let x = x0; x <= x1; x++) {
      const c = (lum(x, y - 1) + lum(x, y) + lum(x, y + 1)) / 3;
      const up = (lum(x, y - r - 1) + lum(x, y - r - 2)) / 2, down = (lum(x, y + r + 1) + lum(x, y + r + 2)) / 2;
      const v = Math.min(up - c, down - c), u = Math.min(c - up, c - down);
      line[y * w + x] = Math.min(12, Math.max(0, v, u));
    }
  }
  /** @type {{v: number, split: number, slope: number}[]} */
  const all = [];
  for (let slope = -0.7; slope <= 0.71; slope += 0.05) {
    for (let y = y0 + bh * 0.3; y < y0 + bh * 0.62; y += 1) {
      const side = [0, 0];
      let n = 0;
      for (let o = bw * 0.12; o < bw * 0.36; o += 2) {
        const yy = Math.round(y + slope * o);
        if (yy < y0 + bh * 0.22 || yy > y0 + bh * 0.72) continue;
        n++;
        // A line bends a little: the best within a pixel or two.
        for (const k of [0, 1]) {
          const x = Math.round(mid + (k ? o : -o));
          side[k] += Math.max(line[(yy - 1) * w + x], line[yy * w + x], line[(yy + 1) * w + x]);
        }
      }
      // Both halves must have it.
      if (n > bw * 0.09) all.push({ v: Math.min(side[0], side[1]) / n, split: (y - y0) / bh, slope });
    }
  }
  if (!all.length) return null;
  const best = all.reduce((a, b) => (b.v > a.v ? b : a));
  const usual = all.map((a) => a.v).sort((a, b) => a - b)[Math.floor(all.length * 0.9)];
  return best.v > 2.5 && best.v > usual * 2 ? { split: best.split, slope: best.slope } : null;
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
  // Part of the mouse is missing.
  if (deepestBay(t.outline) > 0.13) return 0;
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
  // Taller than wide, about 1.4–2.2 times. Anything else is lying on its
  // side, seen from the side, or several mice: never used.
  const ratio = bh / bw;
  if (ratio < 1.2) return 0;
  const shape = ratio < 1.15 ? 0 : ratio < 1.4 ? (ratio - 1.15) / 0.25 : ratio <= 2.3 ? 1 : Math.max(0, 1 - (ratio - 2.3) / 0.7);
  // Touching the photo's edge: cut off.
  const edge = t.cropped ? 0 : 1;
  // Fills a fair part of the photo, and fills its own box (not a thin wisp).
  const frac = area / (w * h);
  const size = frac < 0.04 ? frac / 0.04 : frac > 0.8 ? 0 : 1;
  const solid = Math.min(1, area / (bw * bh) / 0.6);
  return Math.round(100 * (0.35 * mirror + 0.25 * shape + 0.2 * edge + 0.1 * size + 0.1 * solid)) / 100;
}

/**
 * The outline by colour alone, when cutout.rs isn't there. A soft shadow round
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
 * @param {number} [side]  How many buttons its left side has, once the user
 *   has said: up to 3 go along its edge, more in a panel beside it, front
 *   first. Those FreeTheInput doesn't know of are drawn too, with free
 *   numbers. Other buttons go down the middle.
 * @returns {PlacedButton[]}
 */
export function standardButtons(t, buttons, side) {
  const { w, mask } = t;
  const [x0, y0, x1, y1] = t.bounds;
  const bw = x1 - x0, bh = y1 - y0;
  /** The mouse's left edge and middle on a row. @param {number} y */
  const row = (y) => {
    const r = Math.round(y);
    let a = -1, b = -1;
    for (let x = Math.floor(x0); x <= x1; x++) {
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
    const r = row(y0 + bh * 0.2);
    if (!r) return null;
    const hw = bw * 0.045, hh = bh * 0.08;
    const cy = y0 + bh * 0.2;
    return { n: b.n, label: b.label, rect: [r.mid - hw, cy - hh, r.mid + hw, cy + hh], shape: 'box' };
  });
  /** A button down the middle behind the wheel. @param {{n: number, label: string}} b @param {number} i */
  const middle = (b, i) => {
    const cy = y0 + bh * (0.32 + i * 0.06);
    const r = row(cy);
    if (r) out.push({ n: b.n, label: b.label, rect: [r.mid - bw * 0.035, cy - bh * 0.022, r.mid + bw * 0.035, cy + bh * 0.022], shape: 'box' });
  };
  /** One on the left edge. @param {{n: number, label: string}} b @param {number} at  Down the mouse, 0–1. @param {number} tall */
  const edgeOne = (b, at, tall) => {
    const cy = y0 + bh * at;
    const r = row(cy);
    if (!r) return;
    const x = r.left + bw * 0.015;
    out.push({ n: b.n, label: b.label, rect: [x, cy - (bh * tall) / 2, x + bw * 0.045, cy + (bh * tall) / 2], shape: 'box' });
  };
  /** A thumb grid in a panel of its own beside the mouse, joined to its side by a line, so the mouse itself stays clean. @param {{n: number, label: string}[]} list @param {number} cols */
  const grid = (list, cols) => {
    const rows = Math.ceil(list.length / cols);
    const key = Math.min(bw * 0.15, (bh * 0.55) / rows);
    const right = x0 - bw * 0.2;
    const top = y0 + bh * 0.42 - (rows * key) / 2;
    list.forEach((b, i) => {
      const x = right - (cols - (i % cols)) * key, y = top + Math.floor(i / cols) * key;
      out.push({ n: b.n, label: b.label, rect: [x + key * 0.08, y + key * 0.08, x + key * 0.92, y + key * 0.92], shape: 'box', panel: true });
    });
  };
  const known = (/** @type {string} */ id) => buttons.filter((b) => b.id === id);
  const standard = new Set(['left', 'right', 'middle', 'side_front', 'side_back']);
  const extra = buttons.filter((b) => !standard.has(b.id)).sort((a, b) => a.n - b.n);
  if (side !== undefined) {
    // One side button is "back" to Windows; its DPI button is never there.
    const order = [...(side === 1 ? known('side_back') : [...known('side_front'), ...known('side_back')]), ...extra.filter((b) => b.id !== 'dpi')];
    /** @type {{n: number, label: string}[]} */
    const list = order.slice(0, side);
    const used = new Set(buttons.map((b) => b.n));
    for (let n = 5; list.length < side; n++) if (!used.has(n)) list.push({ n, label: `Side button ${list.length + 1}` });
    if (side > 3) grid(list, side > 8 ? 3 : 2);
    else list.forEach((b, i) => edgeOne(b, side === 1 ? 0.43 : side === 2 ? 0.36 + i * 0.13 : 0.33 + i * 0.1, side === 3 ? 0.085 : 0.1));
    extra.filter((b) => !list.includes(b)).slice(0, 4).forEach(middle);
    return out;
  }
  known('side_front').forEach((b) => edgeOne(b, 0.36, 0.1));
  known('side_back').forEach((b) => edgeOne(b, 0.49, 0.1));
  // 8 or more others: an MMO mouse's thumb keys, 3 across in key order. Else
  // up to three down the middle (DPI buttons), and more down the left side.
  if (extra.length >= 8) grid(extra, 3);
  else extra.forEach((b, i) => (i < 3 ? middle(b, i) : edgeOne(b, 0.61 + (i - 3) * 0.11, 0.09)));
  return out;
}

/**
 * A drawing made here, with its buttons laid out again for a mouse with
 * `side` buttons on its left side. Its outline is read back from the
 * drawing, so this works after a restart too.
 * @param {string} svg
 * @param {string} name
 * @param {{id: string, n: number, label: string}[]} buttons
 * @param {number} side
 * @returns {string}  The drawing as it was if it can't be read.
 */
export function withSideButtons(svg, name, buttons, side) {
  const body = /<path id="body" d="([^"]+)"/.exec(svg), line = /data-line="([-\d.]+) ([-\d.]+)"/.exec(svg);
  if (!body || !line) return svg;
  const outline = [...body[1].matchAll(/[ML]([-\d.]+) ([-\d.]+)/g)].map((m) => /** @type {Pt} */ ([Number(m[1]), Number(m[2])]));
  if (outline.length < 8) return svg;
  const xs = outline.map((p) => p[0]), ys = outline.map((p) => p[1]);
  const [x0, y0, x1, y1] = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
  const w = Math.ceil(x1) + 2, h = Math.ceil(y1) + 2;
  /** @type {Trace} */
  const t = { w, h, mask: filled(outline, w, h), outline, bounds: [x0, y0, x1, y1], cropped: false, sharp: 0 };
  const label = (/** @type {string} */ id, /** @type {string} */ or) => (buttons.find((b) => b.id === id) || { label: or }).label;
  return buildDrawing(t, { name, split: Number(line[1]), slope: Number(line[2]), leftLabel: label('left', 'Left button'), rightLabel: label('right', 'Right button'), side, placed: standardButtons(t, buttons, side) });
}
