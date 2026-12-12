// SPDX-License-Identifier: AGPL-3.0-only
//
// Parts of scripts/menu-test.cjs: the corner menu's pen tile, where the
// computer takes a pen; its "Screen" section, with what the computer would
// say given to the page's hook (size and main screen only where offered); and
// the menu on the screens of phones and tablets, held either way, its
// sections in two columns held sideways and in one held upright; and the
// windows' section of a computer that lists them only once its user logs in
// again. `h` holds
// the test's helpers: until, visible, shot, layout, openMenu, closeMenu,
// fullRows, wait. What the menu says is read from the page's own texts, in
// the language it chose (LANG in scripts/menu-test.cjs), which its Rust
// must have chosen too.

// What a computer would say: two monitors and three devices, this one last.
const SCREENS = [
  { index: 0, name: 'Pantalla 1', primary: true },
  { index: 1, name: 'Pantalla 2' },
  { index: 2, name: 'Fire TV' },
  { index: 3, name: 'Tablet de la cocina' },
  { index: 4, name: 'Tablet', isThisDevice: true },
];
// A name that looks like markup, which must show as text.
const MARKUP = [{ index: 0, name: '<i>Pantalla 4</i>' }, { index: 1, name: 'Tablet', isThisDevice: true }];

const options = (page, given) => page.evaluate((o) => self.vitralMenu.setScreenOptions(o), given);
const text = (page, selector) => page.locator(selector).textContent();
// What the menu says, in the page's language, and the language each side
// of the page chose.
const says = (page) => page.evaluate(async () => {
  const t = (await import('./texts.js')).TEXTS.menu;
  const rust = (await import('./vitral_web.js')).pageLanguage();
  return {
    languages: [document.documentElement.lang, rust],
    extended: t.extended,
    primary: t.primary,
    auto: t.auto,
    mirroring: t.mirroring(`Pantalla 1 · ${t.primary}`),
    mirrored: t.mirrorResolution('@', '@').split('@')[0],
    pen: [t.penModes.auto, t.penModes.on, t.penModes.off, t.penModes.auto].join(', '),
  };
});
// The section's first line at the top of the menu, for its picture.
const top = (page) => page.evaluate(() => document.getElementById('screen-now')
  .scrollIntoView({ block: 'start' }));

