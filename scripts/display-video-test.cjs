// SPDX-License-Identifier: AGPL-3.0-only
//
// vitral-display finds a video playing on the desktop and sends it as a
// video layer (docs/video.md). Run inside a GNOME session by
// scripts/gnome-test.sh: vitral-display mirrors the monitor to Chromium on
// 127.0.0.1, a secure page that decodes video (or, with HOST set to an
// address of this computer, to a page over the network, made secure the way
// scripts/raspberry-pi.sh does); GStreamer plays a test video
// in a window on the monitor. The sender must report the video area and the
// page decode its frames; once the video stops, the sender must say that its
// area goes losslessly again.
//
// Usage: scripts/gnome-test.sh scripts/display-video-test.cjs

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47496';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
const HOST = process.env.HOST || '127.0.0.1';
const URL = `http://${HOST}:${PORT}/`;
// A page served over the network decodes video only in a secure context,
// which the whole browser (not its headless shell) grants that address; a
// proxy set in the environment must not carry the link elsewhere.
const OVER_NETWORK = HOST !== '127.0.0.1';
const LAUNCH = OVER_NETWORK
  ? { channel: 'chromium', args: ['--no-proxy-server', `--unsafely-treat-insecure-origin-as-secure=http://${HOST}:${PORT}`] }
  : {};

async function until(check, what, tries = 150) {
  for (let i = 0; i < tries; i++) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(what);
}

const videoFrames = (page) =>
  page.evaluate(async () => (await import('./vitral_web.js')).videoFrames());

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-display-video-'));
  const display = spawn(DISPLAY, ['--mirror', '--web', `${HOST}:${PORT}`, '--identity-dir', dir,
    '--video', 'software', '--video-codec', 'vp9'], { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  let player = null;
  const browser = await chromium.launch(LAUNCH);
  try {
    await new Promise((r) => setTimeout(r, 1500));
    const page = await (await browser.newContext({ locale: 'en-US' })).newPage();
    await page.goto(URL);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => log.includes('connected through'), 'the page did not connect');
    if (OVER_NETWORK && !(await page.evaluate(() => isSecureContext))) throw new Error('the page is not secure');
    console.log('display-video-test: the page shows the desktop');

    // A moving picture of natural texture in a window of the desktop, at 30
    // a second: flat colours, such as test bars, stay lossless
    // (crates/vitral-sender/src/screen/cost.rs).
    player = spawn('gst-launch-1.0', ['-q', 'videotestsrc', 'is-live=true', 'pattern=snow', '!', 'video/x-raw,width=480,height=272,framerate=30/1', '!', 'waylandsink'],
    { stdio: 'ignore' });
    await until(async () => /a video plays at/.test(log), 'the sender found no video area');
    await until(async () => (await videoFrames(page)) > 30, 'the page decoded no video frames');
    console.log(`display-video-test: the video goes as a video layer: ${await videoFrames(page)} frames decoded`);

    player.kill();
    player = null;
    await until(async () => /the video stopped/.test(log), 'the video area did not end');
    console.log('display-video-test: once stopped, its area goes losslessly again');
    console.log('display-video-test: PASS');
  } catch (e) {
    console.error('display-video-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    if (player) player.kill();
    await browser.close();
    display.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
