// SPDX-License-Identifier: AGPL-3.0-only
// The corner menu's pins (menu.js): up to four small buttons above the V
// for the quick actions the user pins in the menu ("Pin beside the V"),
// kept in the browser's storage.

import { icon } from './icons.js';
import { TEXTS } from './texts.js';

const TEXT = TEXTS.menu;

/** The actions that can be pinned, in the order they stand. */
export const PINS = ['keyboard', 'sound', 'tab', 'fullscreen'];
/** Where the pins chosen are kept, and the pins of a new device. */
const PINS_KEY = 'vitral.pins';
const DEFAULT_PINS = ['keyboard', 'sound'];

/** The pins kept, or those of a new device. */
export function loadPins() {
  try {
    const kept = JSON.parse(localStorage.getItem(PINS_KEY));
    if (Array.isArray(kept)) return PINS.filter((p) => kept.includes(p));
  } catch {
    // Storage blocked or nothing kept: the pins of a new device.
  }
  return [...DEFAULT_PINS];
}

/** Keeps `pins` for the next visits. */
export function savePins(pins) {
  try {
    localStorage.setItem(PINS_KEY, JSON.stringify(pins));
  } catch {
    // Storage blocked: the pins last as long as the page.
  }
}

/**
 * Builds a button for each pin in `container`, which runs `act[name]()`
 * when pressed; returns the buttons by name. The sound pin's icon changes
 * with the sound, so the menu draws it.
 */
export function buildPins(container, act) {
  container.dataset.own = '';
  const pin = {};
  for (const name of PINS) {
    const made = document.createElement('button');
    made.type = 'button';
    made.addEventListener('click', () => act[name]());
    made.id = `pin-${name}`;
    pin[name] = made;
    container.append(made);
  }
  pin.keyboard.append(icon('keyboard'));
  pin.tab.append(icon('tab'));
  pin.fullscreen.append(icon('fullscreen'));
  pin.keyboard.setAttribute('aria-label', TEXT.keyboard);
  pin.tab.setAttribute('aria-label', TEXT.nextTab);
  pin.fullscreen.setAttribute('aria-label', TEXT.fullscreen);
  return pin;
}
