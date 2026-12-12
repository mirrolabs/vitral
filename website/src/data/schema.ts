// SPDX-License-Identifier: CC-BY-4.0
// Structured data (schema.org, JSON-LD) of the pages, built from the same copy
// the pages show, so the questions and steps in it always match the visible ones.
import { copy } from './i18n';
import { guides } from './i18n/guides';
import { guideUrl, type Guide } from './guides';
import {
  SITE_URL, LANGS, HREFLANG, MIRROLABS_URL, DONATE_URL, FOUNDER, LINKEDIN_URL, LICENSE_URL,
  SOFTWARE_VERSION, REPO_PUBLIC, REPO_URL, urlFor, type Lang,
} from './site';

type Node = Record<string, unknown>;

const ORG_ID = `${SITE_URL}/#organization`;
const SITE_ID = `${SITE_URL}/#website`;
const APP_ID = `${SITE_URL}/#software`;

export const ogImageUrl = (lang: Lang) => `${SITE_URL}/og/${lang}.png`;

const faqPage = (url: string, items: { q: string; a: string }[]): Node => ({
  '@type': 'FAQPage',
  '@id': `${url}#faq`,
  mainEntity: items.map((f) => ({
    '@type': 'Question',
    name: f.q,
    acceptedAnswer: { '@type': 'Answer', text: f.a },
  })),
});

const howTo = (url: string, lang: Lang, name: string, steps: { title: string; text: string }[]): Node => ({
  '@type': 'HowTo',
  '@id': `${url}#howto`,
  name,
  inLanguage: HREFLANG[lang],
  tool: { '@id': APP_ID },
  step: steps.map((s, i) => ({
    '@type': 'HowToStep',
    position: i + 1,
    name: s.title,
    text: s.text,
    url: `${url}#step-${i + 1}`,
  })),
});

/** What every page carries: who makes Vitral, the site, and the software. */
function base(lang: Lang): Node[] {
  const t = copy[lang];
  const founder = { '@type': 'Person', name: FOUNDER, url: LINKEDIN_URL };
  return [
    {
      '@type': 'Organization',
      '@id': ORG_ID,
      name: 'Mirrolabs',
      url: MIRROLABS_URL,
      founder,
    },
    {
      '@type': 'WebSite',
      '@id': SITE_ID,
      name: 'Vitral',
      url: `${SITE_URL}/`,
      inLanguage: LANGS.map((l) => HREFLANG[l]),
      publisher: { '@id': ORG_ID },
    },
    {
      '@type': 'SoftwareApplication',
      '@id': APP_ID,
      name: 'Vitral',
      description: t.intro.text,
      url: urlFor(lang),
      image: ogImageUrl(lang),
      applicationCategory: 'UtilitiesApplication',
      operatingSystem: 'Windows, Linux',
      softwareVersion: SOFTWARE_VERSION,
      inLanguage: HREFLANG[lang],
      isAccessibleForFree: true,
      license: LICENSE_URL,
      downloadUrl: `${urlFor(lang)}#download`,
      offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
      author: { '@id': ORG_ID },
      publisher: { '@id': ORG_ID },
      creator: founder,
      potentialAction: {
        '@type': 'DonateAction',
        name: t.support.title,
        target: DONATE_URL,
        recipient: founder,
      },
      ...(REPO_PUBLIC ? { sameAs: REPO_URL } : {}),
    },
  ];
}

/** The home page: the software, its questions and its three steps. */
export function homeSchema(lang: Lang): Node {
  const t = copy[lang];
  const url = urlFor(lang);
  return {
    '@context': 'https://schema.org',
    '@graph': [
      ...base(lang),
      {
        '@type': 'WebPage',
        '@id': url,
        url,
        name: t.meta.title,
        description: t.meta.description,
        inLanguage: HREFLANG[lang],
        isPartOf: { '@id': SITE_ID },
        about: { '@id': APP_ID },
      },
      faqPage(url, t.faq.items),
      howTo(url, lang, t.meta.howTo, t.steps.items.map((s) => ({ title: s.title, text: s.desc }))),
    ],
  };
}

/** A guide: its steps, its questions and where it sits in the site. */
export function guideSchema(lang: Lang, guide: Guide): Node {
  const g = guides[lang];
  const c = g[guide];
  const url = guideUrl(lang, guide);
  return {
    '@context': 'https://schema.org',
    '@graph': [
      ...base(lang),
      {
        '@type': 'WebPage',
        '@id': url,
        url,
        name: c.title,
        description: c.description,
        inLanguage: HREFLANG[lang],
        isPartOf: { '@id': SITE_ID },
        about: { '@id': APP_ID },
        breadcrumb: { '@id': `${url}#breadcrumb` },
      },
      {
        '@type': 'BreadcrumbList',
        '@id': `${url}#breadcrumb`,
        itemListElement: [
          { '@type': 'ListItem', position: 1, name: g.home, item: urlFor(lang) },
          { '@type': 'ListItem', position: 2, name: c.h1, item: url },
        ],
      },
      howTo(url, lang, c.h1, c.steps),
      faqPage(url, c.faq),
    ],
  };
}

/**
 * What a page with structured data of its own (the Raspberry Pi guide) shares with
 * the others: who makes Vitral, the site, the software, and the page itself.
 */
export function pageNodes(lang: Lang, page: { url: string; name: string; description: string }): Node[] {
  return [
    ...base(lang),
    {
      '@type': 'WebPage',
      '@id': page.url,
      url: page.url,
      name: page.name,
      description: page.description,
      inLanguage: HREFLANG[lang],
      isPartOf: { '@id': SITE_ID },
      about: { '@id': APP_ID },
    },
  ];
}
