#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""UDP relay that imitates a crowded Wi-Fi, for WebTransport (QUIC) links.

Usage: scripts/lossy-udp.py LISTEN_PORT TARGET_PORT [MBIT_PER_S] [QUEUE_MS]
                            [LOSS] [ONE_WAY_DELAY_MS]

Datagrams from the sender (TARGET_PORT) to the receivers are sent at
MBIT_PER_S (default 40), shared by all of them as an access point's air is,
through a queue that holds QUEUE_MS (default 30) of
them: one that arrives to a full queue is dropped, as a Wi-Fi access point's
buffer drops a burst. Each is also lost at random with probability LOSS
(default 0.005). Both directions are delayed by ONE_WAY_DELAY_MS (default 3).
The receiver's datagrams pass at once, delayed only. SIGUSR1 drops every
datagram both ways until SIGUSR2, as a phone's Wi-Fi that dozes or loses its
access point for a moment. On SIGTERM or SIGINT it prints what it carried
and dropped, one line, and exits.
"""
import asyncio
import random
import signal
import sys

listen_port, target_port = int(sys.argv[1]), int(sys.argv[2])
rate = float(sys.argv[3] if len(sys.argv) > 3 else 40) * 1e6 / 8  # bytes/s
queue = float(sys.argv[4] if len(sys.argv) > 4 else 30) / 1000
loss = float(sys.argv[5] if len(sys.argv) > 5 else 0.005)
delay = float(sys.argv[6] if len(sys.argv) > 6 else 3) / 1000

stats = {"up": 0, "sent": 0, "bytes": 0, "full": 0, "lost": 0, "cut": 0, "longest_ms": 0.0}
# True while every datagram is dropped, from SIGUSR1 until SIGUSR2.
cut = False


def set_cut(value):
    """Drops every datagram both ways from now on if `value`, else none."""
    global cut
    cut = value


class Downstream(asyncio.DatagramProtocol):
    """The sender's side: what it sends goes to the receiver, shaped."""

    def __init__(self, relay, client):
        self.relay, self.client = relay, client

    def connection_made(self, transport):
        self.transport = transport

    def datagram_received(self, data, _addr):
        if cut:
            stats["cut"] += 1
            return
        loop = asyncio.get_running_loop()
        now = loop.time()
        start = max(now, self.relay.free_at)
        if start - now > queue:
            stats["full"] += 1
            return
        self.relay.free_at = start + len(data) / rate
        stats["longest_ms"] = max(stats["longest_ms"], (start - now) * 1000)
        if random.random() < loss:
            stats["lost"] += 1
            return
        stats["sent"] += 1
        stats["bytes"] += len(data)
        loop.call_at(self.relay.free_at + delay, self.relay.transport.sendto, data, self.client)


class Relay(asyncio.DatagramProtocol):
    """The receiver's side: one way to the sender for each receiver."""

    def __init__(self):
        self.ways = {}
        self.free_at = 0.0  # when the shared air is free again

    def connection_made(self, transport):
        self.transport = transport

    def datagram_received(self, data, addr):
        if cut:
            stats["cut"] += 1
            return
        stats["up"] += 1
        loop = asyncio.get_running_loop()
        # One way for each receiver, made once: datagrams that arrive while
        # it is made wait for it, so that the sender sees one address only.
        way = self.ways.get(addr)
        if way is None:
            way = self.ways[addr] = loop.create_task(loop.create_datagram_endpoint(
                lambda: Downstream(self, addr), remote_addr=("127.0.0.1", target_port)))
        loop.create_task(self.forward(way, data))

    @staticmethod
    async def forward(way, data):
        transport, _ = await asyncio.shield(way)
        asyncio.get_running_loop().call_later(delay, transport.sendto, data)


async def main():
    loop = asyncio.get_running_loop()
    await loop.create_datagram_endpoint(Relay, local_addr=("127.0.0.1", listen_port))
    done = asyncio.Event()
    for sig in (signal.SIGTERM, signal.SIGINT):
        loop.add_signal_handler(sig, done.set)
    loop.add_signal_handler(signal.SIGUSR1, set_cut, True)
    loop.add_signal_handler(signal.SIGUSR2, set_cut, False)
    await done.wait()
    print(
        f"lossy-udp: {stats['up']} datagrams from the receiver; {stats['sent']} datagrams ({stats['bytes'] / 1e6:.1f} MB) to the receiver, "
        f"{stats['full']} dropped by the full queue, {stats['lost']} lost at random, "
        f"{stats['cut']} while cut; "
        f"the longest wait in the queue {stats['longest_ms']:.0f} ms",
        flush=True,
    )


asyncio.run(main())
