// SPDX-License-Identifier: AGPL-3.0-only
//
// vitral-display on KDE Plasma 6: a browser that pairs gets a monitor of its
// own, which KWin adds sized to its screen (Virtual-Vitral-1); the page
// shows it exactly, and the desktop's cursor as its own pointer; the
// desktop's windows are listed to it and come to its screen when it asks;
// its keys reach a terminal there and a finger reaches a program that draws
// where it is touched; its monitor is scaled as it asks; and the monitor is
// removed when vitral-display ends. Run in a KDE Plasma session (KWin with
// OpenGL compositing, PipeWire) by scripts/kde-test.sh.
//
// The session may be elsewhere, as in a virtual machine
// (scripts/kde-vm.sh): KDE_SHELL names a program that runs a shell command
// line in it, DISPLAY_URL the page of a vitral-display already serving
// there, DISPLAY_LOG the file it writes and DISPLAY_INPUT the file its
// standard input reads, a line at a time. SLOW multiplies every wait.
// SCREENSHOTS names a directory for the page's pictures at each step.
//
// Needs foot, weston-simple-touch, kscreen-doctor, a built web receiver
// (scripts/build-web.sh) and Playwright with Chromium.

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const ROOT = path.resolve(__dirname, '..');
const PORT = process.env.PORT || '47520';
const SLOW = Number(process.env.SLOW || 1);
const SHELL = process.env.KDE_SHELL ? process.env.KDE_SHELL.split(' ') : ['sh', '-c'];
const REMOTE = process.env.DISPLAY_URL;
const URL = REMOTE || `http://127.0.0.1:${PORT}/`;
const DISPLAY = process.env.DISPLAY_BIN || path.join(ROOT, 'target/release/vitral-display');
const TYPED = process.env.TYPED_FILE || path.join(os.tmpdir(), `vitral-kde-typed-${process.pid}`);
const NAME = 'Virtual-Vitral-1';
const SIZE = { width: 1024, height: 640 };

const sh = (line) => execFileSync(SHELL[0], [...SHELL.slice(1), line], { timeout: 60000 * SLOW }).toString();
const outputs = () => JSON.parse(sh('kscreen-doctor -j')).outputs;
const shot = (page, name) => process.env.SCREENSHOTS
  && page.screenshot({ path: path.join(process.env.SCREENSHOTS, `kde-${name}.png`) });
const added = () => outputs().find((o) => o.name === NAME && o.enabled !== false);

async function until(check, what, tries = 100) {
  for (let i = 0; i < tries * SLOW; i++) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(typeof what === 'function' ? what() : what);
}

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

// Keeps the page's picture, and counts the pixels changed since.
const keep = (page) => page.evaluate(async () => {
  window.kept = await (await import('./vitral_web.js')).picture();
});
const changed = (page) => page.evaluate(async () => {
  const now = await (await import('./vitral_web.js')).picture();
  const kept = window.kept;
  if (!now || !kept || now.length !== kept.length) return -1;
  let n = 0;
  for (let i = 0; i < now.length; i += 4) {
    if (now[i] !== kept[i] || now[i + 1] !== kept[i + 1] || now[i + 2] !== kept[i + 2]) n++;
  }
  return n;
});

// Records the window lists the page hands its menu, and the handlers the
// menu registers, as scripts/bring-windows-test.cjs does.
function spy() {
  self.__menu = { lists: [], options: [], handlers: {} };
  let menu;
  Object.defineProperty(self, 'vitralMenu', {
    configurable: true,
    get: () => menu,
    set: (given) => {
      const wrap = (name, note) => {
        const real = given[name];
        given[name] = (...args) => {
          note(...args);
          return real?.(...args);
        };
      };
      wrap('setWindowList', (windows, screens) => self.__menu.lists.push({ windows, screens }));
      wrap('setScreenOptions', (options) => self.__menu.options.push(options));
      for (const name of ['onMoveWindow', 'onScaleRequest']) {
        wrap(name, (handler) => { self.__menu.handlers[name] = handler; });
      }
      menu = given;
    },
  });
}

