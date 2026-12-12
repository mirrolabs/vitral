// SPDX-License-Identifier: CC-BY-4.0
// Site-wide constants. Copy lives in ./i18n/<lang>.ts.

export const SITE_URL = 'https://vitral.sh';
export const REPO_URL = 'https://github.com/mirrolabs/vitral';
/** Set to true once the repository is public; enables source-code links. */
export const REPO_PUBLIC = true;
/** True when the site is built with its downloads (the Pages workflow's
 *  "Publish the downloads", which sets VITRAL_DOWNLOADS=1); otherwise the
 *  Download section says they are coming. */
export const DOWNLOADS_PUBLIC = process.env.VITRAL_DOWNLOADS === '1';

export const EMAIL = 'hola@mirrolabs.com';
export const LINKEDIN_URL = 'https://www.linkedin.com/in/yonathanavenda';
export const MIRROLABS_URL = 'https://mirrolabs.com';
export const DONATE_URL = 'https://buymeacoffee.com/yonathandev';
export const FOUNDER = 'Yonathan Avendaño';

/** Site languages, named by the path each is served at: the default at `/`,
 *  the others at `/<lang>`. `zh` is Simplified Chinese, `zh-tw` Traditional. */
export const LANGS = [
  'es', 'en', 'pt', 'fr', 'de', 'it', 'nl', 'pl', 'ru',
  'uk', 'tr', 'zh', 'zh-tw', 'ja', 'ko', 'id', 'vi', 'hi',
] as const;
export type Lang = (typeof LANGS)[number];
export const DEFAULT_LANG: Lang = 'es';
/** The page search engines offer to languages the site does not have
 *  (hreflang x-default), and the first-visit detection's fallback. */
export const X_DEFAULT_LANG: Lang = 'en';

/** Each language's name in itself, for the language menus. */
export const LANG_NAMES: Record<Lang, string> = {
  es: 'Español',
  en: 'English',
  pt: 'Português',
  fr: 'Français',
  de: 'Deutsch',
  it: 'Italiano',
  nl: 'Nederlands',
  pl: 'Polski',
  ru: 'Русский',
  uk: 'Українська',
  tr: 'Türkçe',
  zh: '简体中文',
  'zh-tw': '繁體中文',
  ja: '日本語',
  ko: '한국어',
  id: 'Bahasa Indonesia',
  vi: 'Tiếng Việt',
  hi: 'हिन्दी',
};

/** BCP 47 tag of each language, for `lang` and `hreflang`. */
export const HREFLANG: Record<Lang, string> = {
  es: 'es',
  en: 'en',
  pt: 'pt',
  fr: 'fr',
  de: 'de',
  it: 'it',
  nl: 'nl',
  pl: 'pl',
  ru: 'ru',
  uk: 'uk',
  tr: 'tr',
  zh: 'zh-Hans',
  'zh-tw': 'zh-Hant',
  ja: 'ja',
  ko: 'ko',
  id: 'id',
  vi: 'vi',
  hi: 'hi',
};

/** Path of a language's home page. Pages are directories, served with a
 *  trailing slash (GitHub Pages redirects `/en` to `/en/`), so every link,
 *  canonical and alternate names the address that answers without a redirect. */
export const pathFor = (lang: Lang) => (lang === DEFAULT_LANG ? '/' : `/${lang}/`);
/** Absolute URL of a language's home page. */
export const urlFor = (lang: Lang) => `${SITE_URL}${pathFor(lang)}`;

/** Open Graph locale of each language (language_TERRITORY). */
export const OG_LOCALE: Record<Lang, string> = {
  es: 'es_ES', en: 'en_US', pt: 'pt_BR', fr: 'fr_FR', de: 'de_DE', it: 'it_IT',
  nl: 'nl_NL', pl: 'pl_PL', ru: 'ru_RU', uk: 'uk_UA', tr: 'tr_TR', zh: 'zh_CN',
  'zh-tw': 'zh_TW', ja: 'ja_JP', ko: 'ko_KR', id: 'id_ID', vi: 'vi_VN', hi: 'hi_IN',
};

