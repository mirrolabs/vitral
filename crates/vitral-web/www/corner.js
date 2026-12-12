// SPDX-License-Identifier: AGPL-3.0-only
// The corner menu's V (menu.js), a pixel V in the bottom-right corner of the
// picture. A tap opens or closes the menu; a long press (LONG_MS, a bar
// fills on the button) opens or closes the device's keyboard. Nothing done
// on it reaches the computer, and pressing it leaves the focus where it is.

import { logo } from './icons.js';
import { TEXTS } from './texts.js';

const TEXT = TEXTS.menu;

/** How long a press on the V is held to open the keyboard, in ms. */
const LONG_MS = 500;

/**
 * Builds the V in `corner`. `onTap(fromKeys)` runs on a tap, and on Enter
 * or Space with `fromKeys` true; `onLongPress()` runs on a long press.
 */
export function buildCorner(corner, onTap, onLongPress) {
  corner.dataset.own = '';
  corner.setAttribute('aria-label', TEXT.corner);
  corner.setAttribute('aria-haspopup', 'dialog');
  corner.setAttribute('aria-controls', 'menu');
  const bar = document.createElement('span');
  bar.className = 'bar';
  corner.replaceChildren(logo(), bar);
  let press = null;
  const end = (e, done) => {
    if (!press || e.pointerId !== press.id) return;
    clearTimeout(press.timer);
    const { long } = press;
    press = null;
    corner.classList.remove('pressing', 'armed');
    if (!done) return;
    // A finger that slid off the V does nothing.
    const r = corner.getBoundingClientRect();
    if (e.clientX < r.left - 8 || e.clientX > r.right + 8 || e.clientY < r.top - 8
      || e.clientY > r.bottom + 8) return;
    // The keyboard opens here, in the tap's own events, where browsers
    // show it (not when the timer ends, while the finger is still down).
    if (long) onLongPress();
    else onTap(false);
  };
  corner.addEventListener('pointerdown', (e) => {
    // The focus stays where it is: in the keyboard's field, if open.
    e.preventDefault();
    if (press || e.button > 0) return;
    corner.setPointerCapture?.(e.pointerId);
    corner.classList.add('pressing');
    press = { id: e.pointerId, long: false };
    press.timer = setTimeout(() => {
      if (!press) return;
      press.long = true;
      corner.classList.add('armed');
    }, LONG_MS);
  });
  corner.addEventListener('pointerup', (e) => end(e, true));
  corner.addEventListener('pointercancel', (e) => end(e, false));
  corner.addEventListener('contextmenu', (e) => e.preventDefault());
  // Enter or Space on the focused V: a click with no pointer.
  corner.addEventListener('click', (e) => {
    if (e.detail !== 0) return;
    onTap(true);
  });
}
