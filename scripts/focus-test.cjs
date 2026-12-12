// SPDX-License-Identifier: AGPL-3.0-only
//
// The finger first: how soon what a click opens shows on the device while a
// large change elsewhere fills the link. vitral-display on Sway serves one
// device over WebTransport through a crowded Wi-Fi (scripts/lossy-udp.py);
// on its monitor, the wallpaper alternates between two pictures of noise,
// a whole screen of exact pixels no compression shrinks, while a terminal
// window answers each click with a menu where it was clicked
// (scripts/lab/menu.py). The test clicks again and again and measures, on
// the page's picture, the time from the click to the first frame that
// changes the menu around it, and to the frame that shows all of it. It
// prints the median and the 90th percentile of both.
// Run inside a headless Sway session by scripts/sway-test.sh:
//   NO_BUILD=1 [DISPLAY_BIN=...] scripts/sway-test.sh scripts/focus-test.cjs
//
// Environment: LINK (the Wi-Fi, "MBIT,QUEUE_MS,LOSS,DELAY_MS", default
// "40,30,0,3"), TRIALS (clicks measured, default 15), PERIOD (ms between
// wallpapers, default 400), VIDEO (the sender's --video, default off: the
// exact updates alone), DISPLAY_BIN (default target/release/vitral-display),
// WEB (the built receiver, default crates/vitral-web/dist), VERBOSE (the
// sender's log on the standard error), PORT,
// PAGES_PORT, RELAY_PORT.

const { spawn, execFile, execFileSync } = require('child_process');
const crypto = require('crypto');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const { servePages } = require('./lab/site.cjs');
const { throughRelay } = require('./lab/relay.cjs');
const { swaymsg, outputs, until, overlay } = require('./lab/sway.cjs');

const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.resolve(ROOT, process.env.DISPLAY_BIN || 'target/release/vitral-display');
const WEB = path.resolve(ROOT, process.env.WEB || 'crates/vitral-web/dist');
const PORT = process.env.PORT || '47560';
const PAGES_PORT = process.env.PAGES_PORT || '47570';
const RELAY_PORT = process.env.RELAY_PORT || '47580';
const LINK = process.env.LINK || '40,30,0,3';
const TRIALS = Number(process.env.TRIALS || 15);
const PERIOD = Number(process.env.PERIOD || 400);
const VIDEO = process.env.VIDEO || 'off';
const SCREEN = { width: 1280, height: 800 };
// Where the device clicks, on its monitor, and the pointer's box there,
// which Sway and the page's picture may show over the menu.
const CLICK = { x: 560, y: 300 };
const CURSOR = 32;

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
  header[8] = 8;
  header[9] = 2;
  const rows = Buffer.alloc((width * 3 + 1) * height);
  crypto.randomFillSync(rows);
  for (let y = 0; y < height; y++) rows[y * (width * 3 + 1)] = 0;
  fs.writeFileSync(file, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk('IHDR', header), chunk('IDAT', zlib.deflateSync(rows, { level: 1 })), chunk('IEND', Buffer.alloc(0))]));
}

// The receiver as the website serves it, under /receiver/, in `dir`.
function site(dir) {
  const root = path.join(dir, 'site');
  const receiver = path.join(root, 'receiver');
  fs.mkdirSync(root);
  fs.cpSync(WEB, receiver, { recursive: true });
  const files = fs.readdirSync(receiver).filter((f) => f !== 'files.sha256').sort();
  const sums = files.map((f) => `${crypto.createHash('sha256').update(fs.readFileSync(path.join(receiver, f))).digest('hex')}  ${f}`);
  fs.writeFileSync(path.join(receiver, 'files.sha256'), sums.join('\n') + '\n');
  return root;
}

// The monitor `name` as Sway draws it, without the pointer, as RGB.
function drawn(name, dir) {
  const file = path.join(dir, 'drawn.ppm');
  execFileSync('grim', ['-t', 'ppm', '-o', name, file]);
  const data = fs.readFileSync(file);
  const header = data.toString('latin1', 0, 64).split(/\s+/);
  const [width, height] = [Number(header[1]), Number(header[2])];
  const start = data.length - width * height * 3;
  return { width, height, rgb: data.subarray(start) };
}

