// SPDX-License-Identifier: CC-BY-4.0
/*
 * Checks the built site (./dist) for what search engines and assistants read:
 * every page has one <title> and a description of the right length, its
 * canonical, all 18 languages plus x-default as alternates (reciprocal), Open
 * Graph tags with an image under 100 KB, valid JSON-LD whose FAQPage matches the
 * questions on the page, and no script from another origin; the sitemap lists
 * every page with its alternates; robots.txt, llms.txt, llms-full.txt and the
 * IndexNow key are served; crawlers are never redirected by the language
 * detection. Usage, after `npm run build`: node scripts/check-seo.mjs
 */
import { readFileSync, readdirSync, statSync, existsSync } from 'node:fs';
import { join, relative, sep } from 'node:path';

const DIST = new URL('../dist/', import.meta.url).pathname;
const SITE = 'https://vitral.sh';
const LANGS = 18;
const errors = [];
const fail = (where, what) => errors.push(`${where}: ${what}`);

const unescape = (s) =>
  s
    .replace(/<[^>]+>/g, '')
    .replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(Number(n)))
    .replace(/&#x([0-9a-f]+);/gi, (_, n) => String.fromCodePoint(parseInt(n, 16)))
    .replace(/&quot;/g, '"')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&')
    .trim();
const attr = (tag, name) => tag.match(new RegExp(`${name}="([^"]*)"`))?.[1];
const metas = (html, key, value) =>
  [...html.matchAll(/<meta\b[^>]*>/g)].map((m) => m[0]).filter((t) => attr(t, key) === value).map((t) => unescape(attr(t, 'content') ?? ''));
const length = (s) => [...s].length;

function pages(dir = DIST) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name === '_astro' ? [] : pages(path);
    return name === 'index.html' ? [path] : [];
  });
}

const urlOf = (file) => `${SITE}/${relative(DIST, file).split(sep).slice(0, -1).map((p) => `${p}/`).join('')}`;
const files = pages();
const byUrl = new Map(files.map((f) => [urlOf(f), readFileSync(f, 'utf8')]));
const alternatesOf = new Map();

