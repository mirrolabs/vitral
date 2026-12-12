// SPDX-License-Identifier: AGPL-3.0-only
// What this device shows, in the corner menu's "Screen" section: its own
// screen, which extends the computer's desktop, or a copy of another screen
// (one of the computer's monitors, or another device's screen), without the
// computer's application. Its own screen also takes a size (the computer's
// scale for it) and may be the main screen, with the taskbar.
//
// The section shows only where the computer offers it, the same offer as
// its windows' list (windows.js). The hooks below are where the protocol's
// messages plug in; until a sender advertises them, nothing calls them and
// the section stays hidden:
// The section says what the screen shows now, then offers the two choices
// side by side, Extend and Mirror; under them, what goes with the one
// chosen: the size, the main screen and the resolution, or the screens to
// see. Mirror chosen with no screen yet asks for the main one.
//
// - setScreenOptions({ mode, mirrorOf, scale, primary, screens }): what the
//   computer says, or null when it no longer does. `mode` is 'extend' or
//   'mirror'; `mirrorOf`, while mirroring, the index of the screen copied;
//   `scale`, this screen's size, 'auto' or one of SCALES in percent;
//   `primary`, true when this screen is the main one; `screens`:
//   [{ index, name, primary, isThisDevice }], the computer's monitors and
//   the devices' screens. They come from the computer: the page shows them
//   as text only, and keeps the first MOST.
// - The user's choices go to handlers the protocol's work registers:
//   onScreenModeRequest(handler) for requestScreenMode('extend') and
//   requestScreenMode('mirror', index); onScaleRequest(handler) for
//   requestScale(percent | 'auto'); onPrimaryRequest(handler) for
//   requestPrimary(bool). The picture then changes size as a new screen
//   does; the section follows the computer's next setScreenOptions.

import { TEXTS } from './texts.js';

const TEXT = TEXTS.menu;

const MOST = 16;
const LONGEST = 64;
/** The sizes offered, in percent, after 'auto'. */
const SCALES = [100, 125, 150, 175, 200];
/** Integer-only sizes when the desktop has no fractional scaling (e.g. default GNOME). */
const INTEGER_SCALES = [100, 200];

let options = null;
/** The choice tapped, shown until the computer says what it did, and
 * whether it was asked for. */
let chosen = null;
let sent = false;
const asked = { mode: null, scale: null, primary: null };
let view = null;
let changed = () => {};

/** What the computer says of this device's screen, or null (see above). */
export function setScreenOptions(given) {
  if (!given || typeof given !== 'object') {
    options = null;
  } else {
    const index = (value) => (Number.isInteger(value) && value >= 0 ? value : null);
    const screens = (Array.isArray(given.screens) ? given.screens : [])
      .filter((s) => s && index(s.index) !== null)
      .slice(0, MOST)
      .map((s) => ({
        index: s.index,
        name: typeof s.name === 'string' ? s.name.slice(0, LONGEST) : '',
        primary: s.primary === true,
        isThisDevice: s.isThisDevice === true,
      }));
    options = {
      mode: given.mode === 'mirror' ? 'mirror' : 'extend',
      mirrorOf: index(given.mirrorOf),
      scale: SCALES.includes(given.scale) ? given.scale : 'auto',
      primary: given.primary === true,
      // What the computer lets this device change: shown only then.
      canScale: given.canScale === true,
      canPrimary: given.canPrimary === true,
      integerScale: given.integerScale === true,
      screens,
    };
  }
  chosen = null;
  sent = false;
  render();
}

/** Calls `handler(mode, index)` when the user chooses what to show. */
export function onScreenModeRequest(handler) {
  asked.mode = typeof handler === 'function' ? handler : null;
}

/** Calls `handler(percent | 'auto')` when the user chooses a size. */
export function onScaleRequest(handler) {
  asked.scale = typeof handler === 'function' ? handler : null;
}

/** Calls `handler(bool)` when the user makes this screen the main one, or not. */
export function onPrimaryRequest(handler) {
  asked.primary = typeof handler === 'function' ? handler : null;
}

/** Asks for this device's own screen ('extend'), or a copy of `index`. */
export function requestScreenMode(mode, index) {
  if (mode !== 'extend' && mode !== 'mirror') return;
  asked.mode?.(mode, mode === 'mirror' ? index : undefined);
}

/** Asks for this screen's size: a percent of SCALES, or 'auto'. */
export function requestScale(value) {
  if (value === 'auto' || SCALES.includes(value)) asked.scale?.(value);
}

/** Asks for this screen to be the main one, with the taskbar, or not. */
export function requestPrimary(on) {
  asked.primary?.(!!on);
}

/** True while the computer says what this device's screen may show. */
export function screenModeKnown() {
  return options !== null;
}

/** Builds the section into `into`, calling `onChange` when it changes. */
export function buildScreenMode(into, onChange) {
  view = into;
  changed = onChange;
  render();
}

/** Shows the section again, as the picture's size may have changed. */
export function refreshScreenMode() {
  render();
}

function element(tag, className, content) {
  const made = document.createElement(tag);
  if (className) made.className = className;
  if (content) made.textContent = content;
  return made;
}

function choice(className, label, sub, on, onClick) {
  const made = element('button', className);
  made.type = 'button';
  made.setAttribute('aria-pressed', String(on));
  made.append(element('span', 'what', label));
  if (sub) made.append(element('span', 'sub', sub));
  made.addEventListener('click', onClick);
  return made;
}

