// SPDX-License-Identifier: AGPL-3.0-only
// The corner menu: a pixel V in the bottom-right corner of the picture.
// - A tap opens or closes the menu; a long press opens or closes the
//   device's keyboard (corner.js). Nothing done on it reaches the computer.
// - Pins: up to four small buttons above the V for the quick actions the user
//   pins in the menu (pins.js).
// - The menu: the computer's name and the link; quick tiles (sound here,
//   keyboard, full screen, pen: pen.js); the keys a phone's keyboard lacks
//   and shortcuts (keys.js), first while the keyboard is open; the pins,
//   and how transparent they and the V are (fade.js); browser tab
//   shortcuts, sent as keys; whether the keyboard opens by itself for a
//   text field tapped (auto-keyboard.js); what this device's screen shows
//   (screen-mode.js); the computer's open windows, where it offers them, or
//   why they come only after a login (windows.js); disconnect, and a link
//   to support Vitral.
// Everything here floats over the picture, fixed, and never changes its
// layout. The menu is a panel by the V, scrolled within; where it is wide
// (a phone or a tablet held sideways) its sections stand in two columns.
// It opens over the device's keyboard, above it, and leaves it open:
// nothing in it takes the focus from the keyboard's field. The page tells
// this module how the link and the keyboard are, with events on the window
// (src/page/menu.rs); this module asks the page with its functions, from
// taps.

import { toggleKeyboard, pressKeys, hangUp, autoFullscreen } from './vitral_web.js';
import { onSound, toggleSound } from './sound.js';
import { icon } from './icons.js';
import { TEXTS } from './texts.js';
import { buildCorner } from './corner.js';
import { buildAutoKeyboard } from './auto-keyboard.js';
import { buildFade } from './fade.js';
import { buildKeys } from './keys.js';
import { nextPenMode, pen, watchPen } from './pen.js';
import { buildPins, loadPins, PINS, savePins } from './pins.js';
import {
  buildScreenMode, onPrimaryRequest, onScaleRequest, onScreenModeRequest, refreshScreenMode,
  screenModeKnown, setScreenOptions,
} from './screen-mode.js';
import {
  buildWindows, onMoveWindow, onWindowsAsked, setWindowList, setWindowsAfterLogin,
  setWindowsAvailable, windowsAvailable, windowsOpened,
} from './windows.js';

const TEXT = TEXTS.menu;

/** The same page as the website's and the application's (DONATE_URL). */
const DONATE_URL = 'https://buymeacoffee.com/yonathandev';
// Linux key codes of the tab shortcuts: Ctrl, Shift, Tab.
const CTRL = 29;
const SHIFT = 42;
const TAB = 15;
const SHORTCUTS = [[CTRL, SHIFT, TAB], [CTRL, TAB]];

const state = {
  connected: false, input: false, name: '', via: '', rate: 0,
  keyboard: { offered: false, open: false },
  sound: { available: false },
  open: false, view: 'main', pins: loadPins(),
};
const ui = {};

function element(tag, className, content) {
  const made = document.createElement(tag);
  if (className) made.className = className;
  if (content) made.textContent = content;
  return made;
}

function button(className, onClick) {
  const made = element('button', className);
  made.type = 'button';
  made.addEventListener('click', onClick);
  return made;
}

function fullscreenOffered() {
  return !!(document.fullscreenEnabled || document.webkitFullscreenEnabled);
}

function fullscreen() {
  return !!(document.fullscreenElement || document.webkitFullscreenElement);
}

// What the menu's controls do.
const act = {
  keyboard() {
    closeMenu();
    toggleKeyboard();
  },
  sound() {
    toggleSound();
  },
  tab() {
    pressKeys([CTRL, TAB]);
  },
  fullscreen() {
    // Leaving full screen from here keeps the browser's bars: a tap on the
    // picture no longer brings full screen back, until asked for here.
    if (fullscreen()) {
      autoFullscreen(false);
      (document.exitFullscreen || document.webkitExitFullscreen)?.call(document)?.catch?.(() => {});
    } else {
      autoFullscreen(true);
      const root = document.documentElement;
      const request = root.requestFullscreen || root.webkitRequestFullscreen;
      request?.call(root, { navigationUI: 'hide' })?.catch?.(() => {});
    }
  },
  pen() {
    nextPenMode();
  },
};