for (const [url, html] of byUrl) {
  const at = url.slice(SITE.length);
  const titles = [...html.matchAll(/<title>([\s\S]*?)<\/title>/g)].map((m) => unescape(m[1]));
  if (titles.length !== 1) fail(at, `${titles.length} <title> elements`);
  else if (length(titles[0]) > 60) fail(at, `title has ${length(titles[0])} characters: ${titles[0]}`);
  const desc = metas(html, 'name', 'description');
  if (desc.length !== 1) fail(at, `${desc.length} meta descriptions`);
  else if (length(desc[0]) > 155 || length(desc[0]) < 50) fail(at, `description has ${length(desc[0])} characters`);

  const html0 = html.match(/<html\b[^>]*>/)[0];
  if (!attr(html0, 'lang') || attr(html0, 'dir') !== 'ltr') fail(at, 'html lacks lang or dir');

  const links = [...html.matchAll(/<link\b[^>]*>/g)].map((m) => m[0]);
  const canon = links.filter((l) => attr(l, 'rel') === 'canonical').map((l) => attr(l, 'href'));
  if (canon.length !== 1 || canon[0] !== url) fail(at, `canonical ${canon.join(', ')} is not ${url}`);
  const alt = links.filter((l) => attr(l, 'rel') === 'alternate' && attr(l, 'hreflang'));
  const map = Object.fromEntries(alt.map((l) => [attr(l, 'hreflang'), attr(l, 'href')]));
  alternatesOf.set(url, map);
  if (alt.length !== LANGS + 1 || Object.keys(map).length !== LANGS + 1 || !map['x-default']) {
    fail(at, `${alt.length} hreflang alternates, expected ${LANGS} + x-default`);
  }
  if (!Object.values(map).includes(url)) fail(at, 'its own URL is not among its alternates');

  const locale = metas(html, 'property', 'og:locale');
  const others = metas(html, 'property', 'og:locale:alternate');
  if (locale.length !== 1 || others.length !== LANGS - 1 || others.includes(locale[0])) fail(at, 'og:locale and its alternates');
  for (const p of ['og:title', 'og:description', 'og:url', 'og:image', 'og:image:alt']) {
    if (metas(html, 'property', p).length !== 1) fail(at, `missing ${p}`);
  }
  const image = metas(html, 'property', 'og:image')[0] ?? '';
  const imageFile = join(DIST, image.slice(SITE.length));
  if (!image.startsWith(SITE) || !existsSync(imageFile)) fail(at, `og:image ${image} is not built`);
  else if (statSync(imageFile).size > 100 * 1024) fail(at, `og:image ${image} is over 100 KB`);

  for (const m of html.matchAll(/<script\b[^>]*\bsrc="([^"]*)"/g)) {
    if (!m[1].startsWith('/') || m[1].startsWith('//')) fail(at, `script from another origin: ${m[1]}`);
  }
  for (const m of html.matchAll(/\bhref="(\/[^"#?]*)/g)) {
    const path = m[1];
    if (/^\/(receiver|download)\//.test(path)) continue;
    const target = join(DIST, path, path.endsWith('/') ? 'index.html' : '');
    if (!existsSync(target)) fail(at, `link to ${path}, which is not built`);
  }

  const graphs = [...html.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)].map((m) => {
    try {
      return JSON.parse(m[1]);
    } catch (e) {
      fail(at, `JSON-LD does not parse: ${e.message}`);
      return {};
    }
  });
  const nodes = graphs.flatMap((g) => g['@graph'] ?? [g]);
  const types = nodes.map((n) => n['@type']);
  for (const t of ['SoftwareApplication', 'Organization', 'WebSite', 'WebPage', 'FAQPage', 'HowTo']) {
    if (!types.includes(t)) fail(at, `no ${t} in the JSON-LD`);
  }
  const app = nodes.find((n) => n['@type'] === 'SoftwareApplication') ?? {};
  if (app.operatingSystem !== 'Windows, Linux' || app.offers?.price !== '0' || !app.license || !app.softwareVersion) {
    fail(at, 'SoftwareApplication lacks its operating systems, price, license or version');
  }
  for (const howto of nodes.filter((n) => n['@type'] === 'HowTo')) {
    if (!(howto.step?.length >= 3 && howto.step.length <= 8)) fail(at, `HowTo "${howto.name}" needs 3 to 8 steps`);
  }

  // The questions shown: in the FAQ section, or, on a page that shows them elsewhere
  // (the Raspberry Pi guide's common problems), each marked data-faq-q.
  const faq = html.match(/id="faq"[\s\S]*?<\/section>/)?.[0] ?? '';
  const visible = [
    ...[...faq.matchAll(/<summary\b[^>]*>([\s\S]*?)<span|<h3\b[^>]*>([\s\S]*?)<\/h3>/g)].map((m) => m[1] ?? m[2]),
    ...[...html.matchAll(/<[a-z]+\b[^>]*\bdata-faq-q\b[^>]*>([\s\S]*?)<\/[a-z]+>/g)].map((m) => m[1]),
  ].map(unescape);
  const asked = (nodes.find((n) => n['@type'] === 'FAQPage')?.mainEntity ?? []).map((q) => q.name);
  if (visible.length < 3 || JSON.stringify(visible) !== JSON.stringify(asked)) {
    fail(at, `FAQPage (${asked.length}) does not match the visible questions (${visible.length})`);
  }
  const text = unescape(html);
  for (const q of nodes.find((n) => n['@type'] === 'FAQPage')?.mainEntity ?? []) {
    if (!text.includes(q.acceptedAnswer.text)) fail(at, `answer not on the page: ${q.acceptedAnswer.text.slice(0, 40)}`);
  }
}

// The alternates are reciprocal: each version lists the same set.
for (const [url, map] of alternatesOf) {
  for (const other of Object.values(map)) {
    const back = alternatesOf.get(other);
    if (!back) fail(url, `alternate ${other} is not built`);
    else if (JSON.stringify(back) !== JSON.stringify(map)) fail(url, `alternates differ from ${other}'s`);
  }
}