// vitral-display: started here, or already serving in the session.
function startDisplay(dir) {
  if (REMOTE) {
    const read = () => fs.readFileSync(process.env.DISPLAY_LOG, 'utf8');
    const start = read().length;
    return {
      log: () => read().slice(start),
      say: (line) => fs.appendFileSync(process.env.DISPLAY_INPUT, `${line}\n`),
      // The pattern does not match the shell that runs it.
      end: () => sh('pkill -f "[v]itral-display --web"'),
    };
  }
  const display = spawn(DISPLAY, ['--web', `127.0.0.1:${PORT}`, '--identity-dir', dir, '--until-input-ends'],
    { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  return { log: () => log, say: (line) => display.stdin.write(`${line}\n`), end: () => display.stdin.end(), display };
}

// Brings the window titled `title` to the page's screen, from the menu.
async function bring(page, title) {
  let list;
  await until(async () => {
    list = await page.evaluate(() => self.__menu.lists.at(-1));
    return list && list.windows.some((w) => w.title === title);
  }, `the menu was not told of ${title}`, 300);
  const here = list.screens.find((s) => s.here);
  const window = list.windows.find((w) => w.title === title);
  await page.evaluate(([id, screen]) => self.__menu.handlers.onMoveWindow(id, screen), [window.id, here.id]);
  await until(async () => (await page.evaluate(() => self.__menu.lists.at(-1)))
    .windows.find((w) => w.title === title)?.screen === here.id, `${title} did not come to the page's screen`, 300);
  return here;
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-kde-'));
  const display = startDisplay(dir);
  const browser = await chromium.launch();
  const started = [];
  try {
    const context = await browser.newContext({ locale: 'en-US', screen: SIZE, viewport: SIZE, hasTouch: true });
    await context.addInitScript(spy);
    const page = await context.newPage();
    await new Promise((r) => setTimeout(r, 1500));
    await page.goto(URL);
    const code = (await page.locator('.code').textContent({ timeout: 20000 * SLOW })).replace(/\D/g, '');
    display.say(code);
    await until(async () => await overlay(page) === '', 'the page does not show its screen', 300);

    // A monitor of the page's size, added by KWin.
    let output;
    await until(() => (output = added()), `KWin added no ${NAME}`, 100);
    const mode = output.modes.find((m) => m.id === output.currentModeId);
    if (`${mode.size.width}x${mode.size.height}` !== `${SIZE.width}x${SIZE.height}`) {
      throw new Error(`${NAME} is ${mode.size.width}x${mode.size.height}`);
    }
    console.log(`kde-test: KWin added ${NAME}, ${SIZE.width}x${SIZE.height}`);
    const pixels = SIZE.width * SIZE.height;
    await until(() => display.log().includes(`: exact: the device shows all ${pixels} pixels`),
      'vitral-display did not find the page exact', 300);
    console.log('kde-test: the picture arrives: the page shows the monitor exactly');
    await shot(page, '1-monitor');

    // The desktop's cursor, sent apart from the picture, is the page's pointer.
    const box = await page.locator('#screen').boundingBox();
    let css = '';
    await until(async () => {
      await page.mouse.move(box.x + box.width / 3 + Math.random() * 20, box.y + box.height / 3);
      css = await page.evaluate(() => getComputedStyle(document.getElementById('screen')).cursor);
      return css.startsWith('url("data:image/png');
    }, () => `the page shows no cursor of KWin's: ${css}`, 150);
    console.log('kde-test: the page shows the desktop\'s cursor as its own pointer');

    // Keys: a terminal brought to the page's screen takes what it types.
    started.push(`foot -T vitral-keys sh -c 'cat > ${TYPED}'`);
    sh(`(${started.at(-1)}) >/dev/null 2>&1 &`);
    await bring(page, 'vitral-keys');
    console.log('kde-test: the window list is told the terminal, which comes to the page\'s screen');
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await page.waitForTimeout(500 * SLOW);
    await page.keyboard.type('vitral kde', { delay: 50 * SLOW });
    await page.keyboard.press('Enter');
    await until(() => sh(`cat ${TYPED} 2>/dev/null || true`).includes('vitral kde'),
      'the keys did not reach the terminal', 150);
    console.log('kde-test: the page\'s keys reach the terminal');
    await shot(page, '2-keys');

    // A finger: a program that draws where it is touched, and takes no
    // pointer, brought to the page's screen, centred on it.
    started.push('weston-simple-touch');
    sh(`(${started.at(-1)}) >/dev/null 2>&1 &`);
    await bring(page, 'simple-touch');
    await page.waitForTimeout(2000 * SLOW);
    await keep(page);
    const cdp = await context.newCDPSession(page);
    const [cx, cy] = [box.x + box.width / 2, box.y + box.height / 2];
    const touch = (type, dx) => cdp.send('Input.dispatchTouchEvent', {
      type,
      touchPoints: type === 'touchEnd' ? [] : [{ x: cx + dx, y: cy, id: 1, radiusX: 5, radiusY: 5 }],
    });
    await touch('touchStart', -100);
    for (let dx = -95; dx <= 100; dx += 5) {
      await touch('touchMove', dx);
      await new Promise((r) => setTimeout(r, 16 * SLOW));
    }
    await touch('touchEnd', 100);
    let drawn = 0;
    await until(async () => (drawn = await changed(page)) > 50,
      () => `weston-simple-touch drew nothing: ${drawn} pixels changed`, 150);
    console.log(`kde-test: KWin got the finger as a touch: ${drawn} pixels drawn`);
    await shot(page, '3-touch');

    // Its scale, as the page asks.
    await page.evaluate(() => self.__menu.handlers.onScaleRequest(150));
    await until(() => added()?.scale === 1.5, `KWin did not scale ${NAME}`, 150);
    if (!display.log().includes(`${NAME} is scaled to 150 %`)) throw new Error('vitral-display did not say the scale');
    console.log('kde-test: the page scales its own screen');
    await page.waitForTimeout(3000 * SLOW);
    await shot(page, '4-scaled');

    // Told to stop, vitral-display ends its stream: KWin removes the monitor.
    display.end();
    await until(() => !added(), 'the monitor stayed after vitral-display ended', 150);
    console.log('kde-test: the monitor is removed when vitral-display ends');
    const pauses = display.log().match(/the receiver says: (nothing arrived|no frame applied).*/g);
    if (pauses && SLOW === 1) throw new Error(`the link paused: ${pauses.join('; ')}`);
    const differed = display.log().match(/: not exact: .*/g);
    if (differed) throw new Error(`a check found the page differs: ${differed.join('; ')}`);
    console.log('kde-test: PASS');
  } catch (e) {
    console.error('kde-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.display?.kill();
    for (const line of started) {
      // Bracketed, the pattern does not match the shell that runs it.
      const program = line.split(' ')[0];
      try { sh(`pkill -f "[${program[0]}]${program.slice(1)}" || true`); } catch (e) { /* gone */ }
    }
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
