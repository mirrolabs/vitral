// SPDX-License-Identifier: AGPL-3.0-only
//
// The scripts the link side's worker loads, without a browser. The
// WebAssembly glue (vitral_web.js) imports every script that
// crates/vitral-web/src names in a `raw_module` attribute, in the page and
// in the worker alike. A worker has no document and no window: a script
// that touches either as it loads, or a script it imports that does, stops
// the worker, and the page then keeps the link itself. This test loads each
// of those scripts under Node.js, which has neither, with `self` as its
// global object, as a worker's is.
//
// Usage: node scripts/worker-modules-test.cjs   (Node.js 22 or newer)

const fs = require('fs');
const path = require('path');
const { pathToFileURL } = require('url');

const ROOT = path.resolve(__dirname, '..');
const SRC = path.join(ROOT, 'crates/vitral-web/src');
const WWW = path.join(ROOT, 'crates/vitral-web/www');

/** The `.rs` files under `dir`, at any depth. */
function sources(dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(dir, entry.name);
    if (entry.isDirectory()) return sources(file);
    return entry.name.endsWith('.rs') ? [file] : [];
  });
}

(async () => {
  const scripts = new Set();
  for (const file of sources(SRC)) {
    for (const m of fs.readFileSync(file, 'utf8').matchAll(/raw_module\s*=\s*"\.\/([^"]+)"/g)) scripts.add(m[1]);
  }
  if (scripts.size === 0) {
    console.log('worker-modules-test: FAIL: src/ names no raw_module');
    process.exit(1);
  }
  globalThis.self = globalThis;
  let failed = 0;
  for (const script of [...scripts].sort()) {
    try {
      await import(pathToFileURL(path.join(WWW, script)).href);
    } catch (e) {
      console.log(`FAIL ${script} does not load in a worker: ${e.message}`);
      failed += 1;
    }
  }
  if (failed) {
    console.log(`worker-modules-test: ${failed} of ${scripts.size} failed`);
    process.exit(1);
  }
  console.log(`worker-modules-test: ${[...scripts].sort().join(', ')} load without a document`);
  console.log('worker-modules-test: PASS');
})();
