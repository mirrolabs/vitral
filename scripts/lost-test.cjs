// SPDX-License-Identifier: AGPL-3.0-only
//
// A page that lost its computer keeps trying to reach it by itself while it
// is seen (src/recovery.rs, retry_lost_after), and connects again as soon as
// the computer answers, with no tap: a phone that came back with its Wi-Fi
// still waking stayed on "lost" until the user tapped. A hidden page does
// not try, and tries at once when it is seen again. vitral-demo serves the
// page, which keeps its link in the page (?engine=page) so that the links
// it opens are counted; the demo is stopped, then started again with the
// same identity, so that the page is still paired with it.
//
// While it says the computer was lost, the page shows one button, its own
// ("Connect again"), and under it a quiet link to the scanner, which opens
// the camera (a fake one); the first screen shows only the scanner's button.
//
// Usage: node scripts/lost-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47443';
const ROOT = path.resolve(__dirname, '..');

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-lost-'));
  const start = () => spawn(path.join(ROOT, 'target/release/vitral-demo'), [
    '--web', `127.0.0.1:${PORT}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', dir, '--width', '640', '--height', '360', '--fps', '30',
    '--frames', '100000', '--scenario', 'typing',
  ], { stdio: ['pipe', 'ignore', 'ignore'] });
  let demo = start();
  const browser = await chromium.launch({
    args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream'],
  });
  try {
    const page = await browser.newPage();
    // Counts the links the page opens.
    await page.addInitScript(() => {
      const Native = window.WebSocket;
      window.linksOpened = 0;
      window.WebSocket = function (...args) {
        window.linksOpened += 1;
        return new Native(...args);
      };
      Object.assign(window.WebSocket, Native);
      window.WebSocket.prototype = Native.prototype;
    });
    await new Promise((r) => setTimeout(r, 1500));
    await page.goto(`http://127.0.0.1:${PORT}/?engine=page`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    // What the user can tap: the buttons and links shown and not covered.
    const tappable = () => page.evaluate(() => [...document.querySelectorAll('button, a')]
      .filter((el) => {
        if (!el.checkVisibility()) return false;
        const box = el.getBoundingClientRect();
        const top = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
        return top !== null && el.contains(top);
      })
      .map((el) => `${el.id ? `#${el.id}` : `.${el.className}`}`).sort().join(' '));
    const first = await tappable();
    if (first !== '#scan') throw new Error(`the first screen shows ${first}, not #scan alone`);
    demo.stdin.write(code + '\n');
    const showing = (timeout) => page.waitForFunction(
      () => document.getElementById('overlay').style.display === 'none', null, { timeout });
    await showing(20000);
    const links = () => page.evaluate(() => window.linksOpened);
    const hidden = (h) => page.evaluate((h) => {
      Object.defineProperty(document, 'hidden', { configurable: true, get: () => h });
      document.dispatchEvent(new Event('visibilitychange'));
    }, h);
    // Lost, the page has given up its own tries: the same button shows while
    // they go on, once it says what to check.
    const lost = () => page.waitForSelector('#overlay[data-status="lost"] .take-back', { timeout: 40000 });

    // The computer goes away: the page gives up its own tries, says the
    // computer was lost, and keeps trying by itself.
    demo.kill();
    await lost();
    const atLost = await links();
    await page.waitForTimeout(6000);
    const tried = (await links()) - atLost;
    if (tried < 2) throw new Error(`the lost page tried ${tried} times in 6 s`);

    // Hidden, it does not try; seen again, it tries at once.
    await lost();
    await hidden(true);
    await page.waitForTimeout(500);
    const atHidden = await links();
    await page.waitForTimeout(5000);
    if ((await links()) > atHidden + 1) throw new Error('a hidden page kept trying');

    // One button, the page's own, and the scanner as a link under it, which
    // opens the camera.
    await page.waitForSelector('#overlay .scan-other', { timeout: 40000 });
    const atLostShown = await tappable();
    if (atLostShown !== '.scan-other .take-back') {
      throw new Error(`the lost page shows ${atLostShown}, not one button and the scanner's link`);
    }
    await page.click('#overlay .scan-other');
    await page.waitForFunction(() => document.querySelector('#scanner video')?.videoWidth > 0,
      null, { timeout: 10000 });
    await page.click('#scanner button');
    if (await page.locator('#scanner').count()) throw new Error('the scanner did not close');
    const before = await links();
    const shown = Date.now();
    await hidden(false);
    while ((await links()) === before && Date.now() - shown < 2000) await page.waitForTimeout(25);
    if ((await links()) === before) throw new Error('the page did not try when seen');

    // The computer comes back: the page connects with no tap.
    demo = start();
    const back = Date.now();
    await showing(40000);
    console.log(`lost-test: PASS (one button and the scanner's link while lost; ` +
      `${tried} tries in 6 s while lost; connected again ` +
      `${Date.now() - back} ms after the computer came back)`);
  } finally {
    await browser.close();
    demo.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})().catch((e) => {
  console.error(`lost-test: FAIL: ${e.message}`);
  process.exit(1);
});
