// SPDX-License-Identifier: AGPL-3.0-only
//
// The application, sharing a GNOME desktop for real. Run inside a GNOME
// session by scripts/gnome-test.sh:
//
// 1. vitral-display pairs a browser profile (a "tablet"), then stops; the
//    application's first picture shows it starting.
// 2. The application starts sharing (VITRAL_APP_START=share): the tablet
//    reconnects by itself, paired, and the application must show it live.
// 3. A second profile, a new device, opens the page: the application must
//    ask for its pairing code.
//
// The application saves pictures of itself at each step (in OUT, default
// target/app-test) and each must show what it should: the device's green
// block once live, the pairing question over the screen.
//
// Usage: scripts/gnome-test.sh scripts/app-test.cjs

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const ROOT = path.resolve(__dirname, '..');
const OUT = process.env.OUT || path.join(ROOT, 'target/app-test');
const URL = 'http://127.0.0.1:7421/';

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

async function until(check, what, tries = 150) {
  for (let i = 0; i < tries; i++) {
    if (await check()) return;
    await wait(200);
  }
  throw new Error(what);
}

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

// A binary PPM: its size and RGB bytes.
function readPpm(file) {
  const data = fs.readFileSync(file);
  const fields = [];
  let offset = 0;
  while (fields.length < 4) {
    const end = data.indexOf(0x0a, offset);
    fields.push(...data.slice(offset, end).toString().split(' '));
    offset = end + 1;
  }
  return { width: +fields[1], height: +fields[2], rgb: data.slice(offset) };
}

// How many pixels are close to `color`.
function count(file, [r, g, b]) {
  const { rgb } = readPpm(file);
  let n = 0;
  for (let i = 0; i < rgb.length; i += 3) {
    if (Math.abs(rgb[i] - r) < 40 && Math.abs(rgb[i + 1] - g) < 40 && Math.abs(rgb[i + 2] - b) < 40) n++;
  }
  return n;
}

(async () => {
  // Pictures of an earlier run would pass for this run's.
  fs.rmSync(OUT, { recursive: true, force: true });
  fs.mkdirSync(OUT, { recursive: true });
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-app-'));
  const env = { ...process.env, HOME: home, XDG_CONFIG_HOME: path.join(home, '.config') };
  const browser = await chromium.launch();
  let app = null;
  try {
    // 1. Pair the tablet with vitral-display alone.
    const display = spawn(path.join(ROOT, 'target/release/vitral-display'), ['--mirror', '--web', '0.0.0.0:7421'],
      { env, stdio: ['pipe', 'ignore', 'pipe'] });
    let log = '';
    display.stderr.on('data', (d) => { log += d; });
    await wait(1500);
    const tablet = await browser.newContext({ locale: 'es-CO', screen: { width: 1180, height: 820 }, deviceScaleFactor: 2 });
    const page = await tablet.newPage();
    await page.goto(URL);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => (await overlay(page)) === '', 'the tablet did not pair');
    display.kill();
    await new Promise((r) => display.on('exit', r));
    console.log('app-test: the tablet is paired');

    // 2. The application shares; the tablet comes back by itself.
    const shots = ['1.5:waiting', '9:live', '18:pairing'].map((s) => {
      const [at, name] = s.split(':');
      return `${at}:${path.join(OUT, name + '.ppm')}`;
    }).join(',');
    // The application is a window of the GNOME session: Mutter's Wayland
    // socket, which the headless session does not announce.
    const runtime = process.env.XDG_RUNTIME_DIR;
    const socket = fs.readdirSync(runtime).find((f) => /^wayland-\d+$/.test(f));
    if (!socket) throw new Error('GNOME has no Wayland socket');
    app = spawn(path.join(ROOT, 'target/release/vitral'), [], {
      cwd: ROOT,
      env: {
        ...env, WAYLAND_DISPLAY: socket, LANG: 'es_CO.UTF-8', VITRAL_APP_START: 'share', VITRAL_APP_SCREENSHOTS: shots,
      },
      stdio: 'inherit',
    });
    await until(async () => (await overlay(page)) === '', 'the tablet did not come back', 300);
    console.log('app-test: the tablet shows the screen again');

    // 3. A new device asks to pair while the application runs, once the
    // picture of the tablet live is taken.
    await until(async () => fs.existsSync(path.join(OUT, 'live.ppm')), 'no picture of the tablet live', 300);
    const phone = await browser.newContext({ locale: 'es-CO', screen: { width: 390, height: 844 }, deviceScaleFactor: 3 });
    const second = await phone.newPage();
    await second.goto(URL);
    await second.locator('.code').textContent({ timeout: 20000 });
    await until(async () => fs.existsSync(path.join(OUT, 'pairing.ppm')), 'no picture of the pairing question', 300);
    await wait(1000);

    const green = count(path.join(OUT, 'live.ppm'), [52, 211, 120]);
    if (green < 20) throw new Error('the application does not show the tablet live');
    const qr = count(path.join(OUT, 'live.ppm'), [245, 245, 245]);
    if (qr < 2000) throw new Error('the application shows no QR code');
    console.log(`app-test: pictures in ${OUT}; the tablet shows live (${green} green pixels)`);
    console.log('app-test: PASS');
  } catch (e) {
    console.error('app-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    if (app) app.kill();
    await browser.close();
    fs.rmSync(home, { recursive: true, force: true });
  }
})();
