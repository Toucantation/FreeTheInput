// @ts-check
// Moving device cards on the Devices page: hold one for a moment, then drag
// it where it should go. The hold keeps a normal click, or a slip of the
// mouse, from moving anything.
//
// What's being dragged is kept here and not on the page, as the page can be
// redrawn in the middle of it (a battery reading coming in, say).

/** How long a card is held before it can be dragged (ms). */
const HOLD_MS = 750;
/**
 * The mouse may wander while holding, as long as it stays on the card (with
 * this much to spare around it, px): hands and desks shake.
 */
const SLACK = 24;
/** A finger that moves this far (px) before then is scrolling. */
const TOUCH_SLIP = 12;
/** This close to the window's top or bottom (px), dragging scrolls. */
const EDGE = 70;

/** A card pressed but not held long enough yet. @type {{id: string, x: number, y: number, x0: number, y0: number, touch: boolean, timer: number} | null} */
let hold = null;
/** The card being dragged: `order` is every card's id, as they're shown now. @type {{id: string, ghost: HTMLElement, dx: number, dy: number, x: number, y: number, order: string[], frame: number} | null} */
let drag = null;

/** The cards' ids in the order to show them while one is dragged, else null. */
export function draggedOrder() {
  return drag ? drag.order : null;
}

/** @param {ParentNode} root @returns {HTMLElement[]} */
const cardsIn = (root) => /** @type {HTMLElement[]} */ ([...root.querySelectorAll('[data-card]')]);

/** Forgets the hold and the drag, without saving. Returns whether a card was being dragged. */
export function stopDrag() {
  if (hold) window.clearTimeout(hold.timer);
  hold = null;
  if (!drag) return false;
  cancelAnimationFrame(drag.frame);
  drag.ghost.remove();
  drag = null;
  document.body.classList.remove('moving-card');
  document.querySelectorAll('.drag-spot').forEach((c) => c.classList.remove('drag-spot'));
  return true;
}

/**
 * Lets the cards (`data-card`, with an id) in `root` be moved.
 * @param {HTMLElement} root  Also what scrolls.
 * @param {(ids: string[]) => void} save  Given the cards' new order.
 * @param {() => void} redraw  Puts the page back after a drag that was called off.
 * @returns {() => void} Stops listening.
 */
