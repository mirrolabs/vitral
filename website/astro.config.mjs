// SPDX-License-Identifier: CC-BY-4.0
import { defineConfig } from 'astro/config';
import sitemap from '@astrojs/sitemap';
import csp from './scripts/csp.mjs';
import { PAGE_GROUPS } from './src/data/guides.ts';
import { LANGS, HREFLANG, X_DEFAULT_LANG } from './src/data/site.ts';

/* Each page's language versions, by URL: the sitemap lists them as alternates
   (with x-default), as the pages' own <link rel="alternate"> do. Guides have a
   slug in each language, so the versions are named, not guessed from paths. */
const alternates = new Map();
for (const group of PAGE_GROUPS) {
  const links = [
    ...LANGS.map((l) => ({ lang: HREFLANG[l], url: group[l] })),
    { lang: 'x-default', url: group[X_DEFAULT_LANG] },
  ];
  for (const l of LANGS) alternates.set(group[l], links);
}
const built = new Date().toISOString();
/* The browsers the site's scripts and styles are written for: those that run
   JavaScript modules (Safari 14, Chrome 87, Firefox 78, Edge 88), so that older
   tablets and phones get the same page. Vite's default is Safari 16.4, for
   which its CSS minifier writes media queries in range syntax
   (`width<=900px`), which Safari 14 to 16.3 ignores. */
const BROWSERS = ['edge88', 'firefox78', 'chrome87', 'safari14'];

export default defineConfig({
  site: 'https://vitral.sh',
  // Pages are directories: GitHub Pages serves /en/ and redirects /en to it.
  trailingSlash: 'always',
  // HTML whitespace is collapsed as HTML does, keeping one space between
  // inline elements, rather than removed as JSX does.
  compressHTML: true,
  build: {
    format: 'directory',
    inlineStylesheets: 'always',
  },
  vite: {
    build: {
      target: BROWSERS,
      cssTarget: BROWSERS,
      // Fonts stay files, however small: a subset that only some pages use
      // (src/components/Fonts.astro) is fetched by those pages alone instead
      // of being carried inside every page.
      assetsInlineLimit: (file) => (file.endsWith('.woff2') ? false : undefined),
    },
  },
  integrations: [
    // Lists each page's inline scripts in its Content-Security-Policy.
    csp(),
    sitemap({
      serialize(item) {
        const links = alternates.get(item.url);
        if (!links) throw new Error(`sitemap: ${item.url} is not in PAGE_GROUPS (src/data/guides.ts)`);
        return { ...item, links, lastmod: built };
      },
    }),
  ],
});
