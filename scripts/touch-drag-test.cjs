// SPDX-License-Identifier: AGPL-3.0-only
//
// A finger dragged fast on a phone, as the desktop's programs get it: a
// phone in Chromium's mobile emulation shows a monitor through
// vitral-display (mirrored, or a monitor added for the phone with
// VIRTUAL=1), scaled to SCALE (1.5 by default, as a phone's monitor is); a
// window of touch_log (crates/vitral-display/examples/touch_log), full
// screen on it, prints each touch and pointer event it gets.
//
// On GNOME, which takes fingers as a touch screen: a tap must land where
// the finger was, in the monitor's logical pixels; a one-second drag must
// arrive whole, in order, as touches, not the pointer, with the events
// spread in time as the finger's moves were; and vitral-display's touch
// summary must count no backlog. With CHROMIUM=1, the drag scrolls a long
// page in Chromium on Wayland instead, which must follow the finger one to
// one past the page's tap slop; how far it goes on once the finger lifts
// (a fling) is said, not checked: Chromium drawing in software in a
// headless GNOME draws a few frames a second, too few to fling. Run by
// scripts/gnome-touch-drag-test.sh.
//
// On Sway (SWAYSOCK set), which takes no fingers, the page turns them into
// the pointer and a touchpad's scrolling: the tap must click where the
// finger was; the drag must reach touch_log as scrolling by fingers
// (axis_source finger), as far as the finger went once multiplied by the
// gain vitral-display said for it, ended by axis_stop, and nothing after
// it. With APP=gtk (scripts/gtk-scroll-probe.py, GTK 4; PYTHON names the
// Python that has it) or APP=chromium, the drag scrolls that program
// instead: a drag held still before it lifts must move the content as far
// as the finger (within 10 %), a flick must go on once the finger lifts
// and then stop, and a touch soon after a flick must stop it. Run by
// scripts/sway-test.sh scripts/touch-drag-test.cjs once touch_log is built
// (cargo build --release -p vitral-display --example touch_log). On labwc
// (LABWC_PID set, scripts/labwc-test.sh scripts/touch-drag-test.cjs), which
// says not which window is under the finger, the same, but a program's
// distance is said, not checked.

const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright');

const PORT = process.env.PORT || '47498';
const ROOT = path.resolve(__dirname, '..');
const DISPLAY = path.join(ROOT, 'target/release/vitral-display');
const TOUCH_LOG = path.join(ROOT, 'target/release/examples/touch_log');
const URL = `http://127.0.0.1:${PORT}/`;
const SCALE = Number(process.env.SCALE || '1.5');
// A wlroots desktop: Sway, or labwc, which says not which window is where.
const LABWC = Boolean(process.env.LABWC_PID) && !process.env.SWAYSOCK;
const WLR = Boolean(process.env.SWAYSOCK) || LABWC;
const VIRTUAL = process.env.VIRTUAL === '1' && !WLR;
const APP = process.env.APP || (process.env.CHROMIUM === '1' ? 'chromium' : 'touch_log');
const CHROMIUM = APP === 'chromium';
const GTK = APP === 'gtk' && WLR;
const PROBE = path.join(ROOT, 'scripts/gtk-scroll-probe.py');
const WAYLAND = { ...process.env, WAYLAND_DISPLAY: process.env.WAYLAND_DISPLAY || 'wayland-0' };
const NAME = `touch-drag-test (${LABWC ? 'labwc' : WLR ? 'Sway' : 'GNOME'}, ${VIRTUAL ? 'added monitor' : 'mirrored'}, ` +
  `${SCALE * 100} %${APP === 'touch_log' ? '' : `, ${APP}`})`;
