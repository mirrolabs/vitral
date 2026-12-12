// SPDX-License-Identifier: AGPL-3.0-only
//
// A page seen again after a while hidden keeps its link if the link went on
// bringing data meanwhile, as a tab left for another while the computer's
// sound plays: no new link, which would cut the sound and send the screen
// again. A page whose link brought nothing meanwhile, as a phone that
// slept, opens a new link at once instead of waiting for the browser to
// notice that its old link died (the demo is stopped while the page is
// hidden); a short hide opens none. vitral-demo serves the page, which
// keeps its link in the page (?engine=page) so that the links it opens are
// counted; its visibility is set as a browser sets it.
//
// Then a phone asleep while its computer was away, as the published page
// links: from another origin over HTTPS (scripts/lab/site.cjs), over
// WebTransport, with the link in a worker. The page is hidden and frozen
// (DevTools' lifecycle state) while the computer is away for 40 s; its
// link keeps trying, and Chrome counts each session that fails against the
// page, holding its next sessions longer each time (src/throttle.rs). The
// computer comes back, and the page, seen again, must reach it within 5 s
// and show the screen: a page that gave up the sessions Chrome held back
// never reached it again, while a new tab did at once. Looking for the
// computer longer than 10 s, the page says what to check, with one button,
// while it keeps looking; the button connects at once once the computer is
// back. The demo ends with its link, and is started again as a sender keeps
// serving.
//
// Usage: node scripts/resume-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const { servePages } = require('./lab/site.cjs');

const PORT = process.env.PORT || '47442';
const WT_PORT = process.env.WT_PORT || '47446';
const PAGES_PORT = process.env.PAGES_PORT || '47447';
const ROOT = path.resolve(__dirname, '..');
const DIST = path.join(ROOT, 'crates/vitral-web/dist');
// How long the computer is away while the phone sleeps.
const AWAY_MS = Number(process.env.AWAY_MS || 40000);

// Sets the page's visibility as a browser sets it.
const setHidden = (page, h) => page.evaluate((h) => {
  Object.defineProperty(document, 'hidden', { configurable: true, get: () => h });
  Object.defineProperty(document, 'visibilityState', {
    configurable: true, get: () => (h ? 'hidden' : 'visible'),
  });
  document.dispatchEvent(new Event('visibilitychange'));
}, h);

const showing = (page, timeout) => page.waitForFunction(
  () => document.getElementById('overlay').style.display === 'none', null, { timeout });

// A sender over WebTransport for the published page: the demo, started again
// whenever its link ends, while `up`.
function sender(dir, pageUrl) {
  const s = { up: true, log: '', demo: null };
  s.start = () => {
    s.up = true;
    s.demo = spawn(path.join(ROOT, 'target/release/vitral-demo'), [
      '--web', `127.0.0.1:${WT_PORT}`, '--web-root', DIST, '--identity-dir', dir,
      '--web-page', pageUrl, '--width', '640', '--height', '360', '--fps', '30',
      '--frames', '1000000', '--scenario', 'typing',
    ], { stdio: ['pipe', 'ignore', 'pipe'] });
    s.demo.stderr.on('data', (d) => { s.log += d; });
    s.demo.on('exit', () => { if (s.up) setTimeout(() => { if (s.up) s.start(); }, 200); });
  };
  s.stop = () => { s.up = false; s.demo.kill(); };
  s.sessions = () => (s.log.match(/reached this computer by WebTransport from/g) || []).length;
  s.start();
  return s;
}

