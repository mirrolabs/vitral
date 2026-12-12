// SPDX-License-Identifier: AGPL-3.0-only
//
// The page never shows an old picture: once a window stopped animating,
// every tile of the page's canvas shows the monitor as it is, exactly
// outside the video and within a coding tolerance inside it, and exactly
// everywhere a moment later. Run inside a GNOME session by
// scripts/gnome-test.sh: vitral-display mirrors the monitor to Chromium on
// 127.0.0.1.
//
// A headless Mutter animates no window: the shell draws those animations,
// and stops them while a remote desktop session runs. The scene is drawn
// here instead, as a compositor would draw it: one full-screen surface
// (GStreamer's waylandsink, fed raw pictures) showing a textured desktop,
// a blinking caret and a window with high-contrast edges, a title bar and
// a scroll bar, which is maximized, restored, moved and minimized, each
// over ANIMATION_MS. The picture written last is the monitor's picture,
// pixel for pixel; the test checks so on the still screen first.
//
// The window is then restored just above a taskbar, with a soft shadow
// around it that reaches down to the taskbar, and minimized again: the
// picture in which it begins to shrink takes the shadow away and lights
// its button on the taskbar, as a desktop does. The rows of the shadow,
// below where the video shows, must not keep the old shadow as a dark band.
//
// The page's canvas is read at every animation frame after each step
// (crates/vitral-web/src/page/hooks.rs, `shown`) and compared with the
// scene, tile by tile of 32 pixels.
//
// For that last step the link carries LINK_MBIT at most, as a Wi-Fi link
// that a film already fills: the exact pixels of the desktop the window
// uncovers then take several frames, and the rows of the shadow must not
// wait behind them. Only where no video shows is checked then, against
// BAND_MS: the window's place may still show the video's picture of it.
//
// Usage: scripts/gnome-test.sh scripts/stale-test.cjs
// CLEAN_MS and EXACT_MS set the limits; RENDERER=webgl draws with WebGL;
// VERBOSE=1 prints every sample; LINK_MBIT (default 6) and BAND_MS (default
// 300) are the last step's.

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const { slowTcp } = require('./lab/slow-tcp.cjs');

const PORT = process.env.PORT || '47497';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
// How the page draws: as it chooses, the 2D canvas where WebGL runs on the
// processor, as here. RENDERER=webgl draws with WebGL, as a phone does: on
// the processor it shows a picture every 80 ms or so, and the first one
// some 300 ms after a step, so the times it gives are coarse.
const RENDERER = process.env.RENDERER ? `?renderer=${process.env.RENDERER}` : '';
// The page links through a relay, which slows the link for the last step.
const RELAY_PORT = String(Number(PORT) + 1);
const URL = `http://127.0.0.1:${RELAY_PORT}/${RENDERER}`;
const LINK_MBIT = Number(process.env.LINK_MBIT || 6);
const BAND_MS = Number(process.env.BAND_MS || 300);
const [W, H] = [1280, 720];
// How long each animation lasts: a window's, started with a mouse.
const ANIMATION_MS = 200;
// How long after a step's last picture no tile may show an old picture,
// and how long after it every tile must be exact.
const CLEAN_MS = Number(process.env.CLEAN_MS || 300);
const EXACT_MS = Number(process.env.EXACT_MS || 400);
// How long the canvas is watched after each step.
const WATCH_MS = 2500;
const CARET_MS = 530;

