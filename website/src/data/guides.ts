// SPDX-License-Identifier: CC-BY-4.0
// The guide pages: one how-to per need, in every language, each at a slug in
// that language (copy in ./i18n/guides/<lang>.ts). Imported by the sitemap's
// configuration too, so it imports nothing but ./site (and the Raspberry Pi
// guide's addresses, which import nothing else).
import { LANGS, SITE_URL, pathFor, type Lang } from './site';
import { PI_GUIDE_URLS } from './raspberry/paths';

export const GUIDES = ['windows', 'linux', 'wireless'] as const;
export type Guide = (typeof GUIDES)[number];

/** Each guide's slug, in its language's words (Latin letters only). */
export const GUIDE_SLUGS: Record<Lang, Record<Guide, string>> = {
  es: { windows: 'tablet-segundo-monitor-windows', linux: 'segunda-pantalla-linux', wireless: 'pantalla-inalambrica-wifi' },
  en: { windows: 'tablet-second-monitor-windows', linux: 'second-monitor-linux', wireless: 'wireless-second-screen' },
  pt: { windows: 'tablet-segundo-monitor-windows', linux: 'segunda-tela-linux', wireless: 'segunda-tela-sem-fio' },
  fr: { windows: 'tablette-second-ecran-windows', linux: 'second-ecran-linux', wireless: 'ecran-sans-fil-wifi' },
  de: { windows: 'tablet-zweiter-monitor-windows', linux: 'zweiter-monitor-linux', wireless: 'kabelloser-zweiter-bildschirm' },
  it: { windows: 'tablet-secondo-monitor-windows', linux: 'secondo-monitor-linux', wireless: 'secondo-schermo-wireless' },
  nl: { windows: 'tablet-tweede-scherm-windows', linux: 'tweede-scherm-linux', wireless: 'draadloos-tweede-scherm' },
  pl: { windows: 'tablet-drugi-monitor-windows', linux: 'drugi-monitor-linux', wireless: 'bezprzewodowy-drugi-monitor' },
  ru: { windows: 'planshet-vtoroy-monitor-windows', linux: 'vtoroy-monitor-linux', wireless: 'vtoroy-monitor-po-wi-fi' },
  uk: { windows: 'planshet-druhyi-monitor-windows', linux: 'druhyi-monitor-linux', wireless: 'bezdrotovyi-druhyi-monitor' },
  tr: { windows: 'tablet-ikinci-monitor-windows', linux: 'linux-ikinci-monitor', wireless: 'kablosuz-ikinci-ekran' },
  zh: { windows: 'pingban-fuping-windows', linux: 'linux-fuping', wireless: 'wuxian-kuozhan-pingmu' },
  'zh-tw': { windows: 'pingban-dier-yingmu-windows', linux: 'linux-dier-yingmu', wireless: 'wuxian-yanshen-yingmu' },
  ja: { windows: 'tablet-sub-monitor-windows', linux: 'linux-sub-monitor', wireless: 'wireless-sub-display' },
  ko: { windows: 'tablet-bojo-monitor-windows', linux: 'linux-dual-monitor', wireless: 'museon-bojo-monitor' },
  id: { windows: 'tablet-monitor-kedua-windows', linux: 'monitor-kedua-linux', wireless: 'layar-kedua-wireless' },
  vi: { windows: 'may-tinh-bang-man-hinh-phu-windows', linux: 'man-hinh-phu-linux', wireless: 'man-hinh-phu-khong-day' },
  hi: { windows: 'tablet-doosra-monitor-windows', linux: 'linux-doosra-monitor', wireless: 'wireless-doosri-screen' },
};

/** Path of a guide in a language, with the trailing slash of a directory. */
export const guidePath = (lang: Lang, guide: Guide) => `${pathFor(lang)}${GUIDE_SLUGS[lang][guide]}/`;
export const guideUrl = (lang: Lang, guide: Guide) => `${SITE_URL}${guidePath(lang, guide)}`;

/** Every page of the site, as its language versions: the home page and each
 *  guide. The sitemap and the pages' alternates are built from it. */
export const PAGE_GROUPS: Record<Lang, string>[] = [
  Object.fromEntries(LANGS.map((l) => [l, `${SITE_URL}${pathFor(l)}`])) as Record<Lang, string>,
  ...GUIDES.map((g) => Object.fromEntries(LANGS.map((l) => [l, guideUrl(l, g)])) as Record<Lang, string>),
  PI_GUIDE_URLS,
];

export interface GuideCopy {
  /** Short name, for links in lists and the footer. */
  nav: string;
  /** <title>, 60 characters at most, the brand at the end. */
  title: string;
  /** Meta description, 155 characters at most. */
  description: string;
  h1: string;
  /** What the page answers, in sentences that stand on their own. */
  lead: string;
  steps: { title: string; text: string }[];
  faq: { q: string; a: string }[];
}

export interface GuidesCopy {
  kicker: string;
  /** Heading of the guide list on the home page. */
  title: string;
  steps: string;
  faq: string;
  more: string;
  download: string;
  home: string;
  windows: GuideCopy;
  linux: GuideCopy;
  wireless: GuideCopy;
}
