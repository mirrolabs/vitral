// SPDX-License-Identifier: AGPL-3.0-only
//
// A link that carries nothing for a moment, as a phone's Wi-Fi that dozes,
// heals by itself: the page keeps it, and closes the link it opened beside
// it (src/standby.rs), so the sender keeps its session and sends no new
// first picture; a link that stays dead is still replaced. vitral-display
// serves a monitor in a headless Sway session whose bar changes ten times a
// second; the published page (served over HTTPS from another origin) shows
// it over WebTransport through scripts/lossy-udp.py. Each stall is made in
// one of two ways:
//
// - cut: the relay drops every datagram both ways for the stall's length;
// - stop: the sender's process is stopped (SIGSTOP) for that long.
//
// For each, the test prints the links the page opened, how long after the
// stall ended the picture moved again, and whether the sender let go of
// the link. A stall of SHORT_MS or less must open no link and must let the
// picture move again within MOVES_MS; a longer one must have it move again
// within LONG_MOVES_MS, as long as Chrome holds the sessions of a page whose
// sessions failed (src/throttle.rs).
//
// Usage: BAR_STATUS='while :; do date +%T.%N | cut -c1-10; sleep 0.1; done' \
//          NO_BUILD=1 scripts/sway-test.sh scripts/short-stall-test.cjs
//        (after scripts/build-web.sh and cargo build --release --bin vitral-display)
// Environment: STALLS (seconds, default "1,2,3,10"), MODES (default
// "cut,stop"), CHECK (0 only prints), SHORT_MS (default 3000), MOVES_MS
// (default 1500), LONG_MOVES_MS (default 60000), WEB (the built page),
// DISPLAY_BIN (vitral-display), PORT (default 47520), PAGES_PORT (47521),
// RELAY_PORT (47522).

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const { servePages } = require('./lab/site.cjs');
const { throughRelay } = require('./lab/relay.cjs');

const ROOT = path.resolve(__dirname, '..');
const WEB = process.env.WEB || path.join(ROOT, 'crates/vitral-web/dist');
const DISPLAY_BIN = process.env.DISPLAY_BIN || path.join(ROOT, 'target/release/vitral-display');
const STALLS = (process.env.STALLS || '1,2,3,10').split(',').map(Number);
const MODES = (process.env.MODES || 'cut,stop').split(',');
const CHECK = process.env.CHECK !== '0';
const SHORT_MS = Number(process.env.SHORT_MS || 3000);
const MOVES_MS = Number(process.env.MOVES_MS || 1500);
const LONG_MOVES_MS = Number(process.env.LONG_MOVES_MS || 60000);
const PORT = process.env.PORT || '47520';
const PAGES_PORT = process.env.PAGES_PORT || '47521';
const RELAY_PORT = process.env.RELAY_PORT || '47522';
const PAGE_URL = `https://localhost:${PAGES_PORT}/receiver/`;

const wait = (ms) => new Promise((r) => { setTimeout(r, ms); });

// The links the page opened, and the frames it applied: null if the page
// does not answer within a second.
async function counts(page) {
  const asked = page.evaluate(async () => {
    const web = await import('./vitral_web.js');
    const shown = await web.startup();
    const timings = await web.timings();
    return { links: shown ? shown[1] : 0, frames: timings ? timings[0] : 0 };
  }).catch(() => null);
  return Promise.race([asked, wait(1000).then(() => null)]);
}

// The counts, once the page answers.
async function known(page) {
  for (;;) {
    const c = await counts(page);
    if (c) return c;
  }
}

async function until(test, what, ms) {
  for (let t = 0; t < ms; t += 50) {
    if (await test()) return;
    await wait(50);
  }
  throw new Error(what);
}

