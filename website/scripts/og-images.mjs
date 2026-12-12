// SPDX-License-Identifier: CC-BY-4.0
/*
 * Draws the Open Graph image of each language, public/og/<lang>.png
 * (1200x630, under 100 KB): the mark, the headline and the line under it in
 * that language, and the blocks of the site's picture. Run it after changing
 * `hero.title` or `meta.ogLine` in src/data/i18n, and commit the images:
 *
 *   node --experimental-strip-types scripts/og-images.mjs
 *
 * It needs Playwright's Chromium (a global `playwright` is enough) and, for the
 * scripts Geist does not cover, the Noto fonts (Noto Sans, Noto Sans CJK, Noto
 * Sans Devanagari) installed on the system. It loads nothing from the network.
 */
import { createRequire } from 'node:module';
import { execSync } from 'node:child_process';
import { readFileSync, mkdirSync, statSync } from 'node:fs';
import { join } from 'node:path';

const ROOT = new URL('..', import.meta.url).pathname;
const require = createRequire(import.meta.url);
let playwright;
try {
  playwright = require('playwright');
} catch {
  playwright = require(join(execSync('npm root -g').toString().trim(), 'playwright'));
}

const { LANGS } = await import(join(ROOT, 'src/data/site.ts'));
const font = (file) => readFileSync(join(ROOT, 'node_modules/@fontsource', file)).toString('base64');
const geist = font('geist-sans/files/geist-sans-latin-600-normal.woff2');
const mono = font('geist-mono/files/geist-mono-latin-500-normal.woff2');
const mark = readFileSync(join(ROOT, 'public/favicon.svg')).toString('base64');

/* Geist covers Latin-1 only; other scripts use the system's Noto faces. */
const FACES = {
  zh: "'Noto Sans CJK SC'",
  'zh-tw': "'Noto Sans CJK TC'",
  ja: "'Noto Sans CJK JP'",
  ko: "'Noto Sans CJK KR'",
  hi: "'Noto Sans Devanagari', 'Noto Sans'",
};
// eslint-disable-next-line no-control-regex -- Latin-1 starts at U+0000.
const latin1 = (s) => /^[\u0000-ÿ–—’…]*$/.test(s);

/* The blocks: a still grid with a window of lit tiles, as on the site. */
const blocks = [];
for (let y = 0; y < 12; y++) {
  for (let x = 0; x < 22; x++) {
    const lit = x >= 11 && x <= 19 && y >= 3 && y <= 9;
    const top = x >= 11 && x <= 19 && y === 3;
    blocks.push(`<i style="left:${x * 22}px;top:${y * 22}px;background:${top ? '#5a5a5a' : lit ? '#3a3a3a' : '#141414'}"></i>`);
  }
}
blocks.push('<i style="left:220px;top:44px;background:#5ea2ff"></i>');

const page = (lang, title, line) => {
  const face = latin1(title + line) && !FACES[lang] ? "'Geist'" : FACES[lang] ?? "'Noto Sans'";
  return `<!doctype html><html lang="${lang}"><head><meta charset="utf-8"><style>
@font-face{font-family:'Geist';src:url(data:font/woff2;base64,${geist}) format('woff2');font-weight:600}
@font-face{font-family:'GeistMono';src:url(data:font/woff2;base64,${mono}) format('woff2');font-weight:500}
*{margin:0;box-sizing:border-box}
body{width:1200px;height:630px;background:#000;color:#fff;position:relative;overflow:hidden;font-family:${face},sans-serif}
.brand{position:absolute;left:64px;top:60px;display:flex;align-items:center;gap:14px;font:600 40px 'Geist';letter-spacing:-.04em}
.brand img{width:48px;height:48px}
.grid{position:absolute;left:662px;top:56px;width:484px;height:264px}
.grid i{position:absolute;width:18px;height:18px}
h1{position:absolute;left:64px;right:64px;bottom:128px;font-weight:600;font-size:76px;line-height:1.06;letter-spacing:${face === "'Geist'" ? '-.045em' : '-.01em'}}
h1 span{display:block;color:#7a7a7a}
.foot{position:absolute;left:64px;bottom:58px;font:500 18px 'GeistMono';letter-spacing:.08em;color:#9a9a9a}
</style></head><body>
<div class="brand"><img src="data:image/svg+xml;base64,${mark}" alt="">vitral</div>
<div class="grid">${blocks.join('')}</div>
<h1>${title}<span>${line}</span></h1>
<div class="foot">WINDOWS · LINUX · OPEN SOURCE · VITRAL.SH</div>
</body></html>`;
};

const out = join(ROOT, 'public/og');
mkdirSync(out, { recursive: true });
const browser = await playwright.chromium.launch();
const tab = await browser.newPage({ viewport: { width: 1200, height: 630 } });
for (const lang of LANGS) {
  const t = (await import(join(ROOT, `src/data/i18n/${lang}.ts`))).default;
  await tab.setContent(page(lang, t.hero.title, t.meta.ogLine));
  // The callback runs in the page, where `document` is defined.
  /* global document */
  await tab.evaluate(async () => {
    await document.fonts.ready;
    /* The largest size at which the headline stays below the blocks. */
    const h1 = document.querySelector('h1');
    for (let size = 76; size > 36 && h1.getBoundingClientRect().top < 344; size -= 2) h1.style.fontSize = `${size}px`;
  });
  const file = join(out, `${lang}.png`);
  await tab.screenshot({ path: file, type: 'png' });
  const kb = statSync(file).size / 1024;
  console.log(`${lang}: ${kb.toFixed(1)} KB`);
  if (kb > 100) throw new Error(`${file} is over 100 KB`);
}
await browser.close();