/** The section: hidden without the computer's word, then each choice. */
async function screenMode(page, h) {
  const t = await says(page);
  if (t.languages[0] !== t.languages[1]) throw new Error(`the page's scripts speak ${t.languages}`);
  await page.evaluate(() => {
    self.asked = [];
    const ask = (what) => (...args) => self.asked.push([what, ...args]);
    self.vitralMenu.onScreenModeRequest(ask('mode'));
    self.vitralMenu.onScaleRequest(ask('scale'));
    self.vitralMenu.onPrimaryRequest(ask('primary'));
    self.vitralMenu.setWindowsAvailable(true);
  });
  await h.openMenu(page);
  if (await h.visible(page, '#screen-mode')) throw new Error('"Screen" shows without the computer\'s word');
  await options(page, { mode: 'mirror', mirrorOf: 0, screens: MARKUP });
  await h.until(() => h.visible(page, '#screen-sources'), 'the screens to see');
  const marked = await page.locator('#screen-sources .choice').allTextContents();
  if (JSON.stringify(marked) !== '["<i>Pantalla 4</i>"]' || await page.locator('#screen-mode i').count()) {
    throw new Error(`a screen's name was not shown as text: ${JSON.stringify(marked)}`);
  }
  // Size and main screen show only where the computer lets this device
  // change them.
  const parts = async () => [await h.visible(page, '#screen-sizes'), await h.visible(page, '#screen-primary')];
  for (const [canScale, canPrimary] of [[false, false], [true, false], [false, true]]) {
    await options(page, { mode: 'extend', scale: 'auto', primary: false, screens: SCREENS, canScale, canPrimary });
    await h.until(() => h.visible(page, '#screen-mode'), 'the "Screen" section');
    const shown = await parts();
    if (shown[0] !== canScale || shown[1] !== canPrimary) {
      throw new Error(`size and main screen show ${JSON.stringify(shown)} with canScale ${canScale}, canPrimary ${canPrimary}`);
    }
  }
  await options(page, {
    mode: 'extend', scale: 'auto', primary: false, screens: SCREENS, canScale: true, canPrimary: true,
  });
  await h.until(() => h.visible(page, '#screen-sizes'), 'the sizes');
  const now = await text(page, '#screen-now');
  if (now !== t.extended) throw new Error(`the section says "${now}" when extended`);
  const [w, h2] = await page.evaluate(() => {
    const canvas = document.getElementById('screen');
    return [canvas.width, canvas.height];
  });
  const size = await text(page, '#screen-resolution');
  if (!size.includes(`${w}×${h2}`)) throw new Error(`the resolution line says "${size}"`);
  const pressed = (id) => page.locator(id).getAttribute('aria-pressed');
  if (await pressed('#screen-extend') !== 'true' || await pressed('#screen-mirror') !== 'false') {
    throw new Error('Extend and Mirror do not show Extend chosen');
  }
  if (await h.visible(page, '#screen-sources')) throw new Error('the screens to see show while extending');
  if ((await page.locator('#screen-sizes .chip[aria-pressed="true"]').textContent()) !== t.auto) {
    throw new Error('the size is not Auto at first');
  }
  await top(page);
  await h.shot(page, 'screen-extend');
  await page.locator('#screen-sizes [data-scale="150"]').tap();
  await page.locator('#screen-primary').tap();
  // Mirror, chosen with no screen yet: the main one is asked for, and the
  // screens to see show at once, this device's left out, names as text.
  await page.locator('#screen-mirror').tap();
  await h.until(() => h.visible(page, '#screen-sources'), 'the screens to see');
  if (await h.visible(page, '#screen-sizes') || await h.visible(page, '#screen-primary')) {
    throw new Error('size or main screen shows with Mirror chosen');
  }
  const copies = await page.locator('#screen-sources .choice').allTextContents();
  const named = JSON.stringify(copies);
  if (named !== JSON.stringify([`Pantalla 1 · ${t.primary}`, 'Pantalla 2', 'Fire TV', 'Tablet de la cocina'])) {
    throw new Error(`the screens to see are ${named}`);
  }
  await page.locator('#screen-sources .choice').nth(2).tap();
  await page.locator('#screen-extend').tap();
  const asked = JSON.stringify(await page.evaluate(() => self.asked));
  const wanted = '[["scale",150],["primary",true],["mode","mirror",0],["mode","mirror",2],["mode","extend",null]]';
  if (asked !== wanted) throw new Error(`the section asked ${asked}`);
  // Mirroring, as the computer says: no size nor main screen, the screen
  // copied chosen, and the resolution of the screen copied.
  await options(page, { mode: 'mirror', mirrorOf: 0, screens: SCREENS });
  await h.until(async () => (await text(page, '#screen-now')) === t.mirroring,
    'the section to say what it mirrors');
  if (await pressed('#screen-mirror') !== 'true') throw new Error('Mirror is not shown chosen');
  if (await h.visible(page, '#screen-sizes') || await h.visible(page, '#screen-primary')) {
    throw new Error('size or main screen shows while mirroring');
  }
  if (!(await text(page, '#screen-resolution')).startsWith(t.mirrored)) throw new Error('no mirrored resolution line');
  const copied = await page.locator('#screen-sources [aria-pressed="true"]').getAttribute('data-index');
  if (copied !== '0') throw new Error(`the screen mirrored is not shown as chosen (${copied})`);
  await top(page);
  await h.shot(page, 'screen-mirror');
  // A computer with no screen but this device's: Mirror asks nothing, and
  // says why in place of an empty list.
  await page.evaluate(() => { self.asked = []; });
  await options(page, { mode: 'extend', scale: 'auto', screens: [{ index: 0, name: 'Tablet', isThisDevice: true }] });
  // Shown disabled, and still answers a tap.
  await page.locator('#screen-mirror').tap({ force: true });
  await h.until(() => h.visible(page, '#screen-none'), 'why there is no screen to see');
  if (await page.locator('#screen-sources').count()) throw new Error('an empty list of screens to see shows');
  // Mirror tapped again before the computer answered is asked again.
  await options(page, { mode: 'extend', scale: 'auto', screens: SCREENS });
  await page.locator('#screen-mirror').tap();
  await page.locator('#screen-mirror').tap();
  const again = JSON.stringify(await page.evaluate(() => self.asked));
  if (again !== '[["mode","mirror",0],["mode","mirror",0]]') throw new Error(`Mirror tapped twice asked ${again}`);
  await options(page, { mode: 'extend', scale: 125, primary: true, screens: SCREENS, canScale: true, canPrimary: true });
  await h.closeMenu(page);
}

