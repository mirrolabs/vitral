// SPDX-License-Identifier: AGPL-3.0-only
//
// Measures how evenly a playing video shows in a real browser (Chromium
// through Playwright), and checks that the page shows every decoded picture.
// vitral-demo plays the video scene to the page, at most two frames in
// flight as a sender on Wi-Fi keeps them; the page's decoder hands each
// picture over later than the next frame arrives (`?late-decoder`), as a
// phone's hardware decoder does. The page must close no decoded picture
// unseen, replace none before it showed it, and show them evenly.
//
// Usage: node scripts/video-cadence-test.cjs   (after scripts/build-web.sh
//        and cargo build --release --bin vitral-demo)
// Environment: FRAMES (default 300), FPS (default 30), LATE (the decoder's
// delay in ms, default 45), IN_FLIGHT (default 2), PORT (default 47452),
// MEASURE (1 only prints the measures, and fails on nothing), JITTER (ms the
// link holds what the sender sends, once a second, as Wi-Fi does; default
// 0) and MBIT (the link's rate towards the page in Mbit/s; default none):
// with either, the page links through a relay in this script, on PORT + 1.
// FILM (off shows the video as it arrives, with no playout buffer; default
// on), TAP (ms after the page opened at which the test clicks on the
// screen; default never), STICKS (the most intervals over 54 ms the film may
// show once it played two seconds; default not checked), WHERE (1 lists
// the intervals over 54 ms and when they came) and CURSOR (moves has the
// demo move its cursor at every frame, as a user at the computer does: no
// film may begin then; default still).
//
// With JITTER=150 and IN_FLIGHT=6, a film plays through the link's pauses
// (docs/video.md, "A film's playout buffer"): STICKS=0 checks it, and
// FILM=off shows the same without the buffer. With TAP, the click must end
// film mode and release every frame that waited, at once, and the film must
// begin again later.

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const net = require('net');
const { chromium } = require('playwright');

const FRAMES = Number(process.env.FRAMES || 300);
const FPS = Number(process.env.FPS || 30);
const LATE = process.env.LATE || '45';
const IN_FLIGHT = process.env.IN_FLIGHT || '2';
const PORT = process.env.PORT || '47452';
const MEASURE = process.env.MEASURE === '1';
const JITTER = Number(process.env.JITTER || 0);
const MBIT = Number(process.env.MBIT || 0);
const FILM = process.env.FILM !== 'off';
const TAP = Number(process.env.TAP || 0);
const STICKS = process.env.STICKS === undefined ? null : Number(process.env.STICKS);
const CURSOR_MOVES = process.env.CURSOR === 'moves';
// An interval the eye takes for a stick, in ms: three frames of a 60 Hz
// screen, with the lateness of a present.
const STICK_MS = 50 + 4;
// How long the film plays before its sticks are counted, in ms: film mode
// begins after a second, and its delay grows for another half.
const SETTLED_MS = 2000;
const ROOT = path.resolve(__dirname, '..');
const DEMO = path.join(ROOT, 'target/release/vitral-demo');
// The share of the decoded pictures the page may leave unseen, and how much
// longer than the time between two frames an interval may be for all but
// one in twenty: a picture missed doubles its interval.
const MAX_UNSEEN = 0.02;
const MAX_P95 = 1.6;

