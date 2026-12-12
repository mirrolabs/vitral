// SPDX-License-Identifier: AGPL-3.0-only
// What the page says, in the language lang.js chose: one table a language,
// texts-<language>.js, of which only the one chosen loads (English, should
// it fail to). Each table holds the same groups: `page` (index.html's own
// label), `install` (install.js), `scan` (scan.js), `sound` (sound.js)
// and `menu` (menu.js, windows.js, screen-mode.js, fade.js).

import { LANG } from './lang.js';

export const TEXTS = (await import(`./texts-${LANG}.js`)
  .catch(() => import('./texts-en.js'))).default;

// The page says which language it speaks, and index.html's label in it.
// The link side's worker loads this file too (sound.js, through
// vitral_web.js), and has no document.
if (typeof document !== 'undefined') {
  document.documentElement.lang = LANG;
  document.getElementById('typing')?.setAttribute('aria-label', TEXTS.page.keyboard);
}