const say = (line) => console.log(`${NAME}: ${line}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function until(check, what, tries = 100) {
  for (let i = 0; i < tries; i++) {
    if (await check()) return;
    await sleep(200);
  }
  throw new Error(typeof what === 'function' ? what() : what);
}

// GNOME's display configuration, through busctl.
function displayConfig(...args) {
  const out = execFileSync('busctl', ['--user', '--json=short', 'call', 'org.gnome.Mutter.DisplayConfig',
    '/org/gnome/Mutter/DisplayConfig', 'org.gnome.Mutter.DisplayConfig', ...args.map(String)]);
  return out.length ? JSON.parse(out.toString()).data : null;
}

// labwc's monitors, as wlr-randr lists them: name, current mode and scale.
function randr() {
  const found = [];
  for (const line of execFileSync('wlr-randr').toString().split('\n')) {
    const head = line.match(/^(\S+) /);
    const mode = line.match(/^\s+(\d+)x(\d+) px.*\(current/);
    const scale = line.match(/^\s+Scale: ([\d.]+)/);
    const last = found[found.length - 1];
    if (head) found.push({ name: head[1] });
    if (mode && last) [last.width, last.height] = [Number(mode[1]), Number(mode[2])];
    if (scale && last) last.scale = Number(scale[1]);
  }
  return found;
}

// Leaves only the monitor `connector` on, at the scale nearest `scale` it
// takes; its size in pixels, and its scale.
function only(connector, scale) {
  if (LABWC) {
    execFileSync('wlr-randr', ['--output', connector, '--scale', String(scale)]);
    const { width, height, scale: chosen } = randr().find((o) => o.name === connector);
    return { width, height, scale: chosen };
  }
  if (WLR) {
    execFileSync('swaymsg', ['output', connector, 'scale', String(scale)]);
    const output = JSON.parse(execFileSync('swaymsg', ['-r', '-t', 'get_outputs']).toString())
      .find((o) => o.name === connector);
    return { width: output.current_mode.width, height: output.current_mode.height, scale: output.scale };
  }
  const [serial, monitors] = displayConfig('GetCurrentState');
  const monitor = monitors.find((m) => m[0][0] === connector);
  if (!monitor) throw new Error(`GNOME shows no monitor ${connector}`);
  const mode = monitor[1].find((m) => m[6]['is-current'] && m[6]['is-current'].data) || monitor[1][0];
  const [id, width, height, , , scales] = mode;
  const chosen = scales.reduce((a, b) => (Math.abs(b - scale) < Math.abs(a - scale) ? b : a), 1);
  // Method 1: temporary.
  displayConfig('ApplyMonitorsConfig', 'uua(iiduba(ssa{sv}))a{sv}', serial, 1,
    1, 0, 0, chosen, 0, 'true', 1, connector, id, 0, 0);
  return { width, height, scale: chosen };
}

const connectors = () => (LABWC
  ? randr().map((o) => o.name)
  : WLR ? JSON.parse(execFileSync('swaymsg', ['-r', '-t', 'get_outputs']).toString()).map((o) => o.name)
  : displayConfig('GetCurrentState')[1].map((m) => m[0][0]));

const overlay = (page) => page.evaluate(() => {
  const o = document.getElementById('overlay');
  return o.style.display === 'none' ? '' : o.textContent;
});

const percentile = (values, q) => {
  const v = [...values].sort((a, b) => a - b);
  return v.length ? v[Math.min(v.length, Math.max(1, Math.ceil(v.length * q))) - 1] : NaN;
};

// How a program saw the drag on GNOME's touch screen, checked.
function fingerDrag(events, travel) {
  const ofDrag = events.filter((e) => ['down', 'motion', 'up'].includes(e[0]));
  const kinds = ofDrag.map((e) => e[0]);
  const motions = ofDrag.filter((e) => e[0] === 'motion');
  const times = motions.map((e) => Number(e[1]));
  const gaps = times.slice(1).map((t, i) => t - times[i]);
  const xs = motions.map((e) => Number(e[3]));
  const pointer = events.filter((e) => e[0] === 'pointer' || e[0] === 'button').length;
  const same = gaps.filter((g) => g === 0).length;
  if (motions.length < 30) throw new Error(`too few motions reached the program: ${kinds.join(' ')}`);
  // What a program takes for the speed of a fling: the last 100 ms.
  const last = times[times.length - 1];
  const recent = motions.filter((e) => Number(e[1]) >= last - 100);
  const span = last - Number(recent[0][1]);
  const speed = span > 0 ? (Number(recent[0][3]) - xs[xs.length - 1]) / span * 1000 : NaN;
  const lift = Number(ofDrag[ofDrag.length - 1][1]) - last;
  if (process.env.TRACE) say(ofDrag.map((e) => e.join(' ')).join(' | '));
  say(`touch_log got ${kinds[0]}, ${motions.length} motions, ${kinds[kinds.length - 1]}, ` +
    `${pointer} pointer events; a motion every ${percentile(gaps, 0.5)} ms at the median, ` +
    `${percentile(gaps, 0.95)} ms at 95 %, ${Math.max(...gaps)} ms at most, ${same} in the same ms as the one before; ` +
    `${(xs[0] - xs[xs.length - 1]).toFixed(0)} px of ${travel.toFixed(0)} travelled; ` +
    `${speed.toFixed(0)} px/s over the last 100 ms (the finger: ${travel.toFixed(0)}), ` +
    `lifted ${lift} ms after the last motion`);
  if (kinds[0] !== 'down' || kinds[kinds.length - 1] !== 'up' || kinds.slice(1, -1).some((k) => k !== 'motion')) {
    throw new Error(`the drag came out of order: ${kinds.join(' ')}`);
  }
  if (xs.some((x, i) => i > 0 && x > xs[i - 1])) throw new Error('the motions came out of order');
  if (pointer > 0) throw new Error('the finger moved the pointer');
  if (same > motions.length / 4) throw new Error('the motions came in bunches');
  if (Math.abs(xs[0] - xs[xs.length - 1] - travel) > travel * 0.1) throw new Error('the drag went another way');
}

// How touch_log saw the drag on Sway, as a touchpad's scrolling, checked:
// `source 1` (finger) with each scroll, the horizontal values adding up to
// the finger's travel divided by `gain`, then an axis_stop for the lift and
// no scrolling after.
function fingerScroll(events, travel, gain) {
  const stop = events.findIndex((e) => e[0] === 'stop');
  const isAxis = (e) => e[0] === 'axis';
  const during = (stop < 0 ? events : events.slice(0, stop)).filter(isAxis);
  const after = stop < 0 ? [] : events.slice(stop).filter(isAxis);
  const stops = events.filter((e) => e[0] === 'stop');
  const sources = new Set(events.filter((e) => e[0] === 'source').map((e) => e[1]));
  const times = during.map((e) => Number(e[1]));
  const gaps = times.slice(1).map((t, i) => t - times[i]);
  const sum = during.filter((e) => e[2] === '1').reduce((a, e) => a + Number(e[3]), 0);
  if (process.env.TRACE) say(events.map((e) => e.join(' ')).join(' | '));
  say(`touch_log got ${during.length} scroll events while the finger touched, from sources ` +
    `${[...sources].join(',')}, one every ${percentile(gaps, 0.5)} ms at the median, ` +
    `${percentile(gaps, 0.95)} ms at 95 %, ${sum.toFixed(1)} px, times ${gain}: ` +
    `${(sum * gain).toFixed(1)} px of ${travel.toFixed(1)} travelled; ` +
    `${after.length} after it lifted, ${stops.length} axis_stop`);
  if (during.length < 10) throw new Error('too few scroll events reached the program');
  if (sources.size !== 1 || !sources.has('1')) throw new Error('the scrolling came from another source than fingers');
  if (Math.abs(sum * gain - travel) > travel * 0.1) {
    throw new Error('the scrolling went another distance than the finger');
  }
  if (after.length > 0) throw new Error('the scrolling went on after the finger lifted');
  if (stops.length < 1) throw new Error('no axis_stop ended the scrolling');
}

// Where a program's content was at `t` (ms), from its `trace` of [ms, y].
const position = (trace, t, from) => trace.reduce((x, [ms, v]) => (ms <= t ? v : x), from);

(async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'vitral-touch-drag-'));
  const children = [];
  const before = connectors();
  // A mirrored monitor is scaled before it is recorded: GNOME forgets the
  // stream of a monitor reconfigured while recorded ("Unknown stream").
  let monitor = VIRTUAL ? null : only(before[0], SCALE);
  const display = spawn(DISPLAY, [...(VIRTUAL ? [] : ['--mirror']), '--web', `127.0.0.1:${PORT}`,
    '--identity-dir', dir], { stdio: ['pipe', 'ignore', 'pipe'] });
  children.push(display);
  let log = '';
  display.stderr.on('data', (d) => { log += d; });
  const browser = await chromium.launch();
  let shown = null;
  try {
    // A phone of 1200x720 pixels: a monitor added for it is that size,
    // 800x480 at 150 %.
    const context = await browser.newContext({
      locale: 'en-US', viewport: { width: 600, height: 360 }, screen: { width: 600, height: 360 },
      deviceScaleFactor: 2, hasTouch: true, isMobile: true,
    });
    const page = await context.newPage();
    await sleep(1500);
    await page.goto(URL);
    const code = (await page.locator('.code').textContent({ timeout: 20000 })).replace(/\D/g, '');
    display.stdin.write(code + '\n');
    await until(async () => await overlay(page) === '', 'the phone does not show the screen');
    let connector = before[0];
    if (VIRTUAL) {
      await until(() => connectors().length > before.length, 'GNOME added no monitor for the phone');
      connector = connectors().find((c) => !before.includes(c));
      monitor = only(connector, SCALE);
    }
    say(`${connector}: ${monitor.width}x${monitor.height} at ${monitor.scale * 100} %`);
    await sleep(1500);

    // What shows on the monitor, full screen, and what it got: touch_log's
    // events, or the trace of a program's content as [ms, y].
    let events = [];
    let pageScroll = null;
    let content = null;
    if (CHROMIUM) {
      shown = await chromium.launch({
        headless: false,
        args: ['--ozone-platform=wayland', '--start-fullscreen', '--kiosk', '--no-first-run'],
        env: WAYLAND,
      });
      const shownPage = await shown.newPage();
      // Long sideways on GNOME, where the drag goes sideways; long down on
      // Sway, where it goes up.
      const [w, h] = WLR ? ['100vw', '200000px'] : ['200000px', '100vh'];
      await shownPage.setContent(`<body style="margin:0"><div style="width:${w};height:${h};background:` +
        'repeating-linear-gradient(45deg,#fff 0 40px,#ddd 40px 80px)"></div><script>window.trace=[];' +
        'addEventListener("scroll",()=>trace.push([Date.now(),scrollY]));' +
        'addEventListener("touchend",()=>{window.lifted=scrollX},{passive:true})</script></body>');
      pageScroll = (atLift) => shownPage.evaluate((l) => (l ? window.lifted : window.scrollX), atLift);
      content = () => shownPage.evaluate(() => window.trace);
    } else if (GTK) {
      const trace = [];
      let ready = false;
      const probe = spawn(process.env.PYTHON || 'python3', [PROBE], { env: WAYLAND });
      children.push(probe);
      probe.stderr.on('data', (d) => process.stderr.write(`gtk-scroll-probe: ${d}`));
      let rest = '';
      probe.stdout.on('data', (d) => {
        const lines = (rest + d).split('\n');
        rest = lines.pop();
        for (const l of lines) {
          const [kind, , , y] = l.split(' ');
          if (kind === 'ready') ready = true;
          if (kind === 'scroll') trace.push([Date.now(), Number(y)]);
        }
      });
      await until(() => ready, 'the GTK program did not start');
      content = async () => trace;
    } else {
      const drawer = spawn(TOUCH_LOG, [], { env: WAYLAND });
      children.push(drawer);
      drawer.stderr.on('data', (d) => process.stderr.write(`touch_log: ${d}`));
      let rest = '';
      drawer.stdout.on('data', (d) => {
        const lines = (rest + d).split('\n');
        rest = lines.pop();
        for (const l of lines) events.push(l.split(' '));
      });
    }
    await sleep(2000);

    const cdp = await context.newCDPSession(page);
    const box = await page.locator('#screen').boundingBox();
    // The page, at a point of the monitor in its pixels: the picture fits
    // the canvas, in its middle.
    const fit = Math.min(box.width / monitor.width, box.height / monitor.height);
    const left = box.x + (box.width - monitor.width * fit) / 2;
    const top = box.y + (box.height - monitor.height * fit) / 2;
    const at = (x, y) => ({ x: left + x * fit, y: top + y * fit });
    const touch = (type, x, y) => cdp.send('Input.dispatchTouchEvent', {
      type, touchPoints: type === 'touchEnd' ? [] : [{ ...at(x, y), id: 1, radiusX: 5, radiusY: 5 }],
    });
    const tap = async (x, y) => {
      await touch('touchStart', x, y);
      await sleep(60);
      await touch('touchEnd', x, y);
      await sleep(600);
    };
    // GNOME makes its touch screen on the first finger.
    await tap(monitor.width / 2, monitor.height / 2);
    await sleep(1000);
    const firstFinger = Date.now();

    // A tap where the monitor's logical pixels are known.
    const [tx, ty] = [Math.round(monitor.width * 0.3), Math.round(monitor.height * 0.4)];
    events = [];
    await tap(tx, ty);
    if (APP === 'touch_log') {
      // On Sway, where the pointer was when it clicked.
      const press = events.findIndex((e) => e[0] === 'button');
      const down = WLR
        ? events.slice(0, press).filter((e) => e[0] === 'pointer').pop()
        : events.find((e) => e[0] === 'down');
      if (!down || (WLR && press < 0)) {
        throw new Error(`touch_log got no tap: ${events.map((e) => e.join(' ')).join('; ')}`);
      }
      const tapped = WLR ? [Number(down[2]), Number(down[3])] : [Number(down[3]), Number(down[4])];
      const want = [tx / monitor.scale, ty / monitor.scale];
      say(`a tap at ${tx},${ty} of ${monitor.width}x${monitor.height} landed at ${tapped.join(',')}, ` +
        `${want.map((v) => v.toFixed(1)).join(',')} expected`);
      if (Math.hypot(tapped[0] - want[0], tapped[1] - want[1]) > 2) {
        throw new Error('the tap landed elsewhere than the finger');
      }
    }

    // A finger slid up the middle of the monitor from y0 to y1 in `ms`, as
    // often as the phone takes moves (the page sends them once a frame),
    // held still `hold` ms and lifted; when it lifted.
    const slide = async (y0, y1, ms, hold) => {
      const x = monitor.width / 2;
      const t0 = Date.now();
      await touch('touchStart', x, y0);
      for (let t = 0; t < ms; t = Date.now() - t0) {
        await sleep(4);
        await touch('touchMove', x, y0 + (y1 - y0) * Math.min(1, (Date.now() - t0) / ms));
      }
      if (hold) await sleep(hold);
      const lifted = Date.now();
      await touch('touchEnd', x, y1);
      return lifted;
    };
    // In the monitor's logical pixels, as programs get it.
    const logical = (px) => px / monitor.scale;
    const [x0, x1, y] = [monitor.width * 0.8, monitor.width * 0.2, monitor.height / 2];
    const travel = logical(x0 - x1);

    if (WLR && content) {
      // A drag up 70 % of the monitor's height in one second, held still
      // before it lifts: the content goes as far as the finger.
      const [y0, y1] = [monitor.height * 0.85, monitor.height * 0.15];
      const dragged = logical(y0 - y1);
      const start = position(await content(), Date.now(), 0);
      const began = Date.now();
      const heldLift = await slide(y0, y1, 1000, 400);
      await sleep(1500);
      if (process.env.TRACE) {
        say(`lifted at ${heldLift - began} ms: ` + (await content()).filter(([ms]) => ms >= began)
          .map(([ms, x]) => `${ms - began}:${(x - start).toFixed(0)}`).join(' '));
      }
      const held = position(await content(), Date.now(), start) - start;
      const followed = held / dragged;
      say(`a drag of ${dragged.toFixed(0)} px held before it lifted scrolled ${held.toFixed(0)} px ` +
        `(${followed.toFixed(2)} of it)`);
      // A flick, lifted while it moves: the content goes on, then stops.
      const [f0, f1] = [monitor.height * 0.75, monitor.height * 0.5];
      const from = start + held;
      const lifted = await slide(f0, f1, 120, 0);
      await sleep(4000);
      const trace = await content();
      const atLift = position(trace, lifted, from) - from;
      const total = position(trace, Date.now(), from) - from;
      const last = trace.length ? trace[trace.length - 1][0] : lifted;
      const flick = logical(f0 - f1);
      say(`a flick of ${flick.toFixed(0)} px in 120 ms scrolled ${atLift.toFixed(0)} px until it lifted, ` +
        `${(total - atLift).toFixed(0)} px more after (${(total / flick).toFixed(2)} of the flick in all), ` +
        `and stopped ${last - lifted} ms after the lift`);
      // On labwc, which says not which window is where, the distance is
      // the middle gain's (docs/touch-linux.md): said, not checked.
      if (!LABWC && Math.abs(followed - 1) > 0.1) throw new Error('the content did not follow the finger');
      if (total - atLift < flick * 0.2) throw new Error('the flick did not go on once the finger lifts');
      if (Date.now() - last < 1000) throw new Error('the content did not stop');
      // The same flick, then a touch 200 ms after the lift: the content
      // stops (within a frame or two), as on a phone.
      const again = position(await content(), Date.now(), from + total);
      const flung = await slide(f0, f1, 120, 0);
      await sleep(200 - (Date.now() - flung));
      const touched = Date.now();
      await touch('touchStart', monitor.width / 2, monitor.height / 2);
      await sleep(80);
      await touch('touchEnd', monitor.width / 2, monitor.height / 2);
      await sleep(3000);
      const stopping = await content();
      const atTouch = position(stopping, touched, again) - again;
      const after = position(stopping, Date.now(), again) - position(stopping, touched + 100, again);
      say(`the same flick touched 200 ms after the lift had scrolled ${atTouch.toFixed(0)} px, ` +
        `and ${after.toFixed(0)} px from 100 ms after the touch`);
      if (Math.abs(after) > Math.max(10, (total - atLift) * 0.1)) {
        throw new Error('a touch did not stop the content going on');
      }
    } else {
      // A fast drag of 60 % of the monitor's width in one second, lifted
      // while it moves, as a finger that flings.
      events = [];
      const scrolledBefore = pageScroll ? await pageScroll() : 0;
      const t0 = Date.now();
      await touch('touchStart', x0, y);
      for (let t = 0; t < 1000; t = Date.now() - t0) {
        await sleep(4);
        await touch('touchMove', x0 + (x1 - x0) * Math.min(1, (Date.now() - t0) / 1000), y);
      }
      await touch('touchEnd', x1, y);
      await sleep(1500);
      const scrolledAtUp = pageScroll ? await pageScroll(true) : 0;
      if (CHROMIUM) {
        const scrolledAfter = await pageScroll(false);
        const followed = (scrolledAtUp - scrolledBefore) / travel;
        say(`the finger went ${travel.toFixed(0)} px; the page scrolled ${scrolledAtUp - scrolledBefore} px ` +
          `while it touched (${followed.toFixed(2)} of it), and ${scrolledAfter - scrolledAtUp} px more after it lifted`);
        if (followed < 0.9 || followed > 1.05) throw new Error('the page did not follow the finger');
      } else if (WLR) {
        // The gain vitral-display said for the program under the finger.
        const said = log.match(/finger scrolling: .* scrolls ([\d.]+) times as far/g) || [];
        const gain = Number((said.pop() || '').match(/([\d.]+) times/)?.[1]);
        if (!gain) throw new Error('vitral-display said no gain for finger scrolling');
        fingerScroll(events, travel, gain);
      } else {
        fingerDrag(events, travel);
      }
    }

    if (!WLR) {
      // vitral-display's summary, ten seconds after the first finger.
      await sleep(Math.max(0, firstFinger + 10500 - Date.now()));
      await tap(monitor.width / 2, monitor.height * 0.8);
      await until(() => /touch: in /.test(log), 'vitral-display said no touch summary', 50);
      const summary = log.split('\n').filter((l) => l.includes('touch: in ')).pop();
      say(summary);
      const waiting = Number((summary.match(/(\d+) waiting at most/) || [])[1]);
      if (!(waiting <= Number(process.env.MOST_WAITING || '2'))) {
        throw new Error(`${waiting} messages reached GNOME while one waited`);
      }
    }
    say('PASS');
  } catch (e) {
    console.error(`${NAME}: FAIL: ${e.message}`);
    console.error(log.split('\n').slice(-15).join('\n'));
    process.exitCode = 1;
  } finally {
    if (shown) await shown.close();
    await browser.close();
    for (const c of children) c.kill();
    fs.rmSync(dir, { recursive: true, force: true });
  }
})();
