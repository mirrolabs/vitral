// SPDX-License-Identifier: AGPL-3.0-only
// Video layers, decoded by the browser's own decoders (WebCodecs): see
// src/video.rs. Browsers offer them only to secure pages: HTTPS, or a page
// of the computer itself (localhost).

import { asked, CODECS, CODECS_444, note, preferHardware } from './decoders.js';
import { LATE_MS, LateDecoder, SLOW_MS, SlowDecoder } from './slow-decoder.js';

// What src/video.rs asks of the decoders, from this module.
export { probeCodecs, takeNotes } from './decoders.js';

// How long a decoder that failed three times in a row waits to start again.
const RETRY_AFTER_MS = 2000;

// How many pictures a note of how long the decoder takes counts.
const PICTURES_NOTED = 600;

// Pictures handed to a decoder without one coming out, before the console is
// told the decoder seems stuck.
const STALLED_AFTER = 60;
// Frames waiting in the decoder past which it has fallen behind: what waits
// in it is dropped, and the frames that follow are skipped until a key
// frame, which the sender is asked for once, rather than pile up until the
// page stops answering. A key frame given to a decoder that had fallen
// behind was taken whatever waited, and asked for again at the next frame:
// a decoder that gave no pictures held ever more key frames, 188 in 6 s.
const MOST_QUEUED = 8;

// The decoder of one video layer. Each decoded picture is handed to
// `onPicture` as it comes out of the decoder (a VideoFrame), which draws it
// straight where it can (drawFrame), or asks for it as RGBA bytes
// (`picture`). After an error the decoder is replaced and `onError` is
// called: the next frame decoded must be a key frame.
//
// What goes wrong is written to the browser's console, prefixed "vitral:":
// decoder errors, a decoder that gives no pictures, and a first picture that
// draws all black, with the decoder's picture format.
//
// A 4:4:4 layer (`yuv444`) decodes in hardware only: where a 4:2:0 decoder
// that fails starts again with no preference, which may be the processor's,
// a 4:4:4 one that cannot be configured, or fails three times in a row,
// becomes `unusable`, and the link side links again without 4:4:4.
export class VideoLayer {
  constructor(codec, yuv444, width, height, onPicture, onError) {
    this.hardwareOnly = yuv444 && CODECS_444[codec] !== null;
    this.unusable = false;
    this.config = {
      codec: this.hardwareOnly ? CODECS_444[codec] : CODECS[codec],
      codedWidth: width,
      codedHeight: height,
      optimizeForLatency: true,
      // As the senders convert the pictures (BT.709, limited range), so a
      // stream that does not say it is turned back into the same colours
      // as the exact picture around it.
      colorSpace: { primaries: 'bt709', transfer: 'bt709', matrix: 'bt709', fullRange: false },
    };
    if (this.hardwareOnly) {
      this.config.hardwareAcceleration = 'prefer-hardware';
    } else if (asked() === 'software') {
      this.config.hardwareAcceleration = 'prefer-software';
    } else if (preferHardware[codec]) {
      this.config.hardwareAcceleration = 'prefer-hardware';
    }
    this.width = width;
    this.height = height;
    this.onPicture = onPicture;
    this.onError = onError;
    this.count = 0;
    this.shown = 0;
    this.failures = 0;
    this.closed = false;
    this.needsKey = true;
    this.showFrom = 0;
    this.warnedStalled = false;
    this.context = null;
    // When each frame was given, for how long the decoder takes.
    this.given = new Map();
    // How long the decoder took for the picture it last handed over, in ms.
    this.took = 0;
    this.timing = { pictures: 0, total: 0, longest: 0, keys: 0 };
    note('info', `vitral: video layer ${width}x${height}, ${this.config.codec}, ` +
      `${this.config.hardwareAcceleration || 'no-preference'}`);
    this.decoder = this.newDecoder();
  }

  newDecoder() {
    this.needsKey = true;
    const Decoder = SLOW_MS > 0 ? SlowDecoder : (LATE_MS > 0 ? LateDecoder : VideoDecoder);
    const decoder = new Decoder({
      output: (frame) => this.show(frame),
      error: (e) => this.fail(e),
    });
    try {
      decoder.configure(this.config);
    } catch (e) {
      if (this.hardwareOnly) {
        try { decoder.close(); } catch (_) { /* ignore */ }
        note('warn', `vitral: the ${this.config.codec} hardware decoder would not start: ${e}`);
        this.unusable = true;
        return null;
      }
      if (this.config.hardwareAcceleration) {
        delete this.config.hardwareAcceleration;
        try {
          decoder.configure(this.config);
        } catch (err) {
          try { decoder.close(); } catch (_) { /* ignore */ }
          return null;
        }
      } else {
        try { decoder.close(); } catch (_) { /* ignore */ }
        return null;
      }
    }
    return decoder;
  }

