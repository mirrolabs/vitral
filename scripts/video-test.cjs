// SPDX-License-Identifier: AGPL-3.0-only
//
// End-to-end test of video layers in a real browser (Chromium through
// Playwright). vitral-demo serves the web receiver with --web and plays the
// video scene; the picture of its video window goes as a video layer,
// encoded with the system's software encoders and decoded by the browser
// (WebCodecs). The page runs on 127.0.0.1, which browsers treat as a secure
// page, the condition for WebCodecs.
//
// One run per codec: AV1 first, pairing with the code the page shows, then
// VP9, reconnecting as a paired device; then a run with the page opened with
// `?video=off`, which must offer no codec, so that no video layer is made. At the end of each run the picture
// the browser composed must equal the demo's snapshot exactly outside the
// video layer, and the canvas must show it closely inside it: video coding
// loses a little.
//
// Usage: node scripts/video-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)
// Environment: FRAMES (default 90), PORT (default 47450), ENGINE (page keeps
// the link in the page; by default it runs in a worker), RENDERER (webgl or
// 2d; by default the page chooses), TRANSPORT
// (webtransport opens the page with the address the demo's QR code carries).

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const FRAMES = process.env.FRAMES || '90';
const PORT = process.env.PORT || '47450';
const ENGINE = process.env.ENGINE || '';
const RENDERER = process.env.RENDERER || '';
const TRANSPORT = process.env.TRANSPORT || 'websocket';
const ROOT = path.resolve(__dirname, '..');
const DEMO = path.join(ROOT, 'target/release/vitral-demo');
const WIDTH = 640;
const HEIGHT = 360;
// Largest mean difference per colour channel allowed in the video layer. The
// check is that the layer shows the video, not how well an encoder codes this
// noisy picture at a low bit rate, which varies with its version (about 9 to
// 15); a missing or wrong picture differs far more.
const MAX_VIDEO_ERROR = 30;

function readPpm(file) {
  const data = fs.readFileSync(file);
  // "P6\n<w> <h>\n255\n" then RGB.
  let offset = 0;
  const fields = [];
  while (fields.length < 4) {
    const end = data.indexOf(0x0a, offset);
    fields.push(...data.slice(offset, end).toString().split(' '));
    offset = end + 1;
  }
  return { width: +fields[1], height: +fields[2], rgb: data.slice(offset) };
}

