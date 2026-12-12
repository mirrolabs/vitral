// SPDX-License-Identifier: AGPL-3.0-only
//
// End-to-end test of the computer's sound in a real browser (Chromium
// through Playwright). vitral-demo serves the web receiver with --web and
// sends a tone of 440 Hz as its sound (--audio-tone), coded as Opus; the
// page decodes it with WebCodecs and plays it through its AudioWorklet. The
// page runs on 127.0.0.1, which browsers treat as a secure page, the
// condition for WebCodecs and AudioWorklet. Headless Chromium plays into a
// sound card of its own that nobody hears; the worklet says what it played.
//
// It checks that no sound plays before the page's sound pin (beside the
// corner menu's V, the menu's "Sound here" as a pin) is tapped;
// that the tap brings the sound, played as a 440 Hz tone at its loudness,
// with the buffer short and nothing concealed; that a second tap mutes it,
// keeping it on this device ("Muted"); that a third plays it again; and
// that the page told the demo's log what it plays, and the way it comes:
// over WebTransport on the audio lane (specification, section 5.18.1),
// otherwise on the link.
//
// Usage: node scripts/audio-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)
// Environment: PORT (default 47460), DEMO (the demo to run; by default
// target/release/vitral-demo), DIST (the built page; by default
// crates/vitral-web/dist), CHROME (a Chromium to run instead of
// Playwright's own), TRANSPORT (webtransport opens the page with the
// address the demo's QR code carries; by default the page uses the
// WebSocket of the sender that served it), LANE (off: the page leaves the
// audio lane out, so the sound comes on the link over WebTransport too),
// LINK ("MBIT,QUEUE_MS,LOSS,DELAY_MS": with TRANSPORT=webtransport, through
// scripts/lossy-udp.py, a crowded Wi-Fi; the page is then served over HTTPS
// from another origin, as the website serves it, since the page a sender
// serves may link only to the sender's own port), PICTURES ("WIDTHxHEIGHT@FPS,
// SCENARIO": what the demo shows meanwhile; by default 320x240@10, every
// scenario in turn), HOLD (seconds the sound is played and measured; by
// default 3). The page's own account of the sound is printed after the
// first tap.

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const { throughRelay } = require('./lab/relay.cjs');
const { servePages } = require('./lab/site.cjs');

const PORT = process.env.PORT || '47460';
const ROOT = path.resolve(__dirname, '..');
const DEMO = process.env.DEMO || path.join(ROOT, 'target/release/vitral-demo');
const DIST = process.env.DIST || path.join(ROOT, 'crates/vitral-web/dist');
const TRANSPORT = process.env.TRANSPORT || 'websocket';
const LANE = process.env.LANE !== 'off';
const LINK = process.env.LINK || '';
const [SIZE, SCENARIO] = (process.env.PICTURES || '320x240@10').split(',');
const [WIDTH, HEIGHT, FPS] = SIZE.split(/[x@]/);
const HOLD = Number(process.env.HOLD || 3);
// Where the page comes from when it goes through the relay.
const SITE = TRANSPORT === 'webtransport' && LINK ? `https://localhost:${Number(PORT) + 20}/` : '';
const PAGE = SITE || `http://127.0.0.1:${PORT}/`;
const HZ = 440;
// The tone's loudness: a quarter of full scale (vitral-audio's Tone).
const RMS = 0.25 / Math.SQRT2;

async function until(check, what, ms = 20000) {
  const start = Date.now();
  for (;;) {
    const value = await check();
    if (value) return value;
    if (Date.now() - start > ms) throw new Error(`timed out waiting for ${what}`);
    await new Promise((r) => setTimeout(r, 100));
  }
}

const stats = (page) => page.evaluate(() => self.vitralSound?.stats || null);
const label = (page) => page.locator('#pin-sound').getAttribute('aria-label');
// The sound pin, beside the corner menu's V, pinned on a new device.
async function tapSound(page) {
  await page.locator('#pin-sound').click();
}

