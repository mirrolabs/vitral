// SPDX-License-Identifier: AGPL-3.0-only
//
// The web receiver's corner menu, in a real browser: a phone held sideways
// in Chromium's mobile emulation (844x390 CSS pixels, 3 device pixels each)
// pairs with vitral-demo, which prints the input it gets and sends a tone as
// its sound, and uses the menu as a person would:
//
// 1. A tap on the V opens the menu and another closes it; the picture's
//    size, place and scale stay as they were, and nothing reaches the
//    computer.
// 2. (scripts/lab/menu-keys.cjs) A long press on the V opens the device's
//    keyboard (the hidden field focused, no row of keys), and the V and its
//    pins stand right above it once it shows; the device closing it closes it
//    on the page; another long press closes it. The keyboard's pin opens
//    and closes it too, and so does the page's hook for the computer's
//    "text field focused" (textFieldFocused), but only right after a tap on
//    the picture and while the menu's "Automatic keyboard" is on, which
//    the browser's storage keeps; the focus lost closes only a keyboard
//    the page opened. Held either way (844x390, 390x844), with the
//    keyboard open, the menu opens above it and leaves it open, its "Keys"
//    first, all in sight, none overflowing; two taps on ← send two Left
//    presses, Copy sends Ctrl+C, and the menu and the keyboard stay open.
// 3. "Sound here" brings the sound to the page, then mutes it here.
// 4. The shortcuts and a pin send the right keys, as the demo prints them.
// 5. Without the computer's windows' list, "Open windows" is hidden; with a
//    list given to the page's hook, it shows each window, and "Bring" and the
//    other screens call the page's hook for moving a window.
// 6. The pins chosen in the menu show beside the V, and the V and the pins
//    take the transparency chosen with the menu's slider, opaque while the
//    menu is open or a finger presses them; both stay after a reload.
// 7. "Disconnect" closes the link and the overlay offers to connect again,
//    which reconnects without a code.
// 8. Over plain HTTP, by a name rather than 127.0.0.1 (not a secure page, as
//    a sender's own page on the network), to a demo that takes no pen: the
//    menu works, without sound, which needs a secure page, and without the
//    pen tile; the tiles left fill their rows. That demo lists its windows
//    only once its user logs in again (`--windows-after-login`): "Open
//    windows" opens on one dim line that says so, in place of the list, and
//    the page asks the computer for the list.
// 9. (scripts/lab/menu-views.cjs) Where the computer takes a pen
//    (`--accept-pen`), the pen tile goes Auto, On, Off, and Auto again. The
//    "Screen" section: hidden without the computer's word, then given what
//    it says through the page's hook, it says whether this screen extends or
//    mirrors, offers the sizes and the main screen while extending, each
//    only where the computer offers it (canScale, canPrimary), the
//    resolution, and the screens to mirror, and asks the page's hooks for
//    what the user chooses.
// 10. The menu and its windows' list on a phone and a tablet held either
//    way (844x390, 390x844, 1280x800, 800x1280): within the screen, with
//    margins, at most 85 % of its height and 420 pixels wide (600 on a
//    phone held sideways, 720 on a tablet), not from edge to edge on a
//    phone, nothing past their sides, and the picture unchanged; held
//    sideways, with or without the computer's screen and windows, its
//    sections in two columns, none clipped, little to scroll; held upright,
//    in one.
//
// Usage: node scripts/menu-test.cjs   (after scripts/build-web.sh and
//        cargo build --release --bin vitral-demo)
// Environment: PORT (default 47480), SHOTS (a folder: pictures of the menu
// closed with its pins, open, the keyboard up, the menu's keys over it, the
// windows' list and the transparency slider are saved there), LANG (the
// page's language, as en, de or zh-Hant; default es).

const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');
const {
  penTile, screenMode, viewports, windowsAfterLogin,
} = require('./lab/menu-views.cjs');
const { keyboard, keysWhileTyping } = require('./lab/menu-keys.cjs');

