// SPDX-License-Identifier: AGPL-3.0-only
//
// The lab: vitral-display on Sway serving two devices at once, a phone and
// a tablet, each on a monitor of its own, over WebTransport from the
// website's page, through one crowded Wi-Fi (scripts/lossy-udp.py). Windows
// open full screen and close on both monitors at the same time, as on a
// computer in use; the test then says, in one line, how the links fared:
// silences, links opened again, pauses the pages saw, pictures the black
// box found old, and checks that failed. With MUST_HOLD=1 it fails if any
// link stopped answering or was opened again.
// Run inside a headless Sway session by scripts/lab-test.sh.
//
// Last, both monitors take at once a wallpaper of noise, which no
// compression shrinks: some 10 MB of exact pixels each, the largest burst
// a screen makes, as when a video ends over a photograph.
//
// Environment: LINK (the Wi-Fi, "MBIT,QUEUE_MS,LOSS,DELAY_MS", default
// "40,30,0.005,3"), ROUNDS (windows opened on each monitor, default 8),
// VIDEO (the sender's --video, default hardware; off measures the link and
// the exact updates alone, apart from a processor that codes video in
// software, as here),
// PORT, PAGES_PORT, RELAY_PORT, PAGES (the built site, default
// target/pages).

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const { servePages } = require('./lab/site.cjs');
const { throughRelay } = require('./lab/relay.cjs');
const { swaymsg, outputs, until, overlay } = require('./lab/sway.cjs');

const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
const PORT = process.env.PORT || '47520';
const PAGES_PORT = process.env.PAGES_PORT || '47530';
const RELAY_PORT = process.env.RELAY_PORT || '47540';
const PAGES = path.resolve(ROOT, process.env.PAGES || 'target/pages');
const LINK = process.env.LINK || '40,30,0.005,3';
const ROUNDS = Number(process.env.ROUNDS || 8);
const VIDEO = process.env.VIDEO || 'hardware';

