// SPDX-License-Identifier: AGPL-3.0-only
//
// The browser receiver's rule for 4:4:4 video (docs/video-444.md), in a real
// browser (Chromium through Playwright) with WebCodecs' answers stubbed, so
// that it runs without a GPU: `probeCodecs` (crates/vitral-web/www/video.js)
// offers a codec in 4:4:4 only where `VideoDecoder.isConfigSupported` says
// it decodes the 4:4:4 string with 'prefer-hardware', and the codec's 4:2:0
// string in hardware too; it never asks for 4:4:4 without that preference.
// A 4:4:4 layer's decoder keeps 'prefer-hardware', and becomes `unusable`
// rather than fall back to the processor.
//
// Usage: node scripts/video-444-test.cjs   (needs only Playwright's Chromium)

const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const ROOT = path.resolve(__dirname, '..');
// video.js, and the module it imports.
const SCRIPTS = Object.fromEntries(['video.js', 'slow-decoder.js'].map((name) => [
  `/${name}`, fs.readFileSync(path.join(ROOT, 'crates/vitral-web/www', name), 'utf8')]));
// A secure origin, as WebCodecs needs, served by the test itself.
const ORIGIN = 'https://vitral.test';

const AV1 = 'av01.0.13M.08';
const AV1_444 = 'av01.1.13M.08.0.000.01.01.01.0';
const HEVC = 'hvc1.1.6.L153.B0';
const HEVC_444 = 'hvc1.4.10.L153.9E.08';
const VP9 = 'vp09.00.51.08';
const H264 = 'avc1.640033';
// Probe bits: codec n, and 8 + n for it in 4:4:4 (0 AV1, 1 VP9, 2 H.264, 3 HEVC).
const B = { av1: 1, vp9: 2, h264: 4, hevc: 8, av1444: 1 << 8, hevc444: 1 << 11 };

// The stub of WebCodecs a page gets: `hw` decodes with 'prefer-hardware',
// `sw` only without it; `configureThrows` makes configure() throw for those
// codecs with 'prefer-hardware'.
function stub({ hw, sw, configureThrows = [] }) {
  window.__calls = [];
  window.__configured = [];
  const answer = (config) => {
    window.__calls.push({ codec: config.codec, hw: config.hardwareAcceleration || 'none' });
    const hardware = hw.includes(config.codec);
    if (config.hardwareAcceleration === 'prefer-hardware') return hardware;
    return hardware || sw.includes(config.codec);
  };
  class VideoDecoder {
    constructor() { this.state = 'unconfigured'; this.decodeQueueSize = 0; }
    static isConfigSupported(config) {
      return Promise.resolve({ supported: answer(config), config });
    }
    configure(config) {
      window.__configured.push({ codec: config.codec, hw: config.hardwareAcceleration || 'none' });
      if (config.hardwareAcceleration === 'prefer-hardware' &&
        configureThrows.includes(config.codec)) {
        throw new Error('no hardware decoder');
      }
      this.state = 'configured';
    }
    close() { this.state = 'closed'; }
  }
  window.VideoDecoder = VideoDecoder;
}

async function inPage(browser, query, decoders, body) {
  const page = await browser.newPage();
  await page.route(`${ORIGIN}/**`, (route) => {
    const url = new URL(route.request().url());
    if (SCRIPTS[url.pathname]) {
      return route.fulfill({ contentType: 'text/javascript', body: SCRIPTS[url.pathname] });
    }
    return route.fulfill({ contentType: 'text/html', body: '<!doctype html><title>t</title>' });
  });
  await page.addInitScript(stub, decoders);
  await page.goto(`${ORIGIN}/${query}`);
  try {
    return await page.evaluate(body);
  } finally {
    await page.close();
  }
}

// The probe's bits, and every isConfigSupported call it made.
function probe(browser, query, decoders) {
  return inPage(browser, query, decoders, async () => {
    const video = await import('/video.js');
    const bits = await new Promise((resolve) => video.probeCodecs(resolve));
    return { bits, calls: window.__calls };
  });
}

let failures = 0;
function check(name, ok, detail) {
  console.log(`${ok ? 'ok' : 'FAILED'}: ${name}${ok ? '' : ` (${JSON.stringify(detail)})`}`);
  if (!ok) failures += 1;
}

// No 4:4:4 string is ever asked for without 'prefer-hardware'.
function hardwareOnly444(calls) {
  return calls.every((c) => ![AV1_444, HEVC_444].includes(c.codec) || c.hw === 'prefer-hardware');
}

