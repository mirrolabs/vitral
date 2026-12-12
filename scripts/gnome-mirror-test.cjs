// SPDX-License-Identifier: AGPL-3.0-only
//
// A phone that extends a GNOME desktop mirrors GNOME's monitor from its
// corner menu, then extends the desktop again (spec section 5.21,
// docs/bring-windows.md). Run inside a headless GNOME Shell that runs
// Vitral's extension, by scripts/gnome-shell-test.sh:
//
// 1. A phone (Chromium's mobile emulation, held sideways) pairs with
//    vitral-display and gets a landscape monitor of its own.
// 2. Its menu's "Screen" section says it extends the desktop and offers
//    GNOME's monitor to mirror: tapped, "Mirror" shows that monitor, never
//    an empty list.
// 3. Within 2 s the phone mirrors it: the menu says so, the phone shows
//    GNOME's monitor at its size, and its own monitor is removed. The log
//    says what the menu asked and what vitral-display did, as Vitral's
//    application reads it.
// 4. "Extend" tapped: the phone gets a landscape monitor of its own again,
//    where GNOME put the first one, and the menu says it extends.
//
// Usage: scripts/gnome-shell-test.sh scripts/gnome-mirror-test.cjs
// VITRAL_DISPLAY names another build of vitral-display (by default
// target/release/vitral-display); WEB_ROOT another web receiver.

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47530';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = process.env.VITRAL_DISPLAY || path.join(ROOT, 'target/release/vitral-display');
// How long a tap may take to show the other screen.
const SWITCH_MS = 2000;

async function until(check, what, tries = 100) {
  for (let i = 0; i < tries; i++) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(typeof what === 'function' ? what() : what);
}

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

