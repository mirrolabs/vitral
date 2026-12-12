// SPDX-License-Identifier: AGPL-3.0-only
//
// The window list and the device's screen on Sway (docs/bring-windows.md):
// a browser that pairs with vitral-display gets a monitor of its own; the
// page's corner menu is told the desktop's windows and screens, and how
// the device shows the desktop; the device brings a window from Sway's own
// monitor to its screen, scales its screen, mirrors Sway's monitor and
// extends the desktop again, each from the menu's hooks, as a user's tap
// calls them. Run inside a headless Sway session by scripts/sway-test.sh:
//
//   scripts/sway-test.sh scripts/bring-windows-test.cjs
//
// Needs foot, a built web receiver (scripts/build-web.sh) and Playwright with
// Chromium. DISPLAY_BIN names vitral-display (target/release by default).

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47510';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = process.env.DISPLAY_BIN || path.join(ROOT, 'target/release/vitral-display');
const { swaymsg, outputs, until, overlay } = require('./lab/sway.cjs');

// Records what the page hands the menu's hooks, and keeps the handlers the
// page registers, as they are when the menu module sets self.vitralMenu.
function spy() {
  self.__menu = { lists: [], options: [], available: [], handlers: {} };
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
      wrap('setWindowsAvailable', (on) => self.__menu.available.push(on));
      for (const name of ['onMoveWindow', 'onScreenModeRequest', 'onScaleRequest', 'onPrimaryRequest']) {
        wrap(name, (handler) => { self.__menu.handlers[name] = handler; });
      }
      menu = given;
    },
  });
}

