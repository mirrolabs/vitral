#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""TCP relay that imitates a slow link: limited bandwidth and added delay.

Usage: scripts/slow-link.py LISTEN_PORT TARGET_PORT MBIT_PER_S ONE_WAY_DELAY_MS

Traffic from the sender to the receiver is limited to MBIT_PER_S; both
directions are delayed by ONE_WAY_DELAY_MS. Serves one connection, then exits.
"""
import socket
import sys
import threading
import time
import collections

listen_port, target_port = int(sys.argv[1]), int(sys.argv[2])
rate = float(sys.argv[3]) * 1e6 / 8  # bytes per second
delay = float(sys.argv[4]) / 1000


def pump(src, dst, limited):
    queue = collections.deque()
    cond = threading.Condition()
    done = [False]

    def reader():
        link_free = time.monotonic()
        while True:
            try:
                data = src.recv(65536)
            except OSError:
                data = b""
            now = time.monotonic()
            with cond:
                if not data:
                    done[0] = True
                    cond.notify()
                    return
                # Serialise on the link at `rate`, then add the propagation delay.
                start = max(now, link_free)
                link_free = start + (len(data) / rate if limited else 0)
                queue.append((link_free + delay, data))
                cond.notify()

    threading.Thread(target=reader, daemon=True).start()
    while True:
        with cond:
            while not queue and not done[0]:
                cond.wait()
            if not queue and done[0]:
                try:
                    dst.shutdown(socket.SHUT_WR)
                except OSError:
                    pass
                return
            due, data = queue.popleft()
        wait = due - time.monotonic()
        if wait > 0:
            time.sleep(wait)
        try:
            dst.sendall(data)
        except OSError:
            return


server = socket.socket()
server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
server.bind(("127.0.0.1", listen_port))
server.listen(1)
client, _ = server.accept()
upstream = socket.create_connection(("127.0.0.1", target_port))
for s in (client, upstream):
    s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
a = threading.Thread(target=pump, args=(client, upstream, True))
b = threading.Thread(target=pump, args=(upstream, client, False))
a.start()
b.start()
a.join()
b.join()
