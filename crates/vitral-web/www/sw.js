// SPDX-License-Identifier: AGPL-3.0-only
// Offline cache for the hosted receiver (https://vitral.sh/receiver/).
//
// Once the page has loaded, or is installed as an app, this service worker
// serves the receiver's files from the Cache API. The receiver then opens
// without internet access, over Wi-Fi or a USB link: everything else it
// needs comes from the computer, over WebTransport to a certificate the page
// names by its hash.

const BUILD = '__BUILD__';
const PREFIX = 'vitral-receiver-';
const CACHE = `${PREFIX}${BUILD}`;

// CORE and OPTIONAL, the receiver's files (files.js): scripts/build-web.sh
// puts them in place of the next line.
/* global CORE, OPTIONAL */
// __FILES__

const BYPASS = new Set(['build.txt', 'via', 'files.sha256', 'sw.js']);

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then(async (cache) => {
        // Bypass GitHub Pages' 10-minute HTTP cache so a new build always
        // precaches fresh files matching `BUILD`.
        await Promise.all(
          CORE.map((asset) => cache.add(new Request(asset, { cache: 'reload' }))),
        );
        await Promise.all(
          OPTIONAL.map((asset) =>
            // The receiver works without these: a missing one is not cached.
            cache.add(new Request(asset, { cache: 'reload' })).catch(() => {}),
          ),
        );
      })
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((names) =>
        Promise.all(
          names
            .filter((name) => name.startsWith(PREFIX) && name !== CACHE)
            .map((name) => caches.delete(name)),
        ),
      )
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const { request } = event;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  const scope = new URL(self.registration.scope);
  if (!url.pathname.startsWith(scope.pathname)) return;
  const rel = url.pathname.slice(scope.pathname.length);
  if (BYPASS.has(rel)) return;

  if (request.mode === 'navigate') {
    // The cached page, at once, whatever its address after `?` or `#`
    // (options and the computer's address, read by the page itself): it
    // opens even where the internet or DNS cannot be reached.
    event.respondWith(
      caches.open(CACHE).then(async (cache) => {
        const hit =
          (await cache.match('./index.html')) ||
          (await cache.match('./')) ||
          (await caches.match('./index.html'));
        return hit || fetch(request);
      }),
    );
    return;
  }

  event.respondWith(
    caches.open(CACHE).then(async (cache) => {
      const hit =
        (await cache.match(request, { ignoreSearch: true })) ||
        (await caches.match(request, { ignoreSearch: true }));
      if (hit) return hit;
      const response = await fetch(request);
      if (response.ok && response.type === 'basic') {
        // A cache that is full or refused keeps no copy; the page gets the
        // response all the same.
        cache.put(request, response.clone()).catch(() => {});
      }
      return response;
    }),
  );
});
