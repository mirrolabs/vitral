// SPDX-License-Identifier: AGPL-3.0-only
//
// vitral-display adds a landscape monitor for a phone held upright, and
// keeps it when the phone turns (spec §5.16), on whichever desktop runs it:
// scripts/sway-test.sh or scripts/gnome-test.sh runs it in a headless
// session. A phone in Chromium's mobile emulation (400x800 CSS pixels, 2
// device pixels each) pairs held upright, as when it scans the computer's
// code; then:
//
// 1. its monitor is 1600x800, landscape, and the page shows it fitted to
//    the upright screen's width, at half its pixels;
// 2. it turns on its side: the monitor stays as it is, and the page shows
//    it filling the screen, pixel for pixel;
// 3. it turns upright again: the monitor stays as it is.
//
// Usage: scripts/sway-test.sh scripts/landscape-test.cjs (or gnome-test.sh)

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47510';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = process.env.VITRAL_DISPLAY || path.join(ROOT, 'target/release/vitral-display');
const WEB_ROOT = process.env.WEB_ROOT || path.join(ROOT, 'crates/vitral-web/dist');
const URL = `http://127.0.0.1:${PORT}/`;
const W = 400;
const H = 800;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

async function until(check, what, tries = 100) {
  for (let i = 0; i < tries; i++) {
    if (await check()) return;
    await wait(200);
  }
  throw new Error(typeof what === 'function' ? await what() : what);
}

// The desktop's monitors, as vitral-display lists them: name and size.
function monitors() {
  const listed = execFileSync(DISPLAY, ['--list-monitors'], { stdio: ['ignore', 'pipe', 'ignore'] });
  return listed.toString().split('\n').filter(Boolean).map((line) => {
    const name = (line.match(/^\d+: (\S+)/) || [])[1];
    const size = line.match(/(\d+)x(\d+)/);
    return { line, name, width: size ? Number(size[1]) : 0, height: size ? Number(size[2]) : 0 };
  });
}

// The picture's size, and how many of the device's pixels each of its own
// takes, fitted into the canvas's place on the page.
const shown = (page) => page.evaluate(() => {
  const c = document.getElementById('screen');
  const r = c.getBoundingClientRect();
  const fit = Math.min(r.width / c.width, r.height / c.height) * devicePixelRatio;
  return { size: `${c.width}x${c.height}`, scale: Math.round(fit * 100) / 100 };
});
const overlay = (page) => page.evaluate(() => document.getElementById('overlay').style.display);

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-landscape-'));
  const display = spawn(DISPLAY, ['--web', `127.0.0.1:${PORT}`, '--web-root', WEB_ROOT,
    '--identity-dir', dir, '--until-input-ends'], { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const ended = new Promise((resolve) => display.on('exit', resolve));
  const browser = await chromium.launch();
  try {
    await wait(1500);
    const before = monitors();
    const phone = await browser.newContext({
      locale: 'en-US', viewport: { width: W, height: H }, screen: { width: W, height: H },
      deviceScaleFactor: 2, hasTouch: true, isMobile: true,
    });
    const page = await phone.newPage();
    await page.goto(URL);
    const code = (await page.locator('.code').textContent({ timeout: 30000 })).replace(/\D/g, '');
    display.stdin.write(`${code}\n`);
    await until(async () => await overlay(page) === 'none', 'the page does not show its screen', 150);
    const cdp = await phone.newCDPSession(page);
    const hold = (type) => {
      const upright = type.startsWith('portrait');
      return cdp.send('Emulation.setDeviceMetricsOverride', {
        width: upright ? W : H, height: upright ? H : W, deviceScaleFactor: 2, mobile: true,
        screenWidth: upright ? W : H, screenHeight: upright ? H : W,
        screenOrientation: { type, angle: upright ? 0 : 90 },
      });
    };
    const landscape = () => monitors().find((m) => !before.some((b) => b.name === m.name));

    // 1. Upright: a landscape monitor, fitted to the page's width.
    let added;
    await until(() => (added = landscape()), 'no monitor was added for the phone');
    if (added.width !== 2 * H || added.height !== 2 * W) {
      throw new Error(`the phone held upright got ${added.line}, not a landscape monitor`);
    }
    await until(async () => {
      const s = await shown(page);
      return s.size === `${2 * H}x${2 * W}` && s.scale === 0.5;
    }, async () => `the page shows ${JSON.stringify(await shown(page))} held upright`);
    console.log(`landscape-test: held upright, the phone gets ${added.line}, fitted to its width`);

    // 2. On its side: the same monitor, filling the screen.
    await hold('landscapePrimary');
    await until(async () => {
      const s = await shown(page);
      return s.size === `${2 * H}x${2 * W}` && s.scale === 1;
    }, async () => `the page shows ${JSON.stringify(await shown(page))} on its side`);
    await wait(2000);
    const sideways = landscape();
    if (sideways.width !== 2 * H || sideways.height !== 2 * W) {
      throw new Error(`turned on its side, the monitor became ${sideways.line}`);
    }
    console.log('landscape-test: on its side, the monitor stays and fills the screen pixel for pixel');

    // 3. Upright again: the same monitor.
    await hold('portraitPrimary');
    await wait(2000);
    const upright = landscape();
    if (upright.width !== 2 * H || upright.height !== 2 * W || await overlay(page) !== 'none') {
      throw new Error(`turned upright again, the monitor became ${upright.line}`);
    }
    console.log('landscape-test: upright again, the monitor stays landscape');
    display.stdin.end();
    await ended;
    console.log('landscape-test: PASS');
  } catch (e) {
    console.error('landscape-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