// Phones and tablets, held either way, in CSS pixels.
const VIEWPORTS = [[844, 390], [390, 844], [1280, 800], [800, 1280]];
const MARGIN = 8;

/** The menu's panel, and whether anything in it reaches past its sides. */
const panel = (page) => page.evaluate(() => {
  const menu = document.getElementById('menu');
  const r = menu.getBoundingClientRect();
  const out = [];
  for (const el of menu.querySelectorAll('button, a, input, .label, .note, .now, p')) {
    const b = el.getBoundingClientRect();
    if (!b.width) continue;
    if (b.left < r.left - 0.5 || b.right > r.right + 0.5 || el.scrollWidth > el.clientWidth + 1) {
      out.push(el.id || el.className || el.tagName);
    }
  }
  const body = menu.querySelector('.body');
  if (body.scrollWidth > body.clientWidth + 1) out.push('the body scrolls sideways');
  return { x: r.x, y: r.y, w: r.width, h: r.height, out };
});

/**
 * The menu's groups of sections: how many columns they stand in, and what
 * is clipped (a group over another, a control past its group, the groups
 * past what the menu scrolls to), and how far the menu scrolls.
 */
const columns = (page) => page.evaluate(() => {
  const main = document.querySelector('#menu .main');
  const body = document.querySelector('#menu .body');
  const parts = [...main.children].filter((p) => p.getClientRects().length);
  const boxes = parts.map((p) => p.getBoundingClientRect());
  const clipped = [];
  boxes.forEach((a, i) => boxes.forEach((b, j) => {
    if (i < j && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1) {
      clipped.push(`${parts[i].className} over ${parts[j].className}`);
    }
  }));
  for (const el of main.querySelectorAll('button, input')) {
    const r = el.getBoundingClientRect();
    if (!r.width) continue;
    const p = boxes[parts.findIndex((part) => part.contains(el))];
    if (r.left < p.left - 0.5 || r.right > p.right + 0.5 || r.top < p.top - 0.5 || r.bottom > p.bottom + 0.5) {
      clipped.push(el.id || el.className);
    }
  }
  const top = body.getBoundingClientRect().top - body.scrollTop;
  if (Math.max(...boxes.map((b) => b.bottom)) - top > body.scrollHeight + 1) clipped.push('past the scroll');
  const lefts = new Set(parts.filter((p) => p.classList.contains('column'))
    .map((p) => Math.round(p.getBoundingClientRect().left)));
  return { columns: lefts.size, clipped, scroll: body.scrollHeight - body.clientHeight, height: body.clientHeight };
});

/** Two columns held sideways, one held upright; nothing clipped. */
async function columnsFit(page, [width, height], what) {
  const c = await columns(page);
  const where = `${what} at ${width}x${height}: ${JSON.stringify(c)}`;
  const wanted = width > height ? 2 : 1;
  if (c.columns !== wanted) throw new Error(`the sections stand in ${c.columns} columns, not ${wanted}, ${where}`);
  if (c.clipped.length) throw new Error(`${c.clipped.join(', ')} clipped, ${where}`);
  return c;
}

async function fits(page, [width, height], what) {
  const p = await panel(page);
  const where = `${what} at ${width}x${height}: ${JSON.stringify(p)}`;
  if (p.x < MARGIN || p.y < MARGIN || p.x + p.w > width - MARGIN || p.y + p.h > height - MARGIN) {
    throw new Error(`the menu leaves the screen's margins, ${where}`);
  }
  if (p.h > height * 0.85 + 1) throw new Error(`the menu is higher than 85 % of the screen, ${where}`);
  const widest = height <= 560 ? 600 : width > height && width >= 760 ? 720 : 420;
  if (p.w > widest + 1) throw new Error(`the menu is wider than ${widest} px, ${where}`);
  if (width <= 480 && p.x < 24) throw new Error(`the menu goes from edge to edge, ${where}`);
  if (p.out.length) throw new Error(`${p.out.join(', ')} overflow, ${where}`);
}

