// SPDX-License-Identifier: AGPL-3.0-only
// The computer's open windows, in the corner menu: "Open windows ›" opens a
// list, each window with its place ("On screen 2"), "Bring", which brings it
// to this device's screen, and "⋯", which offers the other screens.
//
// The page shows the list only where the computer offers it. The three
// hooks below are where the protocol's window messages plug in; until a
// sender advertises them, nothing calls the first two and the list stays
// hidden:
// - setWindowsAvailable(available): the computer offers its windows' list
//   and moves (its capability), or no longer does (the link closed).
// - setWindowList(windows, screens): the list, as the computer says it.
//   `windows`: [{ id, title, screen }], `screen` being the id of the screen
//   the window shows on; `screens`: [{ id, name, here }], in the computer's
//   order, `here` true for this device's screen, `name` optional
//   ("Screen 2" otherwise). Both come from the computer: the page only
//   shows them as text, and keeps the first MOST of each.
// - onMoveWindow(handler): handler(windowId, screenId) is called when the
//   user brings a window here or moves it to another screen; the list is
//   then updated by the computer's next setWindowList.
// - setWindowsAfterLogin(on): the computer lists its windows only once its
//   user logs in again (Vitral's GNOME Shell extension, not loaded yet).
//   "Open windows ›" still shows; the list says so, in one dim line, in
//   place of the windows, until setWindowsAvailable.
// - onWindowsAsked(handler): handler() is called when the user opens the
//   list while it says so: the computer then tells its own user how to
//   have the windows.

import { icon } from './icons.js';
import { TEXTS } from './texts.js';

const TEXT = TEXTS.menu;

/** The most windows and screens shown. */
const MOST = 64;
/** The longest title shown, in characters. */
const LONGEST = 200;

const state = { available: false, afterLogin: false, windows: [], screens: [], open: new Set() };
let mover = null;
let asker = null;
let changed = () => {};
let list = null;

/** The computer offers its windows' list, or no longer does. */
export function setWindowsAvailable(available) {
  state.available = !!available;
  state.afterLogin = false;
  if (!state.available) {
    state.windows = [];
    state.screens = [];
    state.open.clear();
  }
  render();
}

/** The computer lists its windows only once its user logs in again (see above). */
export function setWindowsAfterLogin(on) {
  state.afterLogin = !!on && !state.available;
  render();
}

/** Calls `handler()` when the user opens the list while it comes after a login. */
export function onWindowsAsked(handler) {
  asker = typeof handler === 'function' ? handler : null;
}

/** The user opened the list: the computer hears it, where its windows come after a login. */
export function windowsOpened() {
  if (state.afterLogin) asker?.();
}

/** The computer's open windows, and its screens (see above). */
export function setWindowList(windows, screens) {
  const ids = (value) => typeof value === 'number' || typeof value === 'string';
  state.screens = (Array.isArray(screens) ? screens : [])
    .filter((s) => s && ids(s.id))
    .slice(0, MOST)
    .map((s) => ({ id: s.id, name: text(s.name), here: s.here === true }));
  state.windows = (Array.isArray(windows) ? windows : [])
    .filter((w) => w && ids(w.id))
    .slice(0, MOST)
    .map((w) => ({
      id: w.id,
      title: text(w.title),
      screen: w.screen,
      minimized: w.minimized === true,
      elevated: w.elevated === true,
    }));
  const known = new Set(state.windows.map((w) => w.id));
  for (const id of state.open) if (!known.has(id)) state.open.delete(id);
  render();
}

/** Calls `handler(windowId, screenId)` when the user moves a window. */
export function onMoveWindow(handler) {
  mover = typeof handler === 'function' ? handler : null;
}

/** True while the menu has the windows' section: the computer offers its list, or says it
 * comes after a login. */
export function windowsAvailable() {
  return state.available || state.afterLogin;
}

/** Builds the list into `view`, calling `onChange` when it changes. */
export function buildWindows(view, onChange) {
  list = view;
  changed = onChange;
  render();
}

function text(value) {
  return typeof value === 'string' ? value.slice(0, LONGEST) : '';
}

function element(tag, className, content) {
  const made = document.createElement(tag);
  if (className) made.className = className;
  if (content) made.textContent = content;
  return made;
}

function button(className, content, onClick) {
  const made = element('button', className, content);
  made.type = 'button';
  made.addEventListener('click', onClick);
  return made;
}

/** How the screen `id` is called, and whether it is this device's. */
function place(id) {
  const index = state.screens.findIndex((s) => s.id === id);
  const screen = state.screens[index];
  const number = index + 1;
  return {
    here: !!screen?.here,
    short: screen?.here ? TEXT.here : screen?.name || TEXT.screen(number || '?'),
    long: screen?.here ? TEXT.thisScreen : TEXT.onScreen(screen?.name || number || '?'),
  };
}

function move(id, screen) {
  state.open.delete(id);
  mover?.(id, screen);
  render();
}

function render() {
  changed();
  if (!list) return;
  if (state.afterLogin) {
    list.replaceChildren(element('p', 'note after-login', TEXT.windowsAfterLogin));
    return;
  }
  if (!state.available) {
    list.replaceChildren();
    return;
  }
  const rows = element('div', 'windows');
  rows.setAttribute('role', 'list');
  const here = state.screens.find((s) => s.here);
  for (const win of state.windows) {
    const where = place(win.screen);
    const locked = win.elevated === true;
    const row = element('div', locked ? 'window locked' : 'window');
    row.setAttribute('role', 'listitem');
    const art = element('span', 'icon');
    art.append(icon('window', { colour: '#8a9099' }));
    const words = element('span', 'words');
    const subtitle = locked ? TEXT.adminWhere(where.long, where.here) : where.long;
    words.append(element('span', 'title', win.title || '—'), element('span', 'where', subtitle));
    // A window minimized on this screen is shown again by bringing it here.
    const shown = where.here && !win.minimized;
    const bringLabel = shown ? TEXT.here : locked ? TEXT.admin : TEXT.bring;
    const bring = button('bring', bringLabel, () => {
      if (!locked && !shown && here) move(win.id, here.id);
    });
    bring.setAttribute('aria-label', `${bringLabel}: ${win.title}`);
    if (locked || shown || !here) {
      bring.setAttribute('aria-disabled', 'true');
      if (locked) bring.disabled = true;
    }
    const open = !locked && state.open.has(win.id);
    const more = button('more', '⋯', () => {
      if (locked) return;
      if (open) state.open.delete(win.id);
      else state.open.add(win.id);
      render();
    });
    more.setAttribute('aria-label', TEXT.move(win.title));
    more.setAttribute('aria-expanded', String(open));
    if (locked) {
      more.setAttribute('aria-disabled', 'true');
      more.disabled = true;
    }
    row.append(art, words, bring, more);
    rows.append(row);
    if (open) {
      const places = element('div', 'places');
      for (const screen of state.screens) {
        const p = place(screen.id);
        const choice = button('place', p.short, () => move(win.id, screen.id));
        if (screen.id === win.screen) choice.setAttribute('aria-current', 'true');
        places.append(choice);
      }
      rows.append(places);
    }
  }
  if (!state.windows.length) rows.append(element('p', 'note', TEXT.noWindows));
  list.replaceChildren(rows, element('p', 'note', TEXT.windowsNote));
}
