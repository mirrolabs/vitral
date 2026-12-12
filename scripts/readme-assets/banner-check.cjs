// SPDX-License-Identifier: AGPL-3.0-only
//
// The README's banners in Chromium, every language and theme, with motion and under
// prefers-reduced-motion: reduce:
// 1. Every glyph a banner uses is defined, with an outline.
// 2. At every moment of the motion (every 50 ms until it settles), and still: the
//    texts and chips stay inside the card, overlap nothing else, and keep at least
//    32 px from the drawing of the devices.
// 3. Under reduced motion nothing moves.
// With a directory, it also writes each banner, settled, as banner[-<lang>]-<theme>.png
// there, and banner[-<lang>]-<theme>-<width>.png at each --width given (a page that
// wide with the image at its full width, as in the README).
//
// Usage: node scripts/readme-assets/banner-check.cjs [directory [--width N...]]

const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const ROOT = path.resolve(__dirname, '../..');
const ASSETS = path.join(ROOT, 'docs/assets/readme');
const W = 1280;
const H = 420;
const GAP = 32; // between a text or chip and the devices
const MARGIN = 24; // between a text and the card's edge
const SETTLED = 8600; // ms: the motion has ended and the scan line is out of the card

const args = process.argv.slice(2);
const out = args[0] && !args[0].startsWith('--') ? args[0] : null;
const widths = args.flatMap((a, i) => (args[i - 1] === '--width' ? [Number(a)] : []));

// The boxes a banner draws, at the current moment of its motion.
function boxes() {
  const box = (el) => {
    const r = el.getBoundingClientRect();
    return { x1: r.left, y1: r.top, x2: r.right, y2: r.bottom };
  };
  const all = (sel) => [...document.querySelectorAll(sel)].map(box);
  const missing = [...document.querySelectorAll('use')]
    .map((u) => u.getAttribute('href'))
    .filter((h) => {
      const el = document.querySelector(h);
      return !el || (el.tagName === 'path' && !el.getAttribute('d'));
    });
  return {
    texts: { name: all('.name'), tagline: all('.tag'), caption: all('.cap') },
    chips: [...document.querySelectorAll('.chip')].map((g) => box(g.querySelector('rect'))),
    chipTexts: [...document.querySelectorAll('.chip')].map((g) => box(g.querySelector('g'))),
    devices: all('.dev, .link'),
    missing,
  };
}

// How far apart two boxes are: 0 when they touch or overlap.
function apart(a, b) {
  const dx = Math.max(a.x1 - b.x2, b.x1 - a.x2, 0);
  const dy = Math.max(a.y1 - b.y2, b.y1 - a.y2, 0);
  return Math.hypot(dx, dy);
}

function problems(b, when) {
  const found = [];
  const inside = (r) => r.x1 >= MARGIN && r.y1 >= MARGIN && r.x2 <= W - MARGIN && r.y2 <= H - MARGIN;
  const named = [
    ...Object.entries(b.texts).flatMap(([k, rs]) => rs.map((r) => [k, r])),
    ...b.chips.map((r, i) => [`chip ${i + 1}`, r]),
  ];
  for (const [k, r] of named) {
    if (!inside(r)) found.push(`${when}: ${k} leaves the card (${JSON.stringify(r)})`);
    for (const d of b.devices) {
      if (apart(r, d) < GAP) {
        found.push(`${when}: ${k} is ${apart(r, d).toFixed(1)} px from the devices`);
        break;
      }
    }
  }
  for (let i = 0; i < named.length; i++) {
    for (let j = i + 1; j < named.length; j++) {
      if (apart(named[i][1], named[j][1]) === 0) found.push(`${when}: ${named[i][0]} touches ${named[j][0]}`);
    }
  }
  b.chipTexts.forEach((t, i) => {
    const c = b.chips[i];
    if (t.x1 < c.x1 || t.x2 > c.x2 || t.y1 < c.y1 || t.y2 > c.y2) found.push(`${when}: chip ${i + 1}'s text leaves it`);
  });
  if (b.missing.length) found.push(`${when}: undefined glyphs ${b.missing.slice(0, 5).join(' ')}`);
  return found;
}

async function at(page, ms) {
  await page.evaluate((t) => {
    for (const a of document.getAnimations()) {
      a.pause();
      a.currentTime = t;
    }
  }, ms);
  return page.evaluate(boxes);
}

async function main() {
  const files = fs.readdirSync(ASSETS).filter((f) => /^banner(-[a-zA-Z-]+)?-(dark|light)\.svg$/.test(f)).sort();
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: W, height: H } });
  let failed = 0;
  for (const file of files) {
    const url = 'file://' + path.join(ASSETS, file);
    const found = [];
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await page.goto(url);
    for (let t = 0; t <= 4000; t += 50) found.push(...problems(await at(page, t), `${t} ms`));
    found.push(...problems(await at(page, SETTLED), 'settled'));
    if (out) await page.screenshot({ path: path.join(out, file.replace('.svg', '.png')) });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.goto(url);
    const moving = await page.evaluate(() => document.getAnimations().length);
    if (moving) found.push(`reduced motion: ${moving} animations run`);
    found.push(...problems(await page.evaluate(boxes), 'reduced motion'));
    if (out) await page.screenshot({ path: path.join(out, file.replace('.svg', '-still.png')) });
    console.log(`${found.length ? 'FAIL' : 'ok  '} ${file}`);
    for (const f of [...new Set(found)].slice(0, 10)) console.log(`     ${f}`);
    failed += found.length ? 1 : 0;
  }
  if (out) {
    for (const width of widths) {
      const narrow = await browser.newPage({ viewport: { width, height: 100 } });
      for (const file of files) {
        const dark = file.endsWith('-dark.svg');
        const html = path.join(out, 'banner-page.html');
        fs.writeFileSync(
          html,
          `<body style="margin:0;padding:16px;background:${dark ? '#0d1117' : '#ffffff'}">` +
            `<img src="file://${path.join(ASSETS, file)}" style="width:100%;display:block"></body>`,
        );
        await narrow.goto('file://' + html);
        await narrow.evaluate(() => document.querySelector('img').decode());
        await narrow.waitForTimeout(3600); // until the motion has ended
        await narrow.screenshot({ path: path.join(out, file.replace('.svg', `-${width}.png`)), fullPage: true });
        fs.unlinkSync(html);
      }
      await narrow.close();
    }
  }
  await browser.close();
  console.log(`${files.length} banners checked, ${failed} with problems`);
  process.exit(failed ? 1 : 0);
}

main();