// Relays the page's connections to the demo. What the demo sends is held
// for JITTER ms at the start of each second, and goes at MBIT at most.
function relay(listen, target) {
  const started = Date.now();
  return net.createServer((client) => {
    const server = net.connect(target, '127.0.0.1');
    // Each piece goes as it is written: held for the answer to the piece
    // before (Nagle's algorithm), frames reached the page two at a time.
    client.setNoDelay(true);
    server.setNoDelay(true);
    const queue = [];
    let free = 0;
    let timer = null;
    let closed = false;
    const pump = () => {
      timer = null;
      while (queue.length) {
        const now = Date.now();
        const held = JITTER - ((now - started) % 1000);
        const wait = Math.max(held, free - now);
        if (wait > 0) {
          timer = setTimeout(pump, wait);
          return;
        }
        const chunk = queue.shift();
        if (MBIT) free = Math.max(now, free) + (chunk.length * 8) / (MBIT * 1000);
        client.write(chunk);
      }
      // What the demo sent before it closed has all gone.
      if (closed) client.end();
    };
    server.on('data', (chunk) => {
      // In pieces a slow link sends one at a time.
      for (let at = 0; at < chunk.length; at += 1400) queue.push(chunk.subarray(at, at + 1400));
      if (!timer) pump();
    });
    client.on('data', (chunk) => server.write(chunk));
    server.on('close', () => {
      closed = true;
      if (!timer) pump();
    });
    const end = () => { client.destroy(); server.destroy(); clearTimeout(timer); };
    client.on('close', end);
    client.on('error', end);
    server.on('error', end);
  }).listen(listen, '127.0.0.1');
}

