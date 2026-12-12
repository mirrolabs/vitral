// SPDX-License-Identifier: AGPL-3.0-only
// The link to a sender over WebTransport (docs/browser-link.md): see
// src/socket.rs. The sender's certificate is accepted because the page names
// it by its fingerprint. One bidirectional stream carries the secure link as
// TCP does: the 8-byte preamble, then records, each preceded by its length
// (u16, little-endian). The sender may open one unidirectional stream to the
// page, the audio lane (specification, section 5.18.1), whose bytes are
// handed over as they come, to be cut into records and opened in Rust.

// How long a session may take to open before a second attempt starts
// beside it; whichever opens first is used. The first attempt is kept
// because what stalls it (packets lost while Wi-Fi dozed, the browser's
// local-network prompt) often does not affect the second. A listening
// sender answers on a local network in well under a second. Only the first
// link after one that opened, or after the device wakes (resetAttempts), has
// a second attempt: after a link that failed, a link has one.
const READY_MS = 1200;
// The page does not give up a session that has not opened: the browser
// settles each itself, within 4 s of sending it. Chrome holds the sessions
// of a page before sending them, longer for each session of that page that
// failed in the last five minutes: 10 ms doubled for each, up to a minute
// and a half (docs/browser-link.md). A session given up while held was
// never sent, and the next waits behind it: a page that gives up its
// sessions sooner than Chrome holds them never reaches the computer again,
// while a new tab, with no failures, does at once. This wait only ends a
// session the browser never settles.
const OPEN_MOST_MS = 120000;
// True after a link that failed: the next has one attempt.
let failing = false;
// The same for a USB link tried before the network: a connected cable
// answers within milliseconds, so one that does not is taken as unplugged.
// It gets one attempt, and does not count as a link that failed. The page
// takes the cable later if it answers then (src/link/route.rs).
const QUICK_READY_MS = 600;
// Handles a rejection that needs nothing done: the promises given it reject
// when a session or a stream closes or fails, which is noted and acted on
// elsewhere (note, finish, the `ready` handlers). Without a handler, the
// browser would report each as unhandled.
const ignoreClosing = () => {};
// How long the records of the link's stream are handled before the worker
// lets its other tasks run: the audio lane's packets, the decoder's sound
// and the timer that conceals a packet that has not come wait behind them.
// A record that completes a frame of a scroll can take tens of ms on its own.
const RECORDS_FOR_MS = 4;
// A channel whose messages are tasks: a turn of it lets the tasks already
// queued run first, without the 4 ms that browsers add to nested timers.
let turns = null;
function nextTurn() {
  if (!turns) {
    turns = { channel: new MessageChannel(), waiting: [] };
    turns.channel.port1.onmessage = () => turns.waiting.shift()?.();
  }
  return new Promise((resolve) => {
    turns.waiting.push(resolve);
    turns.channel.port2.postMessage(0);
  });
}

export class StreamLink {
  // `hashes`: SHA-256 fingerprints of the certificates the sender may
  // present; `quick`, a USB link with other ways after it; `held`, a link
  // opened beside one that went silent (src/standby.rs), which calls
  // `onOpen` once its session opens and opens its stream only after
  // `proceed`, then calls `onOpen` again. `onRecord` gets the preamble
  // first, then each record, as views valid only during the call; `onLane`,
  // the bytes of the audio lane.
  // `onDatagram` receives unreliable WebTransport datagrams (e.g. cursor moves).
  constructor(url, hashes, quick, held, onOpen, onRecord, onLane, onDatagram, onClose) {
    this.quick = quick;
    this.held = held;
    // Ends the wait of a held link, once the page takes or closes it.
    this.release = null;
    this.onOpen = onOpen;
    this.onRecord = onRecord;
    this.onLane = onLane;
    this.onDatagram = onDatagram;
    this.onClose = onClose;
    this.stream = null;
    this.writer = null;
    this.sentPreamble = false;
    // Outgoing records queued for serialized, microtask-coalesced writes so
    // bursts (Ack + Reports/Checks) never overlap on the WritableStream writer.
    this.outQueue = [];
    this.flushing = false;
    // Chunks read from the link, when the last was, unframed bytes waiting
    // for the next chunk, and outgoing write progress.
    this.chunks = 0;
    this.lastRead = 0;
    this.pendingBytes = 0;
    this.writesPending = 0;
    this.writesQueued = 0;
    this.writeBatches = 0;
    this.closed = false;
    // The sessions being tried until one opens (open), and what gives them up.
    this.tries = [];
    this.giveUp = null;
    // The sessions started for this link, and whether one opened.
    this.sessions = 0;
    this.opened = false;
    // Why the link failed, as the browser said it, for the page's steps
    // (src/link/route.rs): the first error, or the wait that ran out.
    this.error = '';
    this.run(url, hashes).catch((e) => { this.note(e); this.finish(); });
  }