/** How many pictures a second the device's screen shows (main.js measures it). */
export function setRate(hz) {
  state.rate = Number.isFinite(hz) ? Math.round(hz) : 0;
  render();
}

function openMenu(fromKeys) {
  // The device's keyboard stays open, under the menu.
  state.open = true;
  state.view = 'main';
  refreshScreenMode();
  // From its top, each time.
  ui.menu.querySelector('.body').scrollTop = 0;
  ui.menu.scrollTop = 0;
  if (fromKeys) ui.menu.querySelector('button, a')?.focus();
}

function closeMenu() {
  if (!state.open) return;
  state.open = false;
  render();
}

function tile(name, label) {
  const made = button('tile', () => act[name]());
  made.id = `tile-${name}`;
  made.setAttribute('aria-pressed', 'false');
  const how = element('span', 'how');
  made.append(element('span', 'dot'), element('span', 'what', label), how);
  ui.tile[name] = { button: made, how };
  return made;
}

function buildMenu() {
  const menu = ui.menu;
  menu.dataset.own = '';
  menu.setAttribute('role', 'dialog');
  menu.setAttribute('aria-label', TEXT.menu);
  const head = element('div', 'head');
  ui.name = element('div', 'name');
  ui.state = element('div', 'state');
  head.append(ui.name, ui.state);
  const body = element('div', 'body');
  ui.main = element('div', 'main');
  ui.tile = {};
  ui.tiles = element('div', 'grid tiles');
  ui.tiles.append(tile('sound', TEXT.sound), tile('keyboard', TEXT.keyboard),
    tile('fullscreen', TEXT.fullscreen), tile('pen', TEXT.pen));
  const chips = element('div', 'grid chips');
  ui.chip = {};
  for (const name of PINS) {
    const chip = button('chip', () => {
      state.pins = state.pins.includes(name)
        ? state.pins.filter((p) => p !== name)
        : PINS.filter((p) => p === name || state.pins.includes(p));
      savePins(state.pins);
      render();
    });
    chip.id = `chip-${name}`;
    chip.append(element('span', 'box'), element('span', '', TEXT.pins[name]));
    ui.chip[name] = chip;
    chips.append(chip);
  }
  ui.shortcuts = element('div', 'shortcuts');
  const keys = element('div', 'grid keys');
  TEXT.keys.forEach(([text, label], i) => {
    const key = button('key', () => pressKeys(SHORTCUTS[i]));
    key.id = `shortcut-${i}`;
    key.textContent = text;
    key.setAttribute('aria-label', label);
    keys.append(key);
  });
  ui.shortcuts.append(element('p', 'label', TEXT.shortcuts), keys);
  ui.windowsEntry = element('div', 'windows-entry');
  const entry = button('row', (e) => {
    state.view = 'windows';
    windowsOpened();
    render();
    // From the keyboard, the focus follows into the list.
    if (e.detail === 0) ui.back.focus();
  });
  entry.id = 'windows-open';
  const words = element('span', 'words');
  words.append(element('span', 'title', TEXT.openWindows), element('span', 'sub', TEXT.windowsSub));
  entry.append(words, element('span', 'go', '›'));
  const entryRow = element('div', 'grid');
  entryRow.append(entry);
  ui.windowsEntry.append(element('p', 'label', TEXT.windows), entryRow);
  ui.keys = element('div');
  buildKeys(ui.keys);
  ui.autoKeyboard = element('div');
  buildAutoKeyboard(ui.autoKeyboard);
  const fade = element('div');
  buildFade(fade, ui.corner);
  ui.screen = element('div', 'screen-mode');
  ui.screen.id = 'screen-mode';
  const screenView = element('div');
  ui.screen.append(element('p', 'label', TEXT.screenSection), screenView);
  // Three groups, one after the other in a narrow panel; in a wide one,
  // two columns of about the same height (menu.css): the first beside the
  // second, or both beside the third where it shows.
  const first = element('div', 'column first');
  first.append(element('p', 'label', TEXT.quick), ui.tiles, ui.keys);
  const second = element('div', 'column second');
  second.append(element('p', 'label', TEXT.pin), chips, element('p', 'label', TEXT.fade), fade,
    ui.shortcuts, ui.autoKeyboard);
  ui.third = element('div', 'column third');
  ui.third.append(ui.screen, ui.windowsEntry);
  ui.main.append(first, second, ui.third);
  ui.windows = element('div', 'windows-view');
  ui.windows.id = 'windows-view';
  const backRow = element('div', 'back-row');
  ui.back = button('back', () => {
    state.view = 'main';
    render();
  });
  ui.back.textContent = TEXT.back;
  backRow.append(ui.back, element('span', 'label', TEXT.openWindows));
  const list = element('div', 'window-list');
  ui.windows.append(backRow, list);
  body.append(ui.main, ui.windows);
  const foot = element('div', 'foot');
  const bye = button('bye', () => {
    closeMenu();
    hangUp();
  });
  bye.id = 'disconnect';
  bye.textContent = TEXT.disconnect;
  const support = element('a', 'support');
  support.id = 'support';
  support.href = DONATE_URL;
  support.target = '_blank';
  support.rel = 'noopener noreferrer';
  support.setAttribute('aria-label', TEXT.supportLabel);
  support.append(icon('cup', { colour: '#e8e8e8' }), document.createTextNode(TEXT.support));
  foot.append(bye, support);
  menu.append(head, body, foot);
  menu.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    closeMenu();
    ui.corner.focus();
  });
  buildWindows(list, render);
  buildScreenMode(screenView, render);
}

