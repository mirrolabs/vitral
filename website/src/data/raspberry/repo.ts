// SPDX-License-Identifier: CC-BY-4.0
/*
 * What the Raspberry Pi guide reads from the repository at build time, so it
 * never drifts from it: the scripts it serves (pages/scripts/[name].ts) and
 * the wasm-bindgen version scripts/build-web.sh needs. The site is built
 * from website/, inside a checkout of the repository.
 */
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const ROOT = resolve(process.cwd(), '..');

export const repoText = (path: string) => readFileSync(resolve(ROOT, path), 'utf8');

/** Scripts of the repository the site serves at /scripts/<name>. */
export const SERVED_SCRIPTS = ['raspberry-pi.sh', 'usb-gadget.sh'] as const;

/** The version of wasm-bindgen-cli that matches the wasm-bindgen crate. */
export function wasmBindgenVersion(): string {
  const found = /name = "wasm-bindgen"\nversion = "([^"]+)"/.exec(repoText('Cargo.lock'));
  if (!found) throw new Error('Cargo.lock: no wasm-bindgen version');
  return found[1];
}
