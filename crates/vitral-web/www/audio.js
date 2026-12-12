// SPDX-License-Identifier: AGPL-3.0-only
// The computer's sound on the link side (a worker, or the page): decoded by
// the browser's own Opus decoder (WebCodecs) and handed to the page's
// AudioWorklet (audio-worklet.js), which plays it: see src/audio.rs, which
// decides what to decode and when to conceal. Nothing here touches the
// page: it talks to the sound button (sound.js) through a MessagePort.

// The port to the page's sound button, and the one to its worklet, once
// the user started the sound there.
let page = null;
let worklet = null;
let player = null;
// Where the sound is, as last told: the button is told again when it asks.
let owner = null;
// The sound given to the decoder that the worklet has not taken yet counts
// as held, up to this much, in ms: a skew of the decoder's timestamps can
// then delay a concealment by this much at most.
const IN_FLIGHT_MOST_MS = 30;

// Whether this browser decodes Opus, at 48 kHz in stereo.
export function probeAudio(callback) {
  if (typeof AudioDecoder === 'undefined') {
    callback(false);
    return;
  }
  AudioDecoder.isConfigSupported({ codec: 'opus', sampleRate: 48000, numberOfChannels: 2 })
    .then((r) => callback(r.supported === true), () => callback(false));
}

// The port to the sound button; `onWant(play)` sends the sender what its
// user asked for.
export function setSoundPort(port, onWant) {
  page = port;
  page.onmessage = (event) => {
    const m = event.data;
    if (m.worklet) {
      worklet = m.worklet;
      worklet.onmessage = (e) => player?.heard(e.data);
      player?.attach();
    }
    if (typeof m.want === 'boolean') onWant(m.want);
  };
  if (owner) page.postMessage(owner);
}

// Where the sound is: state (0 elsewhere, 1 here, 2 here muted, 3 never
// here) and the name of the device it is on.
export function soundOwner(state, name) {
  owner = { owner: state, name };
  page?.postMessage(owner);
}

// The decoder of one stream, and what it hands the worklet.
export class Player {
  constructor(channels, onHeard) {
    this.channels = channels;
    this.onHeard = onHeard;
    this.toc = 0xf4;
    this.timestamp = 0;
    this.closed = false;
    this.lastOpen = 0;
    this.decoder = null;
    this.openDecoder();
    player?.close();
    player = this;
    this.attach();
  }

  openDecoder() {
    this.lastOpen = performance.now();
    this.decoder = new AudioDecoder({
      output: (data) => this.output(data),
      error: (e) => {
        console.warn(`vitral: audio decoder: ${e}`);
        this.decoder = null;
      },
    });
    this.decoder.configure({ codec: 'opus', sampleRate: 48000, numberOfChannels: this.channels });
  }

  // A worklet that came after the stream started starts afresh.
  attach() {
    worklet?.postMessage({ reset: true, target: this.lastTarget || 30, silent: false });
  }

  decode(data) {
    if (data.length > 0) this.toc = data[0];
    this.give(data);
  }

  // A packet of the TOC byte alone, whose frame is empty: the decoder
  // conceals the frame (RFC 6716, section 4.4).
  conceal() {
    this.give(new Uint8Array([this.toc & 0xfc]));
  }

  give(data) {
    if (this.closed) return;
    if ((!this.decoder || this.decoder.state === 'closed') && performance.now() - this.lastOpen >= 1000) {
      try {
        this.openDecoder();
      } catch (e) {
        console.warn(`vitral: audio decoder: ${e}`);
        return;
      }
    }
    if (!this.decoder || this.decoder.state !== 'configured') return;
    try {
      this.decoder.decode(new EncodedAudioChunk({ type: 'key', timestamp: this.timestamp, data }));
    } catch (e) {
      console.warn(`vitral: audio decoder: ${e}`);
    }
    this.timestamp += 10000;
  }

  output(data) {
    try {
      if (!worklet || this.closed) return;
      const frames = data.numberOfFrames;
      const planes = [];
      for (let c = 0; c < this.channels; c++) {
        const plane = new Float32Array(frames);
        data.copyTo(plane, { planeIndex: c, format: 'f32-planar' });
        planes.push(plane);
      }
      // Interleaved stereo, the second channel the first's for mono.
      const pcm = new Float32Array(frames * 2);
      for (let i = 0; i < frames; i++) {
        pcm[2 * i] = planes[0][i];
        pcm[2 * i + 1] = planes[planes.length - 1][i];
      }
      worklet.postMessage({ pcm, end: data.timestamp + data.duration }, [pcm.buffer]);
    } finally {
      data.close();
    }
  }

  target(ms, silent) {
    this.lastTarget = ms;
    worklet?.postMessage({ target: ms, silent });
  }

  // The worklet said what it holds. Sound given to the decoder up to
  // `this.timestamp` but not yet received by the worklet, which has sound up to
  // `report.end`, is on its way and will play: it counts as held.
  heard(report) {
    if (this.closed) return;
    const ahead = typeof report.end === 'number' ? (this.timestamp - report.end) / 1000 : 0;
    const inFlight = Math.min(Math.max(ahead, 0), IN_FLIGHT_MOST_MS);
    this.onHeard(report.held + inFlight, report.playing, report.ranDry);
  }

  close() {
    this.closed = true;
    if (player === this) {
      player = null;
      worklet?.postMessage({ reset: true, target: 30, silent: true });
    }
    try {
      this.decoder?.close();
    } catch (e) {
      // Closed already.
    }
  }
}
