// SPDX-License-Identifier: AGPL-3.0-only
//
// vitral-display on Sway: a browser that pairs gets a monitor of its own,
// sized to its screen and placed right of the others; the page shows it
// exactly, pixel for pixel, as the compositor draws it, and keeps showing it
// as it changes; the page's pointer moves onto it and its keys reach the
// desktop; a window moved on it shows exactly wherever it goes; and the
// monitor goes away when vitral-display is told to stop.
// Run inside a headless Sway session by scripts/sway-test.sh.
//
// Usage: scripts/sway-test.sh

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47500';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
const URL = `http://127.0.0.1:${PORT}/`;
const KEY_MARK = process.env.KEY_MARK;

const { swaymsg, outputs, until, overlay, differing } = require('./lab/sway.cjs');

async function exact(page, name, dir, when) {
  let last;
  await until(async () => (last = await differing(page, name, dir)) === 0,
    () => `${when}: the page's picture differs from Sway's: ${last} pixels`, 50);
  console.log(`sway-test: ${when}: the page shows the monitor exactly`);
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-sway-'));
  const display = spawn(DISPLAY, ['--web', `127.0.0.1:${PORT}`, '--identity-dir', dir, '--until-input-ends'],
    { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const ended = new Promise((resolve) => display.on('exit', resolve));
  const browser = await chromium.launch();
  try {
    await new Promise((r) => setTimeout(r, 1500));
    const laptop = await browser.newContext({ locale: 'en-US', screen: { width: 1280, height: 800 }, viewport: { width: 1280, height: 800 } });
    const page = await laptop.newPage();
    await page.goto(URL);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => await overlay(page) === '', 'the page does not show its screen');

    // A monitor of the laptop's size, right of Sway's own.
    let added;
    await until(() => (added = outputs().find((o) => o.name !== 'HEADLESS-1')), 'Sway has no new monitor');
    const { x, width, height } = added.rect;
    if (`${width}x${height}` !== '1280x800' || x !== 1280) {
      throw new Error(`the new monitor is ${width}x${height} at ${x}`);
    }
    console.log(`sway-test: Sway added ${added.name}, 1280x800, right of its own monitor`);
    await exact(page, added.name, dir, 'at first');
    // The page says what it shows, and vitral-display finds it the same.
    await until(() => log.includes(': exact: the device shows all 1024000 pixels'),
      'vitral-display did not find the page exact', 100);
    console.log('sway-test: vitral-display checked that the page shows its monitor exactly');

    // What changes on it reaches the page.
    swaymsg('output', added.name, 'bg', '#c03020', 'solid_color');
    await exact(page, added.name, dir, 'after its background changed');

    // The page's pointer moves onto it: Sway's focus follows it there.
    const box = await page.locator('#screen').boundingBox();
    for (let i = 0; i < 5; i++) await page.mouse.move(box.x + box.width / 2 + i, box.y + box.height / 2);
    await until(() => outputs().find((o) => o.name === added.name).focused, 'the pointer did not reach the monitor');
    console.log('sway-test: the page\'s pointer moves on the monitor');
    // The pointer goes on moving over a still screen: the link stays busy,
    // with no pause the page would report (see the end).
    for (let i = 0; i < 200; i++) {
      await page.mouse.move(box.x + 200 + (i % 300), box.y + 200 + (i % 50));
      await new Promise((r) => setTimeout(r, 15));
    }
    await exact(page, added.name, dir, 'with the pointer on it');

    // A key reaches the desktop: F12 is bound to leave a mark.
    if (KEY_MARK) {
      await page.keyboard.press('F12');
      await until(() => fs.existsSync(KEY_MARK), 'the key did not reach Sway');
      console.log('sway-test: the page\'s keys reach the desktop');
    }

    // A window opened on it and moved shows exactly wherever it goes: the
    // receiver copies it from where it was, as Sway says where it is.
    let terminal;
    try {
      execFileSync('sh', ['-c', 'command -v foot']);
      terminal = spawn('foot', [], { stdio: 'ignore' });
    } catch (e) {
      console.log('sway-test: no foot terminal; window moves not tried');
    }
    if (terminal) {
      const windows = () => JSON.parse(swaymsg('-t', 'get_tree', '-r'));
      await until(() => JSON.stringify(windows()).includes('"app_id":"foot"'), 'the terminal did not open');
      swaymsg('[app_id=foot]', 'floating', 'enable', ',', 'move', 'position', '40', '60');
      await exact(page, added.name, dir, 'with a window open');
      for (let i = 1; i <= 6; i++) {
        swaymsg('[app_id=foot]', 'move', 'position', String(40 + 70 * i), String(60 + 25 * i));
        await new Promise((r) => setTimeout(r, 50));
      }
      await exact(page, added.name, dir, 'after the window moved');
      terminal.kill();
    }

    // Forgotten, as the application asks, the device loses its link and
    // must pair again, with a new code.
    const id = (log.match(/\(([0-9a-f]{4}(?:-[0-9a-f]{4}){3})\) connected/) || [])[1];
    if (!id) throw new Error('vitral-display did not name the device');
    display.stdin.write(`command forget ${id}\n`);
    await until(() => log.includes(`device ${id} is forgotten`), 'vitral-display did not forget the device');
    await until(async () => (await page.locator('.code').count()) > 0
      && /\d{3}/.test(await page.locator('.code').textContent()), 'the page did not ask to pair again', 150);
    console.log('sway-test: a forgotten device loses its link and must pair again');

    // Told to stop, vitral-display removes the monitor.
    display.stdin.end();
    await ended;
    await until(() => !outputs().some((o) => o.name === added.name), 'the monitor stayed after vitral-display ended');
    console.log('sway-test: the monitor is removed when vitral-display ends');
    // The page reports a pause in what arrived or in what it applied: the
    // link went quiet, as it did once all changes lay below the video layer.
    const pauses = log.match(/the receiver says: (nothing arrived|no frame applied).*/g);
    if (pauses) throw new Error(`the link paused: ${pauses.join('; ')}`);
    const differed = log.match(/: not exact: .*/g);
    if (differed) throw new Error(`a check found the page differs: ${differed.join('; ')}`);
    console.log('sway-test: the link never paused');
    console.log('sway-test: PASS');
  } catch (e) {
    console.error('sway-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
