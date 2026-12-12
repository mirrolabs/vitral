// SPDX-License-Identifier: AGPL-3.0-only
// The corner menu's "Automatic keyboard" switch (menu.js), on for a new
// device and kept in the browser's storage. On, the page opens the
// device's keyboard when a finger or a pen on this device's screen focuses
// a text field on the computer, never for a field a mouse (the computer's
// or the device's) or a keyboard focused (src/auto_keyboard.rs). Off, the page never opens the keyboard by
// itself: the keyboard's tile, its pin and a long press on the V still
// open it. The page takes the choice through setAutoKeyboard().

import { setAutoKeyboard } from './vitral_web.js';
import { TEXTS } from './texts.js';

const TEXT = TEXTS.menu;

/** Where the choice is kept. */
const KEY = 'vitral.keyboard.auto';

function load() {
  try {
    return localStorage.getItem(KEY) !== '0';
  } catch {
    // Storage blocked: on, as on a new device.
    return true;
  }
}

function save(on) {
  try {
    localStorage.setItem(KEY, on ? '1' : '0');
  } catch {
    // Storage blocked: the choice lasts as long as the page.
  }
}

function span(className, text) {
  const made = document.createElement('span');
  made.className = className;
  if (text) made.textContent = text;
  return made;
}

/** Builds the switch in `section`, under its label, and tells the page the
 *  choice kept. */
export function buildAutoKeyboard(section) {
  let on = load();
  setAutoKeyboard(on);
  section.className = 'auto-keyboard';
  const label = document.createElement('p');
  label.className = 'label';
  label.textContent = TEXT.keyboard;
  const grid = document.createElement('div');
  grid.className = 'grid';
  const toggle = document.createElement('button');
  toggle.type = 'button';
  toggle.id = 'auto-keyboard';
  toggle.className = 'choice switch';
  toggle.setAttribute('role', 'switch');
  const track = span('track');
  track.setAttribute('aria-hidden', 'true');
  track.append(span('knob'));
  toggle.append(span('what', TEXT.autoKeyboard), span('sub', TEXT.autoKeyboardSub), track);
  const show = () => toggle.setAttribute('aria-checked', String(on));
  toggle.addEventListener('click', () => {
    on = !on;
    save(on);
    setAutoKeyboard(on);
    show();
  });
  show();
  grid.append(toggle);
  section.append(label, grid);
}