export function movableCards(root, save, redraw) {
  const spot = () => cardsIn(root).find((c) => drag && c.dataset.card === drag.id);

  const place = () => {
    if (drag) drag.ghost.style.transform = `translate(${drag.x - drag.dx}px, ${drag.y - drag.dy}px) rotate(1deg)`;
  };

  /** Moves the card's spot to where the pointer is. */
  const settle = () => {
    const mine = spot();
    if (!drag || !mine) return;
    const { x, y } = drag;
    const over = cardsIn(root).find((c) => {
      const r = c.getBoundingClientRect();
      return c !== mine && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
    });
    if (!over) return;
    const o = over.getBoundingClientRect();
    const m = mine.getBoundingClientRect();
    const middle = o.left + o.width / 2;
    // Only once past the other card's middle (or in another row), so cards
    // of different widths don't jump back and forth.
    if (mine.compareDocumentPosition(over) & Node.DOCUMENT_POSITION_FOLLOWING) {
      if (x > middle || y > m.bottom) over.after(mine);
    } else if (x < middle || y < m.top) over.before(mine);
    drag.order = cardsIn(root).map((c) => c.dataset.card || '');
  };

  const tick = () => {
    if (!drag) return;
    const by = drag.y < EDGE ? -10 : drag.y > window.innerHeight - EDGE ? 10 : 0;
    if (by) {
      root.scrollTop += by;
      if (document.scrollingElement) document.scrollingElement.scrollTop += by;
      settle();
    }
    drag.frame = requestAnimationFrame(tick);
  };

  const lift = () => {
    const h = hold;
    hold = null;
    const card = h ? cardsIn(root).find((c) => c.dataset.card === h.id) : undefined;
    if (!h || !card) return;
    const r = card.getBoundingClientRect();
    const ghost = /** @type {HTMLElement} */ (card.cloneNode(true));
    ghost.removeAttribute('data-card');
    ghost.setAttribute('aria-hidden', 'true');
    ghost.inert = true;
    ghost.classList.add('drag-ghost');
    ghost.style.width = `${r.width}px`;
    ghost.style.height = `${r.height}px`;
    document.body.appendChild(ghost);
    document.body.classList.add('moving-card');
    card.classList.add('drag-spot');
    drag = { id: h.id, ghost, dx: h.x - r.left, dy: h.y - r.top, x: h.x, y: h.y, order: cardsIn(root).map((c) => c.dataset.card || ''), frame: 0 };
    place();
    drag.frame = requestAnimationFrame(tick);
  };

  /** @param {PointerEvent} e */
  const onDown = (e) => {
    const card = e.target instanceof Element ? e.target.closest('[data-card]') : null;
    if (drag || e.button !== 0 || !e.isPrimary || !(card instanceof HTMLElement) || cardsIn(root).length < 2) return;
    stopDrag();
    hold = { id: card.dataset.card || '', x: e.clientX, y: e.clientY, x0: e.clientX, y0: e.clientY, touch: e.pointerType === 'touch', timer: window.setTimeout(() => lifter(), HOLD_MS) };
  };
  /** @param {PointerEvent} e */
  const onMove = (e) => {
    if (hold) {
      const h = hold;
      h.x = e.clientX;
      h.y = e.clientY;
      const card = cardsIn(root).find((c) => c.dataset.card === h.id);
      const r = card ? card.getBoundingClientRect() : null;
      const off = !r || h.x < r.left - SLACK || h.x > r.right + SLACK || h.y < r.top - SLACK || h.y > r.bottom + SLACK;
      if (off || (h.touch && Math.hypot(h.x - h.x0, h.y - h.y0) > TOUCH_SLIP)) stopDrag();
    }
    if (!drag) return;
    drag.x = e.clientX;
    drag.y = e.clientY;
    place();
    settle();
  };
  const onUp = () => {
    const order = drag ? drag.order : null;
    if (!stopDrag() || !order) return;
    // Letting go also clicks what's under the pointer: not this time.
    const noClick = (/** @type {Event} */ e) => {
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener('click', noClick, true);
    window.setTimeout(() => window.removeEventListener('click', noClick, true), 0);
    save(order);
  };
  const callOff = () => {
    if (stopDrag()) redraw();
  };
  /** @param {KeyboardEvent} e */
  const onKey = (e) => {
    if (e.key === 'Escape' && drag) {
      e.preventDefault();
      callOff();
    }
  };
  // The browser's own dragging of links and pictures would take over.
  /** @param {Event} e */
  const noNative = (e) => {
    if (e.target instanceof Element && e.target.closest('[data-card]')) e.preventDefault();
  };
  /** @param {Event} e */
  const whileDragging = (e) => {
    if (drag) e.preventDefault();
  };

  lifter = lift;
  root.addEventListener('pointerdown', onDown);
  root.addEventListener('dragstart', noNative);
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
  window.addEventListener('pointercancel', callOff);
  window.addEventListener('blur', callOff);
  window.addEventListener('keydown', onKey, true);
  window.addEventListener('contextmenu', whileDragging);
  window.addEventListener('touchmove', whileDragging, { passive: false });
  const mine = spot();
  if (mine) mine.classList.add('drag-spot');
  return () => {
    root.removeEventListener('pointerdown', onDown);
    root.removeEventListener('dragstart', noNative);
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
    window.removeEventListener('pointercancel', callOff);
    window.removeEventListener('blur', callOff);
    window.removeEventListener('keydown', onKey, true);
    window.removeEventListener('contextmenu', whileDragging);
    window.removeEventListener('touchmove', whileDragging);
  };
}

/** Lifts the held card, on the page as it's drawn now. */
let lifter = () => {};