const PORT = Number(process.env.PORT || '47480');
const ROOT = path.resolve(__dirname, '..');
const SHOTS = process.env.SHOTS || '';
const LOCALE = /^[a-z]{2}(-[A-Za-z]{2,4})?$/.test(process.env.LANG || '') ? process.env.LANG : 'es-ES';
const PHONE = { width: 844, height: 390 };
let lastRun = null;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

async function until(check, what, ms = 15000) {
  const start = Date.now();
  for (;;) {
    const value = await check();
    if (value) return value;
    if (Date.now() - start > ms) throw new Error(`timed out waiting for ${what}`);
    await wait(100);
  }
}

// The demo serves one session a run: `restart` runs it again, as a sender
// that comes back, and the page, paired, reconnects without a code.
function demo(address, dir, pen = true, more = []) {
  const run = { said: '', from: 0 };
  lastRun = run;
  const start = () => {
    run.child = spawn(path.join(ROOT, 'target/release/vitral-demo'), [
      '--web', address, '--web-root', path.join(ROOT, 'crates/vitral-web/dist'),
      '--identity-dir', dir, '--width', '1688', '--height', '780', '--fps', '10',
      '--seconds', '240', '--scenario', 'typing', '--video', 'off', '--accept-input',
      '--print-input', '--audio-tone', '440', ...(pen ? ['--accept-pen'] : []), ...more,
    ], { stdio: ['pipe', 'ignore', 'pipe'] });
    run.child.stderr.on('data', (d) => { run.said += d; });
  };
  start();
  run.restart = async () => {
    const { child } = run;
    if (child.exitCode === null && child.signalCode === null) {
      const exited = new Promise((r) => child.once('exit', r));
      child.kill();
      await exited;
    }
    start();
    await wait(1000);
  };
  // What the demo printed since the last call.
  run.news = async () => {
    await wait(500);
    const now = run.said.slice(run.from);
    run.from = run.said.length;
    return now;
  };
  return run;
}

async function pair(page, url, run) {
  await page.goto(url);
  const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
  run.child.stdin.write(code + '\n');
  await shown(page);
}

const shown = (page) => page.waitForFunction(
  () => document.getElementById('overlay').style.display === 'none', null, { timeout: 20000 })
  .catch(async () => {
    throw new Error(`the screen did not show: "${await page.locator('#overlay').textContent()}"`);
  });

// The picture's place, size and view, as the page lays it out.
const layout = (page) => page.evaluate(() => {
  const c = document.getElementById('screen');
  const r = c.getBoundingClientRect();
  const root = getComputedStyle(document.documentElement);
  return JSON.stringify([r.x, r.y, r.width, r.height, c.style.transform,
    root.getPropertyValue('--fit-w'), root.getPropertyValue('--fit-h'), devicePixelRatio]);
});

const visible = (page, selector) => page.locator(selector).isVisible();
const typing = (page) => page.evaluate(() => document.activeElement?.id === 'typing');
const keysOf = (said) => [...said.matchAll(/Key \{ key: (\d+), pressed: (true|false) \}/g)]
  .map((m) => `${m[2] === 'true' ? '+' : '-'}${m[1]}`).join(' ');

async function expectKeys(run, what, keys) {
  const got = keysOf(await run.news());
  if (got !== keys) throw new Error(`${what} sent "${got}", not "${keys}"`);
}

async function shot(page, name) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  await page.screenshot({ path: path.join(SHOTS, `${name}.png`) });
}

// A finger held on `selector` for `ms`, through the device's touch screen.
async function press(page, cdp, selector, ms) {
  const box = await page.locator(selector).boundingBox();
  const point = [{ x: box.x + box.width / 2, y: box.y + box.height / 2, id: 1, radiusX: 6, radiusY: 6 }];
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: point });
  await wait(ms);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await wait(150);
}

