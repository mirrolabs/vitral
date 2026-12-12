// SPDX-License-Identifier: AGPL-3.0-only
//
// Fingers on the web receiver, in a real browser: a phone in Chromium's
// mobile emulation pairs with vitral-demo, which prints the input it gets,
// and touches the picture as a person would.
//
// 1. With a sender that takes a mouse only, fingers become one: a tap must
//    click (left button pressed and released), a finger that slides must
//    scroll (the wheel), and a finger held still must right-click.
// 2. With a sender that takes fingers as a touch screen (--accept-touch, as
//    Windows' does), they go as they are: a tap is a finger down and up,
//    and no button is pressed; 20 quick taps (50 to 120 ms, a second apart)
//    are 20 downs each followed by its up, none merged or lost. A finger
//    that trembles within 8 CSS pixels while it taps stays where it touched
//    (no move, the up there), and one that slides further moves, smoothly,
//    to where it is. Two fingers enlarge the picture on the
//    device instead, and close back to it whole; a quick tap with two
//    right-clicks. On the enlarged picture, one finger moves the view and
//    a tap still taps.
// 2b. With a sender that scrolls by a finger's distance
//    (--accept-finger-scroll, as a wlroots desktop's does), a slide is
//    that distance, in the picture's pixels, then its end once the finger
//    lifts, and no wheel; a finger that touches while the content may go on
//    ends it, and does not click.
// 3. The device's keyboard: its pin beside the corner menu's V shows on a
//    touch screen, what is typed goes as text to a sender that types text
//    (--accept-text) and as US keys to one that does not; erasing is
//    Backspace, Enter is Enter and leaves the keyboard open. The corner
//    menu opens over the keyboard and leaves the field focused; its Copy
//    sends Ctrl+C in order, two taps on its ← two Left presses, and the menu
//    stays open; no row of keys shows.
//    Typing never enlarges the picture: the view only moves so
//    that the text cursor the computer says, or where the finger touched,
//    shows above the keyboard. Three fingers that tap the picture close the
//    keyboard and open it again, and click nothing.
//
// Usage: node scripts/touch-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

// True if a CSS transform enlarges the picture (scale above 1).
function enlarged(transform) {
  const m = /scale\(([\d.]+)\)/.exec(transform || '');
  return !!m && Number(m[1]) > 1.001;
}

const PORT = Number(process.env.PORT || '47442');
const ROOT = path.resolve(__dirname, '..');