// GNOME's monitors on the desktop, by connector: place, size and whether
// main, from its display configuration.
function monitors() {
  const out = execFileSync('gdbus', ['call', '--session', '--dest', 'org.gnome.Mutter.DisplayConfig',
    '--object-path', '/org/gnome/Mutter/DisplayConfig', '--method',
    'org.gnome.Mutter.DisplayConfig.GetCurrentState']).toString();
  const sizes = {};
  for (const m of out.matchAll(/\('(Meta-\d+)', '[^']*', '[^']*', '[^']*'\), \[\('(\d+)x(\d+)@/g)) {
    sizes[m[1]] = { width: +m[2], height: +m[3] };
  }
  const found = {};
  const logical = /\((-?\d+), (-?\d+), [\d.]+, (?:uint32 )?\d+, (true|false), \[\('(Meta-\d+)'/g;
  for (const m of out.matchAll(logical)) {
    found[m[4]] = { x: +m[1], y: +m[2], primary: m[3] === 'true', ...sizes[m[4]] };
  }
  return found;
}

// Records what the page hands the menu's "Screen" section.
function spy() {
  self.__options = [];
  let menu;
  Object.defineProperty(self, 'vitralMenu', {
    configurable: true,
    get: () => menu,
    set: (given) => {
      const real = given.setScreenOptions;
      given.setScreenOptions = (options) => {
        self.__options.push(options);
        return real(options);
      };
      menu = given;
    },
  });
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-gnome-mirror-'));
  const args = ['--web', `127.0.0.1:${PORT}`, '--identity-dir', dir, '--until-input-ends'];
  if (process.env.WEB_ROOT) args.push('--web-root', process.env.WEB_ROOT);
  const display = spawn(DISPLAY, args, { stdio: ['pipe', 'ignore', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; });
  const browser = await chromium.launch();
  try {
    const gnome = Object.keys(monitors());
    if (gnome.length !== 1) throw new Error(`GNOME has ${gnome.length} monitors`);
    await new Promise((r) => setTimeout(r, 1500));
    // 1. A phone held sideways pairs and extends the desktop.
    const phone = await browser.newContext({
      locale: 'en-US', hasTouch: true, isMobile: true, deviceScaleFactor: 2,
      userAgent: 'Mozilla/5.0 (Linux; Android 14; SM-S918B) AppleWebKit/537.36 '
        + '(KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36',
      screen: { width: 800, height: 360 }, viewport: { width: 800, height: 360 },
    });
    await phone.addInitScript(spy);
    const page = await phone.newPage();
    await page.goto(`http://127.0.0.1:${PORT}/`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => await overlay(page) === '', 'the phone does not show its screen', 200);
    const own = () => Object.keys(monitors()).find((c) => !gnome.includes(c));
    await until(own, 'GNOME added no monitor for the phone', 150);
    const first = monitors()[own()];
    if (first.width <= first.height) throw new Error(`the phone's monitor is ${first.width}x${first.height}`);
    console.log(`gnome-mirror-test: the phone extends the desktop onto ${own()}, ${first.width}x${first.height}`);

    // 2. The menu says it extends, and offers GNOME's monitor to mirror.
    const last = () => page.evaluate(() => self.__options.at(-1));
    await until(async () => (await last())?.screens?.some((s) => s.isThisDevice),
      () => `the menu was not told the phone's screen: ${log.slice(-1500)}`, 150);
    const extended = await last();
    if (extended.mode !== 'extend') throw new Error(`the menu was told ${extended.mode}`);
    const offered = extended.screens.filter((s) => !s.isThisDevice);
    if (offered.length !== 1 || !offered[0].primary) {
      throw new Error(`"Mirror" would offer ${JSON.stringify(offered)}`);
    }
    await page.tap('#corner');
    await until(() => page.locator('#screen-mirror').isVisible(), 'the menu shows no "Mirror"');
    if (await page.locator('#screen-mirror').getAttribute('aria-disabled')) throw new Error('"Mirror" is disabled');
    const tapped = Date.now();
    await page.tap('#screen-mirror');

    // 3. The phone mirrors GNOME's monitor, its own removed.
    await until(async () => (await last())?.mode === 'mirror' && (await last()).width > 0,
      () => `the phone does not mirror: ${log.slice(-1500)}`, 100);
    const took = Date.now() - tapped;
    if (took > SWITCH_MS) throw new Error(`the phone mirrored ${took} ms after the tap`);
    const mirrored = await last();
    if (mirrored.width !== 1280 || mirrored.height !== 720) {
      throw new Error(`the phone mirrors a ${mirrored.width}x${mirrored.height} screen`);
    }
    await until(() => !own(), 'the phone\'s own monitor stayed', 50);
    for (const said of [/the receiver says: vitral: the menu asks to mirror screen 0/,
      /device \S+ asks to mirror Meta-0/, /device \S+ mirrors Meta-0 from now on/]) {
      if (!said.test(log)) throw new Error(`the log does not say ${said}`);
    }
    console.log(`gnome-mirror-test: the phone mirrors GNOME's monitor ${took} ms after the tap; its own is removed`);

    // 4. Extend: a landscape monitor of its own again, where the first was.
    if (!(await page.locator('#screen-extend').isVisible())) await page.tap('#corner');
    await until(() => page.locator('#screen-extend').isVisible(), 'the menu shows no "Extend"');
    await page.tap('#screen-extend');
    await until(async () => (await last())?.mode === 'extend', 'the phone does not extend again', 100);
    await until(own, 'GNOME added no monitor for the phone again', 150);
    const again = monitors()[own()];
    if (again.width !== first.width || again.height !== first.height || again.x !== first.x
      || again.y !== first.y) {
      throw new Error(`the phone's monitor came back as ${JSON.stringify(again)}, not ${JSON.stringify(first)}`);
    }
    if (!/device \S+ asks to extend the desktop/.test(log)) throw new Error('the log does not say the phone extends');
    console.log('gnome-mirror-test: the phone extends the desktop again, its monitor where it was');
    console.log('gnome-mirror-test: PASS');
  } catch (e) {
    console.error('gnome-mirror-test: FAIL:', e.message);
    console.error(`vitral-display's log ended with:\n${log.slice(-2000)}`);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.stdin.end();
    display.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
