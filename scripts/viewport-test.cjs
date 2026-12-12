// SPDX-License-Identifier: AGPL-3.0-only
//
// The picture stays pixel for pixel while bars come and go, in a real
// browser: a tablet in Chromium's mobile emulation (1280x800 CSS pixels, 2
// device pixels each) shows a 2560x1600 screen of vitral-demo, which fills it
// exactly. Then, as on a real tablet when the browser's or the system's bars
// show (src/fit.rs):
//
// 1. the window loses 25, 60 and 75 pixels of its height for 100 ms, then
//    60 for 1.5 s: the picture's CSS size and place must not change, and what
//    shows must be the same pixels as before, cropped, never resampled, with
//    no grey band;
// 2. a finger drags across the picture: the page must not scroll, nor the
//    window or the picture change;
// 3. the screen turns: the picture is laid out again for it, and what lies
//    around it is black.
//
// Usage: node scripts/viewport-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47460';
const ROOT = path.resolve(__dirname, '..');
const W = 1280;
const H = 800;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

// The canvas's place and size in CSS pixels, its picture's size, and how
// many of the device's pixels each of the picture's takes.
async function layout(page) {
  return page.evaluate(() => {
    const c = document.getElementById('screen');
    const r = c.getBoundingClientRect();
    const fit = Math.min(r.width / c.width, r.height / c.height);
    return {
      x: r.x, y: r.y, w: r.width, h: r.height, scale: fit * devicePixelRatio,
      scrolled: window.scrollY || document.scrollingElement.scrollTop || 0,
      offset: window.visualViewport ? window.visualViewport.offsetTop : 0,
    };
  });
}

function same(a, b) {
  return a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h &&
    Math.abs(a.scale - b.scale) < 1e-6;
}

// Keeps a screenshot in the page under `name`, as ImageData; taken through
// `cdp`, which keeps the window's emulated size as it is.
async function shot(page, cdp, name) {
  const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
  const png = Buffer.from(data, 'base64');
  await page.evaluate(async ([b64, key]) => {
    const img = new Image();
    img.src = `data:image/png;base64,${b64}`;
    await img.decode();
    const c = new OffscreenCanvas(img.width, img.height);
    const g = c.getContext('2d');
    g.drawImage(img, 0, 0);
    window.__shots = window.__shots || {};
    window.__shots[key] = g.getImageData(0, 0, img.width, img.height);
  }, [png.toString('base64'), name]);
}

// Rows of screenshot `now` that differ from the same rows of `before`,
// beyond a few pixels (the cursor may blink).
function differingRows(page, before, now) {
  return page.evaluate(([b, n]) => {
    const was = window.__shots[b];
    const is = window.__shots[n];
    let rows = 0;
    for (let y = 0; y < is.height; y++) {
      let differ = 0;
      for (let x = 0; x < is.width; x++) {
        const i = 4 * (y * is.width + x);
        const j = 4 * (y * was.width + x);
        if (is.data[i] !== was.data[j] || is.data[i + 1] !== was.data[j + 1] ||
          is.data[i + 2] !== was.data[j + 2]) differ++;
      }
      if (differ > 32) rows++;
    }
    return rows;
  }, [before, now]);
}

