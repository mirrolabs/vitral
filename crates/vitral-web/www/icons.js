// SPDX-License-Identifier: AGPL-3.0-only
// The corner menu's icons, drawn in blocks on a small grid, as the page's
// logo is: no lines, no emoji. Each icon is its grid's width and height,
// then its blocks as [x, y, width, height, colour]; a block without a
// colour takes the icon's own, `currentColor` by default.

const SVG = 'http://www.w3.org/2000/svg';
const BLUE = '#5ea2ff';
const WHITE = '#f5f7fa';

// The page's logo, the pixel V (as the overlay draws it, src/page/overlay.rs):
// a block of 8.2 every 10 units, on a grid of 7 by 7.
const LOGO_BLUE = [[0, 0], [1, 0], [0, 1], [1, 1], [1, 2], [2, 2], [1, 3], [2, 3], [2, 4],
  [3, 4], [2, 5], [3, 5], [3, 6]];
const LOGO_WHITE = [[5, 0], [6, 0], [5, 1], [6, 1], [4, 2], [5, 2], [4, 3], [5, 3], [4, 4],
  [4, 5]];

const ICONS = {
  // A keyboard: chamfered pixel frame, two staggered rows of keys and a blue space bar.
  keyboard: [13, 9, [[1, 0, 11, 1], [1, 8, 11, 1], [0, 1, 1, 7], [12, 1, 1, 7],
    [2, 2, 1, 1], [4, 2, 1, 1], [6, 2, 1, 1], [8, 2, 1, 1], [10, 2, 1, 1],
    [3, 4, 1, 1], [5, 4, 1, 1], [7, 4, 1, 1], [9, 4, 1, 1],
    [4, 6, 5, 1, BLUE]]],
  // A speaker, its waves in the second colour (the sound plays here or not).
  sound: [6, 6, [[0, 2, 1, 2], [1, 1, 1, 4], [2, 0, 1, 6], [4, 1, 1, 1, 'wave'],
    [4, 4, 1, 1, 'wave'], [5, 2, 1, 2, 'wave']]],
  // A chevron to the right: the next tab.
  tab: [6, 6, [[1, 0, 1, 1], [2, 1, 1, 1], [3, 2, 1, 2], [2, 4, 1, 1], [1, 5, 1, 1]]],
  // Four corners: full screen.
  fullscreen: [6, 6, [[0, 0, 2, 1], [0, 1, 1, 1], [4, 0, 2, 1], [5, 1, 1, 1], [0, 5, 2, 1],
    [0, 4, 1, 1], [4, 5, 2, 1], [5, 4, 1, 1]]],
  // A cup with steam: support Vitral.
  cup: [7, 6, [[1, 0, 1, 1, BLUE], [3, 0, 1, 1, BLUE], [0, 2, 6, 1], [0, 3, 1, 2], [5, 3, 1, 2],
    [6, 3, 1, 1], [1, 5, 4, 1]]],
  // A window: its bar and frame, for a window without an icon of its own.
  window: [6, 6, [[0, 0, 6, 2], [0, 2, 1, 4], [5, 2, 1, 4], [1, 5, 4, 1]]],
};

function svg(width, height, label) {
  const made = document.createElementNS(SVG, 'svg');
  made.setAttribute('viewBox', `0 0 ${width} ${height}`);
  made.setAttribute('shape-rendering', 'crispEdges');
  made.setAttribute('aria-hidden', 'true');
  if (label) made.dataset.icon = label;
  return made;
}

function block(x, y, width, height, fill) {
  const rect = document.createElementNS(SVG, 'rect');
  rect.setAttribute('x', String(x));
  rect.setAttribute('y', String(y));
  rect.setAttribute('width', String(width));
  rect.setAttribute('height', String(height));
  rect.setAttribute('fill', fill);
  return rect;
}

/** The icon `name`, in `colour`; `wave` colours the sound's waves. */
export function icon(name, { colour = 'currentColor', wave = colour } = {}) {
  const [width, height, blocks] = ICONS[name];
  const made = svg(width, height, name);
  for (const [x, y, w, h, fill] of blocks) {
    made.append(block(x, y, w, h, fill === 'wave' ? wave : fill || colour));
  }
  return made;
}

/** The page's logo, the pixel V, still. */
export function logo() {
  const made = svg(70, 70, 'logo');
  for (const [x, y] of LOGO_BLUE) made.append(logoBlock(x, y, BLUE));
  for (const [x, y] of LOGO_WHITE) made.append(logoBlock(x, y, WHITE));
  made.removeAttribute('shape-rendering');
  return made;
}

function logoBlock(x, y, fill) {
  const rect = block(`${x * 10}.9`, `${y * 10}.9`, 8.2, 8.2, fill);
  rect.setAttribute('rx', '1.6');
  return rect;
}