const tree = () => JSON.parse(swaymsg('-t', 'get_tree', '-r'));
// The output a window titled `title` is on, by Sway's tree.
function outputOf(title) {
  for (const output of tree().nodes) {
    const stack = [output];
    while (stack.length) {
      const node = stack.pop();
      if (node.name === title && node.pid) return output.name;
      stack.push(...(node.nodes || []), ...(node.floating_nodes || []));
    }
  }
  return null;
}

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-bring-'));
  const terminal = spawn('foot', ['-T', 'bring-me', 'sh', '-c', 'sleep 300'], { stdio: 'ignore' });
  const display = spawn(DISPLAY, ['--web', `127.0.0.1:${PORT}`, '--identity-dir', dir, '--until-input-ends'],
    { stdio: ['pipe', 'inherit', 'pipe'] });
  let log = '';
  display.stderr.on('data', (d) => { log += d; process.stderr.write(d); });
  const browser = await chromium.launch();
  try {
    await until(() => outputOf('bring-me') === 'HEADLESS-1', 'the terminal did not open on HEADLESS-1');
    await new Promise((r) => setTimeout(r, 1500));
    const context = await browser.newContext({ screen: { width: 1280, height: 800 }, viewport: { width: 1280, height: 800 } });
    await context.addInitScript(spy);
    const page = await context.newPage();
    await page.goto(`http://127.0.0.1:${PORT}/`);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => await overlay(page) === '', 'the page does not show its screen');
    const added = () => outputs().find((o) => o.name !== 'HEADLESS-1');
    await until(added, 'Sway added no monitor for the page');
    const mine = added().name;
    const menu = () => page.evaluate(() => ({
      lists: self.__menu.lists, options: self.__menu.options, available: self.__menu.available,
      handlers: Object.keys(self.__menu.handlers),
    }));

    // The list: the terminal, on Sway's monitor; the page's screen is here.
    let list;
    await until(async () => {
      const m = await menu();
      list = m.lists.at(-1);
      return list && list.windows.some((w) => w.title === 'bring-me');
    }, 'the menu was not told the terminal', 150);
    // The page's own screen is called by the page's name, Sway's by its own.
    const screens = { [mine]: list.screens.find((s) => s.here), 'HEADLESS-1': list.screens.find((s) => s.name === 'HEADLESS-1') };
    const window = list.windows.find((w) => w.title === 'bring-me');
    if (!screens[mine] || !screens['HEADLESS-1'] || screens['HEADLESS-1'].here) throw new Error(`screens: ${JSON.stringify(list.screens)}`);
    if (window.screen !== screens['HEADLESS-1'].id) throw new Error(`the terminal is on ${window.screen}`);
    const m = await menu();
    if (!m.available.includes(true)) throw new Error('the menu was not told the list is offered');
    for (const h of ['onMoveWindow', 'onScreenModeRequest', 'onScaleRequest', 'onPrimaryRequest']) {
      if (!m.handlers.includes(h)) throw new Error(`the page registered no ${h}`);
    }
    let options;
    await until(async () => (options = (await menu()).options.at(-1)) && options.mode === 'extend',
      'the menu was not told the page extends the desktop');
    if (options.scale !== 'auto' || !options.canScale || options.canPrimary) {
      throw new Error(`options: ${JSON.stringify(options)}`);
    }
    if (!options.screens.find((s) => s.isThisDevice && s.index === screens[mine].id)) {
      throw new Error(`no screen of this device: ${JSON.stringify(options.screens)}`);
    }
    console.log('bring-windows-test: the menu is told the windows, the screens and the page\'s mode');

    // "Bring": the window comes to the page's monitor.
    await page.evaluate(([id, here]) => self.__menu.handlers.onMoveWindow(id, here),
      [window.id, screens[mine].id]);
    await until(() => outputOf('bring-me') === mine, 'the terminal did not come to the page\'s monitor');
    await until(async () => (await menu()).lists.at(-1).windows
      .find((w) => w.title === 'bring-me')?.screen === screens[mine].id, 'the list did not follow');
    console.log('bring-windows-test: a window is brought to the page\'s screen');

    // Its scale, as the page asks: Sway scales the monitor, the menu is told.
    await page.evaluate(() => self.__menu.handlers.onScaleRequest(125));
    await until(() => added()?.scale === 1.25, 'Sway did not scale the page\'s monitor');
    await until(async () => (await menu()).options.at(-1)?.scale === 125, 'the menu was not told the scale');
    if (!log.includes('asks for a scale of 125 %')) throw new Error('vitral-display did not say the scale asked');
    console.log('bring-windows-test: the page scales its own screen');

    // Mirroring Sway's monitor: the page connects again and mirrors it,
    // at its size; then it extends the desktop again.
    await page.evaluate((index) => self.__menu.handlers.onScreenModeRequest('mirror', index),
      screens['HEADLESS-1'].id);
    // Its size once the first picture came.
    await until(async () => (options = (await menu()).options.at(-1))?.mode === 'mirror' && options.width > 0,
      'the page does not mirror', 150);
    const sway = outputs().find((o) => o.name === 'HEADLESS-1');
    if (options.width !== sway.rect.width || options.height !== sway.rect.height) {
      throw new Error(`the mirror is ${options.width}x${options.height}`);
    }
    await until(() => !outputs().some((o) => o.name === mine), 'the page\'s monitor stayed');
    console.log('bring-windows-test: the page mirrors Sway\'s monitor, at its size');
    await page.evaluate(() => self.__menu.handlers.onScreenModeRequest('extend'));
    await until(async () => (await menu()).options.at(-1)?.mode === 'extend', 'the page does not extend again', 150);
    await until(added, 'no monitor was added again');
    console.log('bring-windows-test: the page extends the desktop again');
    if (!/device \S+ asks to mirror HEADLESS-1/.test(log) || !/device \S+ asks to extend the desktop/.test(log)) {
      throw new Error('vitral-display did not tell the application what the device asked');
    }
    console.log('bring-windows-test: PASS');
  } catch (e) {
    console.error('bring-windows-test: FAIL:', e.message);
    process.exitCode = 1;
  } finally {
    await browser.close();
    display.stdin.end();
    display.kill();
    terminal.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
