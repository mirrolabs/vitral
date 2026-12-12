// SPDX-License-Identifier: AGPL-3.0-only
//
// The page's own install button (crates/vitral-web/www/install.js), in a real
// browser (Chromium through Playwright): it shows while the browser offers to
// install the page (beforeinstallprompt), shows the browser's offer when
// pressed, and goes once the page is installed; on Safari for iPhone and
// iPad, which has no such offer, it shows how to add the page to the home
// screen; opened from the home screen, it never shows. It speaks the first
// of the browser's languages the page knows (lang.js).
//
// Usage: node scripts/install-test.cjs   (needs only Playwright's Chromium)

const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const ROOT = path.resolve(__dirname, '..');
const WWW = path.join(ROOT, 'crates/vitral-web/www');
// A secure origin, as installing needs, served by the test itself.
const ORIGIN = 'https://vitral.test';
const PAGE = `<!doctype html><title>t</title>
<div id="overlay"><p>Vitral</p></div>
<button id="install" hidden></button>
<script type="module">
  import { offerInstall } from './install.js';
  offerInstall();
  window.__ready = true;
</script>`;

let failed = 0;
function check(name, ok) {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}`);
  if (!ok) failed += 1;
}

async function open(browser, { init, locale = 'en-US' } = {}) {
  const context = await browser.newContext({ locale });
  const page = await context.newPage();
  if (init) await page.addInitScript(init);
  await page.route(`${ORIGIN}/**`, (route) => {
    const url = new URL(route.request().url());
    // install.js and the page's texts, in the language chosen (lang.js).
    const file = url.pathname.slice(1);
    if (/^[\w.-]+\.js$/.test(file) && fs.existsSync(path.join(WWW, file))) {
      return route.fulfill({ contentType: 'text/javascript', body: fs.readFileSync(path.join(WWW, file)) });
    }
    return route.fulfill({ contentType: 'text/html', body: PAGE });
  });
  await page.goto(`${ORIGIN}/`);
  await page.waitForFunction(() => window.__ready === true);
  return { context, page };
}

const shown = (page) => page.evaluate(() => !document.getElementById('install').hidden);

// The browser's offer, as Chromium sends it: `prompt()` shows it, and
// `userChoice` says what the user chose.
function offer(page, outcome) {
  return page.evaluate((outcome) => {
    window.__prompted = 0;
    const event = new Event('beforeinstallprompt', { cancelable: true });
    event.prompt = async () => {
      window.__prompted += 1;
    };
    event.userChoice = Promise.resolve({ outcome });
    window.dispatchEvent(event);
    return event.defaultPrevented;
  }, outcome);
}

(async () => {
  const browser = await chromium.launch();
  try {
    {
      const { context, page } = await open(browser);
      check('no button before the browser offers to install', !(await shown(page)));
      check('the browser\'s own offer is kept for the button', await offer(page, 'accepted'));
      check('the button shows once the browser offers', await shown(page));
      check('the button says what it does', (await page.textContent('#install .title')) === 'Install Vitral');
      await page.click('#install');
      check('pressing it shows the browser\'s offer', (await page.evaluate(() => window.__prompted)) === 1);
      check('and it goes while the offer shows', !(await shown(page)));
      await page.evaluate(() => window.dispatchEvent(new Event('appinstalled')));
      check('installed, it does not come back', !(await shown(page)));
      await context.close();
    }
    {
      const { context, page } = await open(browser);
      await offer(page, 'dismissed');
      await page.click('#install');
      await page.waitForTimeout(50);
      check('declined, it waits for the browser to offer again', !(await shown(page)));
      await offer(page, 'accepted');
      check('offered again, it shows again', await shown(page));
      await context.close();
    }
    {
      const { context, page } = await open(browser, {
        locale: 'es-CO',
        init: () => Object.defineProperty(navigator, 'standalone', { value: false }),
      });
      check('Safari on iPhone: the button shows without an offer', await shown(page));
      check('in Spanish for a Spanish device', (await page.textContent('#install .title')) === 'Instalar Vitral');
      await page.click('#install');
      const help = await page.textContent('#install-help .steps').catch(() => '');
      check('pressing it says how to add the page to the home screen', help.includes('Compartir') && help.includes('Agregar a inicio'));
      await page.click('#install-help .pill');
      await page.waitForTimeout(400);
      check('and the help closes', (await page.$('#install-help')) === null);
      await context.close();
    }
    {
      // A device that prefers Swiss German, which the page lacks, then German.
      const { context, page } = await open(browser, {
        init: () => Object.defineProperty(navigator, 'languages', { value: ['gsw-CH', 'de-CH', 'de'] }),
      });
      await offer(page, 'accepted');
      check('in German for a device that prefers a language the page lacks, then German',
        (await page.textContent('#install .title')) === 'Vitral installieren'
        && (await page.evaluate(() => document.documentElement.lang)) === 'de');
      await context.close();
    }
    {
      const { context, page } = await open(browser, {
        init: () => Object.defineProperty(navigator, 'languages', { value: ['ja-JP'] }),
      });
      await offer(page, 'accepted');
      check('in Japanese for a Japanese device', (await page.textContent('#install .title')) === 'Vitral をインストール');
      await context.close();
    }
    {
      const { context, page } = await open(browser, {
        init: () => Object.defineProperty(navigator, 'standalone', { value: true }),
      });
      await offer(page, 'accepted');
      check('opened from the home screen, no button', !(await shown(page)));
      await context.close();
    }
  } finally {
    await browser.close();
  }
  if (failed) {
    console.log(`${failed} failed`);
    process.exit(1);
  }
  console.log('PASS');
})();
