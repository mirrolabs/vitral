// SPDX-License-Identifier: AGPL-3.0-only
//
// End-to-end test of the web receiver in a real browser (Chromium through
// Playwright): vitral-demo serves the page with --web, the browser shows a
// pairing code, the test types it into the demo, and at the end the picture
// the browser composed must equal the demo's snapshot byte for byte. A stray
// Enter and a wrong code are tried first: the sender asks again, and the
// page waits for its user, then shows a new code once its button is pressed.
// A second run reconnects without a code, as a paired device.
//
// Usage: node scripts/web-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)
// Environment: FRAMES (default 120), SLOW (how many times slower the browser
// runs, as under emulation: waits and timeouts are that many times longer;
// default 1), PORT (default 47440), RENDERER (webgl or
// 2d; by default the page chooses), ENGINE (page keeps the link in the page;
// by default it runs in a worker), TRANSPORT (webtransport opens the page
// with the address the demo's QR code carries, as a page from a website
// would connect; by default the page uses the WebSocket of the sender that
// served it), PAGES (a site built by scripts/build-pages.sh: it is served
// over HTTPS from another origin, as the website would serve it, with a
// certificate made for the test, and the page under /receiver/ connects over
// WebTransport; implies TRANSPORT=webtransport; needs openssl), CDP (the
// DevTools address of a browser already running, used instead of starting
// one: scripts/arm-test.sh runs an ARM Chromium under emulation), WIDTH and
// HEIGHT (the picture, default 640 by 360), RELAY
// (with TRANSPORT=webtransport, the link goes through scripts/lossy-udp.py,
// a crowded Wi-Fi: its arguments after the ports, separated by commas, as
// "40,30,0.005,3" for 40 Mbit/s, a 30 ms queue, 0.5 % lost and 3 ms each
// way; RELAY_PORT, default 47470), USB (this computer's address on a USB
// link, or on a virtual interface named usb0 that stands in for one,
// docs/usb.md: the demo listens on every address, the page opens it
// there, or with TRANSPORT=webtransport finds it first in its address, and
// both must say the link goes over USB; with USB_GONE=1 the address is not
// reachable, as a cable unplugged, and the page must link through the
// network instead).

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const { servePages } = require('./lab/site.cjs');
const { throughRelay } = require('./lab/relay.cjs');

const FRAMES = process.env.FRAMES || '120';
// How many times slower the browser runs than here, as under emulation:
// waits and timeouts are that many times longer.
const SLOW = Number(process.env.SLOW || 1);
const RENDERER = process.env.RENDERER || '';
const ENGINE = process.env.ENGINE || '';
const PORT = process.env.PORT || '47440';
const PAGES = process.env.PAGES || '';
const PAGES_PORT = process.env.PAGES_PORT || '47460';
const RELAY = process.env.RELAY || '';
const RELAY_PORT = process.env.RELAY_PORT || '47470';
const USB = process.env.USB || '';
const USB_GONE = !!process.env.USB_GONE;
const TRANSPORT = PAGES ? 'webtransport' : process.env.TRANSPORT || 'websocket';
// Where the page comes from when it is not the demo's own.
const PAGE_URL = PAGES ? `https://localhost:${PAGES_PORT}/receiver/` : 'https://vitral.sh/receiver/';
const ROOT = path.resolve(__dirname, '..');
const DEMO = path.join(ROOT, 'target/release/vitral-demo');
const WIDTH = Number(process.env.WIDTH || 640);
const HEIGHT = Number(process.env.HEIGHT || 360);

function readPpm(file) {
  const data = fs.readFileSync(file);
  // "P6\n<w> <h>\n255\n" then RGB.
  let offset = 0;
  const fields = [];
  while (fields.length < 4) {
    let end = data.indexOf(0x0a, offset);
    fields.push(...data.slice(offset, end).toString().split(' '));
    offset = end + 1;
  }
  return { width: +fields[1], height: +fields[2], rgb: data.slice(offset) };
}