// The rectangle of one colour around (x, y) in what Sway draws: the menu.
function menuAt(picture, x, y) {
  const { width, height, rgb } = picture;
  const colour = (px, py) => (rgb[3 * (py * width + px)] << 16) | (rgb[3 * (py * width + px) + 1] << 8)
    | rgb[3 * (py * width + px) + 2];
  const wanted = colour(x, y);
  const seen = new Uint8Array(width * height);
  const stack = [[x, y]];
  let [x0, y0, x1, y1] = [x, y, x, y];
  while (stack.length) {
    const [px, py] = stack.pop();
    if (px < 0 || py < 0 || px >= width || py >= height || seen[py * width + px]) continue;
    seen[py * width + px] = 1;
    if (colour(px, py) !== wanted) continue;
    [x0, y0, x1, y1] = [Math.min(x0, px), Math.min(y0, py), Math.max(x1, px), Math.max(y1, py)];
    stack.push([px + 1, py], [px - 1, py], [px, py + 1], [px, py - 1]);
  }
  return { x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1 };
}

// In the page: waits for the click, then watches the picture until the menu
// shows whole; the times from the click, in milliseconds.
async function watch({ menu, click, cursor, width, timeout }) {
  const m = await import('./vitral_web.js');
  const at = (pic, x, y) => {
    const i = 4 * (y * width + x);
    return (pic[i] << 16) | (pic[i + 1] << 8) | pic[i + 2];
  };
  // The menu's pixels outside the pointer's box, every fourth.
  const points = [];
  for (let y = menu.y + 1; y < menu.y + menu.h - 1; y += 4) {
    for (let x = menu.x + 1; x < menu.x + menu.w - 1; x += 4) {
      const under = x >= click.x && x < click.x + cursor && y >= click.y && y < click.y + cursor;
      if (!under) points.push([x, y]);
    }
  }
  const near = points.filter(([x, y]) => Math.abs(x - click.x) < 48 && Math.abs(y - click.y) < 48);
  const before = await m.picture();
  const old = at(before, near[0][0], near[0][1]);
  let clicked = null;
  window.addEventListener('pointerdown', () => { clicked = performance.now(); }, { capture: true, once: true });
  window.focusTestReady = true;
  let first = null;
  let whole = null;
  let calls = 0;
  let spent = 0;
  const end = performance.now() + timeout;
  while (performance.now() < end && whole === null) {
    const t0 = performance.now();
    const pic = await m.picture();
    const t = performance.now();
    calls += 1;
    spent += t - t0;
    if (clicked === null || !pic) continue;
    const now = at(pic, near[0][0], near[0][1]);
    if (first === null && near.some(([x, y]) => at(pic, x, y) !== old)) first = t - clicked;
    if (first !== null && now !== old && points.every(([x, y]) => at(pic, x, y) === now)) whole = t - clicked;
  }
  window.focusTestReady = false;
  return { first, whole, poll: spent / Math.max(calls, 1) };
}

