// SPDX-License-Identifier: CC-BY-4.0
// /llms.txt and /llms-full.txt: what Vitral is, in plain Markdown for language
// models and assistants (the llms.txt convention). Built from the site's own
// copy and constants, in English, the reference text.
import en from './i18n/en';
import { guides } from './i18n/guides';
import { GUIDES, guideUrl } from './guides';
import { raspberry } from './raspberry';
import { PI_GUIDE_URLS } from './raspberry/paths';
import {
  LANGS, LANG_NAMES, SITE_URL, REPO_URL, REPO_PUBLIC, DOWNLOADS_PUBLIC, RECEIVER_PATH,
  SOFTWARE_VERSION, MIRROLABS_URL, FOUNDER, EMAIL, LICENSING_SUBJECT, urlFor, repoFile, repoDir,
} from './site';

const summary = en.intro.text.split('. ')[0] + '.';

/** A file of the repository: a link once it is public, its path until then. */
const file = (title: string, path: string, note: string) =>
  `- ${REPO_PUBLIC ? `[${title}](${repoFile(path)})` : `${title} (\`${path}\` in the repository)`}: ${note}`;

const facts = [
  `- Computers that share their screen: Windows 10 and 11 (x86-64); Linux (x86-64) with GNOME, KDE Plasma, Sway or Hyprland; Raspberry Pi OS on a Raspberry Pi 4 or 5. A Mac can be a screen, in its browser, but cannot share its own.`,
  `- Screens: any device with a modern browser (Android, iPhone, iPad, laptops, TVs), and a Raspberry Pi with Chromium. Nothing is installed on them: they scan a QR code and open a page.`,
  `- Links: the local Wi-Fi network, or a USB-C cable with USB tethering turned on in the device.`,
  `- Several devices at once, each its own monitor; each extends the desktop or mirrors a screen. Touch, keyboard and the computer's sound work on the device.`,
  `- Security: encrypted end to end (ML-KEM-768 with X25519); devices pair before they connect; no accounts, no cloud, no server between the computer and the device.`,
  `- License: free and open source, AGPL-3.0-only; documentation and specification under CC-BY-4.0. Commercial licence: ${EMAIL} (subject "${LICENSING_SUBJECT}").`,
  `- Status: beta, version ${SOFTWARE_VERSION}. Interface and website in 18 languages.`,
  `- Made by [Mirrolabs](${MIRROLABS_URL}), Colombia; created by ${FOUNDER}.`,
];

const install = DOWNLOADS_PUBLIC
  ? [
      `- One command, for the user only, with no administrator rights; it checks the download's SHA-256, then opens Vitral:
  - Windows (PowerShell): \`irm ${SITE_URL}/install.ps1 | iex\`; extending the screen and opening the firewall later ask for administrator rights once
  - Linux (terminal): \`curl -fsSL ${SITE_URL}/install.sh | sh\``,
      `- Or the packages at ${urlFor('en')}#download${REPO_PUBLIC ? ` and ${REPO_URL}/releases` : ''}: Windows \`.zip\` (unzip it and open \`vitral.exe\`), Linux \`.tar.gz\` (unpack it and run \`vitral\`).`,
    ]
  : [
      `- The downloads are not published yet. They will be at ${urlFor('en')}#download: a one-command installer for Windows (PowerShell) and Linux, a Windows \`.zip\` and a Linux \`.tar.gz\`.`,
    ];
install.push(
  `- Then scan the QR code Vitral shows with the phone or tablet; the screen opens in its browser. A device can also start at ${SITE_URL}${RECEIVER_PATH}.`,
);

const how = [
  '1. The computer records its screen and cuts it into tiles of 32 by 32 pixels.',
  '2. Tiles that keep changing travel as video, through the system’s own codecs; everything else is sent lossless, pixel for pixel.',
  '3. The device keeps what it received: a still screen sends nothing, and a moved window is copied there instead of sent again.',
  '4. The link is encrypted end to end, over WebTransport or WebSocket, on Wi-Fi or a USB-C cable.',
  '5. The receiver is Rust compiled to WebAssembly, drawing on a canvas in the browser. The protocol is open: `spec/protocol-v0.md`.',
];

/** What the crates and the protocol offer to whoever builds on them; every
 *  line is what the code does (each crate's lib.rs, spec/protocol-v0.md). */
