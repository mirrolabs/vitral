// SPDX-License-Identifier: AGPL-3.0-only
import init, {
  start, computerInPicture, displayRate, localNetwork, servedVia,
} from './vitral_web.js';
import { CORE } from './files.js';
import { newer, startAgainUnseen, within } from './update.js';
import { offerScan } from './scan.js';
import { offerInstall } from './install.js';
import { offerMenu, setRate } from './menu.js';

// The page never runs inside another site's frame, where that site could
// overlay it to trick the user (clickjacking). The sender's own server also
// forbids it with a header; a page published on a website cannot send one.
if (window.top !== window.self) {
  document.body.textContent = '';
  throw new Error('Vitral does not run inside a frame');
}

// Opening the page again with another computer's address (after `#`) does
// not reload it by itself: start again with that address.
window.addEventListener('hashchange', () => location.reload());

// Full screen, the page stays sideways, as a computer's screen is, whatever
// way the device is held and whether or not it turns by itself. Browsers
// that do not let a page choose (Safari) keep it as the device is held.
document.addEventListener('fullscreenchange', () => {
  if (document.fullscreenElement) {
    screen.orientation?.lock?.('landscape').catch(() => {});
  }
});

// What the page did before its link side started, and when (ms since it
// started), said to the sender with the steps of its first picture: a
// tablet took 2 s to get there.
const marks = [];
const mark = (what) => marks.push([what, performance.now()]);

// The receiver's code is fetched and compiled at once, while the page asks
// the browser what follows, rather than after; the compiled module is then
// handed to the link side's worker, which does not compile it again.
const compiled = (async () => {
  const url = new URL('vitral_web_bg.wasm', import.meta.url);
  try {
    return await WebAssembly.compileStreaming(fetch(url));
  } catch {
    // A server that does not say application/wasm.
    return WebAssembly.compile(await (await fetch(url)).arrayBuffer());
  }
})().then((module) => {
  mark('code compiled');
  return module;
}, () => undefined);

// Which build is published, asked past every cache while the code compiles:
// the name of a newer build than the page's, or '' (update.js). Offline, or
// where storage is refused, the page kept runs.
const newerBuild = (async () => {
  const own = document.getElementById('build')?.textContent.trim() || '';
  const response = await fetch('build.txt', { cache: 'no-store' });
  const published = response.ok ? (await response.text()).trim() : '';
  return newer(own, published, sessionStorage.getItem('vitral.reloadedFor'));
})().catch(() => '');

// The link side's worker starts at once too, and loads its scripts while
// the page asks and compiles; it waits for the compiled code, which the
// link side hands it (src/page/worker.rs). `?engine=page` keeps the link
// in the page, for tests.
let worker;
if (!/[?&]engine=page/.test(location.search)) {
  try {
    // The page's options (`?video=h264`) reach the worker in its address.
    worker = new Worker(`./worker.js${location.search}`, { type: 'module' });
    // A worker that stops keeps no console of its own: its error is said
    // here, and the page keeps the link (src/page/worker.rs).
    worker.addEventListener('error', (e) => {
      console.warn(`vitral: link worker: ${e.message || 'failed to start'}${e.filename ? ` (${e.filename}:${e.lineno})` : ''}`);
    });
  } catch {
    worker = undefined;
  }
}

// The device's model and its processor's architecture, which Chrome says to
// secure pages only, and only when asked ("SM-X200", "arm"): the model tells
// two devices of a system apart, and an ARM processor under a desktop Linux
// makes a board such as a Raspberry Pi. The page does not wait long for them.
let model;
let architecture;
async function askHints() {
  try {
    const hints = await Promise.race([
      navigator.userAgentData?.getHighEntropyValues(['model', 'architecture']),
      new Promise((resolve) => setTimeout(resolve, 500)),
    ]);
    model = hints?.model || undefined;
    architecture = hints?.architecture || undefined;
  } catch {
    model = undefined;
    architecture = undefined;
  }
}

