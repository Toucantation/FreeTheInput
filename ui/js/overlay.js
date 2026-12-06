// @ts-check
// The in-game macro overlay window (overlay.html): draws the list the Rust
// side sends (src-tauri/src/overlay.rs). It asks for the list once when it
// loads, then redraws on every "overlay-changed" event.

/**
 * @typedef {{button: string, name: string}} OverlayItem
 * @typedef {{profile: string, items: OverlayItem[], more: number}} Shown
 */

const tauri = /** @type {any} */ (window).__TAURI__;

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
  card.hidden = false;
}

if (tauri && tauri.core) {
  tauri.event.listen('overlay-changed', (/** @type {{payload: Shown}} */ e) => draw(e.payload));
  tauri.core.invoke('overlay_state').then(draw).catch(() => {});
}