const developers = [
  'A low-latency remote display for the browser, written in Rust, to build apps and AI agents on.\n',
  '- Receiver: Rust compiled to WebAssembly (`vitral-web`), drawing on a canvas, over WebSocket or WebTransport, encrypted end to end.',
  '- Text travels lossless, pixel for pixel; only changed regions are sent, and video only where something moves.',
  '- Input (pointer, keys, scrolling, touch) goes back to the computer.',
  '- Open protocol: `spec/protocol-v0.md` (CC-BY-4.0).',
  '- Crates (Rust, AGPL-3.0-only): `vitral-proto`, `vitral-engine`, `vitral-receiver-core`, `vitral-transport`, `vitral-web`.',
  file('Overview', 'docs/overview.md', 'the parts, the crates and how to run them'),
  `- ${REPO_PUBLIC ? `[Protocol specification](${repoDir('spec')})` : 'Protocol specification (`spec/` in the repository)'}: \`protocol-v0.md\``,
].join('\n');

const docs = [
  file('Overview', 'docs/overview.md', 'the parts and how to run them'),
  file('Architecture', 'docs/architecture.md', 'crates and data flow'),
  file('Protocol', 'spec/protocol-v0.md', 'the open wire protocol'),
  file('Security', 'docs/security.md', 'pairing and encryption'),
  file('Video', 'docs/video.md', 'video areas and system codecs'),
  file('Audio', 'docs/audio.md', 'the computer’s sound on the device'),
  file('USB', 'docs/usb.md', 'a USB-C cable as the link'),
  file('Several screens', 'docs/several-screens.md', 'several monitors on one receiver'),
  file('Raspberry Pi as a screen', 'docs/raspberry-pi.md', 'a board as a monitor'),
  file('Sharing a Raspberry Pi’s screen', 'docs/raspberry-pi-sender.md', 'a Pi’s desktop on a phone or tablet'),
  file('Benchmarks', 'docs/benchmarks.md', 'measured data per frame'),
  file('Security policy', 'SECURITY.md', 'how to report a vulnerability privately'),
  file('Licensing', 'LICENSING.md', 'AGPL-3.0-only and commercial licences'),
  file('README', 'README.md', `in English; translations in Spanish, Portuguese, Simplified Chinese, Japanese and Russian under \`docs/readme/\``),
];

const guideList = LANGS.map(
  (l) => `  - ${LANG_NAMES[l]}: ${[
    ...GUIDES.map((id) => `[${guides[l][id].h1}](${guideUrl(l, id)})`),
    `[${raspberry[l].footer.crumb}](${PI_GUIDE_URLS[l]})`,
  ].join(' · ')}`,
);

const pages = LANGS.map((l) => `  - [${LANG_NAMES[l]}](${urlFor(l)})`);

const faq = (items: { q: string; a: string }[]) => items.map((f) => `### ${f.q}\n\n${f.a}`).join('\n\n');

export function llms(): string {
  return [
    '# Vitral',
    `> ${summary}`,
    en.intro.text.slice(summary.length).trim(),
    '## Facts',
    facts.join('\n'),
    '## Install',
    install.join('\n'),
    '## How it works',
    how.join('\n'),
    '## For developers and AI agents',
    developers,
    '## Guides',
    [
      ...GUIDES.map((id) => `- [${guides.en[id].h1}](${guideUrl('en', id)}): ${guides.en[id].description}`),
      `- [${raspberry.en.footer.crumb}](${PI_GUIDE_URLS.en}): ${raspberry.en.meta.description}`,
    ].join('\n'),
    '## Documentation',
    docs.join('\n'),
    REPO_PUBLIC ? `Source code: ${REPO_URL}` : '',
    '## Optional',
    `- [Everything on one page](${SITE_URL}/llms-full.txt): these facts, the questions and answers, and the guides in full.`,
    ['- The website in 18 languages:', ...pages, '- The guides in every language:', ...guideList].join('\n'),
  ].filter(Boolean).join('\n\n') + '\n';
}

export function llmsFull(): string {
  const guideText = GUIDES.map((id) => {
    const g = guides.en[id];
    return [
      `## ${g.h1}`,
      `${guideUrl('en', id)}`,
      g.lead,
      g.steps.map((s, i) => `${i + 1}. **${s.title}.** ${s.text}`).join('\n'),
      faq(g.faq),
    ].join('\n\n');
  });
  return [
    '# Vitral',
    `> ${summary}`,
    en.intro.text.slice(summary.length).trim(),
    `Website: ${urlFor('en')} (18 languages; Spanish at ${SITE_URL}/)`,
    '## Facts',
    facts.join('\n'),
    '## Install',
    install.join('\n'),
    '## How it works',
    how.join('\n'),
    '## For developers and AI agents',
    developers,
    '## Questions',
    faq(en.faq.items),
    ...guideText,
    '## Documentation',
    docs.join('\n'),
    REPO_PUBLIC ? `Source code: ${REPO_URL}` : '',
    '## The guides in every language',
    guideList.map((l) => l.slice(2)).join('\n'),
  ].filter(Boolean).join('\n\n') + '\n';
}
