// SPDX-License-Identifier: AGPL-3.0-only
//
// A tablet's pen on the web receiver, in a real browser: a tablet in
// Chromium pairs with vitral-demo, which prints the input it gets, and a pen
// (Chromium's own pen events, with pressure, tilt and twist) draws on the
// picture.
//
// 1. With a sender that takes a pen (--accept-pen, as Windows' does), it goes
//    as `Pen`: hovering, touching with its pressure, tilt and twist, moving,
//    lifting and going out of range, each phase in order; its barrel button
//    and its eraser go with it. Fingers that touch while it draws are a palm,
//    ignored; once it is gone, they are fingers again. Switched off from the
//    page (setPenMode("off")), the pen is a mouse again.
// 2. With a sender that does not take a pen, it is a mouse, as before: no
//    `Pen` goes.
//
// Usage: node scripts/pen-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = Number(process.env.PORT || '47462');
const ROOT = path.resolve(__dirname, '..');

/// Pairs a tablet with a demo started with `extra` arguments, and runs
/// `draw(pen, finger, news, page)`, where `pen(type, dx, dy, how)` moves,
/// presses or releases a pen at a point relative to the picture's middle,
/// `finger(type, points)` touches it, and `news()` is what the demo printed
/// since it was last asked.
async function session(browser, port, extra, draw) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-pen-'));
  const demo = spawn(path.join(ROOT, 'target/release/vitral-demo'), [
    '--web', `127.0.0.1:${port}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', dir, '--width', '640', '--height', '360', '--fps', '30',
    '--frames', '900', '--accept-input', '--print-input', '--accept-touch', ...extra,
  ], { stdio: ['pipe', 'ignore', 'pipe'] });
  let said = '';
  demo.stderr.on('data', (d) => { said += d; });
  const page = await browser.newPage({ viewport: { width: 800, height: 360 }, hasTouch: true });
  try {
    await new Promise((r) => setTimeout(r, 1500));
    await page.goto(`http://127.0.0.1:${port}/`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    demo.stdin.write(code + '\n');
    await page.waitForFunction(() => document.getElementById('overlay').style.display === 'none',
      null, { timeout: 20000 });
    const box = await page.locator('#screen').boundingBox();
    const x = box.x + box.width / 2;
    const y = box.y + box.height / 2;
    const cdp = await page.context().newCDPSession(page);
    const pen = (type, dx, dy, how = {}) => cdp.send('Input.dispatchMouseEvent', {
      type,
      x: x + dx,
      y: y + dy,
      pointerType: 'pen',
      button: type === 'mouseMoved' ? 'none' : 'left',
      clickCount: type === 'mouseMoved' ? 0 : 1,
      ...how,
    });
    const finger = (type, points) => cdp.send('Input.dispatchTouchEvent', {
      type,
      touchPoints: points.map(([dx, dy], i) => ({
        x: x + dx, y: y + dy, id: i + 1, radiusX: 10, radiusY: 10,
      })),
    });
    let from = 0;
    const news = async () => {
      await page.waitForTimeout(500);
      const now = said.slice(from);
      from = said.length;
      return now;
    };
    await draw(pen, finger, news, page);
  } finally {
    await page.close();
    demo.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/// The `Pen` messages in what the demo printed, as objects.
function pens(text) {
  return [...text.matchAll(/Pen \{ ([^}]*) \}/g)].map((m) => Object.fromEntries(
    m[1].split(', ').map((field) => {
      const [name, value] = field.split(': ');
      return [name, Number(value)];
    }),
  ));
}

/// Calls a hook of the page, as its menu does.
const hook = (page, name, ...args) => page.evaluate(
  async ([name, args]) => (await import('./vitral_web.js'))[name](...args), [name, args]);

/// Dispatches a pen's pointer event the CDP cannot make (the eraser, the
/// barrel button) on the picture's middle.
const synthetic = (page, type, init) => page.evaluate(([type, init]) => {
  const c = document.getElementById('screen');
  const r = c.getBoundingClientRect();
  c.dispatchEvent(new PointerEvent(type, {
    pointerId: 42, pointerType: 'pen', isPrimary: true, bubbles: true, cancelable: true,
    clientX: r.left + r.width / 2, clientY: r.top + r.height / 2, ...init,
  }));
}, [type, init]);

const phases = (list) => list.map((p) => p.phase).join(',');

(async () => {
  const browser = await chromium.launch();
  try {
    await session(browser, PORT, ['--accept-pen'], async (pen, finger, news, page) => {
      if (!(await hook(page, 'penTaken'))) throw new Error('the page did not see the computer takes a pen');
      if ((await hook(page, 'penMode')) !== 'auto') throw new Error('the pen is not automatic by default');
      // Near, then touching with its pressure, tilt and twist.
      await pen('mouseMoved', 0, 0, { tiltX: 20, tiltY: -10, twist: 30 });
      await pen('mousePressed', 0, 0, { buttons: 1, force: 0.5, tiltX: 30, tiltY: 15, twist: 45 });
      for (let i = 1; i <= 5; i++) {
        await pen('mouseMoved', 10 * i, 5 * i, { buttons: 1, force: 0.8, tiltX: -40, tiltY: 60, twist: 359 });
      }
      // A palm that rests while it draws reaches nothing.
      await finger('touchStart', [[-120, 40]]);
      await finger('touchMove', [[-110, 40]]);
      await finger('touchEnd', []);
      await pen('mouseReleased', 50, 25, { buttons: 0, force: 0 });
      // Out of the picture: out of range.
      await pen('mouseMoved', -390, 0, { buttons: 0 });
      const drawn = await news();
      if (process.env.VERBOSE) console.log(drawn);
      const got = pens(drawn);
      if (/Touch|PointerButton|PointerMotion/.test(drawn)) {
        throw new Error(`a pen or a palm went as a mouse or a finger:\n${drawn}`);
      }
      const order = phases(got);
      if (!/^0(,0)*,1(,2)+,3(,0)*,4$/.test(order)) throw new Error(`the pen's phases are out of order (${order}):\n${drawn}`);
      const down = got.find((p) => p.phase === 1);
      if (Math.abs(down.pressure - 32768) > 300 || down.tilt_x !== 30 || down.tilt_y !== 15 || down.twist !== 45) {
        throw new Error(`the pen touched without its pressure, tilt or twist: ${JSON.stringify(down)}`);
      }
      if (Math.abs(down.x - 320) > 2 || Math.abs(down.y - 180) > 2) {
        throw new Error(`the pen touched elsewhere than the middle: ${JSON.stringify(down)}`);
      }
      const moved = got.filter((p) => p.phase === 2).pop();
      if (Math.abs(moved.pressure - 52428) > 300 || moved.tilt_x !== -40 || moved.tilt_y !== 60 || moved.twist !== 359) {
        throw new Error(`the pen moved without its pressure, tilt or twist: ${JSON.stringify(moved)}`);
      }
      if (got.some((p) => p.phase !== 1 && p.phase !== 2 && p.pressure !== 0)) {
        throw new Error(`a pen pressed without touching:\n${drawn}`);
      }
      if (!(await hook(page, 'penSeen'))) throw new Error('the page did not note that a pen was used');
      // The eraser end touching (button 5), then the barrel button held while
      // hovering: they go with the pen.
      await synthetic(page, 'pointerdown', { button: 5, buttons: 32, pressure: 0.3 });
      await synthetic(page, 'pointerup', { button: 5, buttons: 0, pressure: 0 });
      await synthetic(page, 'pointerdown', { button: 2, buttons: 2, pressure: 0 });
      await synthetic(page, 'pointerup', { button: 2, buttons: 0, pressure: 0 });
      await synthetic(page, 'pointerleave', { buttons: 0 });
      const buttons = pens(await news());
      const erase = buttons.find((p) => p.phase === 1);
      if (!erase || erase.buttons !== 2) throw new Error(`the eraser did not go: ${JSON.stringify(buttons)}`);
      if (!buttons.some((p) => p.phase === 0 && p.buttons === 1)) {
        throw new Error(`the barrel button did not go: ${JSON.stringify(buttons)}`);
      }
      if (buttons[buttons.length - 1].phase !== 4) throw new Error(`the pen did not go away: ${JSON.stringify(buttons)}`);
      // Once the pen is gone a while, fingers are fingers again.
      await page.waitForTimeout(700);
      await finger('touchStart', [[0, 0]]);
      await finger('touchEnd', []);
      const tapped = await news();
      if (!/Touch \{ output: 0, id: \d+, phase: 0/.test(tapped)) throw new Error(`a finger after the pen did not touch:\n${tapped}`);
      // Switched off, the pen is a mouse again.
      if ((await hook(page, 'setPenMode', 'off')) !== 'off') throw new Error('the pen was not switched off');
      await pen('mouseMoved', 0, 0);
      await pen('mousePressed', 0, 0, { buttons: 1, force: 0.5 });
      await pen('mouseReleased', 0, 0, { buttons: 0 });
      const off = await news();
      if (/Pen \{/.test(off) || !/button: 272, pressed: true/.test(off)) throw new Error(`switched off, the pen was not a mouse:\n${off}`);
      await hook(page, 'setPenMode', 'auto');
    });
    await session(browser, PORT + 1, [], async (pen, finger, news, page) => {
      if (await hook(page, 'penTaken')) throw new Error('the page thinks a computer without a pen takes one');
      await pen('mouseMoved', 0, 0);
      await pen('mousePressed', 0, 0, { buttons: 1, force: 0.5 });
      await pen('mouseMoved', 20, 0, { buttons: 1, force: 0.5 });
      await pen('mouseReleased', 20, 0, { buttons: 0 });
      const before = await news();
      if (/Pen \{/.test(before)) throw new Error(`a pen went to a computer that does not take one:\n${before}`);
      if (!/button: 272, pressed: true/.test(before) || !/button: 272, pressed: false/.test(before)) {
        throw new Error(`without a pen taken, a pen did not click as before:\n${before}`);
      }
    });
    console.log('pen-test: PASS (a pen goes as a pen, with pressure, tilt, twist, barrel and eraser, '
      + 'in order; a palm is ignored; switched off or not taken, it is a mouse)');
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(`pen-test: FAIL: ${e.message}`);
  process.exit(1);
});
