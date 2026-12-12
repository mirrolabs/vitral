// SPDX-License-Identifier: AGPL-3.0-only
//
// Fingers on a GNOME desktop: a phone in Chromium's mobile emulation pairs
// with vitral-display, which mirrors GNOME's monitor and takes fingers as a
// touch screen of GNOME's; a finger drawn across the picture reaches
// weston-simple-touch, a program that draws where it is touched and takes
// no pointer at all, so what it draws shows that GNOME got touches.
// Run inside a GNOME session by scripts/gnome-test.sh.
//
// Usage: scripts/gnome-test.sh scripts/gnome-touch-test.cjs

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47499';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
const URL = `http://127.0.0.1:${PORT}/`;

async function until(check, what, tries = 100) {
  for (let i = 0; i < tries; i++) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(typeof what === 'function' ? what() : what);
}

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

// Keeps the page's picture as it is now, to compare with later.
const keep = (page) => page.evaluate(async () => {
  const m = await import('./vitral_web.js');
  window.kept = await m.picture();
  return window.kept ? window.kept.length : 0;
});

// Pixels of the picture that differ from the one kept; compared in the
// page, as the whole picture is large to carry out.
const changed = (page) => page.evaluate(async () => {
  const m = await import('./vitral_web.js');
  const now = await m.picture();
  const kept = window.kept;
  if (!now || !kept || now.length !== kept.length) return -1;
  let n = 0;
  for (let i = 0; i < now.length; i += 4) {
    if (now[i] !== kept[i] || now[i + 1] !== kept[i + 1] || now[i + 2] !== kept[i + 2]) n++;
  }
  return n;
});

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-gnome-touch-'));
  const drawer = spawn('weston-simple-touch', [], { stdio: 'ignore' });
  const display = spawn(DISPLAY, ['--mirror', '--web', `127.0.0.1:${PORT}`, '--identity-dir', dir],
    { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const browser = await chromium.launch();
  try {
    const context = await browser.newContext({
      locale: 'en-US', viewport: { width: 800, height: 450 }, hasTouch: true, isMobile: true,
    });
    const page = await context.newPage();
    await new Promise((r) => setTimeout(r, 1500));
    await page.goto(URL);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => await overlay(page) === '', 'the phone does not show the screen');
    // The drawing program's window, shown and still.
    await keep(page);
    await until(async () => {
      await new Promise((r) => setTimeout(r, 500));
      const still = await changed(page) === 0;
      await keep(page);
      return still;
    }, 'the picture does not settle', 40);
    console.log('gnome-touch-test: the phone shows GNOME\'s monitor');

    // A finger drawn across the drawing program's window, which GNOME puts
    // at the top left of its monitor (38,72 to 638,572 of 1280 by 720).
    const cdp = await context.newCDPSession(page);
    const box = await page.locator('#screen').boundingBox();
    const [cx, cy] = [box.x + box.width * 338 / 1280, box.y + box.height * 322 / 720];
    const touch = (type, dx) => cdp.send('Input.dispatchTouchEvent', {
      type,
      touchPoints: type === 'touchEnd' ? [] : [{ x: cx + dx, y: cy, id: 1, radiusX: 5, radiusY: 5 }],
    });
    await touch('touchStart', -60);
    for (let dx = -55; dx <= 60; dx += 5) {
      await touch('touchMove', dx);
      await new Promise((r) => setTimeout(r, 16));
    }
    await touch('touchEnd', 60);
    let drawn = 0;
    await until(async () => (drawn = await changed(page)) > 50,
      () => `weston-simple-touch drew nothing: ${drawn} pixels changed`, 50);
    console.log(`gnome-touch-test: GNOME got the finger as a touch: ${drawn} pixels drawn`);
    console.log('gnome-touch-test: PASS');
  } catch (e) {
    console.error('gnome-touch-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.kill();
    drawer.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
