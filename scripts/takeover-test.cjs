// SPDX-License-Identifier: AGPL-3.0-only
//
// A second tab of a device takes its screen back (spec 5.15). Run inside a
// GNOME session by scripts/gnome-test.sh: vitral-display mirrors the screen;
// page A pairs and shows it; page B, the same browser in another tab, opens
// it too and takes the screen; A then says another tab has it, and does
// not reconnect by itself; its button takes the screen back, and B says so.
//
// Usage: scripts/gnome-test.sh scripts/takeover-test.cjs

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47495';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
const URL = `http://127.0.0.1:${PORT}/`;
// What a page says once another took its screen: another device, or, since
// tabs of one browser tell each other, another tab of the same browser.
const TAKEN = /Another device took this screen\.|Vitral is open in another tab of this browser\./;

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

// Waits until the page shows the screen (no message over it).
async function showing(page, name) {
  for (let i = 0; i < 100; i++) {
    if (await overlay(page) === '') return;
    await page.waitForTimeout(200);
  }
  throw new Error(`${name} does not show the screen: "${await overlay(page)}"`);
}

// Waits until the page says another device took the screen.
async function replaced(page, name) {
  for (let i = 0; i < 100; i++) {
    if ((await overlay(page)).match(TAKEN)) return;
    await page.waitForTimeout(200);
  }
  throw new Error(`${name} does not say the screen was taken: "${await overlay(page)}"`);
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-takeover-'));
  const display = spawn(DISPLAY, ['--mirror', '--web', `127.0.0.1:${PORT}`, '--identity-dir', dir],
    { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const browser = await chromium.launch();
  const context = await browser.newContext({ locale: 'en-US' });
  try {
    await new Promise((r) => setTimeout(r, 1500));
    const a = await context.newPage();
    await a.goto(URL);
    const code = (await a.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await showing(a, 'page A');
    console.log('takeover-test: page A paired and shows the screen');

    const b = await context.newPage();
    await b.goto(URL);
    await showing(b, 'page B');
    await replaced(a, 'page A');
    if (!(await a.locator('button.take-back').count())) throw new Error('page A has no button to take the screen back');
    // A must not take the screen back by itself.
    await a.waitForTimeout(3000);
    await replaced(a, 'page A');
    await showing(b, 'page B');
    console.log('takeover-test: page B took the screen; page A says so and waits');

    await a.locator('button.take-back').click();
    await showing(a, 'page A');
    await replaced(b, 'page B');
    console.log('takeover-test: page A took the screen back; page B says so');
    if (!log.includes('takes its screen back')) throw new Error('the sender did not report the takeover');
    console.log('takeover-test: PASS');
  } catch (e) {
    console.error('takeover-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