/** Shows the state: what is offered, what is on, where. */
function render() {
  if (!ui.corner) return;
  const { connected, input, keyboard, sound } = state;
  const stylus = pen();
  const offered = {
    keyboard: connected && keyboard.offered,
    sound: connected && sound.available,
    tab: connected && input,
    fullscreen: connected && fullscreenOffered(),
    // Only where the computer takes a pen.
    pen: connected && input && stylus.taken,
  };
  const on = {
    keyboard: keyboard.open,
    sound: sound.here,
    tab: false,
    fullscreen: fullscreen(),
    pen: stylus.mode === 'on',
  };
  ui.corner.hidden = !connected;
  ui.corner.setAttribute('aria-expanded', String(state.open));
  ui.scrim.hidden = !state.open;
  ui.menu.hidden = !state.open;
  ui.pins.hidden = state.open || !connected;
  for (const name of PINS) {
    ui.pin[name].hidden = !(offered[name] && state.pins.includes(name));
    ui.pin[name].setAttribute('aria-pressed', String(on[name]));
    ui.chip[name].setAttribute('aria-pressed', String(state.pins.includes(name)));
  }
  ui.pin.sound.replaceChildren(icon('sound', { wave: sound.here ? '#5ea2ff' : '#444' }));
  ui.pin.sound.setAttribute('aria-label', sound.label || TEXT.sound);
  const how = {
    sound: sound.playing ? TEXT.soundHere : sound.here ? TEXT.soundTap
      : sound.muted ? TEXT.soundMuted : sound.name ? TEXT.soundOn(sound.name) : TEXT.soundComputer,
    keyboard: keyboard.open ? TEXT.open : TEXT.closed,
    fullscreen: on.fullscreen ? TEXT.on : TEXT.off,
    pen: stylus.seen ? `${TEXT.penModes[stylus.mode]} · ${TEXT.penSeen}` : TEXT.penModes[stylus.mode],
  };
  let tiles = 0;
  for (const [name, t] of Object.entries(ui.tile)) {
    t.button.hidden = !offered[name];
    tiles += offered[name] ? 1 : 0;
    t.button.setAttribute('aria-pressed', String(on[name]));
    t.how.textContent = how[name];
  }
  // The tiles offered fill their rows, with no empty cell: four in two rows
  // of two, or in one row on a short screen; three or fewer in one row.
  ui.tiles.style.setProperty('--tiles', String(Math.max(1, tiles)));
  ui.tiles.style.setProperty('--tile-columns', String(tiles === 4 ? 2 : Math.max(1, tiles)));
  ui.shortcuts.hidden = !input;
  // The keys, where the keyboard is offered: after the tiles, or first,
  // across the menu, while the keyboard is open. Moved only when that
  // changes, never under a finger tapping them.
  ui.keys.hidden = !offered.keyboard;
  ui.autoKeyboard.hidden = !offered.keyboard;
  const keysFirst = keyboard.open;
  if (keysFirst !== (ui.keys.parentElement === ui.main)) {
    if (keysFirst) ui.main.prepend(ui.keys);
    else ui.tiles.after(ui.keys);
  }
  const windows = connected && windowsAvailable();
  ui.windowsEntry.hidden = !windows;
  ui.screen.hidden = !(windows && screenModeKnown());
  ui.third.hidden = !windows;
  ui.main.classList.toggle('with-third', windows);
  if (!windows) state.view = 'main';
  ui.main.hidden = state.view !== 'main';
  ui.windows.hidden = state.view !== 'windows';
  ui.name.textContent = state.name || TEXT.computer;
  const status = [TEXT.connected];
  if (state.via === 'usb') status.push(TEXT.usb);
  if (state.rate) status.push(`${state.rate} Hz`);
  ui.state.textContent = status.join(' · ');
}

