// SPDX-License-Identifier: AGPL-3.0-only
//
// A pairing nobody completes holds up no other browser. vitral-demo serves
// the web receiver; page A, a new device, shows a pairing code nobody types.
// Page B, another new device, opens the page too: it must get a code of its
// own at once, not wait behind A's. A's pairing is given up, and A says so
// and offers a new code instead of trying again by itself. Typing B's code
// pairs B, which then shows the screen.
//
// Usage: node scripts/pairing-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47497';
const ROOT = path.resolve(__dirname, '..');
const DEMO = path.join(ROOT, 'target/release/vitral-demo');
const URL = `http://127.0.0.1:${PORT}/`;
const UNPAIRED = 'Pairing was not completed';

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

async function until(check, what) {
  for (let i = 0; i < 100; i++) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(what);
}

const code = async (page) => (await page.locator('.code').textContent({ timeout: 10000 })).replace(/\D/g, '');

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-pairing-'));
  const demo = spawn(DEMO, ['--web', `127.0.0.1:${PORT}`, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
    '--identity-dir', dir, '--seconds', '60', '--video', 'off'], { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  demo.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const browser = await chromium.launch();
  try {
    await new Promise((r) => setTimeout(r, 1000));
    const a = await (await browser.newContext({ locale: 'en-US' })).newPage();
    await a.goto(URL);
    const codeA = await code(a);
    console.log('pairing-test: page A shows a code nobody types');

    const b = await (await browser.newContext({ locale: 'en-US' })).newPage();
    await b.goto(URL);
    const codeB = await code(b);
    if (codeB === codeA) throw new Error('page B shows the same code as A');
    console.log('pairing-test: page B got a code of its own at once');

    await until(async () => (await overlay(a)).includes(UNPAIRED), 'page A does not say its pairing was given up');
    if (!(await a.locator('button.take-back').count())) throw new Error('page A offers no new code');
    // A must not start a new pairing by itself, which would take B's place.
    await a.waitForTimeout(3000);
    if (!(await overlay(a)).includes(UNPAIRED)) throw new Error('page A tried again by itself');
    console.log('pairing-test: page A says its pairing was not completed and offers a new code');

    demo.stdin.write(codeB + '\n');
    await until(async () => (await overlay(b)) === '', 'page B does not show the screen after pairing');
    console.log('pairing-test: typing B\'s code paired B, which shows the screen');
    console.log('pairing-test: PASS');
  } catch (e) {
    console.error('pairing-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    demo.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
