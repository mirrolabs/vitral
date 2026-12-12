// SPDX-License-Identifier: AGPL-3.0-only
//
// vitral-display on Sway, told by Vitral's application how a device shows
// the desktop: a browser that pairs gets a monitor of its own; told
// `mode DEVICE mirror MONITOR`, it shows that monitor of the desktop
// instead, exactly; told another, it moves there; told `mode DEVICE
// extend`, it gets its own back. `--list-monitors` lists Sway's monitors,
// and `sound DEVICE here` moves the sound there, or says that it cannot.
// Run inside a headless Sway session by scripts/sway-test.sh.
//
// Usage: scripts/sway-test.sh scripts/sway-mirror-test.cjs
// VITRAL_DISPLAY names another build of vitral-display (by default
// target/release/vitral-display); WEB_ROOT another web receiver.

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47510';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = process.env.VITRAL_DISPLAY || path.join(ROOT, 'target/release/vitral-display');
const URL = `http://127.0.0.1:${PORT}/`;

const { swaymsg, outputs, until, overlay, differing } = require('./lab/sway.cjs');

async function exact(page, name, dir, when) {
  let last;
  await until(async () => (last = await differing(page, name, dir)) === 0,
    () => `${when}: the page's picture differs from ${name}: ${last} pixels`, 75);
  console.log(`sway-mirror-test: ${when}: the page shows ${name} exactly`);
}

(async () => {
  // A second monitor of Sway's own, in another colour, for the device to
  // mirror.
  swaymsg('create_output');
  let second;
  await until(() => (second = outputs().find((o) => o.name !== 'HEADLESS-1')), 'Sway made no second monitor');
  swaymsg('output', second.name, 'bg', '#30a040', 'solid_color');
  const listed = execFileSync(DISPLAY, ['--list-monitors']).toString();
  if (!listed.includes('0: HEADLESS-1') || !listed.includes(`1: ${second.name} `)) {
    throw new Error(`--list-monitors said:\n${listed}`);
  }
  console.log('sway-mirror-test: --list-monitors lists Sway\'s monitors');

  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-sway-'));
  const args = ['--web', `127.0.0.1:${PORT}`, '--identity-dir', dir, '--until-input-ends'];
  if (process.env.WEB_ROOT) args.push('--web-root', process.env.WEB_ROOT);
  const display = spawn(DISPLAY, args, { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const browser = await chromium.launch();
  try {
    await new Promise((r) => setTimeout(r, 1500));
    const tablet = await browser.newContext({ locale: 'en-US', screen: { width: 1280, height: 800 }, viewport: { width: 1280, height: 800 } });
    const page = await tablet.newPage();
    await page.goto(URL);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => await overlay(page) === '', 'the page does not show its screen');
    let added;
    await until(() => (added = outputs().find((o) => !['HEADLESS-1', second.name].includes(o.name))),
      'Sway has no monitor for the device');
    await exact(page, added.name, dir, 'at first, its own monitor');
    const id = (log.match(/\(([0-9a-f]{4}(?:-[0-9a-f]{4}){3})\) connected/) || [])[1];
    if (!id) throw new Error('vitral-display did not name the device');

    // Mirroring a monitor named, then another, then its own again.
    display.stdin.write(`command mode ${id} mirror ${second.name}\n`);
    await until(() => log.includes(`device ${id} mirrors ${second.name} from now on`), 'the mode was not taken');
    await exact(page, second.name, dir, 'told to mirror the second monitor');
    display.stdin.write(`command mode ${id} mirror HEADLESS-1\n`);
    await exact(page, 'HEADLESS-1', dir, 'told to mirror the first monitor');
    display.stdin.write(`command mode ${id} extend\n`);
    await exact(page, added.name, dir, 'told to extend again');

    // The sound: it moves there, or the log says the device cannot have it.
    display.stdin.write(`command sound ${id} here\n`);
    await until(() => log.includes(`audio: plays on `) && log.includes(`(${id})`)
      || log.includes(`audio: device ${id} has no link that takes sound`), 'the sound was not moved');
    console.log('sway-mirror-test: the sound goes to the device, or the log says it cannot');
    console.log('sway-mirror-test: PASS');
  } catch (e) {
    console.error('sway-mirror-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.stdin.end();
    display.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
