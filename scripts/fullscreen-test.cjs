// SPDX-License-Identifier: AGPL-3.0-only
//
// On a touch screen, the web receiver takes the whole screen at the first
// tap: a phone in Chromium's mobile emulation pairs with vitral-demo, is not
// full screen, taps the picture, and is. The corner menu's "Full screen"
// leaves it, and a tap on the picture then keeps the browser's bars, until
// the menu asks for full screen again. It also keeps the screen on (the
// screen wake lock) while it shows the picture; headless Chromium refuses
// that lock, so it is checked only with a display (xvfb-run).
//
// Usage: xvfb-run -a node scripts/fullscreen-test.cjs   (after
//        scripts/build-web.sh and cargo build --release --bin vitral-demo)

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47441';
const ROOT = path.resolve(__dirname, '..');

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-fullscreen-'));
  const demo = spawn(path.join(ROOT, 'target/release/vitral-demo'), [
    '--web', `127.0.0.1:${PORT}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', dir, '--width', '640', '--height', '360', '--fps', '30',
    '--frames', '300', '--scenario', 'typing', '--accept-input',
  ], { stdio: ['pipe', 'ignore', 'inherit'] });
  const headless = !process.env.DISPLAY;
  const browser = await chromium.launch({ headless });
  try {
    const page = await browser.newPage({
      viewport: { width: 800, height: 360 }, hasTouch: true, isMobile: true,
    });
    await new Promise((r) => setTimeout(r, 1500));
    await page.goto(`http://127.0.0.1:${PORT}/`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    demo.stdin.write(code + '\n');
    await page.waitForFunction(() => document.getElementById('overlay').style.display === 'none',
      null, { timeout: 20000 });
    const full = () => page.evaluate(() => !!document.fullscreenElement);
    if (await full()) throw new Error('the page is full screen before any tap');
    await page.locator('#screen').tap();
    await page.waitForTimeout(500);
    if (!(await full())) throw new Error('a tap did not make the page full screen');
    const tile = async () => {
      await page.locator('#corner').tap();
      await page.locator('#tile-fullscreen').tap();
      await page.locator('#corner').tap();
      await page.waitForTimeout(500);
    };
    await tile();
    if (await full()) throw new Error('the menu did not leave full screen');
    await page.locator('#screen').tap();
    await page.waitForTimeout(500);
    if (await full()) throw new Error('a tap went full screen again after the menu left it');
    await tile();
    if (!(await full())) throw new Error('the menu did not make the page full screen');
    if (headless) {
      console.log('fullscreen-test: PASS (a tap fills the screen, the menu leaves it and comes back; '
        + 'the wake lock needs a display)');
      return;
    }
    const awake = () => page.evaluate(async () => (await import('./vitral_web.js')).keptAwake());
    for (let i = 0; i < 20 && !(await awake()); i++) await page.waitForTimeout(100);
    if (!(await awake())) throw new Error('the page does not keep the screen on');
    console.log('fullscreen-test: PASS (a tap fills the screen, the menu leaves it and comes back; '
      + 'the screen stays on)');
  } finally {
    await browser.close();
    demo.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})().catch((e) => {
  console.error(`fullscreen-test: FAIL: ${e.message}`);
  process.exit(1);
});
