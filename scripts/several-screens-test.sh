#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# A receiver of two screens becomes two monitors (spec section 5.19): in a
# headless Sway session, vitral-receiver (headless, on this machine) announces
# two screens of different sizes (--screens), and vitral-display, extending the
# desktop, must add a monitor for each, of its size, the second right of the
# first, and send each to its own output on the one link. Each monitor gets a
# background of its own; once still, the picture the receiver composed for each
# output must be its monitor's exactly, byte for byte.
#
# Needs Sway and grim. Usage: scripts/several-screens-test.sh
# (BUILD=debug to use a debug build)

set -euo pipefail
cd "$(dirname "$0")/.."
BUILD="${BUILD:-release}"
if [ "$BUILD" = release ]; then
    cargo build --release --quiet --bin vitral-display --bin vitral-receiver
else
    cargo build --quiet --bin vitral-display --bin vitral-receiver
fi
BIN="target/$BUILD"
OUT="$(mktemp -d)"
chmod 700 "$OUT"
cleanup() {
    for pid in "${DISPLAY_PID:-}" "${RECEIVER:-}" "${SWAY_PID:-}"; do
        [ -n "$pid" ] && kill "$pid" 2>/dev/null
    done
    rm -rf "$OUT"
}
trap cleanup EXIT
cat > "$OUT/config" <<CONFIG
output * bg #204060 solid_color
default_border none
CONFIG
export XDG_RUNTIME_DIR="$OUT" WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
sway -c "$OUT/config" > "$OUT/sway.log" 2>&1 &
SWAY_PID=$!
for _ in $(seq 1 50); do
    SWAYSOCK="$(ls "$OUT"/sway-ipc.*.sock 2>/dev/null | head -1)" && [ -n "$SWAYSOCK" ] && break
    sleep 0.1
done
export SWAYSOCK WAYLAND_DISPLAY="$(cd "$OUT" && ls wayland-[0-9] | head -1)"

PORT=47435
CODE=572031
"$BIN/vitral-receiver" --headless --once --listen "127.0.0.1:$PORT" \
    --identity-dir "$OUT/receiver" --pairing-code "$CODE" --screens 800x600,640x480 \
    --snapshot "$OUT/received.ppm" > "$OUT/receiver.log" 2>&1 &
RECEIVER=$!
sleep 0.5
"$BIN/vitral-display" --connect "127.0.0.1:$PORT" --identity-dir "$OUT/sender" \
    --pairing-code "$CODE" --video off > "$OUT/display.log" 2>&1 &
DISPLAY_PID=$!

# The two monitors the device's screens get, by their size.
outputs() { swaymsg -t get_outputs -r | python3 -c '
import json, sys
for o in json.load(sys.stdin):
    r = o["rect"]
    print(o["name"], r["width"], r["height"], r["x"], r["y"])'; }
first="" second=""
for _ in $(seq 1 100); do
    first="$(outputs | awk '$2 == 800 && $3 == 600' | head -1)"
    second="$(outputs | awk '$2 == 640 && $3 == 480' | head -1)"
    [ -n "$first" ] && [ -n "$second" ] && break
    sleep 0.1
done
if [ -z "$first" ] || [ -z "$second" ]; then
    echo "several-screens-test: the sender did not add a monitor for each screen"
    outputs
    tail -20 "$OUT/display.log" "$OUT/receiver.log"
    exit 1
fi
read -r name1 _ _ x1 y1 <<< "$first"
read -r name2 _ _ x2 y2 <<< "$second"
if [ "$x2" -ne $((x1 + 800)) ] || [ "$y2" -ne "$y1" ]; then
    echo "several-screens-test: the second monitor is not right of the first: $first / $second"
    outputs
    grep -E "adding|monitor" "$OUT/display.log"
    exit 1
fi
echo "several-screens-test: $name1 800x600 at $x1,$y1 and $name2 640x480 at $x2,$y2"
swaymsg -q "output $name1 bg #a03020 solid_color"
swaymsg -q "output $name2 bg #20a040 solid_color"
# The pictures still again.
sleep 4
grim -t ppm -o "$name1" "$OUT/screen-0.ppm"
grim -t ppm -o "$name2" "$OUT/screen-1.ppm"
kill "$DISPLAY_PID" 2>/dev/null || true
wait "$DISPLAY_PID" 2>/dev/null || true
DISPLAY_PID=""
wait "$RECEIVER" 2>/dev/null || true
RECEIVER=""

failed=0
for i in 0 1; do
    if [ ! -f "$OUT/received-$i.ppm" ]; then
        echo "several-screens-test: the receiver composed no output $i"
        failed=1
    elif cmp -s "$OUT/received-$i.ppm" "$OUT/screen-$i.ppm"; then
        echo "several-screens-test: output $i is its monitor's picture, exactly"
    else
        echo "several-screens-test: output $i differs from its monitor"
        failed=1
    fi
done
if [ "$failed" -ne 0 ]; then
    tail -20 "$OUT/display.log" "$OUT/receiver.log"
fi
exit "$failed"
