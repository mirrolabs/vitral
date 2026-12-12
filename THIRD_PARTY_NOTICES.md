# Third-party notices

Files of other projects kept in this repository, with their license and origin
(see [LICENSING.md](LICENSING.md)). Dependencies fetched by Cargo or npm are not listed
here: they keep their own licenses, and every package of the programs lists those
compiled into it in `THIRD_PARTY_LICENSES.txt` (`scripts/third-party-licenses.py`).

## Contributor License Agreement

- **Files:** `CLA.md`.
- **Origin:** the Individual Contributor License Agreement V2.2 of the Apache Software
  Foundation (<https://www.apache.org/licenses/icla.pdf>), modified: the differences
  are listed at the end of `CLA.md`.
- **License:** the ASF allows its contributor agreements to be re-used and modified
  (<https://www.apache.org/licenses/cla-faq.html>), provided that the adapted version
  does not refer to the ASF except to note that it is derived from, and differs from,
  the original.

## Geist fonts (application)

- **Files:** `crates/vitral-app/assets/fonts/Geist-Regular.ttf`, `Geist-Medium.ttf`,
  `GeistMono-Regular.ttf`, embedded in the application (`crates/vitral-app/src/theme.rs`).
- **License:** SIL Open Font License 1.1, with its copyright notice, in
  `crates/vitral-app/assets/fonts/OFL.txt`; packages of the programs carry it as
  `LICENSES/Geist-fonts-OFL-1.1.txt`.
- **Copyright:** 2023 Vercel, in collaboration with basement.studio.
- **Origin:** the Geist font family, unmodified.

## Geist fonts (website)

- **Files:** none kept; the website takes them from the npm packages
  `@fontsource/geist-sans` and `@fontsource/geist-mono` (pinned in
  `website/package.json`) and publishes their latin subsets.
- **License:** SIL Open Font License 1.1 (`website/LICENSES/OFL-1.1.txt`).

## Glyph outlines in the README's pictures

- **Files:** `docs/assets/readme/coffee.svg` and `coffee-<lang>.svg`, drawn by
  `scripts/readme-assets/generate.py`; `features[-<lang>].svg` and
  `features[-<lang>]-still.svg`, drawn by `scripts/readme-assets/features.py`;
  `how[-<lang>].svg` and `how[-<lang>]-still.svg`, drawn by
  `scripts/readme-assets/diagram.py`; `banner[-<lang>]-dark.svg` and
  `banner[-<lang>]-light.svg`, drawn by `scripts/readme-assets/banner.py`. Their text is drawn as paths taken from fonts; no
  font file is kept.
- **Fonts:** Geist Medium, Geist Regular and Geist Mono (2023 Vercel, in collaboration
  with basement.studio), most languages, and Latin letters in Hindi; Inter Medium and
  Inter Regular (2016 The Inter Project Authors), Vietnamese; Noto Sans CJK (2014-2021
  Adobe), Chinese, Japanese and Korean; Noto Sans Devanagari (2015 Google Inc.), Hindi.
- **License:** each font is under the SIL Open Font License 1.1.

## Website build tools

The website is built with Astro and its npm dependencies, which stay on the machine
that builds it: none of their code is published with the site. One of them, the image
library `sharp`, comes with a prebuilt `libvips` licensed LGPL-3.0-or-later for some
platforms; it is used while building only, and nothing of it is in the published site
or in any package of the programs.
