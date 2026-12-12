// SPDX-License-Identifier: AGPL-3.0-only
//
// A TCP relay between a page and a sender that serves it, as a slow or
// uneven link: what the sender sends is held for `jitter` ms at the start
// of each second, as Wi-Fi does, and goes at `mbit` Mbit/s at most. Both
// can be changed while the relay runs; 0 turns each off. What the page
// sends goes at once.

const net = require('net');

// Relays connections to port `listen` to port `target` of this computer.
// Returns the server, and `link`, whose `jitter` and `mbit` say how.
function slowTcp(listen, target, link = { jitter: 0, mbit: 0 }) {
  const started = Date.now();
  const server = net.createServer((client) => {
    const sender = net.connect(target, '127.0.0.1');
    // Each piece goes as it is written: held for the answer to the piece
    // before (Nagle's algorithm), frames reached the page two at a time.
    client.setNoDelay(true);
    sender.setNoDelay(true);
    const queue = [];
    let free = 0;
    let timer = null;
    let closed = false;
    const pump = () => {
      timer = null;
      while (queue.length) {
        const now = Date.now();
        const held = link.jitter - ((now - started) % 1000);
        const wait = Math.max(held, free - now);
        if (wait > 0) {
          timer = setTimeout(pump, wait);
          return;
        }
        const chunk = queue.shift();
        if (link.mbit) free = Math.max(now, free) + (chunk.length * 8) / (link.mbit * 1000);
        client.write(chunk);
      }
      // What the sender sent before it closed has all gone.
      if (closed) client.end();
    };
    sender.on('data', (chunk) => {
      // In pieces a slow link sends one at a time.
      for (let at = 0; at < chunk.length; at += 1400) queue.push(chunk.subarray(at, at + 1400));
      if (!timer) pump();
    });
    client.on('data', (chunk) => sender.write(chunk));
    sender.on('close', () => {
      closed = true;
      if (!timer) pump();
    });
    const end = () => { client.destroy(); sender.destroy(); clearTimeout(timer); };
    client.on('close', end);
    client.on('error', end);
    sender.on('error', end);
  }).listen(listen, '127.0.0.1');
  return { server, link };
}

module.exports = { slowTcp };