async function asleep(browser, dir) {
  const site = path.join(dir, 'site');
  fs.mkdirSync(site);
  fs.symlinkSync(DIST, path.join(site, 'receiver'));
  const server = servePages(site, dir, PAGES_PORT);
  const pageUrl = `https://localhost:${PAGES_PORT}/receiver/`;
  const s = sender(path.join(dir, 'wt'), pageUrl);
  const context = await browser.newContext({ ignoreHTTPSErrors: true });
  try {
    const page = await context.newPage();
    for (let i = 0; i < 50 && !/open (\S+#v=0\S+)/.test(s.log); i++) await page.waitForTimeout(100);
    const address = s.log.match(/open (\S+#v=0\S+)/);
    if (!address) throw new Error('the demo printed no page address for WebTransport');
    await page.goto(`${pageUrl}${address[1].replace(/^[^#]*/, '')}`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    s.demo.stdin.write(code + '\n');
    await showing(page, 20000);
    const engine = await page.evaluate(async () => (await import('./vitral_web.js')).engine());
    if (engine !== 'worker') throw new Error(`the link runs in the ${engine}, not a worker`);

    // The phone sleeps; the computer goes away meanwhile, and comes back.
    const cdp = await context.newCDPSession(page);
    await setHidden(page, true);
    await cdp.send('Page.setWebLifecycleState', { state: 'frozen' });
    s.stop();
    await page.waitForTimeout(AWAY_MS);
    s.start();
    await page.waitForTimeout(2000);
    await cdp.send('Page.setWebLifecycleState', { state: 'active' });
    const before = s.sessions();
    const seen = Date.now();
    await setHidden(page, false).catch(() => {});
    while (s.sessions() === before && Date.now() - seen < 5000) await page.waitForTimeout(50);
    if (s.sessions() === before) {
      throw new Error('seen again, the page did not reach the computer within 5 s');
    }
    const reached = Date.now() - seen;
    await showing(page, 15000);
    const shown = Date.now() - seen;

    // Away again while seen: after 10 s the page says what to check, with one
    // button, and keeps looking; the computer back, the button connects.
    s.stop();
    const away = Date.now();
    await page.waitForFunction(() => {
      const overlay = document.getElementById('overlay');
      const said = overlay.querySelector('.status')?.textContent || '';
      return overlay.style.display !== 'none' && /^Can't find the computer/.test(said);
    }, null, { timeout: 25000 });
    const helped = Date.now() - away;
    if (helped < 9000) throw new Error(`the page said what to check ${helped} ms after the computer went away`);
    if (await page.locator('#overlay .take-back').count() !== 1) throw new Error('no button to connect again');
    await page.waitForTimeout(10000);
    s.start();
    await page.waitForTimeout(500);
    const tapped = Date.now();
    await page.click('#overlay .take-back', { timeout: 1000 });
    await showing(page, 5000);
    console.log(`resume-test: over WebTransport, seen again after ${AWAY_MS / 1000} s asleep, ` +
      `reached the computer in ${reached} ms and showed the screen in ${shown} ms; ` +
      `said what to check after ${helped} ms; connected ${Date.now() - tapped} ms after a tap`);
  } finally {
    s.stop();
    server.close();
    await context.close();
  }
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-resume-'));
  const demo = spawn(path.join(ROOT, 'target/release/vitral-demo'), [
    '--web', `127.0.0.1:${PORT}`, '--web-root', DIST,
    '--identity-dir', dir, '--width', '640', '--height', '360', '--fps', '30',
    '--frames', '100000', '--scenario', 'typing',
  ], { stdio: ['pipe', 'ignore', 'ignore'] });
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    // Counts the links the page opens.
    await page.addInitScript(() => {
      const Native = window.WebSocket;
      window.linksOpened = 0;
      window.WebSocket = function (...args) {
        window.linksOpened += 1;
        return new Native(...args);
      };
      Object.assign(window.WebSocket, Native);
      window.WebSocket.prototype = Native.prototype;
    });
    await new Promise((r) => setTimeout(r, 1500));
    await page.goto(`http://127.0.0.1:${PORT}/?engine=page`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    demo.stdin.write(code + '\n');
    await showing(page, 20000);
    const links = () => page.evaluate(() => window.linksOpened);
    const hidden = (h) => setHidden(page, h);

    const first = await links();
    await hidden(true);
    await page.waitForTimeout(500);
    await hidden(false);
    await page.waitForTimeout(1500);
    if ((await links()) !== first) throw new Error('a short hide linked again');

    // Hidden for long while its link lives: the link is kept.
    await hidden(true);
    await page.waitForTimeout(3300);
    await hidden(false);
    await page.waitForTimeout(1500);
    if ((await links()) !== first) throw new Error('a page whose link lived linked again when seen');
    await showing(page, 1000);
    console.log('resume-test: hidden for 3.3 s with a live link, the page kept it');

    // Hidden while its link brings nothing: a new link at once.
    await hidden(true);
    demo.kill('SIGSTOP');
    await page.waitForTimeout(3300);
    const shown = Date.now();
    await hidden(false);
    while ((await links()) === first && Date.now() - shown < 3000) await page.waitForTimeout(25);
    demo.kill('SIGCONT');
    if ((await links()) === first) throw new Error('the page did not link again when seen');
    console.log(`resume-test: linked again ${Date.now() - shown} ms after being seen`);
    await page.close();
    demo.kill();

    // The test's site certificate is taken, so that the page's worker
    // loads; the sender's is named by its fingerprint as ever.
    const trusting = await chromium.launch({ args: ['--ignore-certificate-errors'] });
    try {
      await asleep(trusting, dir);
    } finally {
      await trusting.close();
    }
    console.log('resume-test: PASS');
  } finally {
    await browser.close();
    demo.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})().catch((e) => {
  console.error(`resume-test: FAIL: ${e.message}`);
  process.exit(1);
});
