// SPDX-License-Identifier: AGPL-3.0-only
//
// vitral-display on labwc, the desktop of Raspberry Pi OS. With MODE=mirror
// (the default), labwc has no keys bound to its monitor actions: the program
// mirrors labwc's monitor to a browser that pairs, which shows it exactly,
// pixel for pixel, as it changes, and whose clicks, keys and typing reach
// labwc. With MODE=extend, the keys are bound: the program adds a monitor of
// the page's size right of labwc's own, the page shows it exactly and drives
// it, a second device mirrors, and the monitor goes when the program ends.
// Run inside a headless labwc session by scripts/labwc-test.sh.
//
// Usage: scripts/labwc-test.sh

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47510';
const MODE = process.env.MODE || 'mirror';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
const URL = `http://127.0.0.1:${PORT}/`;
// labwc's own monitor, and the device's screen.
const OWN = { name: 'HEADLESS-1', width: 1280, height: 720 };
const SCREEN = { width: 1280, height: 800 };

// grim records any wlroots compositor's monitor, as Sway's.
const { until, overlay, drawn, differing } = require('./lab/sway.cjs');

const say = (what) => console.log(`labwc-test (${MODE}): ${what}`);

async function exact(page, output, dir, when) {
  let last;
  await until(async () => (last = await differing(page, output, dir)) === 0,
    () => `${when}: the page's picture differs from labwc's: ${last} pixels`, 50);
  say(`${when}: the page shows ${output} exactly`);
}

// The page's point that shows pixel (x, y) of a monitor of `size`.
function onPage(box, size, x, y) {
  return [box.x + (x + 0.5) * box.width / size.width, box.y + (y + 0.5) * box.height / size.height];
}

// Pixels that differ between two pictures of a monitor.
function changedPixels(before, after) {
  let changed = 0;
  for (let i = 0; i < before.rgb.length; i += 3) {
    if (before.rgb[i] !== after.rgb[i] || before.rgb[i + 1] !== after.rgb[i + 1]
      || before.rgb[i + 2] !== after.rgb[i + 2]) changed++;
  }
  return changed;
}

