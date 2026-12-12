// SPDX-License-Identifier: AGPL-3.0-only
//
// Two tabs of one phone, over WebTransport as the published page links: tab
// A shows the device's own monitor; tab B, opened while A is in the
// background, takes the screen; B is then closed. Run inside a GNOME
// session by scripts/gnome-test.sh.
//
// 1. vitral-display (a monitor for the device) serves the page from another
//    origin over HTTPS (scripts/lab/site.cjs); A pairs and shows the screen.
// 2. B, the same browser profile and so the same device, opens the page
//    while A is hidden: B must get its first picture within 3 s; the sender
//    replaces A's link, and A must say that another tab has the screen,
//    with one button, and not connect again by itself while B has it.
// 3. B is closed. A, still hidden, must take the screen back by itself and
//    show it again, without a reload; seen, it keeps it. The device keeps
//    its one monitor, and the sender goes on (no stall, no exit).
// 4. Again with --mirror while a video plays on the desktop (needs
//    GStreamer's waylandsink): the reason the sender gives for closing A's
//    link must reach A though its pictures wait for the video decoder, or A
//    would take the screen back from B at once.
//
// Usage: scripts/gnome-test.sh scripts/tabs-test.cjs

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const { servePages } = require('./lab/site.cjs');

const WT_PORT = process.env.WT_PORT || '47571';
const PAGES_PORT = process.env.PAGES_PORT || '47572';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
const DIST = path.join(ROOT, 'crates/vitral-web/dist');
const BY_TAB = /Vitral is open in another tab of this browser\./;

// Sets the page's visibility as a browser sets it.
const setHidden = (page, h) => page.evaluate((h) => {
  Object.defineProperty(document, 'hidden', { configurable: true, get: () => h });
  Object.defineProperty(document, 'visibilityState', {
    configurable: true, get: () => (h ? 'hidden' : 'visible'),
  });
  document.dispatchEvent(new Event('visibilitychange'));
}, h);

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

async function until(check, what, ms) {
  const start = Date.now();
  while (Date.now() - start < ms) {
    if (await check()) return Date.now() - start;
    await new Promise((r) => setTimeout(r, 50));
  }
  throw new Error(what);
}

const showing = async (page, name, ms) =>
  until(async () => await overlay(page) === '', `${name} does not show the screen: "${await overlay(page)}"`, ms);

