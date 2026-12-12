// SPDX-License-Identifier: AGPL-3.0-only
//
// When the page starts again for a newer build
// (crates/vitral-web/www/update.js), without a browser. A phone that ran a
// cached page took the newer build while its link opened, and started again
// half a second after its first picture: the screen, then "reconnecting",
// then the screen again. The page must start again at once while it shows no
// screen, and never while it shows one: then only once its link is lost.
//
// Usage: node scripts/update-test.cjs   (Node.js 22 or newer)

const path = require('path');
const { pathToFileURL } = require('url');

const UPDATE = path.resolve(__dirname, '../crates/vitral-web/www/update.js');

function check(ok, what) {
  if (!ok) throw new Error(what);
}

// Lets the promises that are ready run.
const settle = () => new Promise((resolve) => setImmediate(resolve));

// A page's overlay: whether it shows the screen, and who watches its status.
function overlay(shown) {
  const watchers = new Set();
  return {
    screen: {
      shows: () => shown,
      watch: (changed) => {
        watchers.add(changed);
        return () => watchers.delete(changed);
      },
    },
    set(now) {
      shown = now;
      for (const changed of [...watchers]) changed();
    },
    watched: () => watchers.size,
  };
}

(async () => {
  const { newer, within, unseen, startAgainUnseen } = await import(pathToFileURL(UPDATE).href);

  // Which build the page starts again for.
  check(newer('641058a', 'bc99af2', null) === 'bc99af2', 'a newer build is taken');
  check(newer('bc99af2', 'bc99af2', null) === '', 'the same build is not');
  check(newer('641058a', 'bc99af2', 'bc99af2') === '', 'a build is started again for once');
  check(newer('__BUILD__', 'bc99af2', null) === '', 'a page run from source names no build');
  check(newer('641058a', '<html>', null) === '', 'an answer that names no build is none');
  check(newer('641058a', '', null) === '', 'no answer is none');

  // An answer in time, one too late, and one that fails.
  check((await within(Promise.resolve('a'), 50, 'late')) === 'a', 'an answer in time');
  check((await within(new Promise(() => {}), 10, 'late')) === 'late', 'an answer too late');
  check((await within(Promise.reject(new Error('offline')), 50, 'late')) === 'late', 'a failure');

  // A page that shows no screen is unseen at once.
  const idle = overlay(false);
  let resolved = false;
  unseen(idle.screen).then(() => { resolved = true; });
  await settle();
  check(resolved && idle.watched() === 0, 'a page without the screen waits for nothing');

  // The field case: the build is taken while the link opens, and the screen
  // shows by the time it is there. The page does not start again.
  const page = overlay(false);
  let [takes, reloads] = [0, 0];
  let took;
  const take = () => {
    takes += 1;
    return new Promise((resolve) => { took = resolve; });
  };
  const reload = () => { reloads += 1; };
  const done = startAgainUnseen(page.screen, { take, reload });
  await settle();
  check(takes === 1, 'the build is taken at once while no screen shows');
  page.set(true);
  took();
  await settle();
  check(reloads === 0, 'the page started again while it showed the screen');
  // Another status that still shows the screen changes nothing.
  page.set(true);
  await settle();
  check(reloads === 0, 'the page started again while it showed the screen');
  // The link is lost: now.
  page.set(false);
  check((await done) === true && reloads === 1, 'the page starts again once its link is lost');
  check(page.watched() === 0, 'the page stopped watching');

  // A newer build known only once the screen shows is not even taken until
  // the link is lost: the files of two builds never mix under a page that
  // runs.
  const late = overlay(true);
  [takes, reloads] = [0, 0];
  const later = startAgainUnseen(late.screen, { take: () => { takes += 1; return Promise.resolve(); }, reload });
  await settle();
  check(takes === 0 && reloads === 0, 'a build was taken under a page that showed the screen');
  late.set(false);
  check((await later) === true, 'taken once the link is lost');
  check(takes === 1 && reloads === 1, `taken ${takes} times, started again ${reloads} times`);

  // A take already begun is not begun again; one that fails starts nothing.
  const begun = overlay(false);
  [takes, reloads] = [0, 0];
  check(await startAgainUnseen(begun.screen, { take, taken: Promise.resolve(true), reload }), 'a take begun');
  check(takes === 0 && reloads === 1, 'a take already begun was begun again');
  check(!(await startAgainUnseen(begun.screen, { taken: Promise.resolve(false), reload })), 'a failed take');
  const failing = () => Promise.reject(new Error('offline'));
  check(!(await startAgainUnseen(begun.screen, { take: failing, reload })), 'a take that fails');
  check(reloads === 1, 'the page started again without the build');

  console.log('update-test: PASS');
})().catch((e) => {
  console.log(`update-test: FAIL: ${e.message}`);
  process.exit(1);
});