// The scene, for this script and for the page: `makeScene(w, h)` returns
// `compose(state, out)`, which draws the desktop, the caret if
// `state.caret`, the taskbar, its button lit if `state.lit`, and the window
// at `state.rect` (left, top, right, bottom) if there is one, over its
// shadow if `state.shadow`, as RGBA into `out`. Integers only, so that both
// sides draw the same pixels.
function makeScene(w, h) {
  const TASKBAR = 40;
  const SHADOW = 24;
  const hash = (x, y) => {
    let n = (x * 374761393 + y * 668265263) | 0;
    n = Math.imul(n ^ (n >>> 13), 1274126177);
    return (n ^ (n >>> 16)) & 0xff;
  };
  const wave = (v, period) => {
    const p = v % period;
    return Math.abs(p * 2 - period) * 255 / period | 0;
  };
  const desktop = new Uint8Array(w * h * 4);
  const content = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      const grain = hash(x, y) >> 3;
      // The desktop: a photograph's slow gradients and grain, with icons.
      const icon = (x % 160) < 48 && (y % 120) < 48 && ((x >> 3) + (y >> 3)) % 2 === 0;
      desktop[i] = icon ? 230 : 40 + (wave(x + y, 311) >> 1) + grain;
      desktop[i + 1] = icon ? 60 : 60 + (wave(x * 2 + h - y, 419) >> 2) + grain;
      desktop[i + 2] = icon ? 40 : 90 + (wave(y, 173) >> 2) + grain;
      desktop[i + 3] = 255;
      // The window's content: a page of text lines over a picture.
      const text = (y % 22) < 12 && hash(x >> 2, (y / 22) | 0) > 110 && (x % 640) > 24;
      const photo = y > 260 && x > 60;
      content[i] = text ? 20 : photo ? wave(x, 257) : 248;
      content[i + 1] = text ? 20 : photo ? wave(y + x, 199) : 248;
      content[i + 2] = text ? 30 : photo ? 128 + (hash(x >> 4, y >> 4) >> 1) : 244;
      content[i + 3] = 255;
    }
  }
  const fill = (out, x0, y0, x1, y1, r, g, b) => {
    for (let y = Math.max(0, y0); y < Math.min(h, y1); y++) {
      for (let x = Math.max(0, x0); x < Math.min(w, x1); x++) {
        const i = (y * w + x) * 4;
        out[i] = r; out[i + 1] = g; out[i + 2] = b; out[i + 3] = 255;
      }
    }
  };
  return (state, out) => {
    out.set(desktop);
    if (state.caret) fill(out, 40, 640, 44, 670, 255, 255, 255);
    // The taskbar: a strip that never moves, with the window's button.
    fill(out, 0, h - TASKBAR, w, h, 28, 30, 36);
    fill(out, 600, h - TASKBAR + 8, 680, h - 8, state.lit ? 120 : 60, state.lit ? 170 : 64, state.lit ? 255 : 72);
    if (!state.rect) return;
    const [x0, y0, x1, y1] = state.rect;
    if (x1 - x0 < 8 || y1 - y0 < 8) return;
    if (state.shadow) {
      // A soft shadow, SHADOW pixels wide and twice as deep below the
      // window: the desktop darkened, less and less away from the window.
      for (let y = Math.max(0, y0 - SHADOW); y < Math.min(h - TASKBAR, y1 + 2 * SHADOW); y++) {
        for (let x = Math.max(0, x0 - SHADOW); x < Math.min(w, x1 + SHADOW); x++) {
          const dx = Math.max(x0 - x, x - x1 + 1, 0);
          const dy = Math.max(y0 - y, (y - y1 + 1) >> 1, 0);
          const away = Math.max(dx, dy);
          if (away === 0 || away > SHADOW) continue;
          const i = (y * w + x) * 4;
          const keep = 96 + ((160 * away / SHADOW) | 0);
          out[i] = (out[i] * keep) >> 8;
          out[i + 1] = (out[i + 1] * keep) >> 8;
          out[i + 2] = (out[i + 2] * keep) >> 8;
        }
      }
    }
    // The page, from the window's top left; then its title bar, its scroll
    // bar at the right edge, and a border of white inside black.
    for (let y = y0; y < y1; y++) {
      const from = ((y - y0) * w) * 4;
      out.set(content.subarray(from, from + (x1 - x0) * 4), (y * w + x0) * 4);
    }
    fill(out, x0, y0, x1, Math.min(y1, y0 + 28), 24, 48, 160);
    fill(out, x0 + 12, y0 + 10, Math.min(x1, x0 + 180), Math.min(y1, y0 + 18), 255, 255, 255);
    fill(out, x1 - 16, y0 + 28, x1, y1, 225, 225, 225);
    fill(out, x1 - 13, y0 + 60, x1 - 3, Math.min(y1, y0 + 160), 70, 70, 70);
    for (const [inset, shade] of [[0, 0], [2, 255]]) {
      fill(out, x0 + inset, y0 + inset, x1 - inset, y0 + inset + 2, shade, shade, shade);
      fill(out, x0 + inset, y1 - inset - 2, x1 - inset, y1 - inset, shade, shade, shade);
      fill(out, x0 + inset, y0 + inset, x0 + inset + 2, y1 - inset, shade, shade, shade);
      fill(out, x1 - inset - 2, y0 + inset, x1 - inset, y1 - inset, shade, shade, shade);
    }
  };
}

