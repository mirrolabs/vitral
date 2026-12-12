// SPDX-License-Identifier: AGPL-3.0-only
//
// Prints the website's Raspberry Pi guide to the PDFs it offers for download
// (website/public/guides/vitral-raspberry-pi-<lang>.pdf), from the built
// site, the way a browser's "Save as PDF" prints it: the guide's print
// stylesheet, both ways, every fix open, the drawings finished.
//
// Needs the site built (cd website && npm run build) and Playwright with
// Chromium. Usage, from the repository's root:
//
//   node scripts/raspberry-guide-pdf.cjs [lang...]     (default: es en)

const fs = require('fs');
const http = require('http');
const path = require('path');
const { chromium } = require('playwright');

const ROOT = path.resolve(__dirname, '..');
const DIST = path.join(ROOT, 'website', 'dist');
const OUT = path.join(ROOT, 'website', 'public', 'guides');
const LANGS = process.argv.slice(2).length ? process.argv.slice(2) : ['es', 'en'];
const TYPES = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2' };

// The built site, served as Pages serves it.
function serve() {
  const server = http.createServer((req, res) => {
    const url = decodeURIComponent(new URL(req.url, 'http://x').pathname);
    let file = path.join(DIST, url);
    if (!file.startsWith(DIST)) return res.writeHead(403).end();
    if (fs.existsSync(file) && fs.statSync(file).isDirectory()) file = path.join(file, 'index.html');
    if (!fs.existsSync(file)) return res.writeHead(404).end();
    res.writeHead(200, { 'Content-Type': TYPES[path.extname(file)] ?? 'application/octet-stream' });
    fs.createReadStream(file).pipe(res);
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server)));
}

(async () => {
  if (!fs.existsSync(path.join(DIST, 'raspberry-pi', 'index.html'))) {
    throw new Error('build the website first: cd website && npm run build');
  }
  fs.mkdirSync(OUT, { recursive: true });
  const server = await serve();
  const base = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium.launch();
  try {
    for (const lang of LANGS) {
      const page = await browser.newPage({ reducedMotion: 'reduce' });
      await page.goto(`${base}${lang === 'es' ? '' : `/${lang}`}/raspberry-pi/`, { waitUntil: 'networkidle' });
      await page.evaluate(async () => {
        for (const d of document.querySelectorAll('details')) d.open = true;
        await document.fonts.ready;
      });
      await page.emulateMedia({ media: 'print' });
      const file = path.join(OUT, `vitral-raspberry-pi-${lang}.pdf`);
      await page.pdf({ path: file, printBackground: true, preferCSSPageSize: true, tagged: true, outline: true });
      console.log(`${path.relative(ROOT, file)}: ${(fs.statSync(file).size / 1024).toFixed(0)} KB`);
      await page.close();
    }
  } finally {
    await browser.close();
    server.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
