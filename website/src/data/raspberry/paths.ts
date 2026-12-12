// SPDX-License-Identifier: CC-BY-4.0
// Where the Raspberry Pi guide is served, in every language: under each
// language's home, as the site's other pages (with the trailing slash of a
// directory). Imported by the sitemap's page list (../guides.ts), so it
// imports nothing but ../site.
import { LANGS, SITE_URL, pathFor, type Lang } from '../site';

export const piGuidePath = (lang: Lang) => `${pathFor(lang)}raspberry-pi/`;
export const piGuideUrl = (lang: Lang) => `${SITE_URL}${piGuidePath(lang)}`;

/** The guide in every language, as absolute URLs. */
export const PI_GUIDE_URLS = Object.fromEntries(LANGS.map((l) => [l, piGuideUrl(l)])) as Record<Lang, string>;