/// Pairs a phone with a demo started with `extra` arguments, and runs
/// `touches(touch, said)`, where `touch(type, points)` touches the picture
/// at points relative to its middle and `said()` is what the demo printed.
async function session(browser, port, extra, touches) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-touch-'));
  const demo = spawn(path.join(ROOT, 'target/release/vitral-demo'), [
    '--web', `127.0.0.1:${port}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', dir, '--width', '640', '--height', '360', '--fps', '30',
    '--frames', '900', '--scenario', 'typing', '--accept-input', '--print-input', ...extra,
  ], { stdio: ['pipe', 'ignore', 'pipe'] });
  let said = '';
  demo.stderr.on('data', (d) => { said += d; });
  const page = await browser.newPage({
    viewport: { width: 800, height: 360 }, hasTouch: true, isMobile: true,
  });
  try {
    await new Promise((r) => setTimeout(r, 1500));
    await page.goto(`http://127.0.0.1:${port}/`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    demo.stdin.write(code + '\n');
    await page.waitForFunction(() => document.getElementById('overlay').style.display === 'none',
      null, { timeout: 20000 });
    const box = await page.locator('#screen').boundingBox();
    const x = Math.round(box.x + box.width / 2);
    const y = Math.round(box.y + box.height / 2);
    const cdp = await page.context().newCDPSession(page);
    const touch = (type, points) => cdp.send('Input.dispatchTouchEvent', {
      type,
      touchPoints: points.map(([dx, dy], i) => ({
        x: x + dx, y: y + dy, id: i + 1, radiusX: 10, radiusY: 10,
      })),
    });
    let from = 0;
    // What the demo printed since the last call.
    const news = async () => {
      await page.waitForTimeout(500);
      const now = said.slice(from);
      from = said.length;
      return now;
    };
    await touches(touch, news, page, box);
  } finally {
    await page.close();
    demo.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/// Writes into the keyboard's field as a phone's keyboard does: the value
/// changes, and the field says so; no key is named.
const write = (page, value) => page.evaluate((value) => {
  const field = document.getElementById('typing');
  field.value = '\u00a0\u00a0' + value;
  field.dispatchEvent(new InputEvent('input', { inputType: 'insertText', data: value }));
}, value);

/// Opens the device's keyboard with its pin beside the corner menu's V.
const openKeyboard = async (page) => {
  const button = page.locator('#pin-keyboard');
  await button.waitFor({ state: 'visible', timeout: 5000 });
  await button.tap();
  await page.waitForFunction(() => document.activeElement === document.getElementById('typing'));
};

const tap = async (touch, page) => {
  await touch('touchStart', [[0, 0]]);
  await page.waitForTimeout(80);
  await touch('touchEnd', []);
};

(async () => {
  const browser = await chromium.launch();
  try {
    await session(browser, PORT, [], async (touch, news, page) => {
      await tap(touch, page);
      const tapped = await news();
      if (!/button: 272, pressed: true/.test(tapped) || !/button: 272, pressed: false/.test(tapped)) {
        throw new Error(`a tap did not click:\n${tapped}`);
      }
      await touch('touchStart', [[0, 0]]);
      for (let i = 1; i <= 8; i++) {
        await page.waitForTimeout(16);
        await touch('touchMove', [[0, -12 * i]]);
      }
      await touch('touchEnd', []);
      const slid = await news();
      if (!/PointerAxis/.test(slid)) throw new Error(`a slide did not scroll:\n${slid}`);
      if (/pressed: true/.test(slid)) throw new Error(`a slide pressed a button:\n${slid}`);
      await touch('touchStart', [[0, 0]]);
      await page.waitForTimeout(700);
      await touch('touchEnd', []);
      const held = await news();
      if (!/button: 273, pressed: true/.test(held)) {
        throw new Error(`a finger held still did not right-click:\n${held}`);
      }
      // Without text, typing goes as the keys of a US keyboard.
      await openKeyboard(page);
      await write(page, 'A');
      const typed = await news();
      if (!/key: 42, pressed: true/.test(typed) || !/key: 30, pressed: true/.test(typed)) {
        throw new Error(`typing did not go as keys:\n${typed}`);
      }
      // Three fingers that tap close the keyboard, then open it again.
      const typing = () => page.evaluate(() => document.activeElement?.id === 'typing');
      const three = async () => {
        await touch('touchStart', [[-60, 0]]);
        await touch('touchStart', [[-60, 0], [0, 0]]);
        await touch('touchStart', [[-60, 0], [0, 0], [60, 0]]);
        await page.waitForTimeout(60);
        await touch('touchEnd', []);
      };
      await three();
      if (await typing()) throw new Error('three fingers did not close the keyboard');
      await three();
      if (!(await typing())) throw new Error('three fingers did not open the keyboard');
      const threeSaid = await news();
      if (/PointerButton/.test(threeSaid)) throw new Error(`three fingers clicked:\n${threeSaid}`);
    });
    // A computer with no text cursor to say, as for a web browser's field:
    // the picture is neither enlarged nor shrunk.
    await session(browser, PORT + 3, ['--accept-text', '--no-caret'], async (touch, news, page) => {
      await tap(touch, page);
      await news();
      const before = await page.evaluate(() => document.getElementById('screen').clientHeight);
      await openKeyboard(page);
      const zoomed = await page.evaluate(() => document.getElementById('screen').style.transform);
      if (enlarged(zoomed)) throw new Error(`typing enlarged the picture (${zoomed})`);
      // The keyboard comes over the picture, which keeps its size.
      const after = await page.evaluate(() => document.getElementById('screen').clientHeight);
      if (after !== before) throw new Error(`typing shrank the picture (${before} to ${after})`);
    });
    await session(browser, PORT + 2, ['--accept-text', '--caret', '200,120'], async (touch, news, page) => {
      await tap(touch, page);
      await news();
      await openKeyboard(page);
      if (await page.locator('#keys').count()) throw new Error('a row of keys came with the keyboard');
      const zoomed = await page.evaluate(() => document.getElementById('screen').style.transform);
      if (enlarged(zoomed)) throw new Error(`typing enlarged the picture (${zoomed})`);
      // The text cursor the computer says (200,120 of 640x360) is in sight
      // once the view has eased there.
      await page.waitForTimeout(400);
      const caret = await page.evaluate(() => {
        const c = document.getElementById('screen');
        const r = c.getBoundingClientRect();
        const scale = Math.min(c.clientWidth / 640, c.clientHeight / 360);
        const zoom = r.width / c.clientWidth;
        const x = r.left + zoom * ((c.clientWidth - 640 * scale) / 2 + 200.5 * scale);
        const y = r.top + zoom * ((c.clientHeight - 360 * scale) / 2 + 120.5 * scale);
        return [x / c.clientWidth, y / c.clientHeight];
      });
      if (caret[0] < 0 || caret[0] > 1 || caret[1] < 0 || caret[1] > 1) {
        throw new Error(`the text cursor is out of sight (${caret})`);
      }
      await write(page, 'ñá');
      const typed = await news();
      if (!/Text \{ text: "ñá" \}/.test(typed)) throw new Error(`text did not go as text:\n${typed}`);
      await write(page, 'ñ');
      const erased = await news();
      if (!/key: 14, pressed: true/.test(erased)) throw new Error(`erasing was not Backspace:\n${erased}`);
      await page.evaluate(() => document.getElementById('typing').dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Enter', code: '', bubbles: true, cancelable: true })));
      const entered = await news();
      if (!/key: 28, pressed: true/.test(entered)) throw new Error(`Enter was not Enter:\n${entered}`);
      if (!(await page.evaluate(() => document.activeElement?.id === 'typing'))) {
        throw new Error('Enter closed the keyboard');
      }
      // The corner menu, opened while typing, leaves the keyboard open and
      // sends its keys, in order, without closing.
      const typing = () => page.evaluate(() => document.activeElement?.id === 'typing');
      await page.locator('#corner').tap();
      await page.locator('#menu').waitFor({ state: 'visible', timeout: 5000 });
      if (!(await typing())) throw new Error('opening the menu took the focus from the field');
      await page.locator('#key-copy').tap();
      const keys = async () => [...(await news()).matchAll(/Key \{ key: (\d+), pressed: (true|false) \}/g)]
        .map((m) => `${m[2] === 'true' ? '+' : '-'}${m[1]}`).join(' ');
      const copied = await keys();
      if (copied !== '+29 +46 -46 -29') throw new Error(`Copy sent "${copied}", not Ctrl+C`);
      await page.locator('#key-left').tap();
      await page.locator('#key-left').tap();
      const left = await keys();
      if (left !== '+105 -105 +105 -105') throw new Error(`two taps on ← sent "${left}"`);
      if (!(await page.locator('#menu').isVisible())) throw new Error('a key closed the menu');
      if (!(await typing())) throw new Error('a key in the menu took the focus from the field');
      // The V closes the menu, the keyboard's pin then the keyboard.
      await page.locator('#corner').tap();
      await page.locator('#menu').waitFor({ state: 'hidden', timeout: 5000 });
      if (!(await typing())) throw new Error('closing the menu closed the keyboard');
      await page.locator('#pin-keyboard').tap();
      await page.waitForFunction(() => document.activeElement !== document.getElementById('typing'));
    });
    await session(browser, PORT + 1, ['--accept-touch'], async (touch, news, page, box) => {
      // Quick taps, as a person makes them on a tablet, a second apart:
      // every one reaches the computer as a finger down then up, none
      // merged, none lost.
      await news();
      for (let i = 0; i < 20; i++) {
        await touch('touchStart', [[(i % 5) * 20 - 40, 0]]);
        await page.waitForTimeout(50 + ((i * 37) % 71));
        await touch('touchEnd', []);
        await page.waitForTimeout(1000);
      }
      const quick = await news();
      const phases = [...quick.matchAll(/Touch \{ output: 0, id: (\d+), phase: (\d)/g)]
        .map((m) => [m[1], m[2]]);
      const pairs = phases.filter(([, p], i) => p === '0'
        && phases[i + 1] && phases[i + 1][1] === '2' && phases[i + 1][0] === phases[i][0]).length;
      if (pairs !== 20 || phases.length !== 40) {
        throw new Error(`20 quick taps made ${pairs} finger downs and ups:\n${quick}`);
      }
      // A tap that trembles is a tap where it touched: no move is sent.
      const said = (text) => [...text.matchAll(/phase: (\d), x: (-?\d+), y: (-?\d+)/g)]
        .map((m) => m.slice(1).map(Number));
      await touch('touchStart', [[0, 0]]);
      for (const [dx, dy] of [[3, 0], [5, 3], [-2, 6], [4, -4]]) {
        await page.waitForTimeout(16);
        await touch('touchMove', [[dx, dy]]);
      }
      await touch('touchEnd', []);
      const trembled = said(await news());
      if (trembled.length !== 2 || trembled[0][0] !== 0 || trembled[1][0] !== 2
        || trembled[1][1] !== trembled[0][1] || trembled[1][2] !== trembled[0][2]) {
        throw new Error(`a trembling tap did not stay where it touched: ${JSON.stringify(trembled)}`);
      }
      // A finger that slides past the slop moves, a few pixels at a time,
      // and ends where it is.
      await touch('touchStart', [[0, 0]]);
      for (let i = 1; i <= 15; i++) {
        await page.waitForTimeout(16);
        await touch('touchMove', [[2 * i, 0]]);
      }
      await touch('touchEnd', []);
      const slide = said(await news());
      const xs = slide.filter(([p]) => p === 1).map(([, x]) => x);
      const jumps = xs.map((x, i) => x - (i ? xs[i - 1] : slide[0][1]));
      if (!xs.length || slide[slide.length - 1][1] - slide[0][1] < 25
        || jumps.some((j) => j <= 0 || j > 5)) {
        throw new Error(`a slide did not move smoothly to where it is: ${JSON.stringify(slide)}`);
      }
      await tap(touch, page);
      const tapped = await news();
      if (!/Touch \{ output: 0, id: \d+, phase: 0/.test(tapped) || !/phase: 2/.test(tapped)) {
        throw new Error(`a tap was not a finger down and up:\n${tapped}`);
      }
      if (/PointerButton/.test(tapped)) throw new Error(`a finger pressed a button:\n${tapped}`);
      if (!/size: [1-9]/.test(tapped)) throw new Error(`a finger's size was not sent:\n${tapped}`);
      // The sender's cursor stays in the picture, for the computer's own
      // mouse: the page shows no pointer of its own.
      const cursor = await page.evaluate(() => document.getElementById('screen').style.cursor);
      if (/url\(/.test(cursor)) throw new Error(`a touch screen shows its own pointer (${cursor})`);
      // Two fingers that spread enlarge the picture on the device: the
      // computer gets nothing of them, but the first finger taken back.
      await touch('touchStart', [[-50, 0]]);
      await touch('touchStart', [[-50, 0], [50, 0]]);
      for (let i = 1; i <= 6; i++) await touch('touchMove', [[-50 - 20 * i, 0], [50 + 20 * i, 0]]);
      await touch('touchEnd', []);
      const two = await news();
      const downs = [...two.matchAll(/phase: 0/g)].length;
      if (downs > 1 || /phase: 1/.test(two)) throw new Error(`two fingers reached the computer:\n${two}`);
      if (downs === 1 && !/phase: 3/.test(two)) throw new Error(`the first finger was not taken back:\n${two}`);
      const enlarged = await page.evaluate(() => document.getElementById('screen').style.transform);
      if (!/scale/.test(enlarged)) throw new Error(`spreading two fingers did not enlarge (${enlarged})`);
      // On the enlarged picture, one finger that slides moves the view and
      // reaches nothing; a tap still taps the computer.
      await touch('touchStart', [[0, 0]]);
      for (let i = 1; i <= 6; i++) await touch('touchMove', [[-15 * i, 0]]);
      await touch('touchEnd', []);
      const slid = await news();
      if (/Touch/.test(slid)) throw new Error(`moving the view reached the computer:\n${slid}`);
      const moved = await page.evaluate(() => document.getElementById('screen').style.transform);
      if (moved === enlarged) throw new Error('one finger did not move the enlarged view');
      await tap(touch, page);
      const tapped2 = await news();
      if (!/phase: 0/.test(tapped2) || !/phase: 2/.test(tapped2)) {
        throw new Error(`a tap on the enlarged picture did not tap:\n${tapped2}`);
      }
      // Closing them goes back to the whole picture.
      await touch('touchStart', [[-170, 0]]);
      await touch('touchStart', [[-170, 0], [170, 0]]);
      for (let i = 1; i <= 8; i++) await touch('touchMove', [[-170 + 20 * i, 0], [170 - 20 * i, 0]]);
      await touch('touchEnd', []);
      await news();
      const whole = await page.evaluate(() => document.getElementById('screen').style.transform);
      if (whole !== 'none') throw new Error(`closing two fingers did not show the whole picture (${whole})`);
      // A quick tap with two fingers right-clicks.
      await touch('touchStart', [[-20, 0]]);
      await touch('touchStart', [[-20, 0], [20, 0]]);
      await touch('touchEnd', []);
      const right = await news();
      if (!/button: 273, pressed: true/.test(right)) throw new Error(`a two-finger tap did not right-click:\n${right}`);
      // The page is wider than the picture: bars of 80 pixels at its sides.
      // A finger just over the left bar reaches the picture's first column.
      const edge = -(box.height * 640 / 360) / 2 - 16;
      await touch('touchStart', [[edge, 0]]);
      await touch('touchEnd', []);
      const near = await news();
      if (!/phase: 0, x: 0,/.test(near)) throw new Error(`a finger by the edge missed it:\n${near}`);
    });
    await session(browser, PORT + 4, ['--accept-finger-scroll'], async (touch, news, page, box) => {
      await news();
      // 8 moves of 12 CSS pixels up, quick, lifted while it moves.
      await touch('touchStart', [[0, 0]]);
      for (let i = 1; i <= 8; i++) {
        await page.waitForTimeout(16);
        await touch('touchMove', [[0, -12 * i]]);
      }
      await touch('touchEnd', []);
      const slid = await news();
      const scrolls = [...slid.matchAll(/FingerScroll \{ output: \d+, phase: (\d), horizontal: (-?\d+), vertical: (-?\d+)/g)]
        .map((m) => m.slice(1).map(Number));
      const went = scrolls.reduce((sum, [, , v]) => sum + v, 0) / 256;
      // The picture's pixels of 96 CSS pixels.
      const want = 96 * 360 / Math.min(box.height, box.width * 360 / 640);
      const last = scrolls[scrolls.length - 1];
      if (/PointerAxis/.test(slid) || !last || last[0] !== 1 || scrolls.slice(0, -1).some(([p]) => p !== 0)
        || Math.abs(went - want) > 2) {
        throw new Error(`a slide did not go as its distance (${went} of ${want}), then its end:\n${slid}`);
      }
      // Touched again while the content may go on: it ends, no click.
      await tap(touch, page);
      const stopped = await news();
      if (!/FingerScroll \{ output: \d+, phase: 1/.test(stopped) || /PointerButton/.test(stopped)) {
        throw new Error(`a touch did not stop the content going on, or clicked:\n${stopped}`);
      }
      await tap(touch, page);
      if (!/button: 272, pressed: true/.test(await news())) throw new Error('the next tap did not click');
    });
    console.log('touch-test: PASS (a mouse: taps click, slides scroll, a held finger right-clicks; '
      + 'a touch screen: fingers go as they are, a trembling tap stays put; a desktop that scrolls by distance: '
      + 'a slide goes as far as the finger, a touch stops it; the keyboard types text, keys and shortcuts, '
      + 'and three fingers open and close it)');
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(`touch-test: FAIL: ${e.message}`);
  process.exit(1);
});