// The quick tiles shown fill their rows: as many in each, no empty cell.
async function fullRows(page) {
  const boxes = await page.locator('#menu .tile:visible').evaluateAll(
    (tiles) => tiles.map((t) => [Math.round(t.getBoundingClientRect().x), Math.round(t.getBoundingClientRect().y)]));
  const columns = new Set(boxes.map((b) => b[0])).size;
  const rows = new Set(boxes.map((b) => b[1])).size;
  if (!boxes.length || columns * rows !== boxes.length) {
    throw new Error(`${boxes.length} tiles in ${rows} rows of ${columns}: an empty cell`);
  }
  return `${boxes.length} tiles in ${rows} row${rows > 1 ? 's' : ''}`;
}

async function openMenu(page) {
  await page.tap('#corner');
  await until(() => visible(page, '#menu'), 'the menu to open');
}

async function closeMenu(page) {
  await page.tap('#corner');
  await until(async () => !(await visible(page, '#menu')), 'the menu to close');
}

async function menuAndPicture(page, run) {
  // The V shows, in the bottom-right corner, with the pins of a new device.
  await until(() => visible(page, '#corner'), 'the V');
  const v = await page.locator('#corner').boundingBox();
  if (v.width !== 52 || v.height !== 52 || v.x + v.width < PHONE.width - 30 || v.y + v.height < PHONE.height - 30) {
    throw new Error(`the V is not a 52 px button in the bottom-right corner: ${JSON.stringify(v)}`);
  }
  await until(() => visible(page, '#pin-sound'), 'the sound pin');
  for (const [pin, shownByDefault] of [['keyboard', true], ['sound', true], ['tab', false], ['fullscreen', false]]) {
    if (await visible(page, `#pin-${pin}`) !== shownByDefault) throw new Error(`the ${pin} pin is wrong by default`);
  }
  await shot(page, 'menu-closed-pins');
  await run.news();
  const before = await layout(page);
  await openMenu(page);
  if (await visible(page, '#pins')) throw new Error('the pins stayed with the menu open');
  const open = await layout(page);
  if (open !== before) throw new Error(`opening the menu changed the picture: ${before} to ${open}`);
  const name = await page.locator('#menu .name').textContent();
  const status = await until(async () => {
    const text = (await page.locator('#menu .state').textContent()) || '';
    return /\d+ Hz/.test(text) ? text : false;
  }, 'the menu to say the link and its rate', 3000);
  const text = await page.locator('#menu').textContent();
  if (/quantum|cu[aá]ntic/i.test(text + await page.locator('body').textContent())) {
    throw new Error('the page says "post-quantum"');
  }
  if (await visible(page, '#windows-open')) throw new Error('"Open windows" shows without the list');
  const tiles = await fullRows(page);
  await shot(page, 'menu-open');
  // A tap beside the menu closes it, and reaches nothing.
  await page.touchscreen.tap(60, 150);
  await until(async () => !(await visible(page, '#menu')), 'a tap beside the menu to close it');
  await openMenu(page);
  await closeMenu(page);
  const after = await layout(page);
  if (after !== before) throw new Error(`closing the menu changed the picture: ${before} to ${after}`);
  const said = await run.news();
  if (/input (Key|PointerButton|Touch|PointerMotion)/.test(said)) {
    throw new Error(`the V or the menu reached the computer:\n${said}`);
  }
  return `"${name}", "${status}", ${tiles}`;
}

async function sound(page, run) {
  await until(() => page.evaluate(() => self.vitralSound?.state === 0), 'the sound to play elsewhere');
  await openMenu(page);
  await page.tap('#tile-sound');
  await until(() => page.evaluate(() => self.vitralSound.state === 1), '"Sound here" to bring the sound');
  await until(() => /audio: plays on/.test(run.said), 'the demo to send its sound');
  await until(async () => (await page.locator('#tile-sound').getAttribute('aria-pressed')) === 'true',
    'the tile to say the sound plays here');
  await until(() => page.evaluate(() => (self.vitralSound.stats?.sounding || 0) > 0), 'the sound to play');
  await page.tap('#tile-sound');
  await until(() => page.evaluate(() => self.vitralSound.state === 2), '"Sound here" to mute it here');
  if ((await page.locator('#tile-sound').getAttribute('aria-pressed')) !== 'false') {
    throw new Error('the tile says the sound plays here while it is muted');
  }
  await closeMenu(page);
}