function percentile(sorted, p) {
  return sorted.length ? sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))] : 0;
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-cadence-'));
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 800, height: 500 } });
  const logs = [];
  page.on('console', (m) => logs.push(`${m.type()}: ${m.text()}`));
  const demo = spawn(DEMO, [
    '--web', `127.0.0.1:${PORT}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', path.join(dir, 'sender'), '--width', '640', '--height', '360',
    '--fps', String(FPS), '--frames', String(FRAMES), '--scenario', 'video',
    '--video', 'software', '--video-codec', 'vp9', '--max-in-flight', IN_FLIGHT, '--accept-input',
    ...(CURSOR_MOVES ? [] : ['--still-cursor']),
  ], { stdio: ['pipe', 'ignore', 'pipe'] });
  let log = '';
  demo.stderr.on('data', (d) => { log += d; });
  const done = new Promise((resolve) => demo.on('exit', (code) => resolve(code)));
  const through = JITTER || MBIT ? relay(Number(PORT) + 1, Number(PORT)) : null;
  const port = through ? Number(PORT) + 1 : PORT;
  try {
    await new Promise((r) => setTimeout(r, 500));
    await page.goto(`http://127.0.0.1:${port}/?renderer=webgl&late-decoder=${LATE}` +
      (FILM ? '' : '&film=off'));
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    demo.stdin.write(code + '\n');
    const linkState = () => page.evaluate(async () => (await import('./vitral_web.js')).linkState());
    let tapped = null;
    if (TAP) {
      await new Promise((r) => setTimeout(r, TAP));
      const before = await linkState();
      await page.mouse.click(400, 250);
      // Two frames of the screen later, nothing waits for its time.
      await new Promise((r) => setTimeout(r, 35));
      const after = await linkState();
      await new Promise((r) => setTimeout(r, 300));
      tapped = { before, after, later: await linkState() };
    }
    // The film's delay while it plays: read after the link closed, it is 0.
    let delay = 0;
    const sample = setInterval(() => {
      linkState().then((s) => { if (s.film) delay = s.filmDelayMs; }).catch(() => {});
    }, 500);
    const exit = await done;
    clearInterval(sample);
    if (exit !== 0) throw new Error(`the demo failed:\n${log}`);
    const [state, cadence, frames] = await page.evaluate(async () => {
      const m = await import('./vitral_web.js');
      return [await m.linkState(), Array.from(m.videoCadence()), await m.videoFrames()];
    });
    const [given, replaced] = cadence;
    const intervals = cadence.slice(2);
    if (!given || intervals.length < 10) {
      throw new Error(`of ${frames} frames decoded, the page showed ${given} pictures, ` +
        `and ${state.dropped} were closed unseen`);
    }
    intervals.sort((a, b) => a - b);
    const period = 1000 / FPS;
    const shown = given - replaced;
    const unseen = state.dropped + replaced;
    const mean = intervals.reduce((a, b) => a + b, 0) / intervals.length;
    const [p50, p95, max] = [0.5, 0.95, 1].map((p) => percentile(intervals, p));
    const late = intervals.filter((i) => i > 1.5 * period).length;
    // The sticks once the film settled, in the order shown.
    let played = 0;
    const settled = cadence.slice(2).filter((i) => (played += i) > SETTLED_MS);
    const sticks = settled.filter((i) => i > STICK_MS).length;
    if (process.env.WHERE) {
      let at = 0;
      const where = [];
      for (const i of cadence.slice(2)) {
        at += i;
        if (i > STICK_MS) where.push(`${i.toFixed(0)} ms at ${(at / 1000).toFixed(2)} s`);
      }
      console.log(`video-cadence-test: intervals over ${STICK_MS} ms: ${where.join(', ') || 'none'}`);
    }
    console.log(`video-cadence-test: ${frames} frames decoded at ${FPS} a second, the decoder ` +
      `${LATE} ms late, ${IN_FLIGHT} frames in flight` +
      (JITTER ? `, the link held ${JITTER} ms a second` : '') + (MBIT ? `, at ${MBIT} Mbit/s` : '') +
      `: ${shown} pictures shown, ` +
      `${state.dropped} closed unseen, ${replaced} replaced before shown; ` +
      `${(1000 / mean).toFixed(1)} shown a second; intervals in ms: median ${p50.toFixed(1)}, ` +
      `95th percentile ${p95.toFixed(1)}, longest ${max.toFixed(1)}, ` +
      `${late} of ${intervals.length} over ${(1.5 * period).toFixed(0)}; ` +
      `after ${SETTLED_MS / 1000} s, ${sticks} of ${settled.length} over ${STICK_MS} ms; ` +
      `film mode ${FILM ? 'on' : 'off'}, begun ${state.filmEntered} times, ` +
      `delay ${delay.toFixed(0)} ms while it played` +
      (state.filmLeft ? `, last ended because: ${state.filmLeft}` : ''));
    if (tapped) {
      const { before, after, later } = tapped;
      console.log(`video-cadence-test: at the click a film ${before.film ? 'played' : 'did not play'}, ` +
        `${before.filmFrames} frames waiting, delay ${before.filmDelayMs.toFixed(0)} ms; 35 ms later ` +
        `film mode was ${after.film ? 'on' : 'off'}, ${after.filmFrames} frames waiting, ` +
        `${after.backlog} messages to apply; 335 ms later ${later.backlog} messages to apply`);
      if (FILM && !before.film) throw new Error('no film played when the test clicked');
      if (after.film || after.filmFrames > 0) {
        throw new Error('the click did not end film mode at once');
      }
      if (later.backlog > 8) throw new Error(`${later.backlog} messages still wait after the click`);
      if (FILM && state.filmEntered < 2) throw new Error('the film did not begin again after the click');
    }
    if (CURSOR_MOVES) {
      if (state.filmEntered > 0) {
        throw new Error(`film mode began ${state.filmEntered} times while the computer's cursor moved`);
      }
      console.log('video-cadence-test: the computer\'s cursor moved at every frame, and no film began: ' +
        'every frame showed as it arrived');
    } else if (STICKS !== null && FILM && !TAP && state.filmEntered !== 1) {
      throw new Error(`film mode began ${state.filmEntered} times, not once`);
    }
    if (STICKS !== null && sticks > STICKS) {
      throw new Error(`${sticks} intervals over ${STICK_MS} ms once the film settled, ${STICKS} allowed`);
    }
    if (!MEASURE) {
      if (unseen > MAX_UNSEEN * (shown + unseen)) {
        throw new Error(`${unseen} of ${shown + unseen} decoded pictures were never shown`);
      }
      if (p95 > MAX_P95 * period) {
        throw new Error(`one interval in twenty is over ${p95.toFixed(1)} ms, for ${period.toFixed(1)} ms between frames`);
      }
    }
    console.log('video-cadence-test: PASS');
  } catch (e) {
    console.error('video-cadence-test: FAIL:', e.message);
    for (const line of logs) console.error('browser:', line);
    process.exitCode = 1;
  } finally {
    demo.kill();
    if (through) through.close();
    await browser.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
