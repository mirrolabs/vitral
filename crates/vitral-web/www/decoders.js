// SPDX-License-Identifier: AGPL-3.0-only
// What the browser's video decoders (WebCodecs) offer, for video.js: the
// codec string of each protocol codec, which of them this browser decodes
// and how (probeCodecs), the page's `?video=` option, and the notes the
// decoders leave for the sender's log (takeNotes).

// The codec of each protocol codec number (0 AV1, 1 VP9, 2 H.264, 3 HEVC),
// at a level that covers 4K: AV1 Main 5.1, VP9 profile 0 level 5.1, H.264
// High 5.1, HEVC Main 5.1. 8 bits per sample.
export const CODECS = ['av01.0.13M.08', 'vp09.00.51.08', 'avc1.640033', 'hvc1.1.6.L153.B0'];
export const preferHardware = CODECS.map(() => false);
// The same in 4:4:4, which keeps coloured text sharp under the video, for
// AV1 (High profile, 4:4:4, BT.709 limited range) and HEVC (Range
// Extensions, Main 4:4:4): see docs/video-444.md. Offered, as bit 8 + n,
// only where the browser decodes both it and the codec's 4:2:0 string in
// hardware: never through a software decoder.
export const CODECS_444 = ['av01.1.13M.08.0.000.01.01.01.0', null, null, 'hvc1.4.10.L153.9E.08'];

// `?video=h264` (or av1, vp9, hevc) in the page's address offers the sender
// only that codec, `?video=off` none, and `?video=software` decodes with the
// processor: for a device whose decoder draws wrongly. A worker is given the
// page's options in its own address.
const ASKED = ['av1', 'vp9', 'h264', 'hevc'];
export function asked() {
  try {
    return new URLSearchParams(self.location.search).get('video');
  } catch (e) {
    return null;
  }
}
function askedCodecs() {
  const choice = asked();
  if (choice === 'off') return 0;
  const n = ASKED.indexOf(choice);
  return n < 0 ? ~0 : 1 << n;
}

// Calls `callback` with the codecs this browser decodes, among those asked
// for: bit n set for protocol codec n, and bit 8 + n where it decodes the
// codec in 4:4:4 in hardware.
export function probeCodecs(callback) {
  if (typeof VideoDecoder === 'undefined' || typeof OffscreenCanvas === 'undefined') {
    callback(0);
    return;
  }
  // Decoding with the processor, as asked: only the codecs it decodes.
  const software = (codec) => VideoDecoder.isConfigSupported({
    codec,
    optimizeForLatency: true,
    hardwareAcceleration: 'prefer-software',
  }).then((r) => r.supported === true, () => false);
  const checks = CODECS.map((codec, n) => (asked() === 'software' ? software(codec) :
    VideoDecoder.isConfigSupported({
      codec,
      optimizeForLatency: true,
      hardwareAcceleration: 'prefer-hardware',
    })
      .then((r) => {
        if (r.supported === true) {
          preferHardware[n] = true;
          return true;
        }
        return false;
      }, () => false)
      .then((ok) => ok || VideoDecoder.isConfigSupported({ codec, optimizeForLatency: true })
        .then((r) => {
          preferHardware[n] = false;
          return r.supported === true;
        }, () => false))));
  Promise.all(checks).then((supported) => {
    const bits = supported.reduce((all, ok, n) => (ok ? all | (1 << n) : all), 0) &
      askedCodecs();
    const said = ASKED.map((name, n) =>
      `${name} ${!supported[n] ? 'no' : preferHardware[n] ? 'hardware' : 'yes'}`).join(', ');
    probe444(bits).then((bits444) => {
      const said444 = CODECS_444.map((codec, n) => (codec ?
        `, ${ASKED[n]} 4:4:4 ${bits444 & (1 << (8 + n)) ? 'hardware' : 'no'}` : '')).join('');
      note('info', `vitral: decoders: ${said}${said444}${asked() ? ` (asked: ${asked()})` : ''}`);
      callback(bits | bits444);
    });
  });
}

// The 4:4:4 bits (8 + n) of the codecs among `bits` whose 4:2:0 decoder is a
// hardware one and whose 4:4:4 string the browser says it decodes with
// 'prefer-hardware'. The fallback with no preference, which accepts the
// processor, is never asked for 4:4:4, nor is `?video=software`.
function probe444(bits) {
  if (asked() === 'software') return Promise.resolve(0);
  const checks = CODECS_444.map((codec, n) => {
    if (!codec || !(bits & (1 << n)) || !preferHardware[n]) return Promise.resolve(false);
    return VideoDecoder.isConfigSupported({
      codec,
      optimizeForLatency: true,
      hardwareAcceleration: 'prefer-hardware',
    }).then((r) => r.supported === true, () => false);
  });
  return Promise.all(checks)
    .then((ok) => ok.reduce((all, yes, n) => (yes ? all | (1 << (8 + n)) : all), 0));
}

// What the decoders say, for the sender's log as well as the console: the
// page sends these notes as reports (`takeNotes`), so that a device whose
// console nobody sees still says what its decoder does.
const notes = [];
export function note(level, text) {
  console[level](text);
  if (notes.length < 32) notes.push(text);
}
export function takeNotes() {
  return notes.splice(0);
}