/** Builds the corner menu, once, and listens to the page. */
export function offerMenu() {
  for (const id of ['corner', 'pins', 'scrim', 'menu']) {
    ui[id] = document.getElementById(id);
    if (!ui[id]) return;
  }
  // A tap on the V, or Enter or Space on it, opens or closes the menu.
  buildCorner(ui.corner, (fromKeys) => {
    if (state.open) closeMenu();
    else openMenu(fromKeys);
  }, () => act.keyboard());
  ui.pin = buildPins(ui.pins, act);
  buildMenu();
  // Pressing the page's own buttons keeps the focus where it is, in the
  // keyboard's field while it is open, whose keyboard would close; while
  // it is open, so does pressing anywhere in the menu but its slider. The
  // menu still scrolls under a finger.
  for (const own of [ui.pins, ui.menu]) {
    for (const type of ['pointerdown', 'mousedown']) {
      own.addEventListener(type, (e) => {
        if (e.target.closest('button') || (state.keyboard.open && !e.target.closest('input'))) {
          e.preventDefault();
        }
      });
    }
  }
  ui.scrim.dataset.own = '';
  // Closed on the click, which ends on the scrim too: closed as the finger
  // touched, the picture under it would have its lift.
  ui.scrim.addEventListener('pointerdown', (e) => e.preventDefault());
  ui.scrim.addEventListener('click', closeMenu);
  window.addEventListener('vitral-link', (e) => {
    const { connected, input, name, via } = e.detail;
    Object.assign(state, { connected, input, name, via });
    if (!connected) {
      state.open = false;
      setWindowsAvailable(false);
      setScreenOptions(null);
    }
    render();
  });
  window.addEventListener('vitral-keyboard', (e) => {
    state.keyboard = { offered: !!e.detail.offered, open: !!e.detail.open };
    render();
  });
  document.addEventListener('fullscreenchange', render);
  document.addEventListener('webkitfullscreenchange', render);
  watchPen(render);
  onSound((sound) => {
    state.sound = sound;
    render();
  });
  render();
}

// The hooks, for tests and for the protocol's window and screen messages
// (windows.js, screen-mode.js).
self.vitralMenu = {
  setWindowList, setWindowsAvailable, onMoveWindow, setWindowsAfterLogin, onWindowsAsked,
  setScreenOptions, onScreenModeRequest, onScaleRequest, onPrimaryRequest, state,
};