/** The version the structured data announces. */
export const SOFTWARE_VERSION = '0.1.0-beta';
export const LICENSE_URL = 'https://www.gnu.org/licenses/agpl-3.0.html';

/**
 * Verification codes of the search engines' webmaster tools (docs/seo.md):
 * each one set here is rendered as its `<meta>` on every page; an empty one
 * renders nothing. Paste only the code (the `content` value), not the tag.
 */
export const SEARCH_VERIFICATION = {
  'google-site-verification': '',
  'msvalidate.01': '',
  'baidu-site-verification': '',
  'yandex-verification': '',
  'naver-site-verification': '',
} as const;

/** IndexNow key (docs/seo.md): served at /<key>.txt (website/public), it
 *  proves the site's ownership when its changed pages are announced. */
export const INDEXNOW_KEY = '874c00677a85797465efb8c502ad4a41';

/** Key, in the browser's storage, of the language the visitor chose in a
 *  language menu; the first-visit detection on `/` never overrides it. */
export const LANG_STORAGE_KEY = 'vitral.lang';

/** User agents the first-visit language detection leaves alone, so crawlers
 *  index `/` as the Spanish page it is: "bot", "crawl" and "spider" cover most
 *  (Googlebot, Bingbot, Baiduspider, YandexBot, DuckDuckBot, Applebot, GPTBot,
 *  OAI-SearchBot, ClaudeBot, PerplexityBot, CCBot); the rest are named. */
export const CRAWLERS =
  /bot|crawl|spider|slurp|yeti|daum|chatgpt-user|claude-user|claude-web|perplexity-user|google-extended|googleother|google-inspectiontool|mediapartners|facebookexternalhit|bytespider|lighthouse/i;

/** Where the browser receiver is published, on this same origin. */
export const RECEIVER_PATH = '/receiver/';

/** Benchmark results (1920x1080, protocol v0), KB per frame
 *  (docs/benchmarks.md, `vitral-bench`). */
export const BENCH = {
  idle: { flat: 0.0, vitral: 0.0 },
  typing: { flat: 6.9, vitral: 6.9 },
  scrolling: { flat: 176.0, vitral: 10.4 },
  drag: { flat: 213.7, vitral: 0.1 },
  video: { flat: 932.2, vitral: 932.2 },
} as const;

/**
 * Figures measured in the repository, each with where it comes from. The
 * questions in ./i18n state the conditions of each; nothing here is an estimate.
 */
export const MEASURED = {
  /** Bytes a GNOME receiver got for a dragged 600x416 terminal, with the
   *  windows' copies and without, in the two runs on an added monitor
   *  (docs/window-moves-gnome.md): 100 and 93 times fewer. */
  drag: {
    runs: [
      { copies: 36216, none: 3646677 },
      { copies: 42435, none: 3948583 },
    ],
    source: 'docs/window-moves-gnome.md',
  },
  /** Delay of the sound's packets through a crowded relay, ms: on the audio
   *  lane against on the link's stream (docs/audio.md, `sound_on_the_lane`). */
  audio: { lane: 41, lane95: 48, stream: 529, source: 'docs/audio.md' },
  /** `vitral-bench`, synthetic 1920x1080 desktop (docs/benchmarks.md). */
  bench: { source: 'docs/benchmarks.md' },
} as const;

/** Links into the repository; shown only once it is public. */
export const repoFile = (path: string) => `${REPO_URL}/blob/main/${path}`;
/** A directory of the repository; shown only once it is public. */
export const repoDir = (path: string) => `${REPO_URL}/tree/main/${path}`;

/** The email asking for a commercial licence, with its subject filled in
 *  (in English in every language, so that the inbox sorts it). */
export const LICENSING_SUBJECT = 'Vitral commercial licence';
export const LICENSING_MAILTO = `mailto:${EMAIL}?subject=${encodeURIComponent(LICENSING_SUBJECT)}`;