// Pixels of screenshot `name` that are not black in its bands of `band`
// rows at the top and the bottom, and its size.
function notBlack(page, name, band) {
  return page.evaluate(([key, rows]) => {
    const s = window.__shots[key];
    let count = 0;
    for (const y0 of [0, s.height - rows]) {
      for (let y = y0; y < y0 + rows; y++) {
        for (let x = 0; x < s.width; x++) {
          const i = 4 * (y * s.width + x);
          if (s.data[i] || s.data[i + 1] || s.data[i + 2]) count++;
        }
      }
    }
    return count;
  }, [name, band]);
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-viewport-'));
  const demo = spawn(path.join(ROOT, 'target/release/vitral-demo'), [
    '--web', `127.0.0.1:${PORT}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', dir, '--width', String(2 * W), '--height', String(2 * H), '--fps', '30',
    '--frames', '3000', '--scenario', 'idle', '--accept-input', '--accept-touch',
  ], { stdio: ['pipe', 'ignore', 'ignore'] });
  const browser = await chromium.launch();
  try {
    const context = await browser.newContext({
      viewport: { width: W, height: H }, screen: { width: W, height: H },
      deviceScaleFactor: 2, hasTouch: true, isMobile: true,
    });
    const page = await context.newPage();
    await wait(1000);
    await page.goto(`http://127.0.0.1:${PORT}/?renderer=webgl`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    demo.stdin.write(code + '\n');
    await page.waitForFunction(() => document.getElementById('overlay').style.display === 'none',
      null, { timeout: 20000 });
    await wait(1000);
    const first = await layout(page);
    if (first.w !== W || first.h !== H || Math.abs(first.scale - 1) > 1e-6) {
      throw new Error(`the picture is not pixel for pixel at first: ${JSON.stringify(first)}`);
    }
    // The window changes as bars take room; the screen stays as it is.
    const cdp = await context.newCDPSession(page);
    const metrics = (width, height, screenWidth, screenHeight, type) => cdp.send(
      'Emulation.setDeviceMetricsOverride', {
        width, height, deviceScaleFactor: 2, mobile: true, screenWidth, screenHeight,
        screenOrientation: { type, angle: type.startsWith('portrait') ? 0 : 90 },
      });

    // The page's own buttons stay at the bottom of the window, over the
    // picture: hidden, so that only the picture is compared.
    await page.addStyleTag({ content: '#corner, #pins, #build, #via { visibility: hidden; }' });
    await metrics(W, H, W, H, 'landscapePrimary');
    await wait(400);
    await shot(page, cdp, 'before');

    // 1. Bars for a moment, then one that stays.
    for (const [bar, ms] of [[25, 100], [60, 100], [75, 100], [60, 1500]]) {
      await metrics(W, H - bar, W, H, 'landscapePrimary');
      await wait(ms);
      const during = await layout(page);
      if (!same(during, first)) {
        throw new Error(`a bar of ${bar} px for ${ms} ms moved or scaled the picture: ` +
          JSON.stringify(during));
      }
      await shot(page, cdp, 'seen');
      await metrics(W, H, W, H, 'landscapePrimary');
      const rows = await differingRows(page, 'before', 'seen');
      if (rows > 4) {
        throw new Error(`under a bar of ${bar} px, ${rows} rows of the picture differ: resampled`);
      }
      await wait(400);
      const after = await layout(page);
      if (!same(after, first)) {
        throw new Error(`after a bar of ${bar} px the picture changed: ${JSON.stringify(after)}`);
      }
      console.log(`viewport-test: a bar of ${bar} px for ${ms} ms: the picture stays ` +
        `${after.w}x${after.h} at 100 %, cropped, ${rows} rows differing`);
    }

    // 2. A finger drags across the picture, from its bottom up and across.
    const point = (x, y) => [{ x, y, id: 1, radiusX: 8, radiusY: 8 }];
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: point(640, 780) });
    for (let i = 1; i <= 20; i++) {
      await cdp.send('Input.dispatchTouchEvent', {
        type: 'touchMove', touchPoints: point(640 - 20 * i, 780 - 35 * i),
      });
      await wait(16);
    }
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await wait(400);
    const dragged = await layout(page);
    const inner = await page.evaluate(() => [innerWidth, innerHeight]);
    if (!same(dragged, first) || dragged.scrolled !== 0 || dragged.offset !== 0 ||
      inner[0] !== W || inner[1] !== H) {
      throw new Error(`a drag changed the page: ${JSON.stringify({ dragged, inner })}`);
    }
    console.log('viewport-test: a finger dragged across the picture: no scroll, no change');

    // 3. The screen turns: laid out again, black around the picture.
    await metrics(H, W, H, W, 'portraitPrimary');
    await wait(800);
    const turned = await layout(page);
    if (turned.w !== H || turned.h !== W || Math.abs(turned.scale - H / W) > 0.01) {
      throw new Error(`the picture was not laid out for the turned screen: ${JSON.stringify(turned)}`);
    }
    await shot(page, cdp, 'upright');
    // The picture fits the width: above and below it, the bands are black.
    const band = Math.floor((2 * W - (2 * H * H) / W) / 2) - 2;
    const grey = await notBlack(page, 'upright', band);
    if (band < 10 || grey) throw new Error(`${grey} pixels around the picture are not black`);
    console.log(`viewport-test: the screen turned: the picture laid out at ${turned.w}x${turned.h}, ` +
      `bands of ${band} pixels around it all black`);
    console.log('viewport-test: PASS');
  } catch (e) {
    console.error(`viewport-test: FAIL: ${e.message}`);
    process.exitCode = 1;
  } finally {
    await browser.close();
    demo.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