  show(frame) {
    if (this.closed) {
      frame.close();
      return;
    }
    this.failures = 0;
    if (frame.timestamp < this.showFrom) {
      // A frame given while the layer was hidden, held by the decoder:
      // older than the picture shown.
      this.shown++;
      frame.close();
      return;
    }
    if (this.shown++ === 0) {
      const v = frame.visibleRect;
      note('info', `vitral: first video picture, format ${frame.format}, ` +
        `${frame.displayWidth}x${frame.displayHeight}, coded ${frame.codedWidth}x${frame.codedHeight}` +
        (v ? `, visible ${v.x},${v.y} ${v.width}x${v.height}` : ''));
    }
    this.timed(frame.timestamp);
    this.onPicture(frame);
  }

  // Notes how long the decoder took for the frame given at `timestamp`; says
  // every PICTURES_NOTED pictures how long it takes, and how many key frames
  // came, as a slow or failing decoder shows there.
  timed(timestamp) {
    const at = this.given.get(timestamp);
    if (at === undefined) return;
    this.given.delete(timestamp);
    const took = performance.now() - at;
    this.took = took;
    const t = this.timing;
    t.pictures++;
    t.total += took;
    t.longest = Math.max(t.longest, took);
    if (t.pictures >= PICTURES_NOTED) {
      note('info', `vitral: ${this.config.codec} decoded ${t.pictures} pictures in ` +
        `${(t.total / t.pictures).toFixed(1)} ms on average, ${t.longest.toFixed(1)} ms at most, ` +
        `${t.keys} key frames, queue ${this.decoder ? this.decoder.decodeQueueSize : 0}`);
      this.timing = { pictures: 0, total: 0, longest: 0, keys: 0 };
    }
  }

  // The picture `frame` as RGBA bytes of the layer's size; closes it. This
  // copies the picture out of the GPU: only for a layer that cannot be
  // drawn straight.
  picture(frame) {
    if (!this.context) {
      const canvas = new OffscreenCanvas(this.width, this.height);
      this.context = canvas.getContext('2d', { willReadFrequently: true });
    }
    this.context.drawImage(frame, 0, 0, this.width, this.height);
    frame.close();
    const rgba = this.context.getImageData(0, 0, this.width, this.height).data;
    if (!this.checked) {
      this.checked = true;
      if (allBlack(rgba)) note('warn', 'vitral: a video picture drew all black');
    }
    return rgba;
  }

  fail(error) {
    if (this.closed) return;
    this.failures += 1;
    this.needsKey = true;
    note('warn', `vitral: the ${this.config.codec} decoder failed: ${error}`);
    if (this.decoder && this.decoder.state !== 'closed') {
      try { this.decoder.close(); } catch (_) { /* ignore */ }
    }
    if (this.hardwareOnly && this.failures > 2) {
      // No software decoder for 4:4:4: the link goes on without it.
      this.decoder = null;
      this.unusable = true;
      queueMicrotask(() => {
        if (!this.closed) this.onError(`4:4:4 given up after: ${error}`);
      });
      return;
    }
    if (this.failures > 2) {
      // Failing again and again: wait a little, start a decoder afresh
      // without asking for the GPU's, and ask for a key frame, rather than
      // leave the video on its last picture for good.
      this.decoder = null;
      setTimeout(() => {
        if (this.closed) return;
        this.failures = 0;
        delete this.config.hardwareAcceleration;
        this.decoder = this.newDecoder();
        this.onError(`starting again after: ${error}`);
      }, RETRY_AFTER_MS);
      return;
    }
    if (this.failures === 2 && this.config.hardwareAcceleration && !this.hardwareOnly) {
      delete this.config.hardwareAcceleration;
    }
    this.decoder = this.newDecoder();
    // Never call back into the caller while it is still calling us.
    queueMicrotask(() => {
      if (!this.closed) this.onError(String(error));
    });
  }

