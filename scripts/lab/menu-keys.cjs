// SPDX-License-Identifier: AGPL-3.0-only
//
// Parts of scripts/menu-test.cjs: the device's keyboard and the corner
// menu's keys. Chromium's emulation shows no keyboard: one is made by
// telling the page, as Chrome on a phone does, that it covers the bottom of
// the screen (navigator.virtualKeyboard's boundingRect and its
// geometrychange). `h` holds the test's helpers: until, visible, shot,
// openMenu, closeMenu, wait, press, typing, expectKeys, run and shots
// (true when pictures are saved, which then show a grey block where the
// keyboard is).

/** A device's keyboard `height` pixels high over the bottom of the page, as
 *  Chrome reports it; 0 is a keyboard the device closed. */
const deviceKeyboard = (page, height, drawn = false) => page.evaluate(([h, drawn]) => {
  const keyboard = navigator.virtualKeyboard;
  Object.defineProperty(keyboard, 'boundingRect', {
    configurable: true, get: () => new DOMRect(0, innerHeight - h, h ? innerWidth : 0, h),
  });
  keyboard.dispatchEvent(new Event('geometrychange'));
  document.getElementById('device-keyboard')?.remove();
  if (!h || !drawn) return;
  const shown = document.createElement('div');
  shown.id = 'device-keyboard';
  shown.textContent = 'device keyboard';
  Object.assign(shown.style, {
    position: 'fixed', left: 0, right: 0, bottom: 0, height: `${h}px`, zIndex: 9,
    background: '#2b2b2e', color: '#77777c', display: 'flex', alignItems: 'center',
    justifyContent: 'center', font: '14px system-ui', pointerEvents: 'none',
  });
  document.body.append(shown);
}, [height, drawn]);

const bottom = async (page, selector) => {
  const box = await page.locator(selector).boundingBox();
  return box.y + box.height;
};

/** A long press on the V, its pin and the page's textFieldFocused hook
 *  open and close the keyboard (computerFocus); the V and its pins
 *  stand right above it, and nowhere else before it shows; no row of keys
 *  comes with it. */
async function keyboard(page, cdp, h) {
  const v = await bottom(page, '#corner');
  await h.press(page, cdp, '#corner', 650);
  if (!(await h.typing(page))) throw new Error('a long press on the V did not open the keyboard');
  if (await page.locator('#keys').count()) throw new Error('a row of keys came with the keyboard');
  if (await h.visible(page, '#menu')) throw new Error('a long press opened the menu');
  if (await bottom(page, '#corner') !== v) throw new Error('the V moved before the keyboard showed');
  await deviceKeyboard(page, 300, h.shots);
  await h.until(async () => Math.abs(await bottom(page, '#corner') - (v - 300)) < 0.5,
    'the V to stand right above the keyboard', 3000);
  const up = await page.locator('#corner').boundingBox();
  const pin = await page.locator('#pin-keyboard').boundingBox();
  if (pin.y + pin.height > up.y) throw new Error('the pins are not above the V');
  await h.shot(page, 'keyboard-up');
  // The device closes its keyboard: the page lets go of it, the V comes down.
  await deviceKeyboard(page, 0);
  if (await h.typing(page)) throw new Error('the keyboard closed by the device stayed open on the page');
  await h.until(async () => await bottom(page, '#corner') === v, 'the V to come down', 3000);
  await h.press(page, cdp, '#corner', 650);
  await h.press(page, cdp, '#corner', 650);
  if (await h.typing(page)) throw new Error('a second long press did not close the keyboard');
  await page.tap('#pin-keyboard');
  if (!(await h.typing(page))) throw new Error('the keyboard pin did not open the keyboard');
  await page.tap('#pin-keyboard');
  if (await h.typing(page)) throw new Error('the keyboard pin did not close the keyboard');
  await computerFocus(page, h);
}

const hook = (page, focused) => page.evaluate(
  async (f) => (await import('./vitral_web.js')).textFieldFocused(f), focused);

/** A tap on the picture, as on a text field of the computer's; it leaves
 *  the page as it was, not full screen, so that the test may resize it. */
const tapPicture = async (page, h) => {
  const fullscreen = (on) => page.evaluate(
    async (o) => (await import('./vitral_web.js')).autoFullscreen(o), on);
  await fullscreen(false);
  await page.touchscreen.tap(60, 150);
  await h.wait(100);
  await fullscreen(true);
};

/** The computer's word that a text field has focus (textFieldFocused)
 *  opens the keyboard only right after a tap on the picture, and only
 *  while the menu's "Automatic keyboard" is on; the word that the focus
 *  went closes only a keyboard the page opened itself. The switch is kept
 *  in the browser's storage. */