/** How the screen `s` is called. */
function called(s) {
  const name = s.name || TEXT.screenNumber(s.index + 1);
  return s.primary && !name.includes(TEXT.primary) ? `${name} · ${TEXT.primary}` : name;
}

/** The size of the picture this device shows, in the computer's pixels. */
function resolution() {
  const canvas = document.getElementById('screen');
  return [canvas?.width || 0, canvas?.height || 0];
}

/** The screen to mirror when Mirror is chosen: the one mirrored last, or
 * the main one, or the first. */
function source(others) {
  const last = others.find((s) => s.index === options.mirrorOf);
  return (last || others.find((s) => s.primary) || others[0])?.index;
}

/** Asks for `mode` (with Mirror, the screen to see) where it can. */
function ask(mode, others) {
  if (mode === 'extend') requestScreenMode('extend');
  else requestScreenMode('mirror', source(others));
}

/** Asks for `mode` as tapped. A choice the computer has not answered yet is
 * asked again when tapped again, so that a request lost on the way never
 * leaves it stuck; what the computer shows already is asked for only to undo
 * another choice asked. Mirror with no other screen asks nothing, and says
 * why where the screens to see would be. */
function choose(mode, others) {
  if (mode === options.mode) {
    const undo = chosen !== null && sent;
    chosen = null;
    sent = false;
    if (undo) ask(mode, others);
    render();
    return;
  }
  chosen = mode;
  sent = mode === 'extend' || others.length > 0;
  if (sent) ask(mode, others);
  render();
}

/** Extend: the size, the main screen and the resolution. */
function extendParts(scale, primary, [width, height], canScale, canPrimary, integerScale) {
  const sizes = element('div', 'grid sizes');
  sizes.id = 'screen-sizes';
  const offered = integerScale ? INTEGER_SCALES : SCALES;
  for (const value of ['auto', ...offered]) {
    const label = value === 'auto' ? TEXT.auto : `${value} %`;
    const chip = choice('chip', label, '', scale === value, () => requestScale(value));
    chip.dataset.scale = String(value);
    sizes.append(chip);
  }
  const main = element('div', 'grid');
  const toggle = choice('choice switch', TEXT.primaryUse, TEXT.primarySub, primary,
    () => requestPrimary(!primary));
  toggle.id = 'screen-primary';
  toggle.setAttribute('role', 'switch');
  toggle.removeAttribute('aria-pressed');
  toggle.setAttribute('aria-checked', String(primary));
  const track = element('span', 'track');
  track.setAttribute('aria-hidden', 'true');
  track.append(element('span', 'knob'));
  toggle.append(track);
  main.append(toggle);
  const size = element('p', 'note', TEXT.resolution(width, height));
  size.id = 'screen-resolution';
  // Only what the computer lets this device change shows.
  return [
    ...(canScale ? [element('p', 'sublabel', TEXT.size), sizes] : []),
    ...(canPrimary ? [element('p', 'sublabel', TEXT.mainScreen), main] : []),
    size,
  ];
}

/** Mirror: the screens to see, this device's left out; where there is none,
 * why. */
function mirrorParts(others, mirrored, [width, height]) {
  if (!others.length) {
    const none = element('p', 'note', TEXT.noOtherScreen);
    none.id = 'screen-none';
    return [none];
  }
  const list = element('div', 'grid sources');
  list.id = 'screen-sources';
  for (const s of others) {
    const copy = choice('choice', called(s), '', s.index === mirrored,
      () => requestScreenMode('mirror', s.index));
    copy.dataset.index = String(s.index);
    copy.setAttribute('aria-label', TEXT.mirrorOf(called(s)));
    list.append(copy);
  }
  const size = element('p', 'note', TEXT.mirrorResolution(width, height));
  size.id = 'screen-resolution';
  return [element('p', 'sublabel', TEXT.which), list, size];
}

function render() {
  changed();
  if (!view) return;
  if (!options) {
    view.replaceChildren();
    return;
  }
  const { mode, mirrorOf, scale, primary, screens, canScale, canPrimary, integerScale } = options;
  const copied = screens.find((s) => s.index === mirrorOf);
  const now = mode === 'mirror'
    ? TEXT.mirroring(copied ? called(copied) : TEXT.screenNumber((mirrorOf ?? 0) + 1))
    : TEXT.extended;
  const status = element('p', 'now', now);
  status.id = 'screen-now';
  status.setAttribute('aria-live', 'polite');
  const others = screens.filter((s) => !s.isThisDevice);
  const shown = chosen || mode;
  // The two choices, side by side.
  const both = element('div', 'grid modes');
  both.setAttribute('role', 'group');
  both.setAttribute('aria-label', TEXT.screenSection);
  const extend = choice('choice', TEXT.extend, TEXT.extendSub, shown === 'extend',
    () => choose('extend', others));
  extend.id = 'screen-extend';
  const mirror = choice('choice', TEXT.mirror, TEXT.mirrorSub, shown === 'mirror',
    () => choose('mirror', others));
  mirror.id = 'screen-mirror';
  if (!others.length) mirror.setAttribute('aria-disabled', 'true');
  both.append(extend, mirror);
  const size = resolution();
  const rest = shown === 'extend'
    ? extendParts(scale, primary, size, canScale, canPrimary, integerScale)
    : mirrorParts(others, mode === 'mirror' ? mirrorOf : source(others), size);
  view.replaceChildren(status, both, ...rest);
}