async function main() {
  const browser = await chromium.launch();
  try {
    const all = [AV1, VP9, H264, HEVC];
    let r = await probe(browser, '', { hw: [...all, AV1_444, HEVC_444], sw: [] });
    check('4:4:4 offered where both strings decode in hardware',
      r.bits === (B.av1 | B.vp9 | B.h264 | B.hevc | B.av1444 | B.hevc444), r);
    check('4:4:4 asked with prefer-hardware only', hardwareOnly444(r.calls), r.calls);

    r = await probe(browser, '', { hw: all, sw: [AV1_444, HEVC_444] });
    check('4:4:4 in software is not offered', r.bits === (B.av1 | B.vp9 | B.h264 | B.hevc), r);
    check('the software fallback is not asked for 4:4:4', hardwareOnly444(r.calls), r.calls);

    r = await probe(browser, '', { hw: [AV1, HEVC_444], sw: [HEVC] });
    check('4:4:4 needs the 4:2:0 decoder in hardware too', r.bits === (B.av1 | B.hevc), r);

    r = await probe(browser, '?video=software', { hw: [], sw: [...all, AV1_444, HEVC_444] });
    check('?video=software offers no 4:4:4', (r.bits & (B.av1444 | B.hevc444)) === 0, r);
    check('?video=software asks no 4:4:4', r.calls.every((c) => ![AV1_444, HEVC_444]
      .includes(c.codec)), r.calls);

    r = await probe(browser, '?video=hevc', { hw: [...all, AV1_444, HEVC_444], sw: [] });
    check('?video=hevc limits 4:4:4 to HEVC', r.bits === (B.hevc | B.hevc444), r);

    r = await probe(browser, '?video=off', { hw: [...all, AV1_444, HEVC_444], sw: [] });
    check('?video=off offers nothing', r.bits === 0, r);

    // A 4:4:4 layer whose hardware decoder will not start: unusable, never
    // configured without the preference; a 4:2:0 one falls back as before.
    const layers = await inPage(browser, '', {
      hw: [...all, HEVC_444], sw: [], configureThrows: [HEVC_444, HEVC],
    }, async () => {
      const video = await import('/video.js');
      await new Promise((resolve) => video.probeCodecs(resolve));
      const errors = [];
      const yuv444 = new video.VideoLayer(3, true, 64, 64, () => {}, (e) => errors.push(e));
      const configured444 = window.__configured.splice(0);
      const yuv420 = new video.VideoLayer(3, false, 64, 64, () => {}, (e) => errors.push(e));
      const configured420 = window.__configured.splice(0);
      return {
        unusable444: yuv444.unusable, decoder444: yuv444.decoder !== null, configured444,
        unusable420: yuv420.unusable, decoder420: yuv420.decoder !== null, configured420,
      };
    });
    check('a 4:4:4 layer is configured with prefer-hardware only',
      layers.configured444.length > 0 &&
      layers.configured444.every((c) => c.codec === HEVC_444 && c.hw === 'prefer-hardware'),
      layers);
    check('a 4:4:4 layer that cannot decode in hardware is unusable',
      layers.unusable444 && !layers.decoder444, layers);
    check('a 4:2:0 layer still falls back with no preference',
      !layers.unusable420 && layers.decoder420 &&
      layers.configured420.some((c) => c.codec === HEVC && c.hw === 'none'), layers);

    // A 4:4:4 decoder that fails three times in a row gives up, keeping its
    // preference, and says so.
    const failing = await inPage(browser, '', { hw: [...all, HEVC_444], sw: [] }, async () => {
      const video = await import('/video.js');
      await new Promise((resolve) => video.probeCodecs(resolve));
      const errors = [];
      const layer = new video.VideoLayer(3, true, 64, 64, () => {}, (e) => errors.push(e));
      for (let i = 0; i < 3; i++) layer.fail(new Error('decode error'));
      await new Promise((resolve) => setTimeout(resolve, 50));
      return {
        unusable: layer.unusable,
        errors,
        configured: window.__configured,
        preference: layer.config.hardwareAcceleration,
      };
    });
    check('a failing 4:4:4 decoder gives up, never to software',
      failing.unusable && failing.preference === 'prefer-hardware' && failing.errors.length > 0 &&
      failing.configured.every((c) => c.hw === 'prefer-hardware'), failing);
  } finally {
    await browser.close();
  }
  if (failures > 0) {
    console.error(`video-444-test: ${failures} failed`);
    process.exit(1);
  }
  console.log('video-444-test: passed');
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
