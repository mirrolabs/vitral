// SPDX-License-Identifier: AGPL-3.0-only
// The corner menu's keys (menu.js): those a phone's keyboard lacks (Esc,
// Tab, the arrows, as a cluster with Esc and Tab beside the up arrow) and
// shortcuts with plain names (Copy, Paste, Undo, Select all), which press
// Ctrl, then their key, and let both go. They reach the computer as keys,
// through the page (pressKeys), while it takes input.
// The menu opens over the device's keyboard and leaves it open: a tap on a
// key keeps the focus in the keyboard's field (menu.js) and the menu open,
// so that an arrow can be tapped again and again.

import { pressKeys } from './vitral_web.js';
import { TEXTS } from './texts.js';

const TEXT = TEXTS.menu;

// Linux key codes.
const CTRL = 29;
const CODES = {
  esc: 1, tab: 15, left: 105, up: 103, down: 108, right: 106, c: 46, v: 47, z: 44, a: 30,
};
// The cluster, row by row: its id, what it shows, the text that names it
// to a screen reader (none where what it shows says it).
const PAD = [
  ['esc', 'Esc'], ['up', '↑', TEXT.up], ['tab', 'Tab'],
  ['left', '←', TEXT.left], ['down', '↓', TEXT.down], ['right', '→', TEXT.right],
];
// The shortcuts: their id, name and key, with Ctrl.
const SHORTCUTS = [
  ['copy', TEXT.copy, 'c'], ['paste', TEXT.paste, 'v'],
  ['undo', TEXT.undo, 'z'], ['select-all', TEXT.selectAll, 'a'],
];

function key(id, className, keys) {
  const made = document.createElement('button');
  made.type = 'button';
  made.id = `key-${id}`;
  made.className = className;
  made.addEventListener('click', () => pressKeys(keys));
  return made;
}

function span(className, text) {
  const made = document.createElement('span');
  made.className = className;
  made.textContent = text;
  return made;
}

/** Builds the menu's "Keys" section in `section`. */
export function buildKeys(section) {
  section.className = 'keys-section';
  section.id = 'keys-section';
  const label = document.createElement('p');
  label.className = 'label';
  label.textContent = TEXT.keysTitle;
  const pad = document.createElement('div');
  pad.className = 'pad';
  for (const [id, shown, name] of PAD) {
    const made = key(id, `press${name ? ' arrow' : ''}`, [CODES[id]]);
    made.textContent = shown;
    if (name) made.setAttribute('aria-label', name);
    pad.append(made);
  }
  const combos = document.createElement('div');
  combos.className = 'combos';
  for (const [id, name, letter] of SHORTCUTS) {
    const made = key(id, 'press combo', [CTRL, CODES[letter]]);
    const combo = `Ctrl+${letter.toUpperCase()}`;
    made.append(span('what', name), span('how', combo));
    made.setAttribute('aria-label', `${name}, ${combo}`);
    combos.append(made);
  }
  const keypad = document.createElement('div');
  keypad.className = 'keypad';
  keypad.append(pad, combos);
  section.append(label, keypad);
}