// Ms from now until the page applied a frame after `frames`, or null.
async function movedAfter(page, frames, ms) {
  const from = Date.now();
  while (Date.now() - from < ms) {
    const c = await counts(page);
    if (c && c.frames > frames) return Date.now() - from;
    await wait(20);
  }
  return null;
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-short-stall-'));
  fs.cpSync(WEB, path.join(dir, 'pages', 'receiver'), { recursive: true });
  const site = servePages(path.join(dir, 'pages'), dir, PAGES_PORT);
  const display = spawn(DISPLAY_BIN, ['--web', `127.0.0.1:${PORT}`, '--web-root', WEB,
    '--identity-dir', path.join(dir, 'sender'), '--web-page', PAGE_URL, '--until-input-ends'],
  { stdio: ['pipe', 'ignore', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => {
    log += d;
    if (process.env.VERBOSE) process.stderr.write(d);
  });
  const browser = await chromium.launch();
  let relay = null;
  const results = [];
  try {
    await until(() => /open (\S+#v=0\S+)/.test(log), 'vitral-display printed no page address', 20000);
    const url = log.match(/open (\S+#v=0\S+)/)[1];
    const hash = url.indexOf('#');
    const through = await throughRelay(url.slice(hash), RELAY_PORT, '1000,200,0,2');
    relay = through.relay;
    const context = await browser.newContext({
      ignoreHTTPSErrors: true, screen: { width: 1024, height: 640 }, viewport: { width: 1024, height: 640 },
    });
    const page = await context.newPage();
    page.on('pageerror', (e) => console.error('page error:', e));
    await page.goto(url.slice(0, hash) + through.fragment);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(`${code}\n`);
    await until(async () => ((await counts(page)) || { frames: 0 }).frames > 20, 'the screen does not move', 30000);

    for (const mode of MODES) {
      for (const seconds of STALLS) {
        // A steady link first: frames arrive.
        await wait(4000);
        const before = await known(page);
        await until(async () => ((await counts(page)) || before).frames > before.frames + 5,
          'the screen does not move before the stall', 20000);
        const from = log.length;
        const start = await known(page);
        if (mode === 'cut') relay.kill('SIGUSR1');
        else display.kill('SIGSTOP');
        await wait(seconds * 1000);
        const during = (await counts(page)) || start;
        if (mode === 'cut') relay.kill('SIGUSR2');
        else display.kill('SIGCONT');
        const moved = await movedAfter(page, during.frames, LONG_MOVES_MS + 10000);
        await wait(3000);
        const after = await known(page);
        const said = log.slice(from);
        const result = {
          mode,
          seconds,
          links: after.links - start.links,
          moved,
          sessions: (said.match(/a browser reached this computer by WebTransport/g) || []).length,
          dropped: /stopped answering|it ended with \d+ frames unanswered/.test(said),
        };
        results.push(result);
        console.log(`short-stall-test: ${mode} ${seconds} s: ${result.links} links opened, `
          + `the picture moved again ${moved === null ? 'never' : `${moved} ms`} after the stall, `
          + `${result.sessions} sessions reached the sender, `
          + `the sender ${result.dropped ? 'let go of' : 'kept'} the link`);
        const notes = said.split('\n').filter((l) => /receiver says: (nothing arrived|the link)|no answer for|answers again|stopped answering|turned away/.test(l));
        for (const n of notes) console.log(`  ${n.replace(/^.*receiver says: /, 'page: ').slice(0, 200)}`);
      }
    }
    if (CHECK) {
      for (const r of results) {
        const what = `${r.mode} ${r.seconds} s`;
        if (r.moved === null) throw new Error(`${what}: the picture never moved again`);
        if (r.seconds * 1000 <= SHORT_MS) {
          if (r.links > 0) throw new Error(`${what}: the page opened ${r.links} links`);
          if (r.moved > MOVES_MS) throw new Error(`${what}: the picture moved again after ${r.moved} ms`);
        } else if (r.moved > LONG_MOVES_MS) {
          throw new Error(`${what}: the picture moved again after ${r.moved} ms`);
        }
      }
    }
    console.log('short-stall-test: PASS');
  } catch (e) {
    console.error('short-stall-test: FAIL:', e.message);
    console.error(log.split('\n').filter((l) => !/[█▀▄]/.test(l)).slice(-40).join('\n'));
    process.exitCode = 1;
  } finally {
    display.kill('SIGCONT');
    display.stdin.end();
    display.kill();
    if (relay) relay.kill('SIGTERM');
    site.close();
    await browser.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
