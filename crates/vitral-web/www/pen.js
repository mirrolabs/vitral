// SPDX-License-Identifier: AGPL-3.0-only
// The corner menu's pen tile: Auto (the first choice), On or Off, a tap going
// to the next. The page's pen work, where the receiver's module has it,
// exports setPenMode("auto" | "on" | "off"), penMode(), penTaken() (the
// computer takes a pen) and penSeen() (a pen touched the picture), and says
// on the window (`vitral-pen`) when any of them changes. Where the module
// has none of them yet, the tile keeps the choice for itself, and changes
// nothing else.
//
// What the module says is read after the event that told of it, never in
// it: the page may be busy then, telling it.

import * as receiver from './vitral_web.js';

const MODES = ['auto', 'on', 'off'];
// Not taken until the computer says so, where the module can say: the tile
// shows only where the computer takes a pen.
const known = { mode: 'auto', taken: typeof receiver.penTaken !== 'function', seen: false };
let changed = () => {};

const has = (name) => typeof receiver[name] === 'function';

function read() {
  try {
    if (has('penMode') && MODES.includes(receiver.penMode())) known.mode = receiver.penMode();
    if (has('penTaken')) known.taken = !!receiver.penTaken();
    if (has('penSeen')) known.seen = !!receiver.penSeen();
  } catch {
    // Not ready: what was known stays.
  }
  changed();
}

/** The pen as last known: { mode, taken, seen }. */
export function pen() {
  return { ...known };
}

/** Chooses the next mode: Auto, On, Off, Auto again. */
export function nextPenMode() {
  if (!known.taken) return;
  const mode = MODES[(MODES.indexOf(known.mode) + 1) % MODES.length];
  known.mode = mode;
  if (has('setPenMode')) receiver.setPenMode(mode);
  read();
}

/** Calls `onChange` whenever the pen changes, and reads it as the link starts. */
export function watchPen(onChange) {
  changed = onChange;
  const soon = () => queueMicrotask(read);
  window.addEventListener('vitral-pen', soon);
  window.addEventListener('vitral-link', soon);
  soon();
}
