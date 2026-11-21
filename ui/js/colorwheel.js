// @ts-check
// A color wheel: pick hue and strength on the wheel, brightness with the
// slider, or type a hex code. Used for custom profile tile colors.

/**
 * @typedef {Object} Hsv
 * @property {number} h  Hue, 0–360.
 * @property {number} s  Strength (saturation), 0–1.
 * @property {number} v  Brightness (value), 0–1.
 */

/** @param {number} n */
const hex2 = (n) => Math.round(Math.min(255, Math.max(0, n))).toString(16).padStart(2, '0');

/**
 * @param {Hsv} c
 * @returns {string} e.g. "#2a3550"
 */
export function hsvToHex({ h, s, v }) {
  const f = (/** @type {number} */ n) => {
    const k = (n + h / 60) % 6;
    return v - v * s * Math.max(0, Math.min(k, 4 - k, 1));
  };
  return `#${hex2(f(5) * 255)}${hex2(f(3) * 255)}${hex2(f(1) * 255)}`.toUpperCase();
}

/**
 * @param {string} hex  "#RGB" or "#RRGGBB" (the "#" is optional).
 * @returns {Hsv | null}
 */
export function hexToHsv(hex) {
  let t = hex.trim().replace(/^#/, '');
  if (/^[0-9a-f]{3}$/i.test(t)) t = t.replace(/./g, (c) => c + c);
  if (!/^[0-9a-f]{6}$/i.test(t)) return null;
  const r = parseInt(t.slice(0, 2), 16) / 255;
  const g = parseInt(t.slice(2, 4), 16) / 255;
  const b = parseInt(t.slice(4, 6), 16) / 255;
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  let h = 0;
  if (d) {
    if (max === r) h = 60 * (((g - b) / d) % 6);
    else if (max === g) h = 60 * ((b - r) / d + 2);
    else h = 60 * ((r - g) / d + 4);
  }
  return { h: (h + 360) % 360, s: max ? d / max : 0, v: max };
}

/** Where the marker sits on the wheel, in % of its size. @param {Hsv} c */
function dotPosition(c) {
  const a = (c.h * Math.PI) / 180;
  return { left: 50 + Math.sin(a) * c.s * 50, top: 50 - Math.cos(a) * c.s * 50 };
}

/**
 * The wheel's markup.
 * @param {Hsv} c
 * @param {{apply: string, cancel: string, value: string, hex: string}} actions  data-* handler names.
 */
export function colorWheelHtml(c, actions) {
  const dot = dotPosition(c);
  const hex = hsvToHex(c);
  return `
    <div class="wheel-pop" role="dialog" aria-label="Custom color">
      <div class="wheel" data-wheel>
        <div class="wheel-dark" style="opacity:${(1 - c.v).toFixed(3)}"></div>
        <span class="wheel-dot" style="left:${dot.left}%;top:${dot.top}%"></span>
      </div>
      <div class="stack gap-12" style="min-width:180px">
        <label class="stack gap-4">
          <span class="label">Brightness</span>
          <input type="range" min="0" max="100" value="${Math.round(c.v * 100)}" data-input="${actions.value}" aria-label="Brightness">
        </label>
        <div class="row gap-8" style="align-items:center">
          <span class="wheel-preview" style="background:${hex}"></span>
          <input class="input" value="${hex}" maxlength="7" spellcheck="false" autocomplete="off" aria-label="Hex color" data-change="${actions.hex}" style="width:110px;font-family:ui-monospace,Consolas,monospace">
        </div>
        <div class="row gap-8">
          <button type="button" class="btn primary" data-action="${actions.apply}">Use this color</button>
          <button type="button" class="btn" data-action="${actions.cancel}">Cancel</button>
        </div>
      </div>
    </div>`;
}

/**
 * Shows a color in the open wheel without redrawing the page.
 * @param {ParentNode} root
 * @param {Hsv} c
 */
export function showColor(root, c) {
  const hex = hsvToHex(c);
  const dot = /** @type {HTMLElement|null} */ (root.querySelector('.wheel-dot'));
  if (dot) {
    const p = dotPosition(c);
    dot.style.left = `${p.left}%`;
    dot.style.top = `${p.top}%`;
  }
  const dark = /** @type {HTMLElement|null} */ (root.querySelector('.wheel-dark'));
  if (dark) dark.style.opacity = (1 - c.v).toFixed(3);
  const preview = /** @type {HTMLElement|null} */ (root.querySelector('.wheel-preview'));
  if (preview) preview.style.background = hex;
  const field = root.querySelector('.wheel-pop input.input');
  if (field instanceof HTMLInputElement && document.activeElement !== field) field.value = hex;
}

/**
 * Lets the wheel be clicked and dragged. Returns a function that stops it.
 * @param {ParentNode} root
 * @param {Hsv} c  Changed in place.
 * @param {(c: Hsv) => void} changed
 */
export function mountColorWheel(root, c, changed) {
  const wheel = /** @type {HTMLElement|null} */ (root.querySelector('[data-wheel]'));
  if (!wheel) return () => {};
  /** @param {PointerEvent} e */
  const pick = (e) => {
    const r = wheel.getBoundingClientRect();
    const dx = e.clientX - (r.left + r.width / 2);
    const dy = e.clientY - (r.top + r.height / 2);
    c.s = Math.min(1, Math.hypot(dx, dy) / (r.width / 2));
    c.h = ((Math.atan2(dx, -dy) * 180) / Math.PI + 360) % 360;
    // Picking a color on a black wheel would show nothing: lift it a little.
    if (c.v < 0.15) c.v = 0.15;
    const slider = root.querySelector('.wheel-pop input[type="range"]');
    if (slider instanceof HTMLInputElement) slider.value = String(Math.round(c.v * 100));
    showColor(root, c);
    changed(c);
  };
  /** @param {PointerEvent} e */
  const down = (e) => {
    wheel.setPointerCapture(e.pointerId);
    pick(e);
  };
  /** @param {PointerEvent} e */
  const move = (e) => {
    if (wheel.hasPointerCapture(e.pointerId)) pick(e);
  };
  wheel.addEventListener('pointerdown', down);
  wheel.addEventListener('pointermove', move);
  return () => {
    wheel.removeEventListener('pointerdown', down);
    wheel.removeEventListener('pointermove', move);
  };
}
