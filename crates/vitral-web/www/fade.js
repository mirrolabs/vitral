// SPDX-License-Identifier: AGPL-3.0-only
// How transparent the corner menu's V and its pins are while the menu is
// closed, from fairly visible to very faint: a slider in the menu
// ("Transparency"), kept in the browser's storage next to the pins. The
// page's style takes it as --m-idle (menu.css); a finger that presses them,
// or the menu open, makes them opaque, and the menu itself always is.
// While the slider moves, a V beside it, over stripes as over a picture,
// shows the transparency chosen, and so does the real V.

import { logo } from './icons.js';
import { TEXTS } from './texts.js';

const TEXT = TEXTS.menu;

const KEY = 'vitral.opacity';
const FAINTEST = 0.15;
const CLEAREST = 0.9;
const STEP = 0.05;
/** The semi-transparent look of a new device. */
const FIRST = 0.6;

/** An opacity in range, on a step of the slider. */
function inRange(value) {
  const number = Number(value);
  if (!Number.isFinite(number)) return FIRST;
  const clamped = Math.min(CLEAREST, Math.max(FAINTEST, number));
  return Math.round(clamped / STEP) * STEP;
}

function load() {
  try {
    const kept = localStorage.getItem(KEY);
    if (kept !== null) return inRange(kept);
  } catch {
    // Storage blocked: the first look.
  }
  return FIRST;
}

function save(value) {
  try {
    localStorage.setItem(KEY, String(value));
  } catch {
    // Storage blocked: the choice lasts as long as the page.
  }
}

/** Gives the page's style the opacity of the V and its pins. */
function apply(value) {
  document.documentElement.style.setProperty('--m-idle', value.toFixed(2));
}

function words(value) {
  return `${Math.round(value * 100)} %`;
}

/**
 * Builds the slider into `row`, whose moves show on `corner` too, and
 * gives the page the opacity kept.
 */
export function buildFade(row, corner) {
  const value = load();
  apply(value);
  row.className = 'fade';
  const stage = document.createElement('span');
  stage.className = 'stage';
  const swatch = document.createElement('span');
  swatch.className = 'swatch';
  swatch.append(logo());
  stage.append(swatch);
  const slider = document.createElement('input');
  slider.type = 'range';
  slider.id = 'transparency';
  slider.min = String(FAINTEST);
  slider.max = String(CLEAREST);
  slider.step = String(STEP);
  slider.value = String(value);
  slider.setAttribute('aria-label', TEXT.fadeLabel);
  slider.setAttribute('aria-valuetext', words(value));
  const end = (text) => {
    const made = document.createElement('span');
    made.className = 'end';
    made.textContent = text;
    made.setAttribute('aria-hidden', 'true');
    return made;
  };
  row.append(stage, end(TEXT.faint), slider, end(TEXT.clear));
  slider.addEventListener('input', () => {
    const chosen = inRange(slider.value);
    apply(chosen);
    slider.setAttribute('aria-valuetext', words(chosen));
  });
  slider.addEventListener('change', () => save(inRange(slider.value).toFixed(2)));
  // The real V shows the transparency too while a finger moves the slider.
  const previewing = (on) => corner.classList.toggle('previewing', on);
  slider.addEventListener('pointerdown', () => previewing(true));
  for (const name of ['pointerup', 'pointercancel', 'blur']) {
    slider.addEventListener(name, () => previewing(false));
  }
}