const windowsOffered = (page, offered) => page.evaluate((on) => {
  self.vitralMenu.setWindowsAvailable(on);
  if (!on) return;
  self.vitralMenu.setWindowList([
    { id: 1, title: 'Chrome · Correo — una ventana de título largo, muy largo', screen: 0 },
    { id: 2, title: 'Visual Studio Code', screen: 1 },
    { id: 3, title: 'Spotify', screen: 2 },
  ], [{ id: 0 }, { id: 1 }, { id: 2, here: true }]);
}, offered);

/**
 * The menu at each viewport: without the computer's screen and windows,
 * held sideways, in two columns that leave little to scroll; then with
 * them, its windows' list included.
 */
async function viewports(page, h) {
  await options(page, { mode: 'extend', scale: 'auto', primary: false, screens: SCREENS });
  const seen = [];
  for (const viewport of VIEWPORTS) {
    const [width, height] = viewport;
    await windowsOffered(page, false);
    await page.setViewportSize({ width, height });
    await h.wait(1500);
    const before = await h.layout(page);
    await h.openMenu(page);
    await fits(page, viewport, 'the menu');
    const plain = await columnsFit(page, viewport, 'the menu');
    if (plain.scroll > plain.height / 2) {
      throw new Error(`the menu scrolls ${plain.scroll} of ${plain.height} px at ${width}x${height}`);
    }
    await h.shot(page, `menu-${width}x${height}-plain`);
    await h.closeMenu(page);
    await windowsOffered(page, true);
    await h.openMenu(page);
    await fits(page, viewport, 'the menu');
    await columnsFit(page, viewport, 'the menu with the screen');
    await h.fullRows(page);
    await h.shot(page, `menu-${width}x${height}`);
    await page.tap('#windows-open');
    await h.until(() => h.visible(page, '#windows-view'), 'the windows\' list');
    await fits(page, viewport, 'the windows\' list');
    await h.shot(page, `windows-${width}x${height}`);
    await page.tap('#windows-view .back');
    await h.closeMenu(page);
    const after = await h.layout(page);
    if (after !== before) throw new Error(`the menu changed the picture at ${width}x${height}: ${before} to ${after}`);
    seen.push(`${width}x${height} (${plain.columns} column${plain.columns > 1 ? 's' : ''})`);
  }
  await page.evaluate(() => self.vitralMenu.setWindowsAvailable(false));
  await options(page, null);
  return seen.join(', ');
}

/** The pen tile: Auto at first, then On, Off and Auto again, a tap each. */
async function penTile(page, h) {
  await h.openMenu(page);
  const said = () => page.locator('#tile-pen .how').textContent();
  const seen = [await said()];
  for (let i = 0; i < 3; i++) {
    await page.tap('#tile-pen');
    seen.push(await said());
  }
  const modes = seen.map((s) => s.split(' · ')[0]).join(', ');
  if (modes !== (await says(page)).pen) {
    throw new Error(`the pen tile went through ${modes}`);
  }
  await h.closeMenu(page);
  return modes;
}

// A computer that lists its windows only once its user logs in again
// (vitral-demo --windows-after-login, `run` the demo): "Open windows" shows,
// and opens on the page's one dim line that says so in place of the list,
// with no "Screen" section; opening it asks the computer for the list.
async function windowsAfterLogin(page, run, h) {
  await h.until(() => h.visible(page, '#windows-open'), '"Open windows" where they come after a login');
  if (await h.visible(page, '#screen-mode')) throw new Error('"Screen" shows without the computer\'s word');
  const from = run.said.length;
  await page.tap('#windows-open');
  const note = '#windows-view .note.after-login';
  await h.until(() => h.visible(page, note), 'the line about logging in again');
  const wanted = await page.evaluate(async () => (await import('./texts.js')).TEXTS.menu.windowsAfterLogin);
  const said = await text(page, '#windows-view .window-list');
  if (said !== wanted || await text(page, note) !== wanted || await page.locator('#windows-view .window').count()) {
    throw new Error(`the list says ${JSON.stringify(said)}, not only ${JSON.stringify(wanted)}`);
  }
  await h.shot(page, 'windows-after-login');
  await h.until(() => /the receiver asks for the windows \(action 0\)/.test(run.said.slice(from)),
    'the page to ask the computer for its windows');
  await page.tap('#windows-view .back');
}

module.exports = { penTile, screenMode, viewports, windowsAfterLogin };