// The devices: their screens in CSS pixels and their pixel density.
const DEVICES = [
  { name: 'phone', screen: { width: 1170, height: 540 }, scale: 2 },
  { name: 'tablet', screen: { width: 1280, height: 800 }, scale: 2 },
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// A PNG of `width` by `height` random pixels, written to `file`.
function noise(file, width, height) {
  const zlib = require('zlib');
  const crc = (buf) => {
    let c = ~0;
    for (const b of buf) {
      c ^= b;
      for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
    }
    return ~c >>> 0;
  };
  const chunk = (type, data) => {
    const head = Buffer.alloc(8);
    head.writeUInt32BE(data.length);
    head.write(type, 4);
    const tail = Buffer.alloc(4);
    tail.writeUInt32BE(crc(Buffer.concat([head.subarray(4), data])));
    return Buffer.concat([head, data, tail]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width);
  header.writeUInt32BE(height, 4);
  header[8] = 8; // bits per sample
  header[9] = 2; // RGB
  const rows = Buffer.alloc((width * 3 + 1) * height);
  require('crypto').randomFillSync(rows);
  for (let y = 0; y < height; y++) rows[y * (width * 3 + 1)] = 0; // no filter
  fs.writeFileSync(file, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk('IHDR', header), chunk('IDAT', zlib.deflateSync(rows, { level: 1 })), chunk('IEND', Buffer.alloc(0))]));
}
const count = (log, re) => (log.match(re) || []).length;

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-lab-'));
  const site = servePages(PAGES, dir, PAGES_PORT);
  const page = `https://localhost:${PAGES_PORT}/receiver/`;
  const display = spawn(DISPLAY, ['--web', `127.0.0.1:${PORT}`, '--web-page', page,
    '--identity-dir', path.join(dir, 'sender'), '--until-input-ends', '--stats', '--video', VIDEO],
  { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const browser = await chromium.launch();
  let relay = null;
  const windows = [];
  try {
    await until(() => /open (\S+#v=0\S+)/.test(log), 'vitral-display printed no page address', 50);
    const address = log.match(/open (\S+#v=0\S+)/)[1];
    let fragment = address.slice(address.indexOf('#'));
    ({ relay, fragment } = await throughRelay(fragment, RELAY_PORT, LINK));
    console.log(`lab: two devices through one crowded Wi-Fi (${LINK})`);

    // Each device pairs and gets a monitor of its own.
    const pages = [];
    for (const device of DEVICES) {
      const context = await browser.newContext({ locale: 'en-US', ignoreHTTPSErrors: true,
        screen: device.screen, viewport: device.screen, deviceScaleFactor: device.scale });
      const tab = await context.newPage();
      const before = outputs().map((o) => o.name);
      await tab.goto(`${page}${fragment}`);
      const code = (await tab.locator('.code').textContent({ timeout: 30000 })).replace(/\D/g, '');
      display.stdin.write(code + '\n');
      await until(async () => await overlay(tab) === '', `the ${device.name} does not show its screen`, 150);
      let added;
      await until(() => (added = outputs().find((o) => !before.includes(o.name))),
        `Sway has no monitor for the ${device.name}`);
      pages.push({ device, tab, output: added.name });
      console.log(`lab: the ${device.name} shows ${added.name}, ${added.rect.width}x${added.rect.height}`);
    }
    await sleep(2000);
    const settled = log.length;

    // Windows open full screen on both monitors at once, then close.
    for (let round = 0; round < ROUNDS; round++) {
      for (const [i, { output }] of pages.entries()) {
        swaymsg('focus', 'output', output);
        const id = `lab-${round}-${i}`;
        // Text pouring over all of the monitor: nearly every pixel changes.
        const pour = 'while :; do head -c 100000 /dev/urandom | base64; done';
        windows.push(spawn('foot', ['--app-id', id, 'sh', '-c', pour], { stdio: 'ignore' }));
        await until(() => JSON.stringify(JSON.parse(swaymsg('-t', 'get_tree', '-r'))).includes(`"app_id":"${id}"`),
          `window ${id} did not open`, 50);
        swaymsg(`[app_id=${id}]`, 'fullscreen', 'enable');
      }
      await sleep(1500);
      while (windows.length) windows.pop().kill();
      await sleep(1500);
    }
    await sleep(2000);

    // The largest burst: noise over both monitors at once.
    for (const { output } of pages) {
      const { width, height } = outputs().find((o) => o.name === output).rect;
      const file = path.join(dir, `${output}.png`);
      noise(file, width, height);
      swaymsg('output', output, 'bg', file, 'stretch');
    }
    await sleep(8000);

    // What the links went through while windows opened and closed.
    const lab = log.slice(settled);
    const silent = count(lab, /no answer for/g);
    const stopped = count(lab, /stopped answering/g);
    const reached = count(lab, /reached this computer by WebTransport/g);
    const paused = lab.match(/the receiver says: (nothing arrived|no frame applied)[^\n]*/g) || [];
    const old = count(lab, /black box: the device shows an old picture/g);
    const lingered = count(lab, /black box: the video still shows/g);
    const differed = count(lab, /: not exact: /g);
    const rates = (lab.match(/([\d.]+) Mbit\/s/g) || []).map((m) => parseFloat(m));
    // The frame delay of the frames that carried something, summed over the
    // seconds the sender reported: as research on real-time video says it.
    const seconds = [...lab.matchAll(/frame delay mean ([\d.]+) ms, p95 ([\d.]+), p99 ([\d.]+), over (\d+) frames, (\d+) over 100 ms, (\d+) over 200 ms/g)]
      .map((m) => m.slice(1).map(Number));
    const frames = seconds.reduce((n, s) => n + s[3], 0) || 1;
    const mean = seconds.reduce((t, s) => t + s[0] * s[3], 0) / frames;
    const worst95 = Math.max(0, ...seconds.map((s) => s[1]));
    const worst99 = Math.max(0, ...seconds.map((s) => s[2]));
    const stall100 = (100 * seconds.reduce((n, s) => n + s[4], 0)) / frames;
    const stall200 = (100 * seconds.reduce((n, s) => n + s[5], 0)) / frames;
    const peak = rates.length ? Math.max(...rates) : 0;
    console.log(`lab: ${ROUNDS} rounds on 2 monitors: ${silent} silences of 2 s, ${stopped} links let go, `
      + `${reached} links opened again, ${paused.length} pauses the pages saw, ${old} old pictures, `
      + `${lingered} lingering videos, ${differed} failed checks; peak ${peak.toFixed(1)} Mbit/s`);
    console.log(`lab: frame delay over ${frames} frames: mean ${mean.toFixed(1)} ms, worst second's p95 `
      + `${worst95.toFixed(1)} ms and p99 ${worst99.toFixed(1)} ms; ${stall100.toFixed(2)} % over 100 ms, `
      + `${stall200.toFixed(2)} % over 200 ms`);
    for (const p of paused) console.log(`lab: ${p}`);
    if (process.env.MUST_HOLD && (silent || stopped || reached)) throw new Error('a link did not hold');
    console.log('lab: PASS');
  } catch (e) {
    console.error('lab: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    while (windows.length) windows.pop().kill();
    await browser.close();
    display.stdin.end();
    display.kill();
    if (relay) relay.kill('SIGTERM');
    site.close();
    await sleep(300);
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
