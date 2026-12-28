// @ts-check
// Small HTML helpers shared by the screens.

/**
 * Escapes text for use inside HTML or a quoted attribute.
 * @param {unknown} value
 */
export function esc(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

const PATHS = /** @type {Record<string, string>} */ ({
  back: 'M15 18l-6-6 6-6',
  chevron: 'M9 18l6-6-6-6',
  down: 'M6 9l6 6 6-6',
  up: 'M18 15l-6-6-6 6',
  plus: 'M12 5v14M5 12h14',
  close: 'M18 6L6 18M6 6l12 12',
  check: 'M20 6L9 17l-5-5',
  monitor: 'M5 4h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM8 20h8M12 16v4',
  gear: 'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1',
  info: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 11v5M12 8h.01',
  dpi: 'M3.5 18a9 9 0 1 1 17 0M12 14l4-4',
  keys: 'M3 6h18a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1zM6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10',
  macros: 'M4 6h10M4 12h10M4 18h6M16 14l5 3-5 3z',
  light: 'M9 18h6M10 21h4M12 3a6 6 0 0 0-4 10.5c.6.6 1 1.3 1 2.1V16h6v-.4c0-.8.4-1.5 1-2.1A6 6 0 0 0 12 3z',
  branch: 'M6 3a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM6 17a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM18 5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM6 7v10M18 9a6 6 0 0 1-6 6H8',
  external: 'M7 17L17 7M9 7h8v8',
  trash: 'M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3',
  copy: 'M9 9h11v11H9zM5 15H4V4h11v1',
  crosshair: 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM12 2v5M12 17v5M2 12h5M17 12h5',
  download: 'M12 4v12M6 10l6 6 6-6M4 20h16',
  upload: 'M12 20V8M6 14l6-6 6 6M4 4h16',
  refresh: 'M23 4v6h-6M1 20v-6h6M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15',
  edit: 'M12 20h9M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z',
  eye: 'M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z',
  image: 'M3 3h18v18H3zM8.5 10a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zM21 15l-5-5L5 21',
  search: 'M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM21 21l-4.35-4.35',
  link: 'M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71',
  move: 'M5 9l-3 3 3 3M9 5l3-3 3 3M15 19l-3 3-3-3M19 9l3 3-3 3M2 12h20M12 2v20',
  undo: 'M3 7v6h6M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13',
  bell: 'M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9M13.73 21a2 2 0 0 1-3.46 0',
  play: 'M5 3l14 9-14 9V3z',
});

/**
 * A stroke icon. Decorative, so it is hidden from screen readers.
 * @param {string} name
 * @param {number} [size]
 * @param {string} [color]
 */
/**
 * Which icon a button gets for what it does, from its action or its words
 * (barButtons): first match wins.
 * @type {[RegExp, string][]}
 */
const BAR_ICONS = [
  [/^(devices|back|←)/, 'back'],
  [/(keybind)/, 'keys'],
  [/(manage macro)/, 'macros'],
  [/(manage dpi)/, 'dpi'],
  [/(cancel|close|dismiss|not now|^no$|lock$|^hide )/, 'close'],
  [/(delete|remove|forget|erase|clear|take .* out|take out|unlink|disable)/, 'trash'],
  [/(refresh|again|check now|look again|rescan|reset|start over|starting recipe|default spot|back to the corner|usual drawing)/, 'refresh'],
  [/(export|download)/, 'download'],
  [/(import|upload)/, 'upload'],
  [/(copy|duplicate|share)/, 'copy'],
  [/(picture|photo)/, 'image'],
  [/(find|search|browse)/, 'search'],
  [/(link)/, 'link'],
  [/(move)/, 'move'],
  [/(undo)/, 'undo'],
  [/(notification)/, 'bell'],
  [/(run|listen|record|diagnos|test)/, 'play'],
  [/(^add|new |add key|add stage|^key$|^wait$|mouse click)/, 'plus'],
  [/(edit|change|set up|pick its|set it|place|tick|untick|only this)/, 'edit'],
  [/(report)/, 'info'],
  [/(github|source)/, 'branch'],
  [/(license|welcome|explain|what does|tester code|show )/, 'info'],
  [/(done|save|got it|^yes$|apply|unlock|use this|add it|ok$|set as active|this one|switch|update|^link$)/, 'check'],
];

/**
 * Every button as a bar: an icon tile first (its own icon moved into it,
 * else one for what it does), and an arrow when it opens another page.
 * Buttons that are only a symbol (zoom +/−, arrows) become a tile alone.
 * @param {ParentNode} root
 */
export function barButtons(root) {
  for (const b of root.querySelectorAll('.btn')) {
    if (!(b instanceof HTMLElement) || b.querySelector(':scope > .icon-tile')) continue;
    const tile = document.createElement('span');
    tile.className = 'icon-tile';
    const own = b.firstElementChild;
    const text = (b.textContent || '').trim();
    if (own && (own.tagName.toLowerCase() === 'svg' || own.classList.contains('rec-dot')) && !(b.firstChild && b.firstChild.nodeType === 3 && (b.firstChild.textContent || '').trim())) {
      tile.appendChild(own);
    } else if (text.length <= 1) {
      // A symbol: the tile is the button.
      tile.textContent = text;
      b.textContent = '';
      b.classList.add('tile-only');
    } else {
      const words = `${b.dataset.action || ''} ${text}`.toLowerCase().replace(/[‘’']/g, '');
      const hit = BAR_ICONS.find(([re]) => re.test(text.toLowerCase().replace(/[‘’']/g, '')) || re.test(words));
      tile.innerHTML = icon(b.hasAttribute('data-external') ? 'external' : hit ? hit[1] : 'chevron', 16);
    }
    b.prepend(tile);
    // Opens another page: an arrow at the end.
    if (b instanceof HTMLAnchorElement && (b.getAttribute('href') || '').startsWith('#') && !/^(devices|back)/i.test(text) && !b.querySelector('.go')) {
      b.insertAdjacentHTML('beforeend', `<span class="go">${icon('chevron', 14)}</span>`);
    }
  }
}

/**
 * A full bar button: an icon tile, a title, a line saying what it does,
 * and an arrow when it opens another page (as the device cards' shortcuts).
 * @param {{title: string, sub?: string, icon: string, tile?: string, href?: string, action?: string, value?: string, kind?: 'primary' | 'danger', label?: string}} o
 */
export function bar(o) {
  const inner = `<span class="icon-tile">${o.tile ? `<b>${esc(o.tile)}</b>` : icon(o.icon, 18)}</span><span class="grow"><span class="title">${o.title}</span>${o.sub ? `<span class="sub">${o.sub}</span>` : ''}</span>`;
  const cls = `option bar${o.kind ? ` ${o.kind}` : ''}`;
  const aria = o.label ? ` aria-label="${esc(o.label)}"` : '';
  return o.href
    ? `<a class="${cls}" href="${o.href}"${aria}>${inner}${icon('chevron', 16, 'var(--muted)')}</a>`
    : `<button type="button" class="${cls}" data-action="${o.action || ''}"${o.value !== undefined ? ` data-value="${esc(o.value)}"` : ''}${aria}>${inner}</button>`;
}

/** Keeps every button a bar as screens and windows draw (barButtons). */
export function watchButtons() {
  barButtons(document);
  new MutationObserver(() => barButtons(document)).observe(document.body, { childList: true, subtree: true });
}

export function icon(name, size = 20, color = 'currentColor') {
  return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="${color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="${PATHS[name] || ''}"/></svg>`;
}

/**
 * A device's battery: a small battery drawing filled to the charge left,
 * with a lightning bolt while it gets power (cable or POWERPLAY pad), and
 * the percentage.
 * @param {{percent: number|null, charging: boolean, full: boolean, powered?: boolean} | null | undefined} b
 */
export function batteryBadge(b) {
  if (!b) return '';
  const pct = b.full ? 100 : b.percent;
  const power = b.charging || b.full || !!b.powered;
  const low = !power && pct !== null && pct <= 15;
  const color = power ? 'var(--accent)' : low ? '#FF6B6B' : pct !== null && pct <= 30 ? '#F5B83D' : '#E7EAF0';
  const fill = pct === null ? 0 : Math.max(1.5, (pct / 100) * 15);
  const of = pct !== null ? ` · ${pct}%` : '';
  const text = b.full ? 'Full' : b.charging ? `Charging${of}` : power ? `Plugged in${of}` : pct !== null ? `${pct}%` : 'Battery';
  const label = b.full
    ? 'Battery full, getting power'
    : b.charging
      ? `Battery charging${pct !== null ? `, ${pct}%` : ''}`
      : power
        ? `Getting power, not charging just now${pct !== null ? `, ${pct}%` : ''}`
        : pct !== null ? `Battery ${pct}%${low ? ', low' : ''}` : 'Battery level not known';
  return `
    <span class="battery" role="img" aria-label="${label}" title="${label}" style="display:inline-flex;align-items:center;gap:6px;font-weight:600;font-size:13px;color:${color};white-space:nowrap">
      ${power ? `<svg aria-hidden="true" width="12" height="16" viewBox="0 0 12 16"><path d="M7.2 0.8L1.2 9h4.1l-1 6.2L10.8 6.8H6.6z" fill="${color}"/></svg>` : ''}
      <svg aria-hidden="true" width="26" height="14" viewBox="0 0 26 14" fill="none">
        <rect x="1" y="1" width="21" height="12" rx="3" stroke="${color}" stroke-width="1.6"/>
        <rect x="23" y="4.5" width="2" height="5" rx="1" fill="${color}"/>
        <rect x="4" y="4" width="${fill}" height="6" rx="1.2" fill="${color}"/>
      </svg>
      ${text}
    </span>`;
}

/**
 * An on/off switch.
 * @param {{action: string, checked: boolean, labelledBy?: string, label?: string, disabled?: boolean, extra?: string}} o
 */
export function toggle(o) {
  const name = o.labelledBy ? `aria-labelledby="${o.labelledBy}"` : `aria-label="${esc(o.label || '')}"`;
  return `<button type="button" class="switch" role="switch" aria-checked="${o.checked}" ${name} data-action="${o.action}" ${o.disabled ? 'disabled' : ''} ${o.extra || ''}><span></span></button>`;
}

/**
 * An (i) that shows a short explanation on hover or keyboard focus.
 * @param {string} id  Unique on the page.
 * @param {string} text  Plain words; HTML is allowed.
 * @param {string} [label]  What it's about, for screen readers.
 */
export function infoTip(id, text, label = 'What does this do?') {
  return `<span class="info-tip"><button type="button" aria-label="${esc(label)}" aria-describedby="${id}">${icon('info', 18)}</button><span class="tip-pop" role="tooltip" id="${id}">${text}</span></span>`;
}

/**
 * Patch notes as HTML: "## " lines are headings, "- " lines bullet points,
 * **text** bold; anything else a paragraph. Nothing else in them is HTML.
 * @param {string} text
 */
export function notesHtml(text) {
  const inline = (/** @type {string} */ t) => esc(t).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>').replace(/`([^`]+)`/g, '<code>$1</code>');
  /** @type {string[]} */
  const out = [];
  let list = false;
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    const item = /^[-*] (.*)/.exec(line);
    if (item) {
      if (!list) out.push('<ul>');
      list = true;
      out.push(`<li>${inline(item[1])}</li>`);
      continue;
    }
    if (list) out.push('</ul>');
    list = false;
    if (!line || line.startsWith('<!--')) continue;
    const head = /^#{1,4} (.*)/.exec(line);
    out.push(head ? `<h3>${inline(head[1])}</h3>` : `<p>${inline(line)}</p>`);
  }
  if (list) out.push('</ul>');
  return `<div class="patch-notes">${out.join('')}</div>`;
}

/**
 * Shows an explanation while the pointer is over `trigger` (a link or
 * button), or while it has keyboard focus.
 * @param {string} trigger  Its HTML, starting with the tag (e.g. `<a class="btn" ...>`).
 * @param {string} id  Unique on the page.
 * @param {string} text  Plain words; HTML is allowed.
 */
export function hoverTip(trigger, id, text) {
  const t = trigger.replace(/^<(a|button)\b/, `<$1 aria-describedby="${id}"`);
  return `<span class="info-tip">${t}<span class="tip-pop" role="tooltip" id="${id}">${text}</span></span>`;
}

/**
 * The Habits wordmark (assets/habits.svg), used wherever Habits is named
 * on a button or as a title.
 * @param {number} [height]  in pixels
 */
export function habitsMark(height = 18) {
  return `<img class="habits-mark" src="assets/habits.svg" alt="Habits" style="height:${height}px">`;
}

/** The ‘Habits’ wordmark in a line of words, sized and lined up with them. */
export function habitsWord() {
  return '<img class="habits-mark in-text" src="assets/habits.svg" alt="Habits">';
}

/** What ‘Habits’ are for, shown on hover wherever they're offered. */
export const HABITS_TIP = 'Your <b>‘Habits’</b> are the buttons and keys you set the same way in every game, like Mouse 8 → F24. Set them once, then use <b>Apply</b> on any profile\'s page to copy just these into it. Nothing else in that profile changes, and a new profile doesn\'t have to start from scratch.';

/**
 * A row of connected options where one is selected.
 * @param {{action: string, value: string|number, options: {value: string|number, label: string}[], label?: string, labelledBy?: string}} o
 */
export function segmented(o) {
  const name = o.labelledBy ? `aria-labelledby="${o.labelledBy}"` : `aria-label="${esc(o.label || '')}"`;
  const buttons = o.options
    .map(
      (opt) =>
        `<button type="button" role="radio" aria-checked="${String(opt.value) === String(o.value)}" data-action="${o.action}" data-value="${esc(opt.value)}">${esc(opt.label)}</button>`,
    )
    .join('');
  return `<div class="seg" role="radiogroup" ${name}>${buttons}</div>`;
}

const DEVICE_KEY = 'freetheinput.lastDevice';

/**
 * The device last picked on Map Keybinds or Manage Macros ('mouse',
 * 'keyboard' or 'controller'), so the page links open on it. Kept between
 * runs.
 * @returns {'mouse'|'keyboard'|'controller'}
 */
export function lastDevice() {
  try {
    const d = localStorage.getItem(DEVICE_KEY);
    if (d === 'keyboard' || d === 'controller') return d;
  } catch {
    // Storage unavailable: fall back to the mouse.
  }
  return 'mouse';
}

/** @param {'mouse'|'keyboard'|'controller'} device */
export function rememberDevice(device) {
  try {
    localStorage.setItem(DEVICE_KEY, device);
  } catch {
    // Remembering is a convenience; nothing to do.
  }
}

/** The pages of a profile, for the links next to a page's title. */
function profilePages() {
  const d = lastDevice();
  return [
    { id: 'dpi', label: 'Manage DPI', href: 'dpi' },
    { id: 'keybinds', label: 'Map Keybinds', href: `keybinds?device=${d}` },
    { id: 'macros', label: 'Manage Macros', href: `macros?device=${d}` },
  ];
}

/**
 * Where a profile page was opened from, when it wasn't the profile itself:
 * the Devices page ("/devices") or a device's page ("/device/<id>"), from
 * the address's "from". Back and Done go there. Empty otherwise.
 * @param {URLSearchParams} query
 */
export function openedFrom(query) {
  const from = query.get('from') || '';
  return /^\/(devices|device\/[^/?#&]+)$/.test(from) ? from : '';
}

/**
 * An address with "from" added (see openedFrom), if there's one.
 * @param {string} href
 * @param {string} from
 */
export function withFrom(href, from) {
  return from ? `${href}${href.includes('?') ? '&' : '?'}from=${encodeURIComponent(from)}` : href;
}

/**
 * Back button settings for a profile page: back to where it was opened
 * from (openedFrom), else to the profile.
 * @param {URLSearchParams} query
 * @param {string} base
 */
export function backFor(query, base) {
  const from = openedFrom(query);
  if (!from) return { back: base, backLabel: 'Back to Edit Profile' };
  return { back: `#${from}`, backLabel: from === '/devices' ? 'Back to Devices & Profiles' : 'Back to the device' };
}

/**
 * Links to a profile's other pages and Done, for pageHeader's `nav`.
 * @param {string} base  The profile's address, e.g. "#/profile/default".
 * @param {'dpi'|'keybinds'|'macros'} current  The page shown now (left out).
 * @param {string} [from]  Where it was opened from (openedFrom): kept on the
 *   links, and Done goes back there.
 */
export function profileNav(base, current, from = '') {
  // Keyboards and controllers have no DPI: no Manage DPI while one is
  // picked.
  const d = lastDevice();
  const hidden = d === 'mouse' ? [] : ['dpi'];
  return `${profilePages()
    .filter((p) => p.id !== current && !hidden.includes(p.id))
    .map((p) => `<a class="btn small" href="${withFrom(`${base}/${p.href}`, from)}">${p.label}</a>`)
    .join('')}<a class="btn small primary" href="${from ? `#${from}` : base}">Done</a>`;
}

/**
 * Header with a back button, small line above the title, optional links
 * right after the title (`nav`), and an optional right side.
 * @param {{back: string, eyebrow?: string, eyebrowHtml?: string, title: string, nav?: string, right?: string, backLabel?: string}} o
 */
export function pageHeader(o) {
  return `<header class="page-header">
    <div class="row wrap gap-20">
      <a class="icon-btn" href="${o.back}" aria-label="${esc(o.backLabel || 'Back')}">${icon('back', 22)}</a>
      <div class="stack gap-4">
        ${o.eyebrowHtml ? `<span class="muted">${o.eyebrowHtml}</span>` : o.eyebrow ? `<span class="muted">${esc(o.eyebrow)}</span>` : ''}
        <h1>${o.title}</h1>
      </div>
      ${o.nav ? `<nav class="row wrap gap-8 page-nav" aria-label="Other settings for this profile">${o.nav}</nav>` : ''}
    </div>
    ${o.right || ''}
  </header>`;
}

/**
 * Mouse drawing. `led` colors the scroll wheel and logo strip (the app's
 * accent unless given).
 * @param {{led?: string, width?: number, body?: string, stroke?: string}} [o]
 */
export function mouseSvg(o = {}) {
  const led = o.led || 'var(--accent)';
  const w = o.width || 104;
  const h = Math.round((w * 180) / 120);
  const stroke = o.stroke || '#E7EAF0';
  return `<svg aria-hidden="true" width="${w}" height="${h}" viewBox="0 0 120 180" fill="none">
    <rect x="6" y="6" width="108" height="168" rx="54" fill="${o.body || '#10141C'}" stroke="${stroke}" stroke-width="6"/>
    <path d="M60 6v66" stroke="${stroke}" stroke-width="5"/>
    <rect x="51" y="28" width="18" height="30" rx="9" fill="${led}"/>
    <rect x="42" y="140" width="36" height="5" rx="2.5" fill="${led}"/>
  </svg>`;
}

// Key positions for the keyboard drawing, in a 300×120 box.
const KEYS = [
  [20, 22, 18], [44, 22, 18], [68, 22, 18], [92, 22, 18], [116, 22, 18], [140, 22, 18], [164, 22, 18], [188, 22, 22],
  [20, 44, 26], [52, 44, 18], [76, 44, 18], [100, 44, 18], [124, 44, 18], [148, 44, 18], [172, 44, 38],
  [20, 66, 34], [60, 66, 18], [84, 66, 18], [108, 66, 18], [132, 66, 18], [156, 66, 54],
  [20, 88, 22], [48, 88, 22], [76, 88, 106], [188, 88, 22],
  [228, 22, 16], [250, 22, 16], [272, 22, 12], [228, 44, 16], [250, 44, 16],
  [228, 66, 16], [250, 66, 16], [228, 88, 38], [272, 88, 12],
];

/**
 * Keyboard drawing.
 * @param {{led?: string, keyFill?: string, keyOpacity?: number, width?: number, frame?: string}} [o]
 */
export function keyboardSvg(o = {}) {
  const w = o.width || 320;
  const h = Math.round((w * 120) / 300);
  const fill = o.keyFill || '#E7EAF0';
  const keys = KEYS.map(([x, y, kw]) => `<rect x="${x}" y="${y}" width="${kw}" height="14" rx="3"/>`).join('');
  return `<svg aria-hidden="true" width="${w}" height="${h}" viewBox="0 0 300 120" fill="none" class="kb-svg">
    <rect x="4" y="4" width="292" height="112" rx="14" fill="#10141C" stroke="${o.frame || '#E7EAF0'}" stroke-width="5"/>
    <g fill="${fill}" opacity="${o.keyOpacity ?? 1}">${keys}<rect x="272" y="44" width="12" height="36" rx="3"/></g>
    ${o.led ? `<rect x="52" y="44" width="18" height="14" rx="3" fill="${o.led}"/>` : ''}
  </svg>`;
}

/**
 * Game controller drawing (any make): grips, a D-pad, four face buttons and
 * two sticks. `led` colors the light in the middle and one face button.
 * @param {{led?: string, width?: number, stroke?: string}} [o]
 */
export function controllerSvg(o = {}) {
  const led = o.led || 'var(--accent)';
  const w = o.width || 210;
  const h = Math.round((w * 140) / 210);
  const stroke = o.stroke || '#E7EAF0';
  return `<svg aria-hidden="true" width="${w}" height="${h}" viewBox="0 0 210 140" fill="none">
    <path d="M64 16H146C176 16 192 32 198 62L204 104C207 126 190 134 176 124L154 104H56L34 124C20 134 3 126 6 104L12 62C18 32 34 16 64 16Z" fill="#10141C" stroke="${stroke}" stroke-width="5" stroke-linejoin="round"/>
    <g fill="${stroke}">
      <rect x="51" y="42" width="11" height="33" rx="2.5"/>
      <rect x="40" y="53" width="33" height="11" rx="2.5"/>
      <circle cx="154" cy="44" r="6.5"/>
      <circle cx="140" cy="58" r="6.5"/>
      <circle cx="154" cy="72" r="6.5"/>
    </g>
    <circle cx="168" cy="58" r="6.5" fill="${led}"/>
    <rect x="95" y="34" width="20" height="6" rx="3" fill="${led}"/>
    <g stroke="${stroke}" stroke-width="4">
      <circle cx="84" cy="88" r="13"/>
      <circle cx="126" cy="88" r="13"/>
    </g>
    <g fill="${stroke}"><circle cx="84" cy="88" r="5"/><circle cx="126" cy="88" r="5"/></g>
  </svg>`;
}

let toastTimer = 0;

/**
 * Shows a short message at the bottom of the window.
 * @param {string} message
 * @param {'info'|'error'} [kind]
 * @param {number} [ms]  How long it shows (default: 2.2 s, errors 6 s).
 */
export function toast(message, kind = 'info', ms = 0) {
  const el = document.getElementById('toast');
  if (!el) return;
  el.textContent = message;
  el.dataset.kind = kind;
  el.hidden = false;
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    el.hidden = true;
  }, ms || (kind === 'error' ? 6000 : 2200));
}

/**
 * The switch that lets FreeTheInput run a Logitech mouse: DPI, polling rate
 * and buttons. Views that show it handle the "takeover" action.
 * @param {boolean} on
 * @param {string} name  The mouse's name.
 */
export function takeoverCard(on, name) {
  return `
    <section class="card" aria-labelledby="takeover-h">
      <div class="setting-row">
        <div class="stack gap-4">
          <h2 id="takeover-h">Control from FreeTheInput</h2>
          <span class="muted">${on ? `FreeTheInput is setting DPI, polling rate and buttons on your ${esc(name)}.` : `Your ${esc(name)} is using the settings saved in its memory.`}</span>
        </div>
        ${toggle({ action: 'takeover', checked: on, labelledBy: 'takeover-h' })}
      </div>
      <p class="muted small">${on
        ? "The mouse's built-in profile is off while this is on. Buttons you change in Map Keybinds are handled by FreeTheInput; to switch DPI stages with a button, set it to DPI cycle. Turning this off, or closing FreeTheInput, gives the mouse its own settings back. It's on again every time FreeTheInput starts."
        : "Turning this on switches the mouse's built-in profile off so FreeTheInput can set DPI, polling rate and buttons. It's on again every time FreeTheInput starts. Close Logitech G Hub first."}</p>
    </section>`;
}