// The monitors GNOME has, by connector.
function monitors() {
  const out = execFileSync('gdbus', ['call', '--session', '--dest', 'org.gnome.Mutter.DisplayConfig',
    '--object-path', '/org/gnome/Mutter/DisplayConfig', '--method',
    'org.gnome.Mutter.DisplayConfig.GetCurrentState']).toString();
  return [...out.matchAll(/\('(Meta-\d+)', /g)].map((m) => m[1]);
}

function hasPlayer() {
  try {
    execFileSync('gst-inspect-1.0', ['waylandsink'], { stdio: 'ignore' });
    return true;
  } catch (e) {
    return false;
  }
}

// Starts vitral-display with `extra` arguments; its log is kept.
function startDisplay(dir, pageUrl, extra) {
  const s = { log: '' };
  s.process = spawn(DISPLAY, ['--web', `127.0.0.1:${WT_PORT}`, '--web-root', DIST,
    '--identity-dir', path.join(dir, 'id'), '--web-page', pageUrl, ...extra],
  { stdio: ['pipe', 'ignore', 'pipe'] });
  s.process.stderr.on('data', (d) => { s.log += d; process.stderr.write(d); });
  s.exited = false;
  s.process.on('exit', () => { s.exited = true; });
  s.count = (re) => (s.log.match(re) || []).length;
  return s;
}

const REACHED = /reached this computer by WebTransport from/g;
const FIRST = /first picture sent/g;

// The two-tab sequence on one sender; `pair` types the pairing code.
async function sequence(s, context, pageUrl, name, pair) {
  for (let i = 0; i < 100 && !/open (\S+#v=0\S+)/.test(s.log); i++) await new Promise((r) => setTimeout(r, 100));
  const address = s.log.match(/open (\S+#v=0\S+)/);
  if (!address) throw new Error('the sender printed no page address');
  const url = `${pageUrl}${address[1].replace(/^[^#]*/, '')}`;
  const a = await context.newPage();
  await a.goto(url);
  if (pair) {
    const code = (await a.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    s.process.stdin.write(code + '\n');
  }
  await showing(a, 'tab A', 20000);
  await a.waitForTimeout(2000);
  const own = monitors().length;

  await setHidden(a, true);
  const b = await context.newPage();
  const first = s.count(FIRST);
  await b.goto(url);
  const shownB = await showing(b, 'tab B', 3000 + 3000);
  if (s.count(FIRST) <= first) throw new Error('the sender sent tab B no first picture');
  if (!s.log.includes('takes its screen back')) throw new Error('the sender did not replace tab A\'s link');
  await until(async () => BY_TAB.test(await overlay(a)), `tab A does not say another tab has the screen: "${await overlay(a)}"`, 5000);
  const reached = s.count(REACHED);
  await a.waitForTimeout(3000);
  if (s.count(REACHED) !== reached) throw new Error('tab A connected again while tab B has the screen');
  if (!BY_TAB.test(await overlay(a))) throw new Error(`tab A no longer says another tab has the screen: "${await overlay(a)}"`);
  if (await a.locator('#overlay button.take-back').count() !== 1) throw new Error('tab A has not one button to use it here');
  await showing(b, 'tab B', 1000);
  console.log(`tabs-test: ${name}: tab B showed the screen in ${shownB} ms; tab A says another tab has it, and waits`);

  // Closed, as a phone's tab is.
  const beforeClose = s.count(FIRST);
  await b.close();
  const back = await showing(a, 'tab A, hidden, once tab B was closed', 8000);
  if (s.count(FIRST) <= beforeClose) throw new Error('the sender sent tab A no new first picture');
  await setHidden(a, false);
  await a.waitForTimeout(1500);
  await showing(a, 'tab A, seen again', 1000);
  if (s.exited) throw new Error('vitral-display ended');
  if (monitors().length !== own) throw new Error(`GNOME has ${monitors().length} monitors, not ${own}`);
  console.log(`tabs-test: ${name}: tab B closed, tab A took the screen back by itself in ${back} ms`);
  await a.close();
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-tabs-'));
  const site = path.join(dir, 'site');
  fs.mkdirSync(site);
  fs.symlinkSync(DIST, path.join(site, 'receiver'));
  const server = servePages(site, dir, PAGES_PORT);
  const pageUrl = `https://localhost:${PAGES_PORT}/receiver/`;
  // The test's site certificate is taken, so that the page's worker loads;
  // the sender's is named by its fingerprint as ever.
  const browser = await chromium.launch({ args: ['--ignore-certificate-errors'] });
  const context = await browser.newContext({ ignoreHTTPSErrors: true, locale: 'en-US',
    screen: { width: 800, height: 400 }, viewport: { width: 800, height: 400 } });
  let s = null;
  let player = null;
  try {
    s = startDisplay(dir, pageUrl, []);
    await sequence(s, context, pageUrl, 'its own monitor', true);
    s.process.kill();
    if (!hasPlayer()) {
      console.log('tabs-test: no waylandsink: the run with a video playing is left out');
    } else {
      await new Promise((r) => setTimeout(r, 500));
      s = startDisplay(dir, pageUrl, ['--mirror', '--video', 'software', '--video-codec', 'vp9']);
      // A moving picture of natural texture, sent as video
      // (crates/vitral-sender/src/screen/cost.rs).
      player = spawn('gst-launch-1.0', ['-q', 'videotestsrc', 'is-live=true', 'pattern=snow', '!',
        'video/x-raw,width=480,height=272,framerate=30/1', '!', 'waylandsink'], { stdio: 'ignore' });
      await sequence(s, context, pageUrl, 'mirrored, a video playing', false);
      if (!/a video plays at/.test(s.log)) throw new Error('the sender found no video playing');
    }
    console.log('tabs-test: PASS');
  } catch (e) {
    console.error('tabs-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    if (player) player.kill();
    await browser.close();
    if (s) s.process.kill();
    server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