async function shortcuts(page, run) {
  const CTRL = 29; const SHIFT = 42; const TAB = 15;
  const combo = (...keys) => [...keys.map((k) => `+${k}`), ...keys.reverse().map((k) => `-${k}`)].join(' ');
  await run.news();
  await openMenu(page);
  const wanted = [combo(CTRL, SHIFT, TAB), combo(CTRL, TAB)];
  if (await page.locator('#menu .key').count() !== wanted.length) {
    throw new Error(`expected ${wanted.length} tab shortcuts, found ${await page.locator('#menu .key').count()}`);
  }
  for (let i = 0; i < wanted.length; i++) {
    await page.tap(`#shortcut-${i}`);
    await expectKeys(run, `shortcut ${i}`, wanted[i]);
  }
  await closeMenu(page);
  return combo;
}

async function windows(page) {
  await page.evaluate(() => {
    self.moves = [];
    self.vitralMenu.onMoveWindow((window, screen) => self.moves.push([window, screen]));
    self.vitralMenu.setWindowsAvailable(true);
    self.vitralMenu.setWindowList([
      { id: 11, title: 'Chrome · Correo', screen: 1 },
      { id: 12, title: 'Visual Studio Code', screen: 2 },
      { id: 13, title: 'Spotify', screen: 1 },
      { id: 14, title: 'Explorador de archivos', screen: 7 },
      { id: 15, title: '<b>WhatsApp</b>', screen: 3 },
      { id: 16, title: 'Administrador de tareas', screen: 1, elevated: true },
    ], [{ id: 1, name: '' }, { id: 2 }, { id: 3 }, { id: 7, here: true }]);
  });
  await openMenu(page);
  await page.tap('#windows-open');
  await until(() => visible(page, '#windows-view'), 'the windows\' list');
  const rows = await page.locator('#windows-view .window').allTextContents();
  if (rows.length !== 6 || !rows[4].includes('<b>WhatsApp</b>') || await page.locator('#windows-view b').count()) {
    throw new Error(`the list does not show the windows, as text: ${JSON.stringify(rows)}`);
  }
  const locked = page.locator('#windows-view .window.locked');
  if (await locked.count() !== 1 || !(await locked.locator('.bring').isDisabled()) || !(await locked.locator('.more').isDisabled())) {
    throw new Error('the elevated window is not faded and disabled');
  }
  // The same list, as a computer names it, for its picture.
  await page.evaluate(() => self.vitralMenu.setWindowList([
    { id: 11, title: 'Chrome · Correo', screen: 1 },
    { id: 12, title: 'Visual Studio Code', screen: 2 },
    { id: 13, title: 'Spotify', screen: 1 },
    { id: 14, title: 'Explorador de archivos', screen: 7 },
    { id: 15, title: 'WhatsApp', screen: 3 },
    { id: 16, title: 'Administrador de tareas', screen: 1, elevated: true },
    { id: 17, title: 'Notas', screen: 7, minimized: true },
  ], [{ id: 1, name: '' }, { id: 2 }, { id: 3 }, { id: 7, here: true }]));
  await page.locator('#windows-view .window').nth(1).locator('.more').tap();
  await until(() => visible(page, '#windows-view .places'), 'the other screens');
  await shot(page, 'windows-list');
  await page.locator('#windows-view .places .place').nth(2).tap();
  await page.locator('#windows-view .window').nth(0).locator('.bring').tap();
  await page.locator('#windows-view .window').nth(3).locator('.bring').tap({ force: true });
  await page.locator('#windows-view .window').nth(5).locator('.bring').tap({ force: true });
  // A window minimized on this screen is shown again from its own button.
  await page.locator('#windows-view .window').nth(6).locator('.bring').tap();
  const moves = JSON.stringify(await page.evaluate(() => self.moves));
  if (moves !== '[[12,3],[11,7],[17,7]]') throw new Error(`the moves asked were ${moves}`);
  await page.evaluate(() => self.vitralMenu.setWindowsAvailable(false));
  if (await visible(page, '#windows-view') || await visible(page, '#windows-open')) {
    throw new Error('the windows\' list stayed without the computer\'s list');
  }
  await closeMenu(page);
}