async function computerFocus(page, h) {
  await hook(page, true);
  if (await h.typing(page)) throw new Error('a focus with no tap here opened the keyboard');
  await hook(page, false);
  await tapPicture(page, h);
  await hook(page, true);
  if (!(await h.typing(page))) throw new Error('a focus right after a tap did not open the keyboard');
  await hook(page, true);
  if (!(await h.typing(page))) throw new Error('the focus said again closed the keyboard');
  await hook(page, false);
  if (await h.typing(page)) throw new Error('the focus lost did not close the keyboard the page opened');
  await page.tap('#pin-keyboard');
  await hook(page, false);
  if (!(await h.typing(page))) throw new Error('the focus lost closed the keyboard the user opened');
  await page.tap('#pin-keyboard');
  await h.openMenu(page);
  const toggle = page.locator('#auto-keyboard');
  if (!(await toggle.isVisible()) || await toggle.getAttribute('aria-checked') !== 'true') {
    throw new Error('"Automatic keyboard" is not on in the menu');
  }
  if (h.shots) {
    // The switch in the menu held either way, scrolled into sight.
    for (const [width, height] of [[390, 844], [844, 390]]) {
      await page.setViewportSize({ width, height });
      await h.wait(800);
      await toggle.scrollIntoViewIfNeeded();
      await h.shot(page, `auto-keyboard-${width}x${height}`);
    }
  }
  await toggle.tap();
  if (await toggle.getAttribute('aria-checked') !== 'false') throw new Error('the switch did not go off');
  const kept = await page.evaluate(() => localStorage.getItem('vitral.keyboard.auto'));
  if (kept !== '0') throw new Error(`the switch was kept as ${kept}`);
  await h.shot(page, 'auto-keyboard-off');
  await h.closeMenu(page);
  await tapPicture(page, h);
  await hook(page, true);
  if (await h.typing(page)) throw new Error('switched off, a focus after a tap opened the keyboard');
  await hook(page, false);
  await page.tap('#pin-keyboard');
  if (!(await h.typing(page))) throw new Error('switched off, the keyboard pin did not open the keyboard');
  await page.tap('#pin-keyboard');
  await h.openMenu(page);
  await toggle.tap();
  await h.closeMenu(page);
}

// A phone held either way, and the height of its keyboard.
const SIZES = [[844, 390, 200], [390, 844, 336]];

/** What of the keys does not show at once, within the menu and above the
 *  keyboard, or overflows its key. */
const unseen = (page, keyboardHeight) => page.evaluate((k) => {
  const menu = document.getElementById('menu').getBoundingClientRect();
  const out = [];
  if (menu.bottom > innerHeight - k + 0.5) out.push('the menu under the keyboard');
  for (const key of document.querySelectorAll('#keys-section .press')) {
    const r = key.getBoundingClientRect();
    if (r.top < menu.top || r.bottom > menu.bottom || r.left < menu.left || r.right > menu.right) {
      out.push(`${key.id} out of sight`);
    }
    if (key.scrollWidth > key.clientWidth + 1 || key.scrollHeight > key.clientHeight + 1) {
      out.push(`${key.id} overflows`);
    }
  }
  return out;
}, keyboardHeight);

/** With the keyboard open, the menu opens above it and leaves it open, its
 *  keys first; a key sends its keys and leaves the menu open. */
async function keysWhileTyping(page, h) {
  const seen = [];
  for (const [width, height, k] of SIZES) {
    await page.setViewportSize({ width, height });
    await h.wait(1500);
    if (await h.visible(page, '#keys-section')) throw new Error('the keys show with the menu closed');
    await tapPicture(page, h);
    await hook(page, true);
    await deviceKeyboard(page, k, h.shots);
    await h.until(async () => Math.abs(await bottom(page, '#corner') - (height - 16 - k)) < 0.5,
      'the V to stand right above the keyboard', 3000);
    await h.openMenu(page);
    if (!(await h.typing(page))) throw new Error(`opening the menu closed the keyboard at ${width}x${height}`);
    const first = await page.evaluate(() => document.querySelector('#menu .main').firstElementChild.id);
    if (first !== 'keys-section') throw new Error(`the keys are not first while typing, but ${first}`);
    await h.shot(page, `keys-${width}x${height}`);
    const out = await unseen(page, k);
    if (out.length) throw new Error(`at ${width}x${height}: ${out.join(', ')}`);
    await h.run.news();
    await page.tap('#key-left');
    await page.tap('#key-left');
    await h.expectKeys(h.run, 'two taps on ←', '+105 -105 +105 -105');
    await page.tap('#key-copy');
    await h.expectKeys(h.run, 'Copy', '+29 +46 -46 -29');
    if (!(await h.visible(page, '#menu'))) throw new Error('a key closed the menu');
    if (!(await h.typing(page))) throw new Error('a key closed the keyboard');
    await h.closeMenu(page);
    if (!(await h.typing(page))) throw new Error('closing the menu closed the keyboard');
    await deviceKeyboard(page, 0);
    if (await h.typing(page)) throw new Error('the keyboard closed by the device stayed open');
    seen.push(`${width}x${height}`);
  }
  return seen.join(' and ');
}

module.exports = { keyboard, keysWhileTyping };
