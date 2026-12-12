// SPDX-License-Identifier: AGPL-3.0-only
//
// The hosted receiver offline, in a real browser (Chromium through
// Playwright). The page built by scripts/build-web.sh is served over HTTPS
// under /receiver/, as the website serves it (scripts/lab/site.cjs, with a
// certificate made for the test). Its service worker (www/sw.js) must cache
// every file that www/files.js lists, and the page must open again from the
// cache with the network cut, every file found, its WebAssembly started.
//
// Usage: node scripts/offline-test.cjs   (after scripts/build-web.sh; needs
//        openssl)
// Environment: PORT (default 47490), DEBUG (prints the page's console).

const fs = require('fs');
const os = require('os');
const path = require('path');
const { pathToFileURL } = require('url');
const { chromium } = require('playwright');
const { servePages } = require('./lab/site.cjs');

const PORT = process.env.PORT || '47490';
const ROOT = path.resolve(__dirname, '..');
const DIST = path.join(ROOT, 'crates/vitral-web/dist');
const URL_ = `https://localhost:${PORT}/receiver/`;

// What the page shows once its WebAssembly started, without a computer to
// link to (src/texts/en.rs, `scan`).
const SCAN = 'Scan the QR code the computer shows to connect to it.';

async function until(what, test, ms = 15000) {
  const end = Date.now() + ms;
  for (;;) {
    const value = await test();
    if (value) return value;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
}

// The paths the page's caches hold.
const cached = (page) => page.evaluate(async () => {
  const paths = [];
  for (const name of await caches.keys()) {
    const cache = await caches.open(name);
    for (const request of await cache.keys()) paths.push(new URL(request.url).pathname);
  }
  return paths;
});

(async () => {
  const { CORE } = await import(pathToFileURL(path.join(DIST, 'files.js')).href);
  const wanted = CORE.map((file) => `/receiver/${file.slice(2)}`);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-offline-'));
  const site = path.join(dir, 'site');
  fs.mkdirSync(site);
  fs.cpSync(DIST, path.join(site, 'receiver'), { recursive: true });
  const server = servePages(site, dir, PORT);
  // A service worker loads only from a certificate the browser trusts.
  const browser = await chromium.launch({ args: ['--ignore-certificate-errors'] });
  try {
    const context = await browser.newContext({ ignoreHTTPSErrors: true, locale: 'en-US' });
    const page = await context.newPage();
    page.on('console', (m) => process.env.DEBUG && console.log('page:', m.text()));
    await page.goto(URL_);
    await until('the service worker', () => page.evaluate(async () => {
      const registration = await navigator.serviceWorker.getRegistration();
      return !!registration?.active;
    }));
    const held = await until('every file in the cache', async () => {
      const paths = await cached(page);
      return wanted.every((file) => paths.includes(file)) && paths;
    });
    console.log(`offline-test: the service worker caches the ${wanted.length} files of files.js (${held.length} in all)`);

    await context.setOffline(true);
    const failed = [];
    // build.txt, asked past every cache, is the one file not to be had offline.
    page.on('requestfailed', (request) => {
      if (new URL(request.url()).pathname !== '/receiver/build.txt') failed.push(request.url());
    });
    await page.reload();
    await until('the page started offline', () => page.evaluate(
      (scan) => document.getElementById('overlay')?.textContent.includes(scan), SCAN));
    if (failed.length) throw new Error(`offline, the page did not get ${failed.join(', ')}`);
    console.log('offline-test: with the network cut, the page opens from the cache and starts');
    console.log('offline-test: PASS');
  } finally {
    await browser.close();
    server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})().catch((e) => {
  console.error(`offline-test: FAIL: ${e.message}`);
  process.exit(1);
});
