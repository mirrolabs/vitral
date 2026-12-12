// SPDX-License-Identifier: AGPL-3.0-only
// The receiver's files, listed once. main.js fetches CORE again past every
// cache when a newer build is published; the offline service worker (sw.js)
// caches CORE and, where they load, OPTIONAL. A service worker registered as
// a classic script cannot import a module, so scripts/build-web.sh copies
// these two lists into the built sw.js. The tests of vitral-web check that
// they name every file of www/ but sw.js, and the two files wasm-bindgen
// writes.

// What the receiver needs to start: the service worker installs only when
// every one of them is cached, so an interrupted update never replaces a
// working cached build.
export const CORE = [
  './',
  './index.html',
  './main.js',
  './files.js',
  './update.js',
  './worker.js',
  './transport.js',
  './video.js',
  './decoders.js',
  './slow-decoder.js',
  './audio.js',
  './audio-worklet.js',
  './sound.js',
  './scan.js',
  './install.js',
  './menu.js',
  './corner.js',
  './pins.js',
  './menu.css',
  './lang.js',
  './texts.js',
  './texts-en.js',
  './texts-es.js',
  './texts-pt.js',
  './texts-fr.js',
  './texts-de.js',
  './texts-it.js',
  './texts-nl.js',
  './texts-pl.js',
  './texts-ru.js',
  './texts-uk.js',
  './texts-tr.js',
  './texts-zh-Hans.js',
  './texts-zh-Hant.js',
  './texts-ja.js',
  './texts-ko.js',
  './texts-id.js',
  './texts-vi.js',
  './texts-hi.js',
  './icons.js',
  './windows.js',
  './fade.js',
  './keys.js',
  './auto-keyboard.js',
  './screen-mode.js',
  './pen.js',
  './vitral_web.js',
  './vitral_web_bg.wasm',
];

// The icons and the manifest, which the receiver works without.
export const OPTIONAL = [
  './manifest.webmanifest',
  './favicon.svg',
  './icon.png',
  './icon-192.png',
  './icon-512.png',
  './icon-maskable.png',
];