// What was played between two reports of the worklet.
function played(before, after) {
  const sounding = after.sounding - (before?.sounding || 0);
  const ups = after.ups - (before?.ups || 0);
  const energy = after.energy - (before?.energy || 0);
  return {
    seconds: sounding / after.rate,
    hz: (ups * after.rate) / Math.max(1, sounding),
    rms: Math.sqrt(energy / Math.max(1, sounding)),
  };
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-audio-test-'));
  const demo = spawn(DEMO, [
    '--web', `127.0.0.1:${PORT}`, '--web-root', DIST,
    ...(TRANSPORT === 'webtransport' ? ['--web-page', SITE || 'https://vitral.sh/receiver/'] : []),
    '--identity-dir', path.join(dir, 'sender'), '--width', WIDTH, '--height', HEIGHT,
    '--fps', FPS, '--seconds', String(40 + HOLD), '--video', 'off', '--audio-tone', String(HZ),
    ...(SCENARIO ? ['--scenario', SCENARIO] : []),
  ], { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  demo.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const launch = process.env.CHROME ? { executablePath: process.env.CHROME } : {};
  const browser = await chromium.launch(launch);
  const logs = [];
  let relay = null;
  const site = SITE ? servePages(DIST, dir, Number(PORT) + 20) : null;
  try {
    await new Promise((r) => setTimeout(r, 1000));
    const context = await browser.newContext({ locale: 'en-US', ignoreHTTPSErrors: !!SITE });
    const page = await context.newPage();
    page.on('console', (m) => logs.push(m.text()));
    let fragment = '';
    if (TRANSPORT === 'webtransport') {
      const m = log.match(/open (\S+#v=0\S+)/);
      if (!m) throw new Error('the demo printed no page address for WebTransport');
      fragment = m[1].slice(m[1].indexOf('#'));
      if (LINK) {
        ({ relay, fragment } = await throughRelay(fragment, Number(PORT) + 10, LINK));
      }
    }
    await page.goto(`${PAGE}${LANE ? '' : '?without=audio-lane'}${fragment}`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    demo.stdin.write(code + '\n');
    await until(() => /negotiated features: .*opus/.test(log), 'audio to be negotiated');
    const transport = await page.evaluate(async () => (await import('./vitral_web.js')).transport());
    if (transport !== TRANSPORT) throw new Error(`the link uses ${transport}, not ${TRANSPORT}`);
    const lane = TRANSPORT === 'webtransport' && LANE;
    if (/negotiated features: .*audio-lane/.test(log) !== lane) {
      throw new Error(`the audio lane was${lane ? ' not' : ''} negotiated over ${transport}`);
    }

    // The pin says the sound plays nowhere; nothing plays.
    await until(async () => (await label(page)) === 'Play sound here', 'the sound pin');
    await new Promise((r) => setTimeout(r, 1000));
    if (await stats(page)) throw new Error('sound played before the pin was tapped');
    if (/audio: plays on/.test(log)) throw new Error('the demo sent sound before a tap');

    // A tap: the sound comes here.
    await tapSound(page);
    await until(async () => (await label(page)) === 'Sound here', '"Sound here"');
    await until(() => /audio: plays on/.test(log), 'the demo to send sound');
    const start = await until(async () => {
      const s = await stats(page);
      return s && s.sounding > 0 ? s : null;
    }, 'the worklet to play');
    await new Promise((r) => setTimeout(r, HOLD * 1000));
    const after = await stats(page);
    const tone = played(start, after);
    console.log(`audio-test: played ${tone.seconds.toFixed(2)} s at ${tone.hz.toFixed(1)} Hz, ` +
      `rms ${tone.rms.toFixed(3)}, held ${after.held.toFixed(1)} ms, ran dry ${after.ranDry} times, ` +
      `card at ${after.rate} Hz, over ${transport}`);
    const note = await page.evaluate(async () => (await import('./vitral_web.js')).audioNote());
    console.log(`audio-test: the page says: ${note}`);
    if (!note || note.endsWith('audio lane') !== lane) {
      throw new Error(`the sound came on the ${lane ? 'link' : 'audio lane'}`);
    }
    if (/audio: the sound goes on a lane of its own/.test(log) !== lane) {
      throw new Error(`the demo ${lane ? 'opened no' : 'opened an'} audio lane`);
    }
    if (tone.seconds < HOLD - 0.5) throw new Error(`only ${tone.seconds.toFixed(2)} s played in ${HOLD} s`);
    if (Math.abs(tone.hz - HZ) > 5) throw new Error(`the tone played at ${tone.hz.toFixed(1)} Hz`);
    if (Math.abs(tone.rms - RMS) > 0.03) throw new Error(`the tone played at rms ${tone.rms.toFixed(3)}`);
    if (after.held > 80) throw new Error(`${after.held.toFixed(1)} ms held: the buffer grew`);

    // A second tap mutes it here: it stays this device's, silent.
    await tapSound(page);
    await until(async () => (await label(page)) === 'Muted', '"Muted"');
    // The log says the sound is muted here (hub::whereabouts), and it stops.
    await until(() => /audio: muted on /.test(log), 'the demo to stop sending');
    await new Promise((r) => setTimeout(r, 500));
    const muted = await stats(page);
    await new Promise((r) => setTimeout(r, 1500));
    const silent = played(muted, await stats(page));
    if (silent.seconds > 0.05) throw new Error(`${silent.seconds.toFixed(2)} s played while muted`);

    // A third tap plays it again.
    await tapSound(page);
    await until(async () => (await label(page)) === 'Sound here', '"Sound here" again');
    const again = await stats(page);
    await new Promise((r) => setTimeout(r, 1500));
    const resumed = played(again, await stats(page));
    if (resumed.seconds < 1) throw new Error(`only ${resumed.seconds.toFixed(2)} s played once unmuted`);

    // The page told the sender's log what it plays.
    await until(() => /the receiver says: vitral: audio: opus/.test(log), 'the page\'s note');
    console.log('audio-test: PASS');
  } catch (e) {
    console.error('audio-test: FAIL:', e.message);
    for (const line of logs) console.error('browser:', line);
    process.exitCode = 1;
  } finally {
    await browser.close();
    demo.kill();
    relay?.kill('SIGINT');
    site?.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
