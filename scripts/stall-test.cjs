// SPDX-License-Identifier: AGPL-3.0-only
//
// A page or a decoder that falls behind never stops the link, in a real
// browser: the page (Chromium through Playwright) links to vitral-demo over
// WebTransport, as a phone does, and shows its video scene at 30 frames a
// second, in two runs, as a tablet that lost its link under a full-screen
// video (src/pace.rs):
//
// 1. a page slower than the link: it takes SLOW_PAGE ms (default 800) to
//    draw each million pixels, changes and video pictures alike (the
//    page's test option `?slow-page=`), so that it shows about 10 of the
//    demo's 30 pictures a second;
// 2. a decoder that stops: it hands over a picture at most every 30 ms, and
//    none after the first 40 (`?slow-decoder=30&decoder-stops=40`), as a
//    hardware decoder whose buffers are all held.
//
// The demo sends a frame only while fewer than three wait for their
// acknowledgement, as every sender does, so a page that stopped
// acknowledging would stop it. In each run, every second must carry
// frames, the page must keep its first link, keep reading it, answer within
// a second (a page whose messages pile up does not), keep at most about a
// screen for the page to draw, and keep its decoder's queue short.
//
// Usage: node scripts/stall-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)
// Environment: SECONDS (each run, default 12), SLOW_PAGE (default 800),
// TRANSPORT (webtransport, the default, or websocket), PORT (default 47465).

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const ROOT = path.resolve(__dirname, '..');
const PORT = process.env.PORT || '47465';
const SECONDS = Number(process.env.SECONDS || 12);
const SLOW_PAGE = Number(process.env.SLOW_PAGE || 800);
const TRANSPORT = process.env.TRANSPORT || 'webtransport';
const WIDTH = 1280;
const HEIGHT = 720;
// A decoder's queue past which it fell behind (www/video.js), and one more
// for the frame given then.
const MOST_QUEUED = 9;
const wait = (ms) => new Promise((r) => { setTimeout(r, ms); });

// One run: the demo, the page opened with `options`, and what both said.
async function run(page, dir, options, first) {
  // A page opened anew for the demo, not the last one linking again.
  await page.goto('about:blank');
  const demo = spawn(path.join(ROOT, 'target/release/vitral-demo'), [
    '--web', `127.0.0.1:${PORT}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', dir, '--web-page', 'https://vitral.sh/receiver/',
    '--width', String(WIDTH), '--height', String(HEIGHT), '--fps', '30',
    '--seconds', String(SECONDS), '--scenario', 'video', '--video', 'software',
    '--video-codec', 'vp9',
  ], { stdio: ['pipe', 'ignore', 'pipe'] });
  let log = '';
  demo.stderr.on('data', (d) => {
    log += d;
    if (process.env.VERBOSE) process.stderr.write(d);
  });
  const ended = new Promise((r) => { demo.on('exit', r); });
  const logs = [];
  const listen = (m) => logs.push(`${m.type()}: ${m.text()}`);
  page.on('console', listen);
  const said = { log: () => log, logs };
  try {
    await wait(500);
    let fragment = '';
    if (TRANSPORT === 'webtransport') {
      const m = log.match(/open (\S+#v=0\S+)/);
      if (!m) throw new Error('the demo printed no page address for WebTransport');
      fragment = m[1].slice(m[1].indexOf('#'));
    }
    await page.goto(`http://127.0.0.1:${PORT}/?${options}${fragment}`);
    if (first) {
      const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
      demo.stdin.write(code + '\n');
    } else {
      demo.stdin.end();
    }
    // What the page says of its link while the demo runs, every second;
    // a page too busy to answer within a second says nothing.
    const hook = (name) => Promise.race([
      page.evaluate(async (n) => (await import('./vitral_web.js'))[n](), name).catch(() => null),
      wait(1000).then(() => null),
    ]);
    const states = [];
    let transport = null;
    let startup = null;
    await page.waitForFunction(() => document.getElementById('overlay').style.display === 'none',
      null, { timeout: 20000 });
    while (demo.exitCode === null) {
      await wait(1000);
      const state = await hook('linkState');
      if (demo.exitCode !== null) break;
      states.push(state);
      transport = (await hook('transport')) || transport;
      startup = (await hook('startup')) || startup;
    }
    await ended;
    const rates = [...log.matchAll(/vitral-demo: video\s+(\d+) fps/g)].map((m) => Number(m[1]));
    return { states, transport, startup, rates, said };
  } finally {
    page.off('console', listen);
    demo.kill();
  }
}

// Checks a run; returns what the page said last.
function check(name, r) {
  const shown = r.states.filter(Boolean);
  console.log(`stall-test: ${name}: frames sent each second: ${r.rates.join(' ')}`);
  console.log(`stall-test: ${name}: the page, last: ${JSON.stringify(shown[shown.length - 1])}`);
  if (r.rates.length < SECONDS - 3) throw new Error('the demo reported too few seconds');
  const stalled = r.rates.slice(1).filter((n) => n < 3).length;
  if (stalled) throw new Error(`${stalled} seconds carried fewer than 3 frames: the link stalled`);
  const silent = r.states.length - shown.length;
  if (silent > 1) {
    throw new Error(`the page did not answer within a second ${silent} times of ` +
      `${r.states.length}: what it was handed piled up`);
  }
  if (r.transport !== TRANSPORT) throw new Error(`the link used ${r.transport}`);
  if (!r.startup || r.startup[1] !== 1) {
    throw new Error(`the page opened ${r.startup && r.startup[1]} links, not one`);
  }
  for (const s of shown) {
    if (s.msSinceRead > 1000) throw new Error(`the link was not read for ${s.msSinceRead} ms`);
    if (s.inPage > WIDTH * HEIGHT * 2) throw new Error(`the page had ${s.inPage} pixels to draw`);
    if (s.queue > MOST_QUEUED) throw new Error(`a decoder had ${s.queue} frames waiting`);
  }
  return shown[shown.length - 1];
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-stall-'));
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT } });
  let last = null;
  try {
    last = await run(page, dir, `slow-page=${SLOW_PAGE}`, true);
    const slow = check('a slow page', last);
    console.log(`stall-test: a page that draws a million pixels in ${SLOW_PAGE} ms kept the ` +
      `link: ${last.rates.slice(1).reduce((a, b) => a + b, 0)} frames, ${slow.reads} reads`);
    last = await run(page, dir, 'slow-decoder=30&decoder-stops=40', false);
    const decoder = check('a decoder that stops', last);
    if (!(decoder.behind > 0)) throw new Error('the page did not say its decoder fell behind');
    console.log(`stall-test: a decoder that stopped fell behind ${decoder.behind} times, its ` +
      `queue never past ${MOST_QUEUED}, and the link went on: ` +
      `${last.rates.slice(1).reduce((a, b) => a + b, 0)} frames`);
    console.log('stall-test: PASS');
  } catch (e) {
    console.error(`stall-test: FAIL: ${e.message}`);
    if (last) {
      for (const line of last.said.logs.slice(-20)) console.error('browser:', line);
      const lines = last.said.log().split('\n').filter((l) => /answer|says: vitral: (in|link)/.test(l));
      for (const line of lines.slice(-20)) console.error('demo:', line);
    }
    process.exitCode = 1;
  } finally {
    await browser.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
