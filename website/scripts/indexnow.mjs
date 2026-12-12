// SPDX-License-Identifier: CC-BY-4.0
/*
 * Prints the IndexNow announcement of every page in the built sitemap, as the
 * JSON body that https://api.indexnow.org/indexnow takes (docs/seo.md). It
 * sends nothing itself. Usage, after `npm run build`:
 *
 *   node scripts/indexnow.mjs > indexnow.json
 *   curl -sS -X POST https://api.indexnow.org/indexnow \
 *     -H 'Content-Type: application/json; charset=utf-8' --data @indexnow.json
 */
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const DIST = new URL('../dist/', import.meta.url).pathname;
const keys = readdirSync(DIST).filter((f) => /^[0-9a-f]{32}\.txt$/.test(f));
if (keys.length !== 1) throw new Error('indexnow: expected one key file in dist/');
const key = keys[0].slice(0, 32);
const sitemap = readFileSync(join(DIST, 'sitemap-0.xml'), 'utf8');
const urlList = [...sitemap.matchAll(/<loc>(.*?)<\/loc>/g)].map((m) => m[1]);
process.stdout.write(
  `${JSON.stringify({ host: 'vitral.sh', key, keyLocation: `https://vitral.sh/${key}.txt`, urlList }, null, 2)}\n`,
);