// In the page: watches the canvas for `watch` ms after the step's last
// picture, written at `ended` on the computer's clock, which this script and
// the page share, against the scene in state `rect`, which
// was in state `before` when the step began: the window's place, its
// shadow and the taskbar's button. Each animation frame gives the time
// since that picture and the tiles that are `wrong` or `soft`, and how many
// of the wrong ones lie within `only`, if given. A tile is
// wrong if it is nearer to the picture of before than to the scene, an old
// picture, or far from both; soft if it is near the scene but not exact,
// as a video's coded picture of it is.
async function watchCanvas({ source, size, rect, before, ended, watch, only }) {
  const [w, h] = size;
  const TILE = 32;
  // The mean difference of a channel above which a tile shows something else.
  const FAR = 48;
  if (!window.staleScene) window.staleScene = (new Function(`return (${source})`)())(w, h);
  const pictures = (r) => [false, true].map((caret) => {
    const out = new Uint8Array(w * h * 4);
    window.staleScene({ ...r, caret }, out);
    return out;
  });
  const [truths, olds] = [pictures(rect), pictures(before)];
  const mod = await import('./vitral_web.js');
  const samples = [];
  const worst = { wrong: [], at: 0 };
  // The least difference of tile (tx, ty) of `shown` from one of `from`:
  // the caret blinks meanwhile, so the nearer of shown and hidden counts.
  const least = (shown, from, tx, ty) => {
    let best = Infinity;
    for (const picture of from) {
      let sum = 0;
      for (let y = ty; y < Math.min(h, ty + TILE); y++) {
        for (let i = (y * w + tx) * 4; i < (y * w + Math.min(w, tx + TILE)) * 4; i += 4) {
          sum += Math.abs(shown[i] - picture[i]) + Math.abs(shown[i + 1] - picture[i + 1])
            + Math.abs(shown[i + 2] - picture[i + 2]);
        }
      }
      best = Math.min(best, sum);
      if (best === 0) break;
    }
    return best;
  };
  for (;;) {
    await new Promise((r) => requestAnimationFrame(r));
    const at = Date.now() - ended;
    const shown = mod.shown();
    if (!shown || shown.length !== w * h * 4) return { error: 'the canvas has another size' };
    let [wrong, soft, band] = [0, 0, 0];
    const tiles = [];
    for (let ty = 0; ty < h; ty += TILE) {
      for (let tx = 0; tx < w; tx += TILE) {
        const now = least(shown, truths, tx, ty);
        if (now === 0) continue;
        const channels = (Math.min(h, ty + TILE) - ty) * (Math.min(w, tx + TILE) - tx) * 3;
        if (now > FAR * channels || least(shown, olds, tx, ty) < now) {
          wrong++;
          // Within `only` (left, top, right, bottom), if given, a tile
          // counts when it is clearly the old picture: twice as near to it
          // as to the scene, and nearer by a quarter of what the step
          // changed in it. Where the step changed a few pixels of a tile,
          // a video's coding of the tile differs from both by more.
          const inside = only && tx >= only[0] && ty >= only[1] && tx < only[2] && ty < only[3];
          const old = inside ? least(shown, olds, tx, ty) : 0;
          if (inside && now - old > Math.max(old, least(truths[0], [olds[0]], tx, ty) / 4)) {
            band++;
            worst.band = [tx / TILE, ty / TILE];
          }
          tiles.push([tx / TILE, ty / TILE]);
        } else {
          soft++;
        }
      }
    }
    samples.push([Math.round(at), wrong, soft, band]);
    if (wrong > 0) { worst.wrong = tiles.slice(0, 12); worst.at = Math.round(at); }
    if (at >= watch) return { samples, worst };
  }
}

