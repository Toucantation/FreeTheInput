// @ts-check
// The in-game macro overlay window (overlay.html): draws the list the Rust
// side sends (src-tauri/src/overlay.rs). It asks for the list once when it
// loads, then redraws on every "overlay-changed" event. While it's being
// moved ("Move overlay" in Settings) it can be dragged, and Done saves where
// it is.

/**
 * @typedef {{button: string, name: string}} OverlayItem
 * @typedef {{profile: string, items: OverlayItem[], more: number, editing?: boolean}} Shown
 */

const tauri = /** @type {any} */ (window).__TAURI__;
let editing = false;

/** @param {string} text */
function esc(text) {
  return text.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

/** @param {Shown} shown */
function draw(shown) {
  const card = /** @type {HTMLElement} */ (document.getElementById('card'));
  const profile = /** @type {HTMLElement} */ (document.getElementById('profile'));
  const list = /** @type {HTMLElement} */ (document.getElementById('list'));
  if (!shown || !shown.items || !shown.items.length) {
    card.hidden = true;
    return;
  }
  profile.textContent = shown.profile;
  list.innerHTML = shown.items
    .map((i) => `<li><span class="btn">${esc(i.button)}</span><span class="name">${esc(i.name)}</span></li>`)
    .join('') + (shown.more > 0 ? `<li class="more">+${shown.more} more</li>` : '');
  editing = !!shown.editing;
  card.classList.toggle('editing', editing);
  /** @type {HTMLElement} */ (document.getElementById('bar')).hidden = !editing;
  card.hidden = false;
}

if (tauri && tauri.core) {
  document.addEventListener('mousedown', (e) => {
    const target = /** @type {HTMLElement} */ (e.target);
    if (!editing || e.button !== 0 || target.closest('button')) return;
    e.preventDefault();
    tauri.core.invoke('overlay_drag').catch(() => {});
  });
  /** @type {HTMLElement} */ (document.getElementById('done')).addEventListener('click', () => {
    tauri.core.invoke('overlay_edit', { on: false }).catch(() => {});
  });
  tauri.event.listen('overlay-changed', (/** @type {{payload: Shown}} */ e) => draw(e.payload));
  tauri.core.invoke('overlay_state').then(draw).catch(() => {});
}