  // Keeps the first error the browser gave, by its name and message.
  note(e) {
    if (this.error || e === undefined || e === null) return;
    const name = e.name || 'Error';
    const source = e.source ? ` (${e.source})` : '';
    this.error = `${name}${source}: ${e.message || String(e)}`;
  }

  // Why the link failed, if the browser said.
  why() {
    return this.error;
  }

  // The sessions of this link that did not open: each failed, or was
  // closed before it opened, which Chrome counts as a failure if it had
  // sent it (OPEN_MOST_MS).
  failedSessions() {
    return this.sessions - (this.opened ? 1 : 0);
  }

  async run(url, hashes) {
    const transport = await this.open(url, hashes);
    if (!transport || this.closed) {
      try { transport?.close(); } catch (e) { /* already closed */ }
      this.finish();
      return;
    }
    this.transport = transport;
    this.opened = true;
    transport.closed.catch((e) => this.note(e)).finally(() => this.finish());
    if (!this.quick) failing = false;
    if (this.held) {
      // No stream yet, so that the sender starts no link for a session
      // the page closes: the page takes the link (proceed) or closes it.
      this.onOpen();
      if (this.held && !this.closed) await new Promise((resolve) => { this.release = resolve; });
      if (this.closed) return;
    }
    const stream = await transport.createBidirectionalStream();
    this.stream = stream;
    this.writer = stream.writable.getWriter();
    this.onOpen();
    this.lanes().catch(ignoreClosing);
    this.datagrams().catch(ignoreClosing);
    await this.read(stream.readable.getReader());
    this.finish();
  }

  // The first session to open to `url`, or null if none opens: one try,
  // then, unless quick or after a link that failed, a second beside it once
  // the first has not opened after READY_MS, or has failed. The other is
  // closed.
  open(url, hashes) {
    const options = {
      serverCertificateHashes: hashes.map((value) => ({ algorithm: 'sha-256', value })),
    };
    const most = this.quick || failing ? 1 : 2;
    const wait = this.quick ? QUICK_READY_MS : OPEN_MOST_MS;
    return new Promise((resolve) => {
      let done = false;
      let failed = 0;
      let second;
      const settle = (winner) => {
        if (done) return;
        done = true;
        if (!winner && !this.quick) failing = true;
        clearTimeout(second);
        clearTimeout(late);
        for (const other of this.tries) {
          if (other !== winner) {
            try { other.close(); } catch (e) { /* already closed */ }
          }
        }
        this.tries = [];
        resolve(winner);
      };
      const lost = () => {
        failed += 1;
        if (failed < this.tries.length) return;
        if (this.tries.length < most) start();
        else settle(null);
      };
      const start = () => {
        clearTimeout(second);
        if (done || this.closed) {
          settle(null);
          return;
        }
        let transport;
        try {
          transport = new WebTransport(url, options);
        } catch (e) {
          this.note(e);
          settle(null);
          return;
        }
        this.tries.push(transport);
        this.sessions += 1;
        transport.closed.catch(ignoreClosing);
        transport.ready.then(() => {
          if (done) {
            try { transport.close(); } catch (e) { /* already closed */ }
          } else {
            settle(transport);
          }
        }, (e) => {
          this.note(e);
          lost();
        });
      };
      const late = setTimeout(() => {
        this.note({ name: 'timeout', message: `no session opened within ${wait} ms` });
        settle(null);
      }, wait);
      this.giveUp = () => settle(null);
      start();
      if (most > 1) second = setTimeout(start, READY_MS);
    });
  }

  // The audio lane: the first stream the sender opens to the page. A sender
  // opens no other; one that does is not listened to.
  async lanes() {
    const streams = this.transport.incomingUnidirectionalStreams.getReader();
    let first = true;
    for (;;) {
      const { value, done } = await streams.read();
      if (done || this.closed) return;
      if (!first) {
        value.cancel().catch(ignoreClosing);
        continue;
      }
      first = false;
      this.readLane(value.getReader()).catch(ignoreClosing);
    }
  }

  async readLane(reader) {
    for (;;) {
      const { value, done } = await reader.read();
      if (done || this.closed) return;
      this.onLane(value);
    }
  }

  // Unreliable datagrams (cursor moves): arrive independently of stream loss.
  async datagrams() {
    const readable = this.transport.datagrams?.readable;
    if (!readable || !this.onDatagram) return;
    const reader = readable.getReader();
    for (;;) {
      const { value, done } = await reader.read();
      if (done || this.closed) return;
      this.onDatagram(value);
    }
  }