  // Drops the frames waiting in the decoder, and its pictures not handed
  // over yet: it decodes from the next key frame.
  dropQueued() {
    try {
      this.decoder.reset();
      this.decoder.configure(this.config);
    } catch (e) {
      this.fail(e);
    }
  }

  // Reconfigures the decoder for a new coded size on the same display layer;
  // the next frame must be a key frame.
  resize(width, height) {
    if (this.closed) return;
    this.config.codedWidth = width;
    this.config.codedHeight = height;
    this.needsKey = true;
    note('info', `vitral: video layer scaled to ${width}x${height} (display ${this.width}x${this.height})`);
    if (this.decoder && this.decoder.state !== 'closed') {
      this.dropQueued();
    } else {
      this.decoder = this.newDecoder();
    }
  }

  // The most frames that waited in the decoder since last asked.
  takePeak() {
    const peak = this.peak || 0;
    this.peak = this.decoder ? this.decoder.decodeQueueSize : 0;
    return peak;
  }

  // From now on, only pictures of frames given from now are handed over.
  showFromNow() {
    this.showFrom = this.count;
  }

  // Gives a frame to the decoder; returns its timestamp, which its picture
  // will carry, or -1 if it was not given.
  decode(keyframe, data) {
    if (this.closed || !this.decoder || this.decoder.state === 'closed') return -1;
    if (this.needsKey && !keyframe) return -1;
    const queued = this.decoder.decodeQueueSize;
    this.peak = Math.max(this.peak || 0, queued);
    if (queued >= MOST_QUEUED) {
      note('warn', `vitral: the ${this.config.codec} decoder fell behind ` +
        `(${queued} frames waiting): ${keyframe ? 'starting again from this key frame' :
          'waiting for a key frame'}`);
      this.dropQueued();
      if (!keyframe) {
        this.needsKey = true;
        queueMicrotask(() => {
          if (!this.closed) this.onError('fell behind');
        });
        return -1;
      }
    }
    this.needsKey = false;
    if (!this.warnedStalled && this.count - this.shown >= STALLED_AFTER) {
      this.warnedStalled = true;
      note('warn', `vitral: the ${this.config.codec} decoder gave ${this.shown} pictures ` +
        `for ${this.count} frames (state ${this.decoder.state}, queue ${this.decoder.decodeQueueSize})`);
    }
    const timestamp = this.count++;
    this.given.set(timestamp, performance.now());
    if (this.given.size > 64) this.given.delete(this.given.keys().next().value);
    if (keyframe) this.timing.keys++;
    try {
      this.decoder.decode(new EncodedVideoChunk({
        type: keyframe ? 'key' : 'delta',
        timestamp,
        data,
      }));
    } catch (e) {
      this.fail(e);
      return -1;
    }
    return timestamp;
  }

  close() {
    this.closed = true;
    if (this.decoder && this.decoder.state !== 'closed') {
      try { this.decoder.close(); } catch (_) { /* ignore */ }
    }
  }
}

// True if a sample of the picture's pixels are all black: a decoded picture
// that could not be drawn.
function allBlack(rgba) {
  const step = 4 * 97;
  for (let i = 0; i < rgba.length; i += step) {
    if (rgba[i] | rgba[i + 1] | rgba[i + 2]) return false;
  }
  return true;
}

// Puts the decoded picture `frame` in the WebGL texture `texture`, at the
// frame's size, and closes it: the picture goes from the decoder to the
// texture without leaving the GPU.
export function uploadFrame(gl, texture, frame) {
  try {
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, frame);
  } finally {
    frame.close();
  }
}

// Draws the decoded picture `frame` on a 2D canvas at (x, y), w by h, and
// closes it. Where `mask` is not null ([layer, tile, columns, rows, bits]),
// only in the tiles whose bit is set, the least significant bit of each
// byte first.
export function paintFrame(context, x, y, w, h, frame, mask) {
  try {
    if (!mask) {
      context.drawImage(frame, x, y, w, h);
      return;
    }
    const [, tile, columns, rows, bits] = mask;
    const clip = new Path2D();
    for (let i = 0; i < columns * rows; i++) {
      if (bits[i >> 3] & (1 << (i & 7))) {
        const tx = (i % columns) * tile;
        const ty = Math.floor(i / columns) * tile;
        clip.rect(x + tx, y + ty, Math.min(tile, w - tx), Math.min(tile, h - ty));
      }
    }
    context.save();
    context.clip(clip);
    context.drawImage(frame, x, y, w, h);
    context.restore();
  } finally {
    frame.close();
  }
}
