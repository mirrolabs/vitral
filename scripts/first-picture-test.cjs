// SPDX-License-Identifier: AGPL-3.0-only
//
// How soon the published receiver page shows the screen over WebTransport,
// measured in a real browser (Chromium through Playwright), as a phone that
// scans the computer's QR code: the page is served over HTTPS from another
// origin, as the website serves it, and links to the sender by the address
// its QR code carries. Three cases, each printed and checked against a bound:
//
// - first connection, no stored pairing: from the code typed on the sender
//   to the first picture;
// - known device, three times: from the page's start to its first picture,
//   as the page itself counts it (its `startup()` hook);
// - a sender that is silent for LATE_MS between its greeting and its first
//   picture, as Windows is while it adds a display or gives it the device's
//   size (vitral-demo only): the page must wait on the same link, not open
//   another, and show the picture as soon as it comes.
//
// The page's own account of where the time went ("vitral: steps (ms): ...")
// is printed with each case.
//
// Usage: node scripts/first-picture-test.cjs
//          (after scripts/build-web.sh and cargo build --release --bin vitral-demo)
//        SENDER=display scripts/sway-test.sh scripts/first-picture-test.cjs
//          (vitral-display in a headless Sway session: a real sender that adds
//          a monitor for the browser; after cargo build --release --bin vitral-display)
// Environment: SENDER (demo, the default, or display), BOUND_MS (the most a
// first picture may take, default 2000), LATE_MS (default 4000), SLOW (how
// many times slower the browser runs: bounds are that many times longer),
// RELAY (the link goes through scripts/lossy-udp.py, a crowded Wi-Fi: its
// arguments after the ports, separated by commas, as "20,60,0.02,40"), CPU
// (the page's processor slowed this many times, as a phone's), PAGES (a site
// built by scripts/build-pages.sh, instead of one made of the built page),
// WIDTH and HEIGHT (the demo's screen, default 640x360), PORT (default 47480), PAGES_PORT (47481), RELAY_PORT (47482).

const { spawn } = require('child_process');
const dgram = require('dgram');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const { servePages } = require('./lab/site.cjs');
const { throughRelay } = require('./lab/relay.cjs');

const ROOT = path.resolve(__dirname, '..');
const SENDER = process.env.SENDER || 'demo';
const SLOW = Number(process.env.SLOW || 1);
const BOUND_MS = Number(process.env.BOUND_MS || 2000) * SLOW;
const LATE_MS = Number(process.env.LATE_MS || 4000);
const RELAY = process.env.RELAY || '';
const CPU = Number(process.env.CPU || 1);
const DEAD_USB = !!process.env.DEAD_USB;
const DEAD_PORT = process.env.DEAD_PORT || '47483';
const PORT = process.env.PORT || '47480';
const WIDTH = process.env.WIDTH || '640';
const HEIGHT = process.env.HEIGHT || '360';
const PAGES_PORT = process.env.PAGES_PORT || '47481';
const RELAY_PORT = process.env.RELAY_PORT || '47482';
const PAGE_URL = `https://localhost:${PAGES_PORT}/receiver/`;
const WEB = path.join(ROOT, 'crates/vitral-web/dist');

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

// A sender, its log, and a way to wait for a line of it.
function start(program, args) {
  const child = spawn(path.join(ROOT, 'target/release', program), args, { stdio: ['pipe', 'inherit', 'pipe'] });
  const sender = { child, log: '', ended: new Promise((r) => child.on('exit', r)) };
  child.stderr.on('data', (d) => {
    sender.log += d;
    if (process.env.VERBOSE) process.stderr.write(d);
  });
  sender.until = async (pattern, what, ms = 20000 * SLOW) => {
    for (let t = 0; t < ms; t += 50) {
      const m = sender.log.match(pattern);
      if (m) return m;
      await wait(50);
    }
    throw new Error(`${program}: ${what}`);
  };
  return sender;
}

// The sender's arguments: the demo serves one link and ends; vitral-display
// serves them all until its input ends.
function sender(dir, late) {
  const common = ['--web', `127.0.0.1:${PORT}`, '--web-root', WEB, '--identity-dir', path.join(dir, 'sender'),
    '--web-page', PAGE_URL];
  if (SENDER === 'display') return start('vitral-display', [...common, '--until-input-ends']);
  return start('vitral-demo', [...common, '--width', WIDTH, '--height', HEIGHT, '--fps', '30',
    '--seconds', String(Math.ceil((late + 8000 * SLOW) / 1000)), '--first-picture-after', String(late),
    '--scenario', 'typing']);
}

// When the page's first picture showed, in ms since it started, and how many
// links it opened; null until it shows.
async function startup(page) {
  return page.evaluate(async () => {
    try {
      const shown = await (await import('./vitral_web.js')).startup();
      return shown && shown[0] !== null ? shown : null;
    } catch (e) {
      return null;
    }
  }).catch(() => null);
}

async function firstPicture(page, ms) {
  for (let t = 0; t < ms; t += 25) {
    const shown = await startup(page);
    if (shown) return { ms: Math.round(shown[0]), links: shown[1] };
    await wait(25);
  }
  throw new Error(`no picture within ${ms} ms`);
}

