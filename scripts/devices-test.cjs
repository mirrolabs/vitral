// SPDX-License-Identifier: AGPL-3.0-only
//
// One vitral-display serves several devices, each with a monitor of its own
// sized to its screen. Run inside a GNOME session by scripts/gnome-test.sh:
// two browser profiles play a tablet (1024 x 768, twice as dense: 2048 x
// 1536, its own pixels) and a laptop (1280 x 800); each pairs, GNOME gets a
// monitor for each, of their sizes, and both show their screens at once. A
// second tab of the tablet takes the tablet's screen back; the laptop keeps
// its own. Then the laptop mirrors the main monitor, as the application asks,
// and extends the desktop again.
//
// Usage: scripts/gnome-test.sh scripts/devices-test.cjs

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47498';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
const URL = `http://127.0.0.1:${PORT}/`;
// What a page says once another took its screen: another device, or, since
// tabs of one browser tell each other, another tab of the same browser.
const TAKEN = /Another device took this screen\.|Vitral is open in another tab of this browser\./;

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

async function until(check, what) {
  for (let i = 0; i < 100; i++) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(what);
}

const showing = (page, name) => until(async () => await overlay(page) === '', `${name} does not show its screen`);

// The sizes of GNOME's monitors, by connector.
function monitors() {
  const out = execFileSync('gdbus', ['call', '--session', '--dest', 'org.gnome.Mutter.DisplayConfig',
    '--object-path', '/org/gnome/Mutter/DisplayConfig', '--method',
    'org.gnome.Mutter.DisplayConfig.GetCurrentState']).toString();
  const found = {};
  for (const m of out.matchAll(/\('(Meta-\d+)', '[^']*', '[^']*', '[^']*'\), \[\('(\d+)x(\d+)@/g)) {
    found[m[1]] = `${m[2]}x${m[3]}`;
  }
  return found;
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-devices-'));
  const display = spawn(DISPLAY, ['--web', `127.0.0.1:${PORT}`, '--identity-dir', dir],
    { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const browser = await chromium.launch();
  try {
    await new Promise((r) => setTimeout(r, 1500));
    const pair = async (context, name) => {
      const page = await context.newPage();
      await page.goto(URL);
      const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
      display.stdin.write(code + '\n');
      await showing(page, name);
      return page;
    };
    const tablet = await browser.newContext({ locale: 'en-US', screen: { width: 1024, height: 768 }, deviceScaleFactor: 2 });
    const laptop = await browser.newContext({ locale: 'en-US', screen: { width: 1280, height: 800 }, deviceScaleFactor: 1 });
    const a = await pair(tablet, 'the tablet');
    const b = await pair(laptop, 'the laptop');
    await showing(a, 'the tablet');
    console.log('devices-test: the tablet and the laptop both show their screens');

    // GNOME adds a monitor once its recording starts.
    const both = () => ['1280x800', '2048x1536'].every((want) => Object.values(monitors()).includes(want));
    await until(async () => both(), `GNOME lacks a monitor: ${JSON.stringify(monitors())}`);
    if (!/adding a 2048x1536 monitor for Linux · Chrome/.test(log)) throw new Error('the tablet\'s monitor was not reported');
    console.log(`devices-test: GNOME has a monitor for each, of its size: ${JSON.stringify(monitors())}`);

    const again = await tablet.newPage();
    await again.goto(URL);
    await showing(again, 'the tablet\'s second tab');
    await until(async () => (await overlay(a)).match(TAKEN), 'the tablet\'s first tab does not say its screen was taken');
    await showing(b, 'the laptop');
    if (Object.keys(monitors()).length !== 3) throw new Error(`monitors changed: ${JSON.stringify(monitors())}`);
    console.log('devices-test: a second tab of the tablet took its screen back; the laptop kept its own');

    // The application has the laptop mirror the main monitor, then extend
    // again: it comes back by itself to the other screen each time.
    const ids = [...log.matchAll(/Linux · Chrome \(([0-9a-f-]+)\) connected/g)].map((m) => m[1]);
    const laptopId = ids[1];
    if (!laptopId) throw new Error(`no fingerprint for the laptop in: ${ids}`);
    const size = (page) => page.evaluate(() => {
      const c = document.getElementById('screen');
      return `${c.width}x${c.height}`;
    });
    const shows = (page, want, what) => until(
      async () => await overlay(page) === '' && await size(page) === want,
      `${what}: the laptop does not show a ${want} screen`);
    display.stdin.write(`command mode ${laptopId} mirror\n`);
    await shows(b, '1280x720', 'mirroring');
    console.log('devices-test: the laptop mirrors the main monitor');
    display.stdin.write(`command mode ${laptopId} extend\n`);
    await shows(b, '1280x800', 'extending again');
    await showing(again, 'the tablet');
    console.log('devices-test: the laptop extends the desktop again; the tablet kept its own');
    console.log('devices-test: PASS');
  } catch (e) {
    console.error('devices-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