  // Splits the stream into the preamble and records. Bytes left over from
  // one chunk are joined to the next.
  async read(reader) {
    let pending = new Uint8Array(0);
    let preamble = true;
    let since = performance.now();
    for (;;) {
      const { value, done } = await reader.read();
      if (done) return;
      this.chunks += 1;
      this.lastRead = performance.now();
      let data = value;
      if (pending.length) {
        data = new Uint8Array(pending.length + value.length);
        data.set(pending);
        data.set(value, pending.length);
      }
      let at = 0;
      for (;;) {
        if (preamble) {
          if (data.length - at < 8) break;
          this.onRecord(data.subarray(at, at + 8));
          at += 8;
          preamble = false;
          continue;
        }
        if (data.length - at < 2) break;
        const length = data[at] | (data[at + 1] << 8);
        if (data.length - at < 2 + length) break;
        this.onRecord(data.subarray(at + 2, at + 2 + length));
        at += 2 + length;
        if (performance.now() - since > RECORDS_FOR_MS) {
          await nextTurn();
          if (this.closed) return;
          since = performance.now();
        }
      }
      pending = data.slice(at);
      this.pendingBytes = pending.length;
    }
  }

  // The chunks read from the link, when the last was, unframed bytes
  // waiting for the next chunk, writes still in flight, total records queued,
  // and completed writer.write() batches.
  reads() {
    return [
      this.chunks,
      this.lastRead,
      this.pendingBytes,
      this.writesPending,
      this.writesQueued,
      this.writeBatches,
    ];
  }

  // The first call sends the preamble as it is; later ones, records.
  // Writes are coalesced per microtask turn and serialized against
  // `writer.ready` so back-to-back Ack/Report bursts go in one QUIC write
  // instead of overlapping on the WebTransport WritableStream.
  send(record) {
    if (!this.writer || this.closed) return false;
    let bytes;
    if (this.sentPreamble) {
      bytes = new Uint8Array(2 + record.length);
      bytes[0] = record.length & 0xff;
      bytes[1] = record.length >> 8;
      bytes.set(record, 2);
    } else {
      bytes = record.slice();
      this.sentPreamble = true;
    }
    this.outQueue.push(bytes);
    this.writesPending += 1;
    this.writesQueued += 1;
    if (!this.flushing) {
      this.flushing = true;
      queueMicrotask(() => this.flushWrites());
    }
    return true;
  }

  async flushWrites() {
    try {
      while (!this.closed && this.writer && this.outQueue.length > 0) {
        const batch = this.outQueue;
        this.outQueue = [];
        let data;
        if (batch.length === 1) {
          data = batch[0];
        } else {
          let total = 0;
          for (const chunk of batch) total += chunk.length;
          data = new Uint8Array(total);
          let offset = 0;
          for (const chunk of batch) {
            data.set(chunk, offset);
            offset += chunk.length;
          }
        }
        try {
          await this.writer.ready;
          if (this.closed) return;
          await this.writer.write(data);
          this.writeBatches += 1;
        } catch (e) {
          this.note(e);
          this.finish();
          return;
        } finally {
          this.writesPending -= batch.length;
        }
      }
    } finally {
      this.flushing = false;
      if (!this.closed && this.writer && this.outQueue.length > 0) {
        this.flushing = true;
        queueMicrotask(() => this.flushWrites());
      }
    }
  }

  close() {
    try { this.transport?.close(); } catch (e) { /* already closed */ }
    this.finish();
  }

  // Takes a held link: its stream opens at once if its session is open,
  // else as soon as it opens.
  proceed() {
    this.held = false;
    this.release?.();
  }

  finish() {
    if (this.closed) return;
    this.closed = true;
    this.giveUp?.();
    this.release?.();
    try { this.transport?.close(); } catch (e) { /* already closed */ }
    // Never call back into the caller while it is still calling us.
    queueMicrotask(() => this.onClose());
  }
}

// Whether a WebTransport session to `url` opens within `ms`, told once to
// `answer`: a way to the sender tried while linked another way, as a USB
// link while linked through the network (docs/usb.md). The session is
// closed as soon as it opens, before any stream, so the sender starts no
// link for it.
export function probe(url, hashes, ms, answer) {
  let told = false;
  const tell = (yes) => {
    if (told) return;
    told = true;
    answer(yes);
  };
  let transport;
  try {
    transport = new WebTransport(url, {
      serverCertificateHashes: hashes.map((value) => ({ algorithm: 'sha-256', value })),
    });
  } catch (e) {
    tell(false);
    return;
  }
  const close = () => {
    try { transport.close(); } catch (e) { /* already closed */ }
  };
  const late = setTimeout(() => {
    tell(false);
    close();
  }, ms);
  transport.closed.catch(ignoreClosing);
  transport.ready.then(
    () => {
      clearTimeout(late);
      tell(true);
      close();
    },
    () => {
      clearTimeout(late);
      tell(false);
    },
  );
}

// True where the browser offers WebTransport (secure pages only).
export function hasWebTransport() {
  return typeof WebTransport !== 'undefined';
}

// After the device wakes or the network comes back, the next link has a
// second attempt again.
export function resetAttempts() {
  failing = false;
}