// The page's account of where the time went, and the sender's, from the
// sender's log.
function steps(log, from) {
  return log.slice(from).split('\n')
    .filter((l) => /receiver says: vitral: (first picture|steps)|first picture sent/.test(l))
    .map((l) => `  ${l.replace(/^.*receiver says: /, '')}`).join('\n');
}

function check(what, ms, bound) {
  console.log(`first-picture-test: ${what}: ${ms} ms (bound ${bound} ms)`);
  if (ms > bound) throw new Error(`${what} took ${ms} ms, more than ${bound} ms`);
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-first-'));
  let site = process.env.PAGES ? path.resolve(process.env.PAGES) : path.join(dir, 'pages');
  if (!process.env.PAGES) fs.cpSync(WEB, path.join(site, 'receiver'), { recursive: true });
  site = servePages(site, dir, PAGES_PORT);
  const browser = await chromium.launch();
  // Where the dead USB link goes: a port that takes datagrams and never
  // answers, as an address the network carries nowhere.
  const dead = DEAD_USB ? dgram.createSocket('udp4') : null;
  if (dead) dead.bind(Number(DEAD_PORT), '127.0.0.1');
  // Links a page opens to show the screen: one, and one more after a dead
  // USB link.
  const LINKS = DEAD_USB ? 2 : 1;
  let relay = null;
  let current = null;
  try {
    const context = await browser.newContext({
      ignoreHTTPSErrors: true, screen: { width: 1280, height: 800 }, viewport: { width: 1280, height: 800 },
    });
    const page = await context.newPage();
    page.on('pageerror', (e) => console.error('page error:', e));
    if (CPU > 1) {
      const cdp = await context.newCDPSession(page);
      await cdp.send('Emulation.setCPUThrottlingRate', { rate: CPU });
    }
    // The address the QR code carries, through the crowded Wi-Fi if asked.
    const address = async (s) => {
      let url = (await s.until(/open (\S+#v=0\S+)/, 'printed no page address'))[1];
      // A USB link named first that never answers, as a cable unplugged
      // since the QR code was shown, whose address the phone's Wi-Fi then
      // carries nowhere: the page must soon try the network.
      if (DEAD_USB) url += `&u=127.0.0.1:${DEAD_PORT}`;
      if (!RELAY) return url;
      if (!relay) {
        const hash = url.indexOf('#');
        const through = await throughRelay(url.slice(hash), RELAY_PORT, RELAY);
        relay = { process: through.relay, url: url.slice(0, hash) + through.fragment };
      }
      return relay.url;
    };
    // A new sender for each case with the demo, one for all with
    // vitral-display; the page is closed first, so that it does not link to
    // the new sender before it starts again.
    const next = async (late) => {
      await page.goto('about:blank');
      if (current && SENDER !== 'display') {
        current.child.kill();
        await current.ended;
        current = null;
      }
      current = current || sender(dir, late);
      return current;
    };

    // First connection: the page shows a code, the sender's user types it.
    let s = await next(0);
    const url = await address(s);
    let from = s.log.length;
    await page.goto(url);
    const code = (await page.locator('.code').textContent({ timeout: 20000 * SLOW })).replace(/\D/g, '');
    const typed = Date.now();
    s.child.stdin.write(`${code}\n`);
    const paired = await firstPicture(page, 20000 * SLOW);
    const pairedMs = Date.now() - typed;
    await wait(300);
    console.log(steps(s.log, from));
    check('first connection, from the code typed to the first picture', pairedMs, BOUND_MS);
    console.log(`first-picture-test: (the page says ${paired.ms} ms after it started, `
      + 'its pairing code shown and typed meanwhile)');

    // A known device: the page's start to its first picture, on one link.
    for (let i = 1; i <= 3; i++) {
      s = await next(0);
      await address(s);
      from = s.log.length;
      await page.goto(url);
      const known = await firstPicture(page, 20000 * SLOW);
      await wait(300);
      console.log(steps(s.log, from));
      check(`known device, run ${i}, from the page's start to its first picture`, known.ms, BOUND_MS);
      if (known.links !== LINKS) throw new Error(`the page opened ${known.links} links`);
    }

    if (SENDER !== 'display') {
      // A sender silent between its greeting and its first picture: the
      // page waits on its link, which the demo, serving one, needs.
      s = await next(LATE_MS);
      await address(s);
      from = s.log.length;
      await page.goto(url);
      const late = await firstPicture(page, (LATE_MS + 20000) * SLOW);
      await wait(300);
      console.log(steps(s.log, from));
      if (late.links !== LINKS) throw new Error(`the page opened ${late.links} links while the sender prepared`);
      if (/opened again/.test(s.log.slice(from))) throw new Error('the page opened its link again');
      check(`a sender silent for ${LATE_MS} ms, the first picture after that`, late.ms - LATE_MS, BOUND_MS);
    }
    console.log('first-picture-test: PASS');
  } catch (e) {
    console.error('first-picture-test: FAIL:', e.message);
    if (current) console.error(current.log.split('\n').filter((l) => !/[█▀▄]/.test(l)).slice(-30).join('\n'));
    process.exitCode = 1;
  } finally {
    if (current) {
      current.child.stdin.end();
      current.child.kill();
    }
    if (relay) relay.process.kill('SIGTERM');
    if (dead) dead.close();
    site.close();
    await browser.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