// The opacity of the V and of a pin, as shown.
const opacities = (page) => page.evaluate(() => ['corner', 'pin-keyboard']
  .map((id) => Number(getComputedStyle(document.getElementById(id)).opacity)));

async function pinsAndTransparency(page, run, combo, cdp) {
  await openMenu(page);
  await page.tap('#chip-tab');
  await page.tap('#chip-sound');
  // The V and its pins at their faintest, as the slider is dragged.
  await page.locator('#transparency').scrollIntoViewIfNeeded();
  const slider = await page.locator('#transparency').boundingBox();
  await page.touchscreen.tap(slider.x + 2, slider.y + slider.height / 2);
  await until(async () => (await page.locator('#transparency').inputValue()) === '0.15',
    'the slider to go to its faintest');
  await wait(300);
  const [open] = await opacities(page);
  if (open !== 1) throw new Error(`the V is not opaque while the menu is open (${open})`);
  await shot(page, 'transparency');
  await closeMenu(page);
  if (!(await visible(page, '#pin-tab')) || await visible(page, '#pin-sound')) {
    throw new Error('the pins chosen do not show');
  }
  await wait(300);
  if (String(await opacities(page)) !== '0.15,0.15') {
    throw new Error(`the V and the pins do not take the transparency chosen (${await opacities(page)})`);
  }
  // A finger on the V makes it opaque, to be seen as it is pressed.
  const box = await page.locator('#corner').boundingBox();
  const point = [{ x: box.x + 26, y: box.y + 26, id: 1, radiusX: 6, radiusY: 6 }];
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: point });
  await wait(250);
  const [pressed] = await opacities(page);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchCancel', touchPoints: [] });
  if (pressed !== 1) throw new Error(`the V is not opaque while pressed (${pressed})`);
  await run.news();
  await page.tap('#pin-tab');
  await expectKeys(run, 'the next tab pin', combo(29, 15));
}

// The page disconnects, from the menu: the demo sees the link closed and
// ends; run again, it is not linked to until the user asks.
async function hangUp(page, run) {
  await openMenu(page);
  await page.tap('#disconnect');
  await until(() => visible(page, '#overlay .take-back'), 'the overlay to offer to connect again');
  await until(() => /the receiver closed the link/.test(run.said), 'the demo to see the link closed');
  await run.restart();
  await wait(3000);
  if (!(await visible(page, '#overlay .take-back'))) throw new Error('the page connected again by itself');
}

async function disconnect(page, run) {
  await hangUp(page, run);
  await page.tap('#overlay .take-back');
  await shown(page);
}

async function kept(page, run) {
  await hangUp(page, run);
  await page.reload();
  await shown(page);
  await until(() => visible(page, '#pin-tab'), 'the pins chosen to stay after a reload');
  if (await visible(page, '#pin-sound') || !(await visible(page, '#pin-keyboard'))) {
    throw new Error('the pins chosen did not stay after a reload');
  }
  await wait(300);
  if (String(await opacities(page)) !== '0.15,0.15') {
    throw new Error(`the transparency did not stay after a reload (${await opacities(page)})`);
  }
}