// The sitemap: every page, with its alternates and a date.
const sitemap = readFileSync(join(DIST, 'sitemap-0.xml'), 'utf8');
const entries = [...sitemap.matchAll(/<url>([\s\S]*?)<\/url>/g)].map((m) => m[1]);
const listed = new Set(entries.map((e) => e.match(/<loc>(.*?)<\/loc>/)[1]));
for (const url of byUrl.keys()) if (!listed.has(url)) fail('sitemap', `${url} is missing`);
for (const e of entries) {
  const n = (e.match(/<xhtml:link /g) ?? []).length;
  if (n !== LANGS + 1 || !e.includes('<lastmod>')) fail('sitemap', `${e.match(/<loc>(.*?)<\/loc>/)[1]}: ${n} alternates or no lastmod`);
}

// robots.txt, llms.txt, llms-full.txt, the IndexNow key.
const robots = readFileSync(join(DIST, 'robots.txt'), 'utf8');
if (!/^Allow: \/$/m.test(robots) || /^Disallow: *\S/m.test(robots) || !robots.includes(`Sitemap: ${SITE}/sitemap-index.xml`)) {
  fail('robots.txt', 'must allow everything and name the sitemap');
}
for (const name of ['llms.txt', 'llms-full.txt']) {
  const path = join(DIST, name);
  if (!existsSync(path)) {
    fail(name, 'not built');
    continue;
  }
  const body = readFileSync(path, 'utf8');
  if (!body.startsWith('# Vitral\n\n> ')) fail(name, 'must start with "# Vitral" and a summary');
  for (const url of byUrl.keys()) if (url !== `${SITE}/` && !body.includes(url) && name === 'llms.txt') fail(name, `does not list ${url}`);
}
const keys = readdirSync(DIST).filter((f) => /^[0-9a-f]{32}\.txt$/.test(f));
if (keys.length !== 1 || readFileSync(join(DIST, keys[0]), 'utf8').trim() !== keys[0].slice(0, 32)) fail('IndexNow', 'key file');

// Crawlers are never redirected by the first-visit detection on `/`.
const detect = byUrl.get(`${SITE}/`).match(/if\((\/.*?\/i)\.test\(n\.userAgent/);
if (!detect) fail('/', 'language detection: crawler test not found');
else {
  const re = new Function(`return ${detect[1]}`)();
  const crawlers = [
    'Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)',
    'Mozilla/5.0 (compatible; bingbot/2.0; +http://www.bing.com/bingbot.htm)',
    'Mozilla/5.0 (compatible; Baiduspider/2.0; +http://www.baidu.com/search/spider.html)',
    'Mozilla/5.0 (compatible; YandexBot/3.0; +http://yandex.com/bots)',
    'Mozilla/5.0 (compatible; Yeti/1.1; +https://naver.me/spd)',
    'DuckDuckBot/1.1; (+http://duckduckgo.com/duckduckbot.html)',
    'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_5) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/13.1.1 Safari/605.1.15 (Applebot/0.1)',
    'Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; GPTBot/1.2; +https://openai.com/gptbot)',
    'Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko); compatible; OAI-SearchBot/1.0; +https://openai.com/searchbot',
    'Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko); compatible; ChatGPT-User/1.0; +https://openai.com/bot',
    'Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; ClaudeBot/1.0; +claudebot@anthropic.com)',
    'Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; Claude-User/1.0; +Claude-User@anthropic.com)',
    'Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; PerplexityBot/1.0; +https://perplexity.ai/perplexitybot)',
    'Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; Perplexity-User/1.0; +https://perplexity.ai/perplexity-user)',
    'Google-Extended',
    'CCBot/2.0 (https://commoncrawl.org/faq/)',
  ];
  const browsers = [
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36',
    'Mozilla/5.0 (iPad; CPU OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1',
    'Mozilla/5.0 (Linux; Android 14; SM-X710) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36',
    'Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0',
  ];
  for (const ua of crawlers) if (!re.test(ua)) fail('/', `language detection would redirect ${ua}`);
  for (const ua of browsers) if (re.test(ua)) fail('/', `language detection treats a browser as a crawler: ${ua}`);
}
for (const [url, html] of byUrl) {
  if (url !== `${SITE}/` && html.includes('localStorage.getItem')) {
    if (/location\.replace/.test(html)) fail(url.slice(SITE.length), 'language detection outside /');
  }
}

if (errors.length) {
  console.error(errors.join('\n'));
  console.error(`check-seo: ${errors.length} problem(s) in ${byUrl.size} pages`);
  process.exit(1);
}
console.log(`check-seo: ${byUrl.size} pages, sitemap, robots.txt, llms.txt and IndexNow key are fine`);
