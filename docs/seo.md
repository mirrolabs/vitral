# Search engines and assistants

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

What vitral.sh does so that search engines and AI assistants find and describe Vitral,
and the steps to take by hand once the site is published. The site loads no code from
another origin for any of this: verification is done with `<meta>` tags and files, and
measurement happens in each search engine's own tools, never on the page.

## What the site already does

- **Pages.** In each of the 18 languages: the home page and four guides (a tablet or
  phone as a second monitor on Windows; the same on Linux; a wireless second screen over
  Wi-Fi, with USB-C as the option; a Raspberry Pi). 90 pages, each with its own `<title>` (60 characters
  at most) and description (155 at most), written around the phrases people search in
  that language.
- **Languages.** Every page names its canonical address and all 18 language versions of
  itself as `hreflang` alternates, plus `x-default` (English). Addresses end with a slash
  (`https://vitral.sh/en/`), the form GitHub Pages serves without a redirect.
- **Sitemap.** `https://vitral.sh/sitemap-index.xml`, with every page, its alternates and
  the date of the build.
- **Structured data.** JSON-LD built from the visible copy: SoftwareApplication (price 0,
  Windows and Linux, AGPL-3.0, version, a DonateAction), Organization, WebSite, WebPage,
  FAQPage (the questions on the page), HowTo (the steps on the page) and, on guides,
  BreadcrumbList.
- **Open Graph.** Title, description, locale with the 17 other locales, and an image per
  language (`website/public/og/<lang>.png`).
- **Assistants.** `https://vitral.sh/llms.txt` and `https://vitral.sh/llms-full.txt`: what
  Vitral is, platforms, installation, how it works, documentation and every guide, in
  plain Markdown. Each page opens with a short "What is Vitral?" paragraph, and every
  answer in the questions stands on its own when quoted.
- **Crawlers.** `robots.txt` allows every crawler, search engines' and AI assistants'
  alike. The first-visit language redirect on `/` never applies to crawlers
  (`CRAWLERS` in `website/src/data/site.ts`).

After every change to the site: `cd website && npm run build && npm run check:seo`.

## After launch

Each search engine verifies that the site is yours with a code. Paste each code into
`SEARCH_VERIFICATION` in `website/src/data/site.ts` (only the value of `content`, not
the whole tag), commit, and publish the site again with the Pages workflow; the tag then
appears on every page. Codes are not secret. An empty code renders nothing.

| Search engine | Where | Key in `SEARCH_VERIFICATION` |
|---|---|---|
| Google | Search Console, `search.google.com/search-console` | `google-site-verification` |
| Bing | Webmaster Tools, `bing.com/webmasters` | `msvalidate.01` |
| Baidu | 搜索资源平台, `ziyuan.baidu.com` | `baidu-site-verification` |
| Yandex | Webmaster, `webmaster.yandex.com` | `yandex-verification` |
| Naver | Search Advisor, `searchadvisor.naver.com` | `naver-site-verification` |

### 1. Google Search Console

1. Add a property. A **Domain** property (`vitral.sh`) is verified with a DNS TXT record
   at the domain's registrar and needs no tag; a **URL prefix** property
   (`https://vitral.sh/`) can use the HTML tag: copy its `content` value into
   `google-site-verification`.
2. Publish the site, then press **Verify**.
3. **Sitemaps**: submit `https://vitral.sh/sitemap-index.xml`.
4. **URL inspection**: request indexing of `https://vitral.sh/`, `https://vitral.sh/en/`
   and the English guides; the rest follows from the sitemap and the alternates.
5. Check **Pages** and **International targeting** (hreflang) after a few days.

### 2. Bing Webmaster Tools

Bing's index also feeds the web search of several AI assistants, so this step matters
for them as much as for Bing.

1. Sign in and **import from Google Search Console** (fastest), or add
   `https://vitral.sh/` and choose the HTML meta tag: copy its `content` into
   `msvalidate.01`.
2. **Sitemaps**: submit `https://vitral.sh/sitemap-index.xml`.
3. IndexNow (below) tells Bing about changes within minutes.

### 3. Baidu 搜索资源平台

1. Sign in with a Baidu account (it may ask for a phone number) and open
   **用户中心 → 站点管理 → 添加网站**. Add `https://vitral.sh`, choose the site's
   categories, then **HTML标签验证**: copy the `content` value into
   `baidu-site-verification`, publish, and verify.
2. **普通收录 → sitemap**: submit `https://vitral.sh/sitemap-index.xml`. Also submit the
   Simplified Chinese pages one by one under **普通收录 → 手动提交**: `https://vitral.sh/zh/`
   and its three guides (`/zh/pingban-fuping-windows/`, `/zh/linux-fuping/`,
   `/zh/wuxian-kuozhan-pingmu/`).

### 4. Yandex Webmaster

1. Add `https://vitral.sh/`, choose **Meta tag**, copy its `content` into
   `yandex-verification`, publish and verify.
2. **Indexing → Sitemap files**: add `https://vitral.sh/sitemap-index.xml`.
3. Yandex takes IndexNow too.

### 5. Naver Search Advisor

1. **웹마스터 도구 → 사이트 등록**: add `https://vitral.sh`, choose **HTML 태그**, copy its
   `content` into `naver-site-verification`, publish and verify.
2. **요청 → 사이트맵 제출**: submit `https://vitral.sh/sitemap-index.xml`.
3. **요청 → 웹 페이지 수집**: request `https://vitral.sh/ko/` and the Korean guides.
4. Naver takes IndexNow too.

### 6. IndexNow after each publication

IndexNow tells Bing, Yandex, Naver and Seznam at once that pages changed. The key is in
`INDEXNOW_KEY` (`website/src/data/site.ts`) and is served at
`https://vitral.sh/<key>.txt` (`website/public/`), which proves the site is ours.

After the Pages workflow has published the site:

```sh
cd website
npm ci && npm run build
npm run --silent indexnow > indexnow.json      # every page of the sitemap
curl -sS -X POST https://api.indexnow.org/indexnow \
  -H 'Content-Type: application/json; charset=utf-8' --data @indexnow.json
```

A `200` or `202` answer means it was received. To do it on every publication, the same
two commands can become a last step of the Pages workflow, after the deployment.

To change the key, generate 32 hexadecimal characters, rename the file in
`website/public/` and its content, and update `INDEXNOW_KEY`.

## Chinese search

- Baidu ranks Simplified Chinese content written for readers in mainland China. The
  `/zh/` pages are Simplified Chinese (`lang="zh-Hans"`), with their own titles,
  descriptions, questions and guides using the words searched there (副屏, 扩展屏幕,
  第二屏幕). Baidu reads little of `hreflang`, so submit `/zh/` pages directly
  (step 3). `/zh-tw/` is Traditional Chinese for Taiwan and Hong Kong (延伸螢幕, 第二螢幕).