// Chrome asks before a page from a website reaches a device on the local
// network; once that is refused, every link fails without a word. The page
// keeps the answer (localNetworkState) to say so, and starts again
// once it is allowed. While Chrome asks, it holds the first link until the
// user answers: the link side is told the answer, for the steps it reports,
// and links at once when it becomes yes. The permission's name changed
// between versions. A page the computer serves itself is on the local
// network already, and is not asked.
const onLocalNetwork =
  /^(localhost|127\.|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.|\[)|\.local$/i.test(
    location.hostname,
  );
let started = false;
let localNetworkState;
async function askLocalNetwork() {
  for (const name of onLocalNetwork ? [] : ['local-network-access', 'local-network']) {
    try {
      const status = await navigator.permissions.query({ name });
      localNetworkState = status.state;
      status.onchange = () => {
        const was = localNetworkState;
        localNetworkState = status.state;
        if (was === 'denied' && status.state === 'granted') location.reload();
        else if (started) localNetwork(status.state);
      };
      break;
    } catch {
      // Not a permission this browser knows.
    }
  }
}

// A page the computer serves itself asks it whether it came over a USB
// cable (docs/usb.md), to say so once linked (servedVia). It does
// not wait long for the answer.
let via = '';
async function askVia() {
  if (location.protocol !== 'http:') return;
  try {
    const answer = await Promise.race([
      fetch('via', { cache: 'no-store' }).then((r) => (r.ok ? r.text() : '')),
      new Promise((resolve) => setTimeout(() => resolve(''), 500)),
    ]);
    via = answer.trim();
  } catch {
    via = '';
  }
}

// The three questions together, while the code compiles: one after the
// other, each up to 500 ms, they held the page's start.
await Promise.all([askHints(), askLocalNetwork(), askVia()]);
mark('browser asked');

// Register the offline Service Worker on hosted HTTPS origins (never on the
// sender's own HTTP server, which already serves the live files locally).
const swReady =
  location.protocol === 'https:' && 'serviceWorker' in navigator
    ? navigator.serviceWorker
        .register('./sw.js', { scope: './', updateViaCache: 'none' })
        .catch(() => null)
    : Promise.resolve(null);

// A device that kept the page in its browser's cache or offline Service Worker
// gets it again from there after a new build is published. For a newer build
// the page refreshes the Service Worker (or HTTP cache, for the receiver's
// files: files.js) and starts again once for that build, never while it
// shows the screen (update.js).
async function refreshServiceWorker(reg) {
  if (!reg) return false;
  await reg.update().catch(() => {});
  const next = reg.installing || reg.waiting;
  if (!next) return false;
  await Promise.race([
    new Promise((resolve) => {
      if (next.state === 'activated' || next.state === 'redundant') {
        resolve();
        return;
      }
      next.addEventListener('statechange', () => {
        if (next.state === 'activated' || next.state === 'redundant') resolve();
      });
    }),
    new Promise((resolve) => setTimeout(resolve, 5000)),
  ]);
  return next.state === 'activated';
}
async function takeBuild(published) {
  sessionStorage.setItem('vitral.reloadedFor', published);
  const reg = await swReady;
  const swUpdated = navigator.serviceWorker?.controller
    ? await refreshServiceWorker(reg)
    : false;
  if (!swUpdated) {
    // A file that fails stays as cached; the reload still takes the rest.
    await Promise.all(CORE.map((file) => fetch(file, { cache: 'reload' }).catch(() => {})));
  }
}
// The page shows the screen while its overlay's status is the empty one
// (src/status.rs, HIDE); the overlay says each change of its status.
const overlay = document.getElementById('overlay');
const screenShown = {
  shows: () => overlay?.getAttribute('data-status') === '',
  watch: (changed) => {
    const observer = new MutationObserver(changed);
    observer.observe(overlay, { attributes: true, attributeFilter: ['data-status'] });
    return () => observer.disconnect();
  },
};

await init({ module_or_path: await compiled });
mark('page ready');
offerScan(computerInPicture);
offerInstall();
// The corner menu listens to the page before it starts. The computer's
// open windows and what this device's screen shows reach it through
// windows.js (setWindowsAvailable, setWindowList, onMoveWindow) and
// screen-mode.js (setScreenOptions, onScreenModeRequest), once the protocol
// carries them.
offerMenu();
servedVia(via);
// A newer build known by now is taken before the link starts: the page then
// starts again without having shown the screen. The answer came while the
// code compiled, on the network the link will use; the page waits for it
// 300 ms more at most, and 8 s for the build, some megabytes, before it
// links as it is and starts again when its link is next lost.
const BUILD_ASKED_MS = 300;
const BUILD_TAKEN_MS = 8000;
const published = await within(newerBuild, BUILD_ASKED_MS, undefined);
const taken = published
  ? takeBuild(published).then(() => true, () => false)
  : undefined;
if (taken && (await within(taken, BUILD_TAKEN_MS, false))) {
  location.reload();
  // The page is leaving: nothing links.
  await new Promise(() => {});
}
const reload = () => location.reload();
if (taken) {
  startAgainUnseen(screenShown, { taken, reload });
} else if (published === undefined) {
  newerBuild.then((late) => {
    if (late) startAgainUnseen(screenShown, { take: () => takeBuild(late), reload });
  });
}
start(model, architecture, marks, worker);
started = true;
if (localNetworkState) localNetwork(localNetworkState);
measureRate().then((hz) => {
  displayRate(hz);
  setRate(hz);
});

// How many pictures a second the screen shows: the middle of the gaps
// between 60 of the browser's frames, half a second on a screen of 120 Hz.
// A computer that makes a screen for this device may then run it as fast,
// where its user chose so (docs/windows.md); else it runs at 60.
function measureRate() {
  return new Promise((resolve) => {
    const times = [];
    const frame = (now) => {
      times.push(now);
      if (times.length <= 60) {
        requestAnimationFrame(frame);
        return;
      }
      const gaps = times.slice(1).map((t, i) => t - times[i]).sort((a, b) => a - b);
      const middle = gaps[gaps.length >> 1];
      if (middle > 0) resolve(1000 / middle);
    };
    requestAnimationFrame(frame);
  });
}
