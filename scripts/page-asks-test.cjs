// SPDX-License-Identifier: AGPL-3.0-only
//
// What www/main.js asks before the page starts reaches the page, in a real
// browser (Chromium through Playwright), with vitral-demo serving the page:
//
// 1. How the page came (`via`): the computer's answer, here "usb", is what
//    the page says once linked (the `#via` badge's `data-via`).
// 2. The browser's answer about the local network: on a page reached by a
//    name, where Chrome asks, a "denied" answer makes the page say, once
//    the link closes, that the browser does not let it reach the computer.
// 3. Neither answer is left on `window` for other scripts.
//
// Usage: node scripts/page-asks-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)
// Environment: PORT (default 47500; PORT + 1 is used too).

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = Number(process.env.PORT || '47500');
const ROOT = path.resolve(__dirname, '..');
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// What the page says once the link closes where the browser refused the
// local network (src/texts/en.rs, `network_refused`).
const REFUSED = 'This browser does not let the page reach devices on your network.';

function demo(address, dir) {
  const child = spawn(path.join(ROOT, 'target/release/vitral-demo'), [
    '--web', address, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', dir, '--width', '640', '--height', '360', '--fps', '10',
    '--seconds', '120', '--video', 'off',
  ], { stdio: ['pipe', 'ignore', 'pipe'] });
  child.stderr.on('data', () => {});
  return child;
}

// Pairs `page`, opened at `url`, with the demo `child`, and waits for the
// screen.
async function pair(page, url, child) {
  await page.goto(url);
  const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
  child.stdin.write(code + '\n');
  await page.waitForFunction(
    () => document.getElementById('overlay').style.display === 'none', null, { timeout: 20000 });
}

const globals = (page) => page.evaluate(
  () => ['vitralVia', 'vitralLocalNetwork'].filter((name) => name in window));

async function via(browser, dir) {
  const child = demo(`127.0.0.1:${PORT}`, dir);
  try {
    await wait(1000);
    const page = await browser.newPage();
    // The computer says the page came over a USB cable.
    await page.route('**/via', (route) => route.fulfill({ status: 200, body: 'usb\n' }));
    await pair(page, `http://127.0.0.1:${PORT}/`, child);
    const said = await page.waitForFunction(
      () => document.getElementById('via')?.dataset.via, null, { timeout: 10000 })
      .then((h) => h.jsonValue());
    if (said !== 'usb') throw new Error(`the page says it came through ${said}, not usb`);
    const left = await globals(page);
    if (left.length) throw new Error(`main.js leaves ${left} on window`);
    await page.close();
    return 'the computer\'s answer "usb" is what the page says once linked';
  } finally {
    child.kill();
  }
}

async function localNetwork(dir) {
  const child = demo(`127.0.0.1:${PORT + 1}`, dir);
  const env = { ...process.env, https_proxy: '', HTTPS_PROXY: '', http_proxy: '', HTTP_PROXY: '' };
  const browser = await chromium.launch({
    env, args: ['--host-resolver-rules=MAP vitral 127.0.0.1', '--no-proxy-server'],
  });
  try {
    await wait(1000);
    const context = await browser.newContext({ locale: 'en-US' });
    // The browser answers that the page may not reach the local network.
    await context.addInitScript(() => {
      const query = navigator.permissions.query.bind(navigator.permissions);
      navigator.permissions.query = (descriptor) => (descriptor?.name === 'local-network-access'
        ? Promise.resolve({ state: 'denied', onchange: null })
        : query(descriptor));
    });
    const page = await context.newPage();
    await pair(page, `http://vitral:${PORT + 1}/`, child);
    const left = await globals(page);
    if (left.length) throw new Error(`main.js leaves ${left} on window`);
    // The computer goes: the page says why it cannot reach it again.
    child.kill();
    await page.waitForFunction(
      (text) => document.getElementById('overlay').textContent.includes(text), REFUSED,
      { timeout: 20000 })
      .catch(async () => {
        throw new Error(`the page says "${await page.locator('#overlay').textContent()}"`);
      });
    return 'with the local network denied, the page says so once the link closes';
  } finally {
    await browser.close();
    child.kill();
  }
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-asks-'));
  const browser = await chromium.launch();
  try {
    console.log(`page-asks-test: ${await via(browser, dir)}`);
    console.log(`page-asks-test: ${await localNetwork(dir)}`);
    console.log('page-asks-test: neither answer is left on window');
    console.log('page-asks-test: PASS');
  } finally {
    await browser.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})().catch((e) => {
  console.error(`page-asks-test: FAIL: ${e.message}`);
  process.exit(1);
});