// labwc's monitors that are on, as wlr-randr lists them: name, size and place.
function monitors() {
  const found = [];
  for (const line of execFileSync('wlr-randr').toString().split('\n')) {
    const head = line.match(/^(\S+) /);
    const mode = line.match(/^\s+(\d+)x(\d+) px.*\(current/);
    const place = line.match(/^\s+Position: (-?\d+),/);
    const on = line.match(/^\s+Enabled: (\w+)/);
    const last = found[found.length - 1];
    if (head) found.push({ name: head[1], on: true });
    else if (last && mode) Object.assign(last, { width: Number(mode[1]), height: Number(mode[2]) });
    else if (last && place) last.x = Number(place[1]);
    else if (last && on) last.on = on[1] === 'yes';
  }
  return found.filter((m) => m.on);
}

async function pair(browser, display) {
  const context = await browser.newContext({ locale: 'en-US', screen: SCREEN, viewport: SCREEN });
  const page = await context.newPage();
  await page.goto(URL);
  const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
  display.stdin.write(code + '\n');
  await until(async () => await overlay(page) === '', 'the page does not show its screen');
  return page;
}

// The page clicks the desktop and presses F12, both bound to leave a mark.
async function drive(page, size) {
  for (const mark of [process.env.CLICK_MARK, process.env.KEY_MARK]) fs.rmSync(mark, { force: true });
  const box = await page.locator('#screen').boundingBox();
  for (let i = 0; i < 5; i++) await page.mouse.move(...onPage(box, size, 600 + i, 400));
  await page.mouse.down();
  await page.mouse.up();
  await until(() => fs.existsSync(process.env.CLICK_MARK), 'the click did not reach labwc');
  say('the page\'s pointer clicks labwc\'s desktop');
  await page.keyboard.press('F12');
  await until(() => fs.existsSync(process.env.KEY_MARK), 'the key did not reach labwc');
  say('the page\'s keys reach labwc');
  return box;
}

async function mirror(browser, display, log, dir) {
  await until(() => log().includes(`recording ${OWN.name} of labwc`), 'vitral-display did not record labwc\'s monitor');
  if (!log().includes('labwc adds no monitors for other programs: every device mirrors')) {
    throw new Error('vitral-display did not say it mirrors on labwc');
  }
  say('vitral-display found labwc and mirrors its monitor');
  const page = await pair(browser, display);
  await exact(page, OWN.name, dir, 'at first');
  await until(() => log().includes(`: exact: the device shows all ${OWN.width * OWN.height} pixels`),
    'vitral-display did not find the page exact', 100);
  say('vitral-display checked that the page shows the monitor exactly');
  const box = await drive(page, OWN);
  await exact(page, OWN.name, dir, 'with the pointer on it');

  // labwc's menu opens where the page clicks with its right button.
  const before = drawn(OWN.name, dir);
  await page.mouse.move(...onPage(box, OWN, 200, 150));
  await page.mouse.down({ button: 'right' });
  await page.mouse.up({ button: 'right' });
  await until(() => changedPixels(before, drawn(OWN.name, dir)) > 2000, 'labwc\'s menu did not open');
  await exact(page, OWN.name, dir, 'with labwc\'s menu open');
  await page.keyboard.press('Escape');

  // A window typed into from the page shows what was typed.
  let terminal;
  try {
    execFileSync('sh', ['-c', 'command -v foot']);
    terminal = spawn('foot', ['--override=colors.background=204060'], { stdio: 'ignore' });
  } catch (e) {
    say('no foot terminal; typing into a window not tried');
    return;
  }
  try {
    await until(() => changedPixels(before, drawn(OWN.name, dir)) > 20000, 'the terminal did not open', 100);
    const opened = drawn(OWN.name, dir);
    // labwc gives the keys to the new window.
    await page.keyboard.type('vitral');
    await until(() => changedPixels(opened, drawn(OWN.name, dir)) > 20, 'the typed text did not show');
    await exact(page, OWN.name, dir, 'after typing into a window');
    say('keys typed on the page show in labwc\'s window');
  } finally {
    terminal.kill();
  }
}

async function extend(browser, display, log, dir) {
  if (!log().includes('adding monitors to labwc, one at a time')) {
    throw new Error('vitral-display did not find labwc\'s keys');
  }
  const page = await pair(browser, display);
  let added;
  await until(() => (added = monitors().find((m) => m.name !== OWN.name)), 'labwc has no new monitor');
  // Added at labwc's size for headless monitors, then sized and placed.
  const placed = () => added.width === SCREEN.width && added.height === SCREEN.height
    && added.x === OWN.width;
  const { name } = added;
  await until(() => (added = monitors().find((m) => m.name === name)) && placed(),
    () => `the new monitor is ${added && added.width}x${added && added.height} at ${added && added.x}`);
  say(`labwc added ${added.name}, ${added.width}x${added.height}, right of its own monitor`);
  await exact(page, added.name, dir, 'at first');
  await drive(page, SCREEN);
  await exact(page, added.name, dir, 'with the pointer on it');

  // A second device mirrors labwc's own monitor: one is added at a time.
  const second = await pair(browser, display);
  await until(() => log().includes('labwc takes one added monitor at a time'),
    'the second device did not mirror');
  await exact(second, OWN.name, dir, 'on a second device');

  display.stdin.end();
  await until(() => !monitors().some((m) => m.name === added.name),
    'the monitor stayed after vitral-display ended');
  say('the monitor is removed when vitral-display ends');
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-labwc-'));
  const display = spawn(DISPLAY, ['--web', `127.0.0.1:${PORT}`, '--identity-dir', dir, '--until-input-ends'],
    { stdio: ['pipe', 'inherit', 'pipe'] });
  let text = '';
  const log = () => text;
  display.stderr.on('data', (d) => { text += d; process.stderr.write(d); });
  const ended = new Promise((resolve) => display.on('exit', resolve));
  const browser = await chromium.launch();
  try {
    await until(() => text.includes(' open http://'), 'vitral-display did not start', 100);
    await (MODE === 'extend' ? extend : mirror)(browser, display, log, dir);
    display.stdin.end();
    await ended;
    const pauses = text.match(/the receiver says: (nothing arrived|no frame applied).*/g);
    if (pauses) throw new Error(`the link paused: ${pauses.join('; ')}`);
    const differed = text.match(/: not exact: .*/g);
    if (differed) throw new Error(`a check found the page differs: ${differed.join('; ')}`);
    say('the link never paused');
    say('PASS');
  } catch (e) {
    console.error(`labwc-test (${MODE}): FAIL:`, e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
