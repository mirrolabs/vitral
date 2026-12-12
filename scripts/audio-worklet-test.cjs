// SPDX-License-Identifier: AGPL-3.0-only
//
// The page's audio worklet (crates/vitral-web/www/audio-worklet.js), without
// a browser: its fades as pure functions, then its processor, run under
// Node.js with the few globals of an AudioWorkletGlobalScope it uses. The
// sound must fade out before the worklet runs dry, fade in when it plays
// again, and crossfade sound dropped past the buffer, so that no edge
// clicks: no step between two samples larger than a fade allows.
//
// Usage: node scripts/audio-worklet-test.cjs   (Node.js 22 or newer)

const path = require('path');
const { pathToFileURL } = require('url');

const WORKLET = path.resolve(__dirname, '../crates/vitral-web/www/audio-worklet.js');
const RATE = 48000;
// A fade of 4 ms at 48 kHz, in samples.
const FADE = 192;

function check(ok, what) {
  if (!ok) throw new Error(what);
}

// The largest step between two samples of `samples`.
function largestStep(samples) {
  let most = 0;
  for (let i = 1; i < samples.length; i++) most = Math.max(most, Math.abs(samples[i] - samples[i - 1]));
  return most;
}

// A processor, its link side and what it reported.
function start(Processor) {
  const processor = new Processor();
  const reports = [];
  const link = { postMessage: (m) => reports.push(m), onmessage: null };
  processor.port.onmessage({ data: { link } });
  const give = (m) => link.onmessage({ data: m });
  // Plays `ms` of output in quanta of 128 samples; returns the left channel.
  const play = (ms) => {
    const left = [];
    for (let n = 0; n < (ms * RATE) / 1000 / 128; n++) {
      const out = [new Float32Array(128), new Float32Array(128)];
      processor.process([], [out]);
      left.push(...out[0]);
    }
    return left;
  };
  return { processor, reports, give, play };
}

(async () => {
  let Processor = null;
  globalThis.sampleRate = RATE;
  globalThis.AudioWorkletProcessor = class {
    constructor() {
      this.port = { postMessage() {}, onmessage: null };
    }
  };
  globalThis.registerProcessor = (_name, processor) => {
    Processor = processor;
  };
  const { nextGain, crossfade } = await import(pathToFileURL(WORKLET).href);

  // The gain follows what is left down to zero, and rises a step at a time.
  check(nextGain(1, 1000, FADE) === 1, 'full while sound is held');
  check(nextGain(1, FADE / 2, FADE) === 0.5, 'half a fade before running dry');
  check(nextGain(0.5, 0, FADE) === 0, 'silent with the last sample');
  check(nextGain(0, 1000, 4) === 0.25, 'fades in a step at a time');
  check(crossfade(1, 0, FADE, FADE) === 1 && crossfade(1, 0, 0, FADE) === 0, 'crossfade ends');
  check(Processor, 'the worklet registers its processor');

  // Full scale, then dry: it fades in, plays, fades out, and says it ran dry.
  const dry = start(Processor);
  dry.give({ reset: true, target: 10, silent: false });
  dry.give({ pcm: new Float32Array(2 * 480).fill(1), end: 10000 });
  const played = dry.play(20);
  check(played[0] < 0.01, `fades in from ${played[0]}`);
  check(played.slice(FADE, 280).every((s) => s === 1), 'plays the sound as it is');
  check(largestStep(played) <= 1 / FADE + 1e-6, `a step of ${largestStep(played)} as it runs dry`);
  check(dry.reports.some((r) => r.ranDry), 'reports that it ran dry');
  check(dry.reports.at(-1).end === 10000, 'reports the end of the sound taken');

  // A ramp plays from a buffer of 30 ms; then a burst holds it 100 ms past
  // the buffer: the 100 ms dropped would jump by 0.48, and the crossfade
  // spreads the jump over a fade.
  const burst = start(Processor);
  burst.give({ reset: true, target: 30, silent: false });
  const frames = (RATE / 1000) * 170;
  const ramp = new Float32Array(2 * frames);
  for (let i = 0; i < frames; i++) ramp[2 * i] = ramp[2 * i + 1] = i * 1e-4;
  const at = (RATE / 1000) * 40;
  burst.give({ pcm: ramp.subarray(0, 2 * at) });
  const before = burst.play(8);
  burst.give({ pcm: ramp.subarray(2 * at) });
  const ramped = [before.at(-1), ...burst.play(10)];
  check(burst.processor.heldMs() < 30, `holds ${burst.processor.heldMs()} ms after the drop`);
  check(largestStep(ramped) < 0.48 / FADE + 1e-3, `a step of ${largestStep(ramped)} at the drop`);

  console.log('audio-worklet-test: PASS');
})().catch((e) => {
  console.log(`audio-worklet-test: FAIL: ${e.message}`);
  process.exit(1);
});
