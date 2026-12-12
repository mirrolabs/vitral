// SPDX-License-Identifier: AGPL-3.0-only
// The player of the computer's sound, in the page's audio thread. It plays
// what the link side gives it (48 kHz stereo, interleaved) at the pace of
// the sound card: it waits until it holds the buffer the link side asks
// for, when it starts and each time it ran dry, and says every 10 ms how
// much it holds and up to which time of the stream, so that the link side conceals in
// time a packet that has not come (src/audio.rs). Sound held well past the
// buffer, as after a burst, is dropped down to it, crossfaded. The sound
// fades out over FADE_MS before the player runs dry and fades in when it
// plays again, so that neither edge clicks. Every half a second the page is
// told what was played, for tests: samples, rises through zero and energy.

const RATE = 48000;
// A second of sound, at most.
const CAPACITY = RATE * 2;
// Past the buffer by this much, sound is dropped down to it.
const EXCESS_MS = 40;
// Gently accelerate playback (1.5 %) when held audio sits above target by
// this margin so shrinking targets drain smoothly without hard-drop clicks.
const DRIFT_MS = 12;
const CATCHUP_RATE = 1.015;
// The length of a fade and of a crossfade: long enough to remove the click
// of a step, short enough to keep the sound around it.
const FADE_MS = 4;
const REPORT_EVERY = RATE / 100;
const STATS_EVERY = RATE / 2;

/**
 * The gain of the next sample, from the gain of the last one, when `left`
 * samples remain before the player runs dry and a fade lasts `fade` samples.
 *
 * The gain follows `left / fade` down, so it reaches zero with the last
 * sample, and rises by at most `1 / fade` a sample, so sound that comes
 * again fades in.
 */
export function nextGain(gain, left, fade) {
  return Math.min(1, left / fade, gain + 1 / fade);
}

/**
 * The sample of a crossfade from `older` to `newer`, `left` samples before
 * the crossfade of `fade` samples ends.
 */
export function crossfade(older, newer, left, fade) {
  const k = left / fade;
  return older * k + newer * (1 - k);
}

// Node.js loads this module to test the functions above, outside the audio
// thread's scope.
const Processor = globalThis.AudioWorkletProcessor || class {};

class VitralAudio extends Processor {
  constructor() {
    super();
    this.ring = new Float32Array(CAPACITY * 2);
    this.read = 0;
    this.held = 0;
    this.playing = false;
    this.ranDry = false;
    this.target = 30;
    this.silent = true;
    this.link = null;
    // Where the next sample is read, between two samples, when the sound
    // card's rate is not 48 kHz.
    this.step = RATE / sampleRate;
    this.frac = 0;
    // The end of the last sound received, in µs of the stream's time, for
    // the link side; null until sound comes.
    this.end = null;
    this.gain = 0;
    this.fade = Math.max(1, Math.round((sampleRate * FADE_MS) / 1000));
    // Where the sound dropped is read while it fades out, and for how many
    // samples more.
    this.older = 0;
    this.crossing = 0;
    this.sinceReport = 0;
    this.stats = { played: 0, sounding: 0, ups: 0, energy: 0, ranDry: 0, last: 0 };
    this.sinceStats = 0;
    this.port.onmessage = (event) => {
      this.link = event.data.link;
      this.link.onmessage = (e) => this.take(e.data);
    };
  }

  take(m) {
    if (m.reset) {
      this.read = 0;
      this.held = 0;
      this.end = null;
      this.playing = false;
      this.crossing = 0;
    }
    if (typeof m.target === 'number') this.target = m.target;
    if (typeof m.silent === 'boolean') this.silent = m.silent;
    if (m.pcm) this.push(m.pcm);
    if (typeof m.end === 'number') this.end = m.end;
  }

  push(pcm) {
    const frames = Math.min(pcm.length / 2, CAPACITY - this.held);
    let write = (this.read + this.held) % CAPACITY;
    for (let i = 0; i < frames; i++) {
      this.ring[2 * write] = pcm[2 * i];
      this.ring[2 * write + 1] = pcm[2 * i + 1];
      write = (write + 1) % CAPACITY;
    }
    this.held += frames;
  }

  heldMs() {
    return (this.held * 1000) / RATE;
  }

  // The stereo sample at `at`, interpolated `frac` of the way to the next.
  sample(at) {
    const b = (at + 1) % CAPACITY;
    const f = this.frac;
    return [
      this.ring[2 * at] * (1 - f) + this.ring[2 * b] * f,
      this.ring[2 * at + 1] * (1 - f) + this.ring[2 * b + 1] * f,
    ];
  }

  process(inputs, outputs) {
    const out = outputs[0];
    const left = out[0];
    const right = out[1] || out[0];
    if (!this.playing && this.heldMs() >= this.target) {
      this.playing = true;
      this.gain = 0;
    }
    if (this.playing && this.heldMs() > this.target + EXCESS_MS) {
      const drop = Math.floor(((this.heldMs() - this.target) * RATE) / 1000);
      // The sound dropped fades out over the sound kept. The ring still
      // holds it: writes go past what is held, a second ahead at most.
      this.older = this.read;
      this.crossing = this.fade;
      this.read = (this.read + drop) % CAPACITY;
      this.held -= drop;
    }
    const step = this.playing && this.heldMs() > this.target + DRIFT_MS
      ? this.step * CATCHUP_RATE
      : this.step;
    for (let i = 0; i < left.length; i++) {
      let l = 0;
      let r = 0;
      if (this.playing) {
        if (this.held < 2) {
          this.playing = false;
          if (!this.silent) {
            this.ranDry = true;
            this.stats.ranDry += 1;
          }
        } else {
          [l, r] = this.sample(this.read);
          if (this.crossing > 0) {
            const [ol, or] = this.sample(this.older);
            l = crossfade(ol, l, this.crossing, this.fade);
            r = crossfade(or, r, this.crossing, this.fade);
            this.crossing -= 1;
          }
          // The last sample is read between the last two frames held.
          this.gain = nextGain(this.gain, (this.held - 1) / step, this.fade);
          l *= this.gain;
          r *= this.gain;
          this.frac += step;
          const whole = Math.floor(this.frac);
          this.frac -= whole;
          this.read = (this.read + whole) % CAPACITY;
          this.older = (this.older + whole) % CAPACITY;
          this.held -= whole;
          this.stats.sounding += 1;
        }
      }
      left[i] = l;
      if (right !== left) right[i] = r;
      if (this.playing) {
        if (this.stats.last < 0 && l >= 0) this.stats.ups += 1;
        this.stats.last = l;
        this.stats.energy += l * l;
      }
    }
    this.stats.played += left.length;
    this.sinceReport += left.length;
    if (this.sinceReport >= REPORT_EVERY && this.link) {
      this.sinceReport = 0;
      const report = { held: this.heldMs(), end: this.end, playing: this.playing, ranDry: this.ranDry };
      this.link.postMessage(report);
      this.ranDry = false;
    }
    this.sinceStats += left.length;
    if (this.sinceStats >= STATS_EVERY) {
      this.sinceStats = 0;
      this.port.postMessage({ stats: { ...this.stats, rate: sampleRate, held: this.heldMs() } });
    }
    return true;
  }
}

if (globalThis.registerProcessor) registerProcessor('vitral-audio', VitralAudio);
