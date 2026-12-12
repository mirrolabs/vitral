#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""A terminal program that answers clicks, for scripts/focus-test.cjs.

Run in a terminal (foot): it asks for the terminal's mouse reports and, on
each press of the left button, draws a block of ROWS by COLUMNS cells from
the cell clicked, down and to the right, as a menu that opens there; its
colour alternates between two, so that each click changes all of it.

Usage: scripts/lab/menu.py [ROWS] [COLUMNS]
"""
import os
import re
import sys
import termios
import tty

ROWS = int(sys.argv[1]) if len(sys.argv) > 1 else 12
COLUMNS = int(sys.argv[2]) if len(sys.argv) > 2 else 24
COLOURS = (41, 44)  # red, blue backgrounds

fd = sys.stdin.fileno()
saved = termios.tcgetattr(fd)
tty.setraw(fd)
out = sys.stdout
# Hide the cursor, clear, and report presses in SGR form.
out.write("\x1b[?25l\x1b[2J\x1b[?1000h\x1b[?1006h")
out.flush()
pending = b""
clicks = 0
try:
    while True:
        data = os.read(fd, 256)
        if not data or b"\x03" in data:
            break
        pending += data
        while True:
            m = re.search(rb"\x1b\[<(\d+);(\d+);(\d+)([Mm])", pending)
            if not m:
                pending = pending[-32:]
                break
            pending = pending[m.end():]
            button, x, y, kind = int(m[1]), int(m[2]), int(m[3]), m[4]
            if kind != b"M" or button != 0:
                continue
            colour = COLOURS[clicks % 2]
            clicks += 1
            block = "".join(
                f"\x1b[{y + r};{x}H\x1b[{colour}m" + " " * COLUMNS for r in range(ROWS)
            )
            out.write(block + "\x1b[0m")
            out.flush()
finally:
    out.write("\x1b[?1000l\x1b[?1006l\x1b[?25h")
    out.flush()
    termios.tcsetattr(fd, termios.TCSADRAIN, saved)