async function until(check, what, tries = 150) {
  for (let i = 0; i < tries; i++) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(what);
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const lerp = (a, b, t) => Math.round(a + (b - a) * t);

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-stale-'));
  const compose = makeScene(W, H);
  const picture = new Uint8Array(W * H * 4);
  // The monitor's surface: raw pictures, each shown as it arrives.
  const surface = spawn('gst-launch-1.0', ['-q', 'fdsrc', 'fd=0', '!', 'rawvideoparse', `width=${W}`, `height=${H}`,
    'format=rgbx', 'framerate=60/1', '!', 'waylandsink', 'fullscreen=true', 'sync=false'],
  { stdio: ['pipe', 'ignore', 'inherit'] });
  const state = { rect: null, caret: false, shadow: false, lit: false };
  let animating = false;
  const draw = () => new Promise((resolve) => {
    compose(state, picture);
    surface.stdin.write(Buffer.from(picture), resolve);
  });
  const blink = setInterval(() => {
    state.caret = !state.caret;
    if (!animating) draw();
  }, CARET_MS);

  let display = null;
  let relay = null;
  let log = '';
  let browser = null;
  try {
    const restored = [208, 112, 848, 560];
    state.rect = restored;
    await draw();
    await sleep(1000);
    display = spawn(DISPLAY, ['--mirror', '--web', `127.0.0.1:${PORT}`, '--identity-dir', dir,
      '--video', 'software', '--video-codec', 'vp9'], { stdio: ['pipe', 'inherit', 'pipe'] });
    display.stderr.on('data', (d) => { log += d; if (process.env.VERBOSE) process.stderr.write(d); });
    relay = slowTcp(Number(RELAY_PORT), Number(PORT));
    browser = await chromium.launch();
    await sleep(1500);
    const context = await browser.newContext({ locale: 'en-US', viewport: { width: W, height: H } });
    const page = await context.newPage();
    await page.goto(URL);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => log.includes('connected through'), 'the page did not connect');

    const still = ({ rect, shadow, lit }) => ({ rect, shadow, lit });
    const watch = (rect, before, ended, ms, only) => page.evaluate(watchCanvas,
      { source: makeScene.toString(), size: [W, H], rect, before, ended, watch: ms, only });
    // The still screen: the scene is the monitor's picture, pixel for pixel.
    await until(async () => {
      const seen = await watch(still(state), still(state), Date.now(), 100);
      if (seen.error) throw new Error(seen.error);
      return seen.samples.every(([, wrong, soft]) => wrong === 0 && soft === 0);
    }, 'the page does not show the scene exactly while it is still: the test cannot tell an old picture', 40);
    const renderer = await page.evaluate(async () => (await import('./vitral_web.js')).renderer());
    console.log(`stale-test: the page shows the still scene exactly, drawn with ${renderer}`);

    // One step: the window goes from `from` to `to` over ANIMATION_MS, a
    // picture every 60th of a second, and is `gone` at its end if minimized.
    // Its first picture is in the state `first` (shadow, lit), its last in
    // the state `last`.
    const animate = async (from, to, gone, first = {}, last = {}) => {
      animating = true;
      const began = Date.now();
      Object.assign(state, first);
      for (;;) {
        const t = Math.min(1, (Date.now() - began) / ANIMATION_MS);
        state.rect = from.map((v, i) => lerp(v, to[i], t));
        if (t === 1 && gone) state.rect = null;
        if (t === 1) Object.assign(state, last);
        await draw();
        if (t === 1) break;
        await sleep(Math.max(0, 16 - ((Date.now() - began) % 16)));
      }
      animating = false;
      return Date.now();
    };
    const whole = [0, 0, W, H];
    const moved = [468, 202, 1108, 650];
    const button = [600, 700, 680, 720];
    // Just above the taskbar: the shadow below the window reaches it.
    const low = [150, 180, 1130, 640];
    const steps = [
      ['maximized', restored, whole, false],
      ['restored', whole, restored, false],
      ['moved', restored, moved, false],
      ['minimized', moved, button, true],
      ['restored above the taskbar', button, low, false, {}, { shadow: true }],
      ['minimized, its shadow above the taskbar', low, button, true, { shadow: false, lit: true },
        {}, [0, low[3], W, H]],
    ];
    let failed = false;
    for (const [name, from, to, gone, begins, ends, below] of steps) {
      const before = { ...still(state), rect: from };
      // The step that checks the rows below the window goes over a slow link.
      relay.link.mbit = below ? LINK_MBIT : 0;
      const ended = await animate(from, to, gone, begins, ends);
      const result = await watch(still(state), before, ended, WATCH_MS, below);
      if (result.error) throw new Error(result.error);
      if (process.env.VERBOSE) console.log(JSON.stringify(result.samples));
      const last = (bad) => result.samples.filter(([, wrong, soft]) => bad(wrong, soft)).pop();
      const dirty = last((wrong) => wrong > 0);
      const inexact = last((wrong, soft) => wrong + soft > 0);
      const most = Math.max(...result.samples.map(([, wrong]) => wrong));
      const first = result.samples[0][0];
      console.log(`stale-test: ${name}: first seen ${first} ms after the last change; an old picture showed `
        + `until ${dirty ? `${dirty[0]} ms` : 'before that'} (${most} tiles at most), and the screen was not `
        + `exact until ${inexact ? `${inexact[0]} ms` : 'before that'}`
        + (dirty ? `; tiles ${JSON.stringify(result.worst.wrong)} at ${result.worst.at} ms` : ''));
      if (below) {
        const band = result.samples.filter((sample) => sample[3] > 0).pop();
        console.log(`stale-test: ${name}: at ${LINK_MBIT} Mbit/s, the rows below the window showed an old `
          + `picture until ${band ? `${band[0]} ms (${band[3]} tiles then, the last ${JSON.stringify(result.worst.band)})` : 'before that'}`);
        if (band && band[0] > BAND_MS) {
          console.error(`stale-test: ${name}: a band below the window showed an old picture ${band[0]} ms `
            + `after the last change, more than ${BAND_MS} ms`);
          failed = true;
        }
        await sleep(700);
        continue;
      }
      if (dirty && dirty[0] > CLEAN_MS) {
        console.error(`stale-test: ${name}: a tile showed an old picture ${dirty[0]} ms after the last change, `
          + `more than ${CLEAN_MS} ms`);
        failed = true;
      }
      if (inexact && inexact[0] > EXACT_MS) {
        console.error(`stale-test: ${name}: the screen was not exact ${inexact[0]} ms after the last change, `
          + `more than ${EXACT_MS} ms`);
        failed = true;
      }
      await sleep(700);
    }
    const frames = await page.evaluate(async () => (await import('./vitral_web.js')).videoFrames());
    console.log(`stale-test: ${frames} video frames decoded`);
    if (frames === 0) console.log('stale-test: note: nothing went as video; only the exact path was tested');
    if (failed) throw new Error('the page showed an old picture for too long');
    console.log('stale-test: PASS');
  } catch (e) {
    console.error('stale-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    clearInterval(blink);
    if (browser) await browser.close();
    if (display) display.kill();
    if (relay) relay.server.close();
    surface.stdin.destroy();
    surface.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