// The page as a sender serves it on the network, over plain HTTP: not a
// secure page. The browser reaches the demo by a name (`vitral`, as a name
// on the local network), which no browser treats as secure as it does
// 127.0.0.1; it goes straight there, not through a proxy of the machine's.
async function plainHttp() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-menu-http-'));
  // This computer takes no pen: the pen tile does not show. It lists its
  // windows only once its user logs in again, as GNOME before it loads
  // Vitral's extension.
  const run = demo(`127.0.0.1:${PORT + 1}`, dir, false, ['--windows-after-login']);
  const env = { ...process.env, https_proxy: '', HTTPS_PROXY: '', http_proxy: '', HTTP_PROXY: '' };
  const browser = await chromium.launch({
    env, args: ['--host-resolver-rules=MAP vitral 127.0.0.1', '--no-proxy-server'],
  });
  try {
    const context = await browser.newContext({ ...phone(), locale: LOCALE });
    // Chrome asks before a page reaches a device by a name it does not
    // know as local; a page at a private address is not asked.
    await context.grantPermissions(['local-network-access']);
    const page = await context.newPage();
    await wait(1500);
    await pair(page, `http://vitral:${PORT + 1}/`, run);
    if (await page.evaluate(() => isSecureContext)) throw new Error('http://vitral is a secure page');
    await openMenu(page);
    await until(() => visible(page, '#tile-keyboard'), 'the keyboard tile');
    if (await visible(page, '#tile-sound')) throw new Error('"Sound here" shows on a page without sound');
    if (!(await visible(page, '#tile-fullscreen'))) throw new Error('no full screen over plain HTTP');
    if (await visible(page, '#tile-pen')) throw new Error('the pen tile shows where the computer takes no pen');
    const tiles = await fullRows(page);
    await run.news();
    await page.tap('#shortcut-1');
    await expectKeys(run, 'a shortcut over plain HTTP', '+29 +15 -15 -29');
    await windowsAfterLogin(page, run, { until, visible, shot });
    return `over plain HTTP, not a secure page, the menu works, without sound nor pen (${tiles}); ` +
      'windows that come after a login are said so, and asked for';
  } finally {
    await browser.close();
    run.child.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

const phone = () => ({
  viewport: PHONE, deviceScaleFactor: 3, isMobile: true, hasTouch: true,
});

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-menu-'));
  const run = demo(`127.0.0.1:${PORT}`, dir);
  const browser = await chromium.launch();
  try {
    const context = await browser.newContext({ ...phone(), locale: LOCALE });
    const page = await context.newPage();
    const cdp = await context.newCDPSession(page);
    await wait(1500);
    await pair(page, `http://127.0.0.1:${PORT}/`, run);
    const header = await menuAndPicture(page, run);
    console.log(`menu-test: a tap opens and closes the menu (${header}); the picture stays as it was`);
    const helpers = {
      until, visible, shot, layout, openMenu, closeMenu, fullRows, wait, press, typing, expectKeys,
      run, shots: !!SHOTS,
    };
    await keyboard(page, cdp, helpers);
    console.log('menu-test: a long press, the pin and textFieldFocused open and close the keyboard');
    const held = await keysWhileTyping(page, helpers);
    console.log(`menu-test: at ${held}, the menu opens over the keyboard, which stays, and its keys send theirs`);
    await page.setViewportSize(PHONE);
    await wait(1500);
    await sound(page, run);
    console.log('menu-test: "Sound here" brings the sound, then mutes it here');
    const combo = await shortcuts(page, run);
    console.log('menu-test: the tab shortcuts send their keys');
    await windows(page);
    console.log('menu-test: the windows\' list shows only with a list, and asks for moves');
    console.log(`menu-test: the pen tile goes ${await penTile(page, helpers)}`);
    await screenMode(page, helpers);
    console.log('menu-test: "Screen" shows only with the computer\'s word, and asks for its choices');
    const sizes = await viewports(page, helpers);
    console.log(`menu-test: the menu fits ${sizes}, and leaves the picture as it was`);
    await page.setViewportSize(PHONE);
    await wait(1500);
    await pinsAndTransparency(page, run, combo, cdp);
    console.log('menu-test: the pins and the transparency chosen show');
    await disconnect(page, run);
    console.log('menu-test: "Disconnect" closes the link until the user connects again');
    await kept(page, run);
    console.log('menu-test: the pins and the transparency chosen stay after a reload');
    console.log(`menu-test: ${await plainHttp()}`);
    console.log('menu-test: PASS');
  } finally {
    await browser.close();
    run.child.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})().catch((e) => {
  console.error(`menu-test: FAIL: ${e.message}`);
  // What the demo said last, but the input it printed.
  const said = (lastRun?.said || '').split('\n').filter((l) => !/ input /.test(l));
  console.error(said.slice(-20).join('\n'));
  process.exit(1);
});
