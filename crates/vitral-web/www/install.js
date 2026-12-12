// SPDX-License-Identifier: AGPL-3.0-only
// The page's own install button, shown on the start screen until the page is
// installed. Browsers show their own install offer once at most, and not
// again for months once it is closed; this button stays.
// - Chromium (Android, Windows, ChromeOS): the browser's offer is kept
//   (beforeinstallprompt) and shown when the button is pressed. The browser
//   sends it only while the page is installable and not installed, so the
//   button shows only then.
// - Safari on iPhone and iPad, which has no such offer: the button opens a
//   sheet that shows, in two steps, how to add the page to the home screen.
// - Opened from the home screen, the page is installed: no button.
// Nothing is stored; nothing leaves the device.

import { TEXTS } from './texts.js';

const TEXT = TEXTS.install;

// Icons drawn in rounded lines.
const SVG = 'http://www.w3.org/2000/svg';
const ICONS = {
  // A square with an arrow up out of it: Safari's Share.
  share: ['M8.5 9.5H7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-7a2 2 0 0 0-2-2h-1.5', 'M12 3.5v11', 'M8.5 7 12 3.5 15.5 7'],
  // A rounded square with a plus: "Add to Home Screen".
  add: ['M7 4h10a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3Z', 'M12 8.5v7', 'M8.5 12h7'],
  // An arrow down into a tray: install.
  install: ['M12 4v10', 'M8 10.5 12 14.5 16 10.5', 'M5 15.5v1.5a2.5 2.5 0 0 0 2.5 2.5h9a2.5 2.5 0 0 0 2.5-2.5v-1.5'],
};

function icon(name) {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  for (const d of ICONS[name]) {
    const path = document.createElementNS(SVG, 'path');
    path.setAttribute('d', d);
    svg.append(path);
  }
  return svg;
}

function element(tag, className, text) {
  const made = document.createElement(tag);
  if (className) made.className = className;
  if (text) made.textContent = text;
  return made;
}

/** True when the page runs as an installed app, not in a browser's tab. */
export function installed() {
  return (
    navigator.standalone === true ||
    ['standalone', 'fullscreen', 'minimal-ui'].some(
      (mode) => window.matchMedia?.(`(display-mode: ${mode})`).matches,
    )
  );
}

/** Safari on iPhone and iPad: it alone says `navigator.standalone`. */
function apple() {
  return 'standalone' in navigator && navigator.standalone === false;
}

// Listened for at once, as the module loads: the browser may send its offer
// before the page has started.
let offer = null;
const ready = [];
window.addEventListener('beforeinstallprompt', (event) => {
  event.preventDefault();
  offer = event;
  ready.splice(0).forEach((show) => show());
});
window.addEventListener('appinstalled', () => {
  offer = null;
  document.getElementById('install')?.setAttribute('hidden', '');
});

/** Shows the button where the page can be installed and is not. */
export function offerInstall() {
  const button = document.getElementById('install');
  if (!button || !window.isSecureContext || installed()) return;
  const app = element('img', 'app');
  app.src = 'icon-192.png';
  app.alt = '';
  const words = element('span', 'words');
  words.append(element('span', 'title', TEXT.title), element('span', 'subtitle', TEXT.subtitle));
  button.replaceChildren(app, words, icon('install'));
  button.setAttribute('aria-label', TEXT.title);
  const show = () => {
    button.hidden = false;
  };
  button.addEventListener('click', async () => {
    if (offer) {
      const kept = offer;
      offer = null;
      button.hidden = true;
      await kept.prompt();
      const choice = await kept.userChoice.catch(() => null);
      // Declined: the browser offers again later; the button waits for it.
      if (choice?.outcome !== 'accepted') ready.push(show);
    } else if (apple()) {
      sheet();
    }
  });
  if (apple() || offer) show();
  else ready.push(show);
}

/** A sheet from the bottom, over the dimmed page, with the two steps. */
function sheet() {
  const view = element('div');
  view.id = 'install-help';
  const card = element('div', 'sheet');
  card.setAttribute('role', 'dialog');
  card.setAttribute('aria-label', TEXT.sheet);
  const app = element('img', 'app');
  app.src = 'icon-192.png';
  app.alt = '';
  const steps = element('ol', 'steps');
  for (const [name, text] of [['share', TEXT.share], ['add', TEXT.add]]) {
    const step = element('li');
    step.append(icon(name), element('p', '', text));
    steps.append(step);
  }
  const done = element('button', 'pill', TEXT.done);
  card.append(app, element('h2', '', TEXT.sheet), steps, done);
  view.append(card);
  const close = () => {
    view.classList.remove('open');
    setTimeout(() => view.remove(), 220);
  };
  done.addEventListener('click', close);
  view.addEventListener('click', (event) => {
    if (event.target === view) close();
  });
  document.body.append(view);
  requestAnimationFrame(() => view.classList.add('open'));
}