// Serves a built site over HTTPS, as a website would: plain files of a
// directory, with a certificate made for the test.
function runDemo(dir, snapshot) {
  const demo = spawn(DEMO, [
    '--web', `${USB ? '0.0.0.0' : '127.0.0.1'}:${PORT}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', path.join(dir, 'sender'),
    ...(TRANSPORT === 'webtransport' ? ['--web-page', PAGE_URL] : []), '--width', String(WIDTH), '--height', String(HEIGHT),
    '--fps', '30', '--frames', FRAMES, '--snapshot', snapshot, '--scenario', 'drag,scrolling,typing',
    '--accept-input',
  ], { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  demo.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const done = new Promise((resolve) => demo.on('exit', (code) => resolve(code)));
  return { demo, done, log: () => log };
}

async function compare(page, snapshot) {
  // Read everything at once, before the page starts reconnecting.
  const { rgba, canvasDiffers } = await page.evaluate(async () => {
    const m = await import('./vitral_web.js');
    const rgba = Array.from((await m.picture()) || []);
    const expected = (await m.presented()) || [];
    const got = m.shown() || [];
    let n = expected.length === got.length ? 0 : -1;
    for (let i = 0; n >= 0 && i < expected.length; i++) if (got[i] !== expected[i]) n++;
    return { rgba, canvasDiffers: n };
  });
  const { width, height, rgb } = readPpm(snapshot);
  if (width !== WIDTH || height !== HEIGHT) throw new Error(`snapshot is ${width}x${height}`);
  if (rgba.length !== width * height * 4) throw new Error(`browser picture has ${rgba.length} bytes`);
  let differ = 0;
  for (let i = 0; i < width * height; i++) {
    if (rgba[4 * i] !== rgb[3 * i] || rgba[4 * i + 1] !== rgb[3 * i + 1] || rgba[4 * i + 2] !== rgb[3 * i + 2]) differ++;
  }
  if (differ) throw new Error(`${differ} pixels differ from the sender's picture`);
  // The canvas is redrawn in parts; it must still show the full picture.
  if (canvasDiffers) throw new Error(`the canvas differs from the full picture (${canvasDiffers})`);
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-web-'));
  // CDP: a browser already running, such as an ARM build under emulation
  // (scripts/arm-test.sh), reached through its DevTools endpoint.
  const browser = process.env.CDP ? await chromium.connectOverCDP(process.env.CDP) : await chromium.launch();
  // The test's own site certificate is trusted; the sender's is not, and is
  // still named by its fingerprint.
  const page = await browser.newPage({ viewport: { width: 800, height: 500 }, ignoreHTTPSErrors: !!PAGES });
  page.on('pageerror', (e) => console.error('page error:', e));
  // Why the link worker stopped, as the page says it (www/main.js).
  const workerErrors = [];
  page.on('console', (m) => { if (m.text().startsWith('vitral: link worker:')) workerErrors.push(m.text()); });
  const site = PAGES ? servePages(path.resolve(PAGES), dir, PAGES_PORT) : null;
  let relay = null;
  try {
    if (site) {
      // Opened without a computer's address, the page asks for the QR code.
      await page.goto(PAGE_URL);
      await page.waitForFunction(() => /QR/.test(document.getElementById('overlay').textContent),
        null, { timeout: 20000 * SLOW });
      console.log('web-test: without an address, the published page asks for the QR code');
    }
    // First run: pairing with the code the page shows.
    const first = runDemo(dir, path.join(dir, 'first.ppm'));
    await new Promise((r) => setTimeout(r, 500));
    // RENDERER=webgl or 2d chooses how the page draws; by default it
    // chooses itself, which is the 2D canvas where WebGL runs in software.
    // The cursor as large as in the picture, which the canvas is compared with.
    const query = [RENDERER && `renderer=${RENDERER}`, ENGINE && `engine=${ENGINE}`].filter(Boolean).join('&');
    let fragment = '';
    if (TRANSPORT === 'webtransport') {
      // The demo prints the address its QR code carries.
      for (let i = 0; i < 50 && !/open (\S+#v=0\S+)/.test(first.log()); i++) await new Promise((r) => setTimeout(r, 100));
      const m = first.log().match(/open (\S+#v=0\S+)/);
      if (!m) throw new Error('the demo printed no page address for WebTransport');
      fragment = m[1].slice(m[1].indexOf('#'));
      if (USB) {
        // The USB link comes first, the network after it.
        if (!fragment.includes(`&u=${USB}:${PORT}`)) throw new Error(`the address names no USB link: ${fragment}`);
        // Gone: an address nothing answers at, as a cable unplugged; the
        // network is this machine's loopback, which the demo listens on too.
        if (USB_GONE) {
          fragment = fragment.replace(`&u=${USB}:${PORT}`, `&u=198.51.100.250:${PORT}`)
            .replace(/a=[^&]+/, `a=127.0.0.1:${PORT}`);
        }
        console.log(`web-test: the page's address names the USB link first (${USB})`);
      }
      if (RELAY) {
        // The page reaches the sender through the crowded Wi-Fi.
        ({ relay, fragment } = await throughRelay(fragment, RELAY_PORT, RELAY));
        console.log(`web-test: the link goes through a crowded Wi-Fi (${RELAY})`);
      }
    }
    // Over USB, the page the demo serves itself is opened on the cable.
    const host = USB && TRANSPORT === 'websocket' ? USB : '127.0.0.1';
    const origin = site ? PAGE_URL : `http://${host}:${PORT}/`;
    await page.goto(`${origin}${query ? `?${query}` : ''}${fragment}`);
    const readCode = async () =>
      (await page.locator('.code').textContent({ timeout: 20000 * SLOW })).replace(/\D/g, '');
    const wrong = await readCode();
    console.log(`web-test: the page shows pairing code ${wrong}`);
    // The waiting screen names the commit the page was built from, and the
    // name goes with it when the picture shows.
    const build = await page.evaluate(() => {
      const el = document.getElementById('build');
      const overlay = document.getElementById('overlay');
      const shown = [el.textContent, getComputedStyle(el).display];
      overlay.style.display = 'none';
      const hidden = getComputedStyle(el).display;
      overlay.style.display = 'flex';
      return [...shown, hidden];
    });
    if (!/^([0-9a-f]{7}|dev)$/.test(build[0]) || build[1] === 'none' || build[2] !== 'none') {
      throw new Error(`the build name is wrong: ${build.join(', ')}`);
    }
    console.log(`web-test: the waiting screen names build ${build[0]}`);
    // A stray Enter is asked again; a wrong code fails this attempt only.
    // The page then waits for its user (src/pairing.rs: a sender cannot try
    // code after code by itself), and shows a new code once asked.
    first.demo.stdin.write('\n' + (wrong === '000000' ? '111111' : '000000') + '\n');
    await page.waitForSelector('#overlay[data-status="unpaired"] .take-back', { timeout: 20000 * SLOW });
    if (await page.locator('.code').count()) throw new Error('the page shows a code by itself after a wrong one');
    await page.click('#overlay .take-back');
    await page.waitForFunction(
      (old) => { const c = document.querySelector('.code'); return c && c.textContent.replace(/\D/g, '') !== old; },
      wrong, { timeout: 20000 * SLOW });
    const code = await readCode();
    console.log(`web-test: after a wrong code the page shows a new one, ${code}`);
    first.demo.stdin.write(code + '\n');
    if (await first.done !== 0) throw new Error('the demo failed');
    await compare(page, path.join(dir, 'first.ppm'));
    const { renderer, engine } = await page.evaluate(async () => {
      const m = await import('./vitral_web.js');
      return { renderer: m.renderer(), engine: m.engine() };
    });
    if (RENDERER && renderer !== RENDERER) throw new Error(`the page draws with ${renderer}, not ${RENDERER}`);
    if (engine !== (ENGINE || 'worker')) {
      throw new Error(`the link runs in the ${engine}, not the ${ENGINE || 'worker'}`
        + (workerErrors.length ? `: ${workerErrors.join('; ')}` : ''));
    }
    const transport = await page.evaluate(async () => (await import('./vitral_web.js')).transport());
    if (transport !== TRANSPORT) throw new Error(`the link uses ${transport}, not ${TRANSPORT}`);
    console.log(`web-test: first run identical, pairing worked (drawn with ${renderer}, link in the ${engine}, over ${transport})`);
    if (USB) {
      const via = await page.evaluate(() => document.getElementById('via').dataset.via);
      const want = USB_GONE ? 'network' : 'usb';
      if (via !== want) throw new Error(`the page says it is linked through ${via || 'nothing'}, not ${want}`);
      const said = /connected to .* over USB/.test(first.log());
      if (said === USB_GONE) throw new Error(`the demo ${said ? 'says' : 'does not say'} the link went over USB`);
      console.log(`web-test: the page and the demo say the link went through ${want}`);
    }
    if (TRANSPORT === 'webtransport') {
      // The sender named the certificates of the weeks ahead; the page keeps
      // them, beyond the two its address named.
      const named = await page.evaluate(() =>
        (localStorage.getItem('vitral.sender') || '').split('h=')[1]?.split('&')[0].split(',').length || 0);
      if (named <= 2) throw new Error(`the page keeps ${named} certificates, not those ahead`);
      console.log(`web-test: the page keeps ${named} certificates of the weeks ahead`);
    }
    const stats = first.log().match(/total .*/);

    // Second run: the page reconnects by itself and needs no code.
    const second = runDemo(dir, path.join(dir, 'second.ppm'));
    second.demo.stdin.end();
    // A mouse driving the sender's pointer: the page shows the sender's
    // cursor picture as its own pointer, and the picture leaves it out.
    // The page reconnects a moment after the first run ends, and a frame may
    // be half received when the pictures are read: try for a few seconds.
    await page.waitForTimeout(1500 * SLOW);
    const box = await page.locator('#screen').boundingBox();
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    let local;
    for (let attempt = 0; attempt < 20 * SLOW; attempt++) {
      await page.mouse.move(box.x + box.width / 3 + attempt, box.y + box.height / 3);
      await page.waitForTimeout(250 * SLOW);
      local = await page.evaluate(async () => {
        const m = await import('./vitral_web.js');
        const [picture, presented] = await Promise.all([m.picture(), m.presented()]);
        let same = !!picture && !!presented && picture.length === presented.length;
        for (let i = 0; same && i < picture.length; i++) if (picture[i] !== presented[i]) same = false;
        return { css: getComputedStyle(document.getElementById('screen')).cursor, same };
      });
      if (local.css.startsWith('url("data:image/png') && local.same) break;
    }
    if (!local.css.startsWith('url("data:image/png')) throw new Error(`no local cursor: ${local.css} (same=${local.same})`);
    if (!local.same) throw new Error('the picture still includes the local cursor');
    console.log('web-test: the page shows the sender\'s cursor as its own pointer');
    // Away from the picture, the page's pointer drives nothing: the sender's
    // cursor is drawn in the picture again, wherever the sender puts it.
    await page.locator('#screen').dispatchEvent('pointerleave');
    await page.waitForTimeout(250 * SLOW);
    const away = await page.evaluate(() => getComputedStyle(document.getElementById('screen')).cursor);
    if (away.startsWith('url(')) throw new Error(`the page keeps the local cursor away from the picture: ${away}`);
    await page.locator('#screen').dispatchEvent('pointerenter');
    console.log('web-test: away from the picture, the sender\'s cursor is drawn in it');
    if (await second.done !== 0) throw new Error('the reconnection failed');
    await compare(page, path.join(dir, 'second.ppm'));
    console.log('web-test: second run identical, reconnected without a code');
    if (stats) console.log(`web-test: ${stats[0]}`);
    console.log('web-test: PASS');
  } catch (e) {
    console.error('web-test: FAIL:', e.message);
    await page.screenshot({ path: path.join(ROOT, 'target/web-test-failure.png') }).catch(() => {});
    process.exitCode = 1;
  } finally {
    if (relay) relay.kill('SIGTERM');
    if (site) site.close();
    await browser.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