const median = (v) => [...v].sort((a, b) => a - b)[Math.floor(v.length / 2)];
const p90 = (v) => [...v].sort((a, b) => a - b)[Math.min(v.length - 1, Math.floor(v.length * 0.9))];

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-focus-'));
  const server = servePages(site(dir), dir, PAGES_PORT);
  const page = `https://localhost:${PAGES_PORT}/receiver/`;
  const display = spawn(DISPLAY, ['--web', `127.0.0.1:${PORT}`, '--web-page', page,
    '--identity-dir', path.join(dir, 'sender'), '--until-input-ends', '--video', VIDEO],
  { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; if (process.env.VERBOSE) process.stderr.write(d); });
  const browser = await chromium.launch();
  let relay = null;
  let terminal = null;
  let swapping = false;
  try {
    await until(() => /open (\S+#v=0\S+)/.test(log), 'vitral-display printed no page address', 50);
    const address = log.match(/open (\S+#v=0\S+)/)[1];
    let fragment = address.slice(address.indexOf('#'));
    ({ relay, fragment } = await throughRelay(fragment, RELAY_PORT, LINK));
    const context = await browser.newContext({ locale: 'en-US', ignoreHTTPSErrors: true,
      screen: SCREEN, viewport: SCREEN, deviceScaleFactor: 1 });
    const tab = await context.newPage();
    const before = outputs().map((o) => o.name);
    await tab.goto(`${page}${fragment}`);
    const code = (await tab.locator('.code').textContent({ timeout: 30000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => await overlay(tab) === '', 'the device does not show its screen', 150);
    let output;
    await until(() => (output = outputs().find((o) => !before.includes(o.name))), 'Sway has no monitor for the device');
    const { width, height } = output.rect;
    console.log(`focus-test: the device shows ${output.name}, ${width}x${height}, through ${LINK}; video ${VIDEO}`);

    // The menu's terminal, floating over the wallpaper.
    swaymsg('focus', 'output', output.name);
    terminal = spawn('foot', ['--app-id', 'focus-menu', 'python3', path.join(__dirname, 'lab/menu.py'), '16', '40'],
      { stdio: 'ignore' });
    await until(() => swaymsg('-t', 'get_tree', '-r').includes('"app_id": "focus-menu"')
      || swaymsg('-t', 'get_tree', '-r').includes('"app_id":"focus-menu"'), 'the terminal did not open', 50);
    swaymsg('[app_id=focus-menu]', 'floating', 'enable', ',', 'resize', 'set', '800', '560', ',',
      'move', 'position', '440', '200');
    await sleep(1500);

    // Where the menu opens, from a first click, as Sway draws it.
    await tab.mouse.move(CLICK.x, CLICK.y);
    await sleep(300);
    await tab.mouse.click(CLICK.x, CLICK.y);
    await sleep(1500);
    const menu = menuAt(drawn(output.name, dir), CLICK.x + CURSOR + 8, CLICK.y + 2);
    if (menu.w < 64 || menu.h < 64 || menu.x > CLICK.x + 2 || menu.y > CLICK.y + 2) {
      throw new Error(`no menu where the device clicked: ${JSON.stringify(menu)}`);
    }
    console.log(`focus-test: the menu opens at ${menu.x},${menu.y} (${menu.w}x${menu.h})`);

    // The wallpaper: two pictures of noise, by turns.
    const walls = [0, 1].map((i) => path.join(dir, `noise-${i}.png`));
    walls.forEach((f) => noise(f, width, height));
    swapping = true;
    (async () => {
      for (let i = 0; swapping; i++) {
        execFile('swaymsg', ['output', output.name, 'bg', walls[i % 2], 'stretch'], () => {});
        await sleep(PERIOD);
      }
    })();
    await sleep(2000);

    const firsts = [];
    const wholes = [];
    const polls = [];
    for (let trial = 0; trial < TRIALS; trial++) {
      await sleep(300 + Math.random() * PERIOD);
      const run = tab.evaluate(watch, { menu, click: CLICK, cursor: CURSOR, width, timeout: 5000 });
      await until(() => tab.evaluate(() => window.focusTestReady === true), 'the page does not watch', 50);
      await tab.mouse.click(CLICK.x, CLICK.y);
      const { first, whole, poll } = await run;
      if (first === null || whole === null) {
        console.log(`focus-test: click ${trial + 1}: the menu did not show within 5 s (${first}, ${whole})`);
        continue;
      }
      firsts.push(first);
      wholes.push(whole);
      polls.push(poll);
      console.log(`focus-test: click ${trial + 1}: first change ${first.toFixed(0)} ms, whole menu ${whole.toFixed(0)} ms`);
    }
    swapping = false;
    if (!firsts.length) throw new Error('no click measured');
    console.log(`focus-test: ${firsts.length} clicks: first change around the click: median ${median(firsts).toFixed(0)} ms, `
      + `p90 ${p90(firsts).toFixed(0)} ms; whole menu: median ${median(wholes).toFixed(0)} ms, `
      + `p90 ${p90(wholes).toFixed(0)} ms (the page's picture read every ${median(polls).toFixed(1)} ms)`);
    console.log('focus-test: PASS');
  } catch (e) {
    console.error('focus-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    swapping = false;
    if (terminal) terminal.kill();
    await browser.close();
    display.stdin.end();
    display.kill();
    if (relay) relay.kill('SIGTERM');
    server.close();
    await sleep(300);
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
