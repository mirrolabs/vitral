// SPDX-License-Identifier: AGPL-3.0-only
//
// A crowded Wi-Fi between browsers and a sender's WebTransport port
// (scripts/lossy-udp.py), and the page address that goes through it.

const path = require('path');
const { spawn } = require('child_process');

const RELAY = path.resolve(__dirname, '..', process.env.LOSSY_UDP || 'lossy-udp.py');

// Starts the relay on `port` for the sender named in `fragment` (the part
// after `#` of the address the sender's QR code carries), with `link` as
// "MBIT,QUEUE_MS,LOSS,DELAY_MS"; returns it and the fragment that goes
// through it.
async function throughRelay(fragment, port, link) {
  const target = fragment.match(/a=[^&:]+:(\d+)/)[1];
  const relay = spawn('python3', [RELAY, String(port), target, ...link.split(',')],
    { stdio: ['ignore', 'inherit', 'inherit'] });
  await new Promise((r) => setTimeout(r, 300));
  return { relay, fragment: fragment.replace(/a=([^&:]+):\d+/, `a=127.0.0.1:${port}`) };
}

module.exports = { throughRelay };
