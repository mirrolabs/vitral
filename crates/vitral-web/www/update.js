// SPDX-License-Identifier: AGPL-3.0-only
// When the page starts again for a newer build (main.js).
//
// A device that kept the page in its browser's cache or offline Service
// Worker runs an older build than the one published. The page learns of the
// newer build while it starts, takes it and starts again. Taking a build
// lasts seconds on a phone, and the link opens meanwhile: a page that
// started again then showed the screen, then "reconnecting", then the
// screen again. So the page never starts again while it shows the screen:
//
// 1. A newer build known before the link starts is taken first, and the
//    page starts again without having linked.
// 2. A newer build known later is taken, and the page started again, once
//    the page shows no screen: at once before its first picture, else when
//    its link is next lost.
//
// No document is touched here, so that the rules run under Node.js
// (scripts/update-test.cjs).

// A build's name: the first seven digits of its commit.
const BUILD = /^[0-9a-f]{7}$/;

// The build to start again for: `published` if it names a build other than
// the page's `own` and the page has not already started again for it
// (`reloadedFor`, kept for the tab), else ''. A page that names no build,
// as one run from source, never starts again.
export function newer(own, published, reloadedFor) {
  if (!BUILD.test(own) || !BUILD.test(published)) return '';
  return published === own || published === reloadedFor ? '' : published;
}

// The value `asked` resolves to if it does within `ms` milliseconds, else
// `otherwise`; also if it rejects.
export function within(asked, ms, otherwise) {
  return Promise.race([
    Promise.resolve(asked).catch(() => otherwise),
    new Promise((resolve) => setTimeout(() => resolve(otherwise), ms)),
  ]);
}

// Resolves once the page shows no screen: at once if `shows()` is false,
// else when it is false after a change of the page's status, which
// `watch(changed)` reports by calling `changed`; `watch` returns what stops
// it.
export function unseen({ shows, watch }) {
  return new Promise((resolve) => {
    if (!shows()) {
      resolve();
      return;
    }
    const stop = watch(() => {
      if (shows()) return;
      stop();
      resolve();
    });
  });
}

// Takes the newer build `published` and starts the page again, never while
// it shows the screen. `take()` fetches the build, unless `taken`, the
// outcome of a take already begun, is given; a take that fails leaves the
// page as it runs. The screen may have come while the build was taken, so
// the page waits again before `reload()`.
export async function startAgainUnseen(screen, { take, taken, reload }) {
  let ok = taken;
  if (ok === undefined) {
    await unseen(screen);
    ok = take().then(() => true, () => false);
  }
  if (!(await ok)) return false;
  await unseen(screen);
  reload();
  return true;
}
