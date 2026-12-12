// SPDX-License-Identifier: CC-BY-4.0
/*
 * Astro integration that lists each built page's inline scripts in its
 * Content-Security-Policy (src/components/Csp.astro).
 *
 * Once the site is built, every HTML page under the output directory must hold
 * exactly one policy <meta> element in <head>, before its first script. The
 * SHA-256 of each of its inline scripts is added to the policy's `script-src`,
 * so those scripts run and no other inline script does. Data blocks such as
 * JSON-LD are not run, and need no hash. A script loaded by `src` must come
 * from the site itself. Any other page fails the build.
 */
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const META = /<meta http-equiv="Content-Security-Policy" content="([^"]*)"\s*\/?>/g;
const SCRIPT = /<script\b([^>]*)>([\s\S]*?)<\/script\s*>/gi;
/** Script types a browser runs: none, a module, or a JavaScript MIME type. */
const RUN = /^(|module|(text|application)\/(x-)?(java|ecma)script)$/i;

/** The HTML files under `dir`, at any depth. */
function htmlFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = join(dir, entry.name);
    if (entry.isDirectory()) return htmlFiles(file);
    return entry.name.endsWith('.html') ? [file] : [];
  });
}

/** The value of attribute `name` in an element's attribute text, or undefined. */
function attribute(attrs, name) {
  const m = attrs.match(new RegExp(`(?:^|\\s)${name}(?:\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+)))?`, 'i'));
  if (!m) return undefined;
  return m[1] ?? m[2] ?? m[3] ?? '';
}

/**
 * Adds the hashes of one page's inline scripts to its policy.
 *
 * Returns the page's new HTML, or throws an Error naming what is wrong.
 */
export function completePolicy(html) {
  const metas = [...html.matchAll(META)];
  if (metas.length !== 1) throw new Error(`${metas.length} Content-Security-Policy <meta> elements`);
  const meta = metas[0];
  const head = html.indexOf('</head>');
  if (head < 0 || meta.index > head) throw new Error('the Content-Security-Policy is not in <head>');
  const hashes = new Set();
  for (const s of html.matchAll(SCRIPT)) {
    if (s.index < meta.index) throw new Error('a script comes before the Content-Security-Policy');
    const src = attribute(s[1], 'src');
    if (src !== undefined) {
      if (!src.startsWith('/') || src.startsWith('//')) throw new Error(`script from another origin: ${src}`);
      continue;
    }
    if (!RUN.test((attribute(s[1], 'type') ?? '').trim())) continue;
    hashes.add(`'sha256-${createHash('sha256').update(s[2], 'utf8').digest('base64')}'`);
  }
  const directives = meta[1].split(';').map((d) => d.trim());
  const at = directives.findIndex((d) => d.split(/\s+/)[0] === 'script-src');
  if (at < 0) throw new Error('the Content-Security-Policy has no script-src');
  directives[at] = [directives[at], ...hashes].join(' ');
  const element = `<meta http-equiv="Content-Security-Policy" content="${directives.join('; ')}">`;
  return html.slice(0, meta.index) + element + html.slice(meta.index + meta[0].length);
}

/** The integration, for astro.config.mjs. */
export default function csp() {
  return {
    name: 'vitral-csp',
    hooks: {
      'astro:build:done': ({ dir, logger }) => {
        const root = fileURLToPath(dir);
        const files = htmlFiles(root);
        const errors = [];
        for (const file of files) {
          try {
            writeFileSync(file, completePolicy(readFileSync(file, 'utf8')));
          } catch (e) {
            errors.push(`${relative(root, file)}: ${e.message}`);
          }
        }
        if (errors.length > 0) throw new Error(`Content-Security-Policy:\n${errors.join('\n')}`);
        logger.info(`script hashes added to the policy of ${files.length} pages`);
      },
    },
  };
}
