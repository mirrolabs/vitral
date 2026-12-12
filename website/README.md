# Vitral website

Source of [vitral.sh](https://vitral.sh): a static [Astro](https://astro.build)
site in eighteen languages: Spanish at `/`, and English, Portuguese, French, German,
Italian, Dutch, Polish, Russian, Ukrainian, Turkish, Simplified Chinese (`/zh`),
Traditional Chinese (`/zh-tw`), Japanese, Korean, Indonesian, Vietnamese and Hindi at
`/<lang>`.

## Develop

```sh
cd website
npm ci
npm run dev       # http://localhost:4321
npm run build     # writes ./dist
npm run preview   # serves ./dist
```

Requires Node.js 22.23.4 or newer (Astro 7).

## Content

- All copy lives in `src/data/i18n/<lang>.ts`. `es.ts` defines the shape; the other
  languages are type-checked against it, so a missing string fails the build.
- Site-wide values (URLs, contact) are in `src/data/site.ts`, with the measured figures the
  page shows (`BENCH`, `MEASURED`). Each figure names the file in the repository it comes
  from, which the page lists under the questions; the site shows no figure that is not
  measured there.
- Set `REPO_PUBLIC` to `true` in `src/data/site.ts` when the repository becomes public;
  it turns on the source-code links.

To add a language, add it to `LANGS`, `LANG_NAMES` (its name in itself), `HREFLANG`
and `OG_LOCALE` in `src/data/site.ts` and its guides' slugs to `GUIDE_SLUGS` in
`src/data/guides.ts`; create `src/data/i18n/<lang>.ts` and
`src/data/i18n/guides/<lang>.ts`, register them in the `index.ts` beside each, and draw
its Open Graph image with `npm run og`. The sitemap follows by itself. A script Geist
does not cover gets its system fonts in `src/styles/languages.css`.

## Languages

- Every page lists all languages as `hreflang` alternates (`zh-Hans` and `zh-Hant` for
  Chinese), with `x-default` on the English page: search engines show it to languages
  the site does not have.
- On a first visit to `/`, an inline script at the top of `<head>`
  (`src/components/LangDetect.astro`) picks the first of the browser's languages the
  site has (zh-TW, zh-HK, zh-MO and zh-Hant go to `/zh-tw/`, other Chinese to `/zh/`;
  English when none matches) and, unless it is Spanish, replaces the page with that
  language's before anything is painted. It loads nothing.
- A language chosen in the header's or the footer's list is kept in the browser's
  storage (`vitral.lang`); `/` then always opens in it and detection never overrides
  it. Where storage is unavailable, and for crawlers (search engines' and AI
  assistants', named by `CRAWLERS` in `src/data/site.ts`), `/` stays Spanish.
- Geist is self-hosted for the Latin script (Geist Mono also for its Cyrillic and
  Vietnamese letters); `src/components/Fonts.astro` says which letters each face
  covers. Chinese, Japanese, Korean, Devanagari and Cyrillic text use the system's
  fonts, named per language in `src/styles/languages.css`
  (PingFang and Microsoft YaHei or JhengHei, Hiragino and Yu Gothic, Apple SD Gothic
  Neo and Malgun Gothic, Noto Sans Devanagari and Nirmala UI); no font is loaded from
  another site.

## Guides, search and assistants

- Three guide pages per language (`src/components/GuidePage.astro`): a tablet or phone
  as a second monitor on Windows, the same on Linux, and a wireless second screen. Each
  has a slug in its language (`src/data/guides.ts`) and its copy in
  `src/data/i18n/guides/<lang>.ts`; the home page and the footer link to them.
- Pages are directories served with a trailing slash (`/en/`): canonicals,
  alternates, the sitemap (with `lastmod` and every language as an alternate, plus
  `x-default`) and the links all name that address.
- Structured data (`src/data/schema.ts`) is built from the copy the page shows:
  SoftwareApplication, Organization, WebSite, WebPage, FAQPage and HowTo, and a
  BreadcrumbList on guides.
- `/llms.txt` and `/llms-full.txt` (`src/data/llms.ts`) describe Vitral for language
  models, in English, with a short section for developers and AI agents and the
  commercial licensing contact. `robots.txt` lets every crawler read everything.
- Each language has its Open Graph image, `public/og/<lang>.png`, drawn by
  `npm run og` from `hero.title` and `meta.ogLine`; run it after changing either.
- `npm run check:seo`, after a build, checks titles, descriptions, canonicals,
  alternates, Open Graph, JSON-LD against the visible questions, the sitemap,
  `robots.txt`, `llms.txt` and that crawlers are never redirected.
- What to do once the site is published (webmaster tools, verification codes in
  `src/data/site.ts`, IndexNow): [`docs/seo.md`](../docs/seo.md).

## Design system

The site uses the block design system defined in `src/styles/global.css`: a framed
1200px column, sections separated by full-width rules, cells that share 1px borders,
square corners, Geist Sans and Geist Mono, and a single signal colour reserved for
things that change or are live.

The page, in order: the hero (a headline, one line, two actions and a live scene of a
laptop extending onto a tablet and a phone: `HeroScene.astro`,
`src/scripts/hero-scene.ts`); three measured figures; what Vitral is, in plain
sentences, with the three guides (`Intro.astro`); how it works, with the devices;
what makes it different, with a diagram of tiles that turn video while they move and
exact when still (`TileDiagram.astro`); features, with security in one row beneath;
download; supporting Vitral (`Support.astro`); questions, with the figures' sources;
what Vitral offers developers and AI agents (`Developers.astro`, `#developers`): a
one-sentence lead and six cards of one line each on the crates, the protocol and the
input. Contact and the donation link are the first row of the footer, and licensing
(`Licensing.astro`, `#licensing`) the second, on every page, in one line: free under the
AGPL-3.0, and the email for a commercial licence, which opens with its subject filled in
(`LICENSING_MAILTO` in `src/data/site.ts`). It names no price.
Their copy is in `src/data/i18n/developers/<lang>.ts`. Copy stays brief: a short title and one line per section or
item, the pictures carrying the rest. Pictures are drawn in the page (inline SVG, CSS and
canvas), never loaded; every animation pauses off screen, has a pause button where it
runs on its own, and stays still where the system asks for reduced motion.

The logo is drawn in `src/components/Logo.astro`; `public/brand/` holds only the
home-screen icon (`vitral-mark-512.png`).

## No code from other sites

The site shares its origin with the browser receiver, which is published under
`/receiver/` and keeps the device's private key in the browser's storage for this
origin ([`docs/browser-link.md`](../docs/browser-link.md)). Any script the site runs
could read it. The site therefore never loads code from another origin: no analytics,
advertising, chat widgets, embedded social buttons or scripts from a CDN. Fonts and
images are served by the site itself. Links to other sites are fine.

Every page carries a Content-Security-Policy that enforces this
(`src/components/Csp.astro`, first in `<head>`; GitHub Pages sets no headers, so it is
a `<meta>` element). Scripts, styles, fonts, images and requests come from the site
itself; an inline script runs only if its SHA-256 is in the page's policy, which
`scripts/csp.mjs` adds once the page is built. A new inline script is listed by itself;
a script from another origin fails the build, and an inline event handler
(`onclick="…"`) is blocked: use a `<script>` in the component instead. Inline styles
stay allowed. The policy is left out of `npm run dev`.

## Installers

`public/install.ps1` and `public/install.sh` are served at the root of the site, so that
Vitral installs and opens with one command, which the Download section shows with a copy
button:

```sh
irm https://vitral.sh/install.ps1 | iex           # Windows, in PowerShell
curl -fsSL https://vitral.sh/install.sh | sh      # Linux
```

Each asks GitHub for the latest release of `mirrolabs/vitral`, downloads
`vitral-windows-x86_64.zip` or `vitral-linux-x86_64.tar.gz` (the names
`scripts/package-downloads.sh` gives them) with its SHA-256 (`<asset>.sha256`, or the
release's `SHA256SUMS`), stops unless they match, and installs for the user only:
`%LOCALAPPDATA%\Programs\Vitral` with a Start menu shortcut, or `~/.local/share/vitral`
with `~/.local/bin/vitral` and a menu entry. They connect to GitHub only, keep to ASCII
(Windows PowerShell 5.1 reads a script served without a character set as Latin-1) and
are code, under the AGPL like the scripts. `-Uninstall` (`--uninstall` on Linux) removes
what they installed; `docs/windows.md` (*Installing Vitral*) has the details.
`scripts/installers-test.sh` runs both against a release served on the computer, and the
*Website* workflow lints them (shellcheck, PSScriptAnalyzer) and runs that test.

They need a GitHub release with those assets, readable without signing in: until the
repository is public and has one, they stop with a message saying so. The Download
section shows them, with the step-by-step guide to the .zip (and a drawing of the screen
Windows shows for a program that is not signed yet) and how to verify a download, only
when the site is built with its downloads.

## Deploy

The output in `dist/` is fully static. It is published on GitHub Pages together with the
browser receiver: `scripts/build-pages.sh` builds both, and the *Pages* workflow, started
by hand, publishes them, as [`docs/browser-link.md`](../docs/browser-link.md)
(*Publishing*) describes.

## Licenses

The website content is licensed CC-BY-4.0, like the rest of the documentation. The Geist
fonts are distributed under the SIL Open Font License 1.1 (`LICENSES/OFL-1.1.txt`).
