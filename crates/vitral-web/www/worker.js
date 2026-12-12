// SPDX-License-Identifier: AGPL-3.0-only
// The receiver's link, in a worker of its own: see src/link.rs.

// The receiver's scripts load at once, while the page compiles its code.
// They are imported here rather than named at the top of this script: a
// script they import waits for the page's texts (texts.js), and the browser
// hands this worker its first message once this script has run, not once
// its imports have; a listener added after them would miss that message,
// and the page would keep the link itself.
const glue = import('./vitral_web.js');

// The page first hands over the receiver's code, compiled (src/page/worker.rs),
// so that the worker does not fetch and compile it again; without it, the
// worker does.
self.addEventListener('message', (event) => {
  const [tag, module] = Array.isArray(event.data) ? event.data : [];
  glue
    .then(({ default: init, worker_main: main }) =>
      init(tag === 'module' && module ? { module_or_path: module } : undefined).then(() => main()))
    .catch((e) => console.warn(`vitral: link worker: ${e}`));
}, { once: true });