function runDemo(dir, snapshot, codec) {
  const demo = spawn(DEMO, [
    '--web', `127.0.0.1:${PORT}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', path.join(dir, 'sender'),
    ...(TRANSPORT === 'webtransport' ? ['--web-page', 'https://vitral.sh/receiver/'] : []), '--width', String(WIDTH), '--height', String(HEIGHT),
    '--fps', '30', '--frames', FRAMES, '--snapshot', snapshot, '--scenario', 'video',
    '--video', 'software', '--video-codec', codec,
  ], { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  demo.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const done = new Promise((resolve) => demo.on('exit', (code) => resolve(code)));
  return { demo, done, log: () => log };
}

// The video layer's place on the output, as the demo reports it.
function videoRect(log) {
  const m = log.match(/video layer at (-?\d+),(-?\d+) (\d+)x(\d+) with (\S+)/);
  if (!m) throw new Error('the demo made no video layer');
  return { x: +m[1], y: +m[2], w: +m[3], h: +m[4], encoder: m[5] };
}

// Compares the composed picture with the demo's snapshot outside the video
// layer, and what the canvas shows inside it: a video that nothing covers is
// drawn straight from the decoder, not composed.
async function compare(page, snapshot, rect) {
  const [rgba, onCanvas] = await page.evaluate(async () => {
    const m = await import('./vitral_web.js');
    return [Array.from((await m.picture()) || []), Array.from(m.shown() || [])];
  });
  const { width, height, rgb } = readPpm(snapshot);
  if (width !== WIDTH || height !== HEIGHT) throw new Error(`snapshot is ${width}x${height}`);
  if (rgba.length !== width * height * 4) throw new Error(`browser picture has ${rgba.length} bytes`);
  if (onCanvas.length !== width * height * 4) throw new Error(`the canvas has ${onCanvas.length} bytes`);
  const inVideo = (x, y) => x >= rect.x && x < rect.x + rect.w && y >= rect.y && y < rect.y + rect.h;
  let differ = 0;
  let videoError = 0;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = y * width + x;
      const seen = inVideo(x, y) ? onCanvas : rgba;
      const d = [0, 1, 2].map((c) => Math.abs(seen[4 * i + c] - rgb[3 * i + c]));
      if (inVideo(x, y)) videoError += d[0] + d[1] + d[2];
      else if (d[0] || d[1] || d[2]) differ++;
    }
  }
  if (differ) throw new Error(`${differ} pixels outside the video layer differ`);
  const mean = videoError / (rect.w * rect.h * 3);
  if (mean > MAX_VIDEO_ERROR) throw new Error(`the video differs by ${mean.toFixed(1)} on average`);
  return mean;
}

async function videoFrames(page) {
  return page.evaluate(async () => (await import('./vitral_web.js')).videoFrames());
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-video-'));
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 800, height: 500 } });
  const logs = [];
  page.on('console', (m) => logs.push(`${m.type()}: ${m.text()}`));
  page.on('pageerror', (e) => console.error('page error:', e));
  let address = '';
  try {
    let decoded = 0;
    for (const codec of ['av1', 'vp9']) {
      const snapshot = path.join(dir, `${codec}.ppm`);
      const run = runDemo(dir, snapshot, codec);
      if (codec === 'av1') {
        // First run: pairing with the code the page shows.
        await new Promise((r) => setTimeout(r, 500));
        let fragment = '';
        if (TRANSPORT === 'webtransport') {
          const m = run.log().match(/open (\S+#v=0\S+)/);
          if (!m) throw new Error('the demo printed no page address for WebTransport');
          fragment = m[1].slice(m[1].indexOf('#'));
        }
        const query = [ENGINE && `engine=${ENGINE}`, RENDERER && `renderer=${RENDERER}`]
          .filter(Boolean).join('&');
        address = (extra) => {
          const all = [query, extra].filter(Boolean).join('&');
          return `http://127.0.0.1:${PORT}/${all ? `?${all}` : ''}${fragment}`;
        };
        await page.goto(address(''));
        const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
        run.demo.stdin.write(code + '\n');
      } else {
        // The page reconnects by itself, as a paired device.
        run.demo.stdin.end();
      }
      if (await run.done !== 0) throw new Error(`the ${codec} run failed`);
      if (!run.log().includes(`negotiated features:`) || !new RegExp(`negotiated features: .*${codec}`).test(run.log())) {
        throw new Error(`${codec} was not negotiated`);
      }
      const rect = videoRect(run.log());
      const mean = await compare(page, snapshot, rect);
      const frames = await videoFrames(page);
      const transport = await page.evaluate(async () => (await import('./vitral_web.js')).transport());
      if (transport !== TRANSPORT) throw new Error(`the link uses ${transport}, not ${TRANSPORT}`);
      if (frames <= decoded) throw new Error(`no ${codec} frame reached the browser's decoder`);
      console.log(`video-test: ${codec} with ${rect.encoder}: ${frames - decoded} frames decoded, ` +
        `exact outside the video, mean difference ${mean.toFixed(2)} inside, over ${transport}`);
      decoded = frames;
    }
    // The page asked for no video: the demo makes no video layer. The page
    // is closed first, or it would reconnect by itself as it was.
    await page.goto('about:blank');
    const off = runDemo(dir, path.join(dir, 'off.ppm'), 'vp9');
    await new Promise((r) => setTimeout(r, 500));
    await page.goto(address('video=off'));
    off.demo.stdin.end();
    if (await off.done !== 0) throw new Error('the run without video failed');
    const features = (off.log().match(/negotiated features: (.*)/) || [])[1];
    if (features === undefined) throw new Error('the page did not connect without video');
    if (/av1|vp9|h264|hevc/.test(features) || /video layer at/.test(off.log())) {
      throw new Error(`video went though the page asked for none: ${features}`);
    }
    console.log('video-test: with ?video=off, no codec is offered and no video layer made');
    console.log('video-test: PASS');
  } catch (e) {
    console.error('video-test: FAIL:', e.message);
    for (const line of logs) console.error('browser:', line);
    await page.screenshot({ path: path.join(ROOT, 'target/video-test-failure.png') }).catch(() => {});
    process.exitCode = 1;
  } finally {
    await browser.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
