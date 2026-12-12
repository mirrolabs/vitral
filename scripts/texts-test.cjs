// SPDX-License-Identifier: AGPL-3.0-only
//
// The web receiver's languages, without a browser:
// 1. www/lang.js picks the page's language from the browser's as
//    src/lang.rs does (the same cases), and both list the same languages.
// 2. Every language has its table, www/texts-<language>.js, with the keys
//    of the English one and nothing else: no empty text; each function
//    takes as many values as the English one and shows them as it does;
//    each {placeholder} and each name kept as it is (Vitral, USB, the keys'
//    names, the V) as in English.
// 3. The offline service worker (www/sw.js) keeps every table: www/files.js
//    lists it.
//
// Usage: node scripts/texts-test.cjs   (Node.js 22 or newer)

const fs = require('fs');
const path = require('path');
const { pathToFileURL } = require('url');

const ROOT = path.resolve(__dirname, '..');
const WWW = path.join(ROOT, 'crates/vitral-web/www');
const load = async (file) => import(pathToFileURL(path.join(WWW, file)).href);

let failed = 0;
function check(what, ok) {
  if (!ok) {
    console.log(`FAIL ${what}`);
    failed += 1;
  }
}

// The same cases as src/lang.rs's tests.
const CASES = [
  [['pt-PT'], 'pt'], [['pt-BR'], 'pt'], [['zh-TW'], 'zh-Hant'], [['zh-HK'], 'zh-Hant'],
  [['zh-MO'], 'zh-Hant'], [['zh-Hant-CN'], 'zh-Hant'], [['zh'], 'zh-Hans'], [['zh-CN'], 'zh-Hans'],
  [['zh-SG'], 'zh-Hans'], [['zh-Hans-HK'], 'zh-Hans'], [['xx'], 'en'], [[], 'en'], [[''], 'en'],
  [['xx', 'de-AT', 'fr'], 'de'], [['en-GB', 'es'], 'en'], [['ES-co'], 'es'], [['ja_JP'], 'ja'],
  [['in-ID'], 'id'], [['uk-UA'], 'uk'], [['hi-IN'], 'hi'], [['nb-NO', 'nl-BE'], 'nl'],
];

/** Names that stay as they are in every language. */
const KEPT = [/Vitral/, /USB/, /Ctrl\+Shift\+Tab/, /Ctrl\+Tab/, /⋯/, /\bV\b/];
const placeholders = (text) => (text.match(/\{[^}]*\}/g) || []).sort().join(' ');

/** Compares `value` in `language` with `english`, at `where`. */
function compare(language, where, value, english) {
  const at = `${language}: ${where}`;
  if (typeof english === 'function') {
    check(`${at} is not a function`, typeof value === 'function');
    if (typeof value !== 'function') return;
    check(`${at} takes ${value.length} values, not ${english.length}`, value.length === english.length);
    const given = Array.from({ length: english.length }, (_, i) => `@${i}@`);
    compare(language, `${where}(…)`, value(...given), english(...given));
    for (const [i, arg] of given.entries()) {
      check(`${at} leaves out its value ${i}`, value(...given).includes(arg) === english(...given).includes(arg));
    }
    return;
  }
  if (typeof english === 'string') {
    check(`${at} is not a text`, typeof value === 'string');
    if (typeof value !== 'string') return;
    check(`${at} is empty`, value.trim() !== '');
    check(`${at} changes the placeholders`, placeholders(value) === placeholders(english));
    for (const kept of KEPT) {
      check(`${at} does not keep ${kept}`, kept.test(value) === kept.test(english));
    }
    return;
  }
  check(`${at} is not ${Array.isArray(english) ? 'a list' : 'a group'}`,
    value && typeof value === 'object' && Array.isArray(value) === Array.isArray(english));
  if (!value || typeof value !== 'object') return;
  const keys = Object.keys(english).sort().join();
  check(`${at} has the keys ${Object.keys(value).sort().join()}, not ${keys}`, Object.keys(value).sort().join() === keys);
  for (const key of Object.keys(english)) {
    if (key in value) compare(language, where ? `${where}.${key}` : key, value[key], english[key]);
  }
}

(async () => {
  const { LANGUAGES, pick } = await load('lang.js');
  for (const [tags, wanted] of CASES) {
    check(`${JSON.stringify(tags)} picks ${pick(tags)}, not ${wanted}`, pick(tags) === wanted);
  }
  for (const language of LANGUAGES) check(`${language} does not pick itself`, pick([language]) === language);
  const rust = fs.readFileSync(path.join(ROOT, 'crates/vitral-web/src/lang.rs'), 'utf8')
    .match(/LANGUAGES: \[&str; \d+\] = \[([^\]]*)\]/)[1].match(/"[^"]+"/g).map((s) => s.slice(1, -1));
  check(`src/lang.rs lists ${rust}, www/lang.js ${LANGUAGES}`, rust.join() === LANGUAGES.join());

  const english = (await load('texts-en.js')).default;
  for (const language of LANGUAGES) {
    compare(language, '', (await load(`texts-${language}.js`)).default, english);
  }
  const files = fs.readdirSync(WWW).filter((f) => /^texts-.+\.js$/.test(f)).sort();
  const wanted = LANGUAGES.map((l) => `texts-${l}.js`).sort();
  check(`the tables are ${files}, not ${wanted}`, files.join() === wanted.join());
  const { CORE } = await load('files.js');
  for (const file of [...wanted, 'lang.js', 'texts.js']) {
    check(`files.js does not list ${file}, which sw.js keeps offline`, CORE.includes(`./${file}`));
  }

  if (failed) {
    console.log(`texts-test: ${failed} failed`);
    process.exit(1);
  }
  console.log(`texts-test: ${LANGUAGES.length} languages, each with every text; ${CASES.length} cases pick as src/lang.rs does`);
  console.log('texts-test: PASS');
})();
