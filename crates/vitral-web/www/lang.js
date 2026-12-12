// SPDX-License-Identifier: AGPL-3.0-only
// The language the page speaks: the first of the browser's languages
// (navigator.languages, in the user's order) that the page knows, else
// English. Chinese is told apart by its script, or by its region where the
// tag names no script; any other language by its primary subtag alone, so
// pt-PT speaks the page's Portuguese and fr-CA its French. The page's Rust
// chooses the same way (src/lang.rs; pageLanguage()), and texts.js loads
// what the page says in the language chosen here.

/** The languages the page speaks; English, the fallback, first. */
export const LANGUAGES = ['en', 'es', 'pt', 'fr', 'de', 'it', 'nl', 'pl', 'ru', 'uk', 'tr',
  'zh-Hans', 'zh-Hant', 'ja', 'ko', 'id', 'vi', 'hi'];

/** The language of the page that speaks `tag`, or null. */
export function known(tag) {
  const [primary, ...rest] = String(tag).trim().toLowerCase().replace(/_/g, '-').split('-');
  if (primary === 'zh') {
    const traditional = rest.includes('hant')
      || (!rest.includes('hans') && rest.some((part) => ['tw', 'hk', 'mo'].includes(part)));
    return traditional ? 'zh-Hant' : 'zh-Hans';
  }
  // Indonesian's former code, which some systems still send.
  if (primary === 'in') return 'id';
  return LANGUAGES.includes(primary) ? primary : null;
}

/** The language for the browser's `tags`: the first the page knows. */
export function pick(tags) {
  for (const tag of tags || []) {
    const language = known(tag);
    if (language) return language;
  }
  return LANGUAGES[0];
}

/** The page's language. */
export const LANG = pick(typeof navigator === 'undefined' ? []
  : navigator.languages?.length ? navigator.languages : [navigator.language || '']);
