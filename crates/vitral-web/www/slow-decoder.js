// SPDX-License-Identifier: AGPL-3.0-only
// For tests only: `?slow-decoder=N` makes every decoder hand over at most a
// picture every N ms, holding the others back and counting them as waiting,
// as a tablet's decoder at its limit does; with `&decoder-stops=M`, it hands
// over none after M pictures, as a hardware decoder whose buffers are all
// held does (scripts/stall-test.cjs). `?late-decoder=N` makes every decoder
// hand each picture over N ms after it decoded it, none held back for another,
// as a hardware decoder that takes longer than the time between two frames
// does (scripts/video-cadence-test.cjs).
function option(name) {
  try {
    return Number(new URLSearchParams(self.location.search).get(name)) || 0;
  } catch (e) {
    return 0;
  }
}
export const SLOW_MS = option('slow-decoder');
const STOPS_AFTER = option('decoder-stops');
export const LATE_MS = option('late-decoder');

export class LateDecoder {
  constructor(init) {
    this.late = 0;
    this.closed = false;
    this.inner = new VideoDecoder({
      output: (frame) => {
        this.late += 1;
        // Timers of one delay run in the order they were set.
        setTimeout(() => {
          this.late -= 1;
          if (this.closed) frame.close();
          else init.output(frame);
        }, LATE_MS);
      },
      error: init.error,
    });
  }

  get decodeQueueSize() { return this.inner.decodeQueueSize; }

  get state() { return this.inner.state; }

  configure(config) { this.inner.configure(config); }

  reset() { this.inner.reset(); }

  decode(chunk) { this.inner.decode(chunk); }

  close() {
    this.closed = true;
    this.inner.close();
  }
}

export class SlowDecoder {
  constructor(init) {
    this.output = init.output;
    this.held = [];
    this.next = 0;
    this.timer = null;
    this.handed = 0;
    this.inner = new VideoDecoder({
      output: (frame) => {
        this.held.push(frame);
        this.pump();
      },
      error: init.error,
    });
  }

  get decodeQueueSize() { return this.inner.decodeQueueSize + this.held.length; }

  get state() { return this.inner.state; }

  configure(config) { this.inner.configure(config); }

  reset() {
    clearTimeout(this.timer);
    this.timer = null;
    for (const frame of this.held) frame.close();
    this.held = [];
    this.inner.reset();
  }

  decode(chunk) { this.inner.decode(chunk); }

  close() {
    clearTimeout(this.timer);
    for (const frame of this.held) frame.close();
    this.held = [];
    this.inner.close();
  }

  pump() {
    if (this.timer || !this.held.length) return;
    if (STOPS_AFTER && this.handed >= STOPS_AFTER) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      if (this.inner.state === 'closed' || !this.held.length) return;
      this.next = performance.now() + SLOW_MS;
      this.handed += 1;
      this.output(this.held.shift());
      this.pump();
    }, Math.max(0, this.next - performance.now()));
  }
}
