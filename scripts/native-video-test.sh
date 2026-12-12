#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The native receiver decodes video layers: in a headless Sway session,
# vitral-display mirrors the monitor to vitral-receiver (headless, on this
# machine) and sends what a test video plays as a video layer, in each codec
# both sides have (the system's software encoders and decoders). The receiver
# must say it decodes it; once the video stops, the picture it composed must
# be the monitor's exactly, and its check (section 5.17) must say so to the
# sender.
#
# Needs Sway, grim, GStreamer with its software video encoders and decoders.
# Usage: scripts/native-video-test.sh [codec...]   (default: av1 hevc vp9)

set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --quiet --bin vitral-display --bin vitral-receiver
CODECS="${*:-av1 hevc vp9}"
OUT="$(mktemp -d)"
chmod 700 "$OUT"
trap 'kill "${SWAY_PID:-0}" "${PLAYER:-0}" "${RECEIVER:-0}" "${DISPLAY_PID:-0}" 2>/dev/null || true; rm -rf "$OUT"' EXIT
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

PORT=47431
CODE=482910
failed=0
for codec in $CODECS; do
    rm -rf "$OUT/receiver" "$OUT/sender"
    target/release/vitral-receiver --headless --once --listen "127.0.0.1:$PORT" \
        --identity-dir "$OUT/receiver" --pairing-code "$CODE" \
        --snapshot "$OUT/received.ppm" > "$OUT/receiver.log" 2>&1 &
    RECEIVER=$!
    sleep 0.5
    target/release/vitral-display --mirror --connect "127.0.0.1:$PORT" \
        --identity-dir "$OUT/sender" --pairing-code "$CODE" \
        --video software --video-codec "$codec" > "$OUT/display.log" 2>&1 &
    DISPLAY_PID=$!
    sleep 3
    # A test video plays in a window for a while, then stops.
    gst-launch-1.0 -q videotestsrc is-live=true pattern=ball \
        ! video/x-raw,width=480,height=272,framerate=30/1 ! waylandsink > /dev/null 2>&1 &
    PLAYER=$!
    sleep 6
    kill "$PLAYER" 2>/dev/null || true
    wait "$PLAYER" 2>/dev/null || true
    # The screen still again: its exact picture goes below the video.
    sleep 4
    grim -t ppm "$OUT/screen.ppm"
    kill "$DISPLAY_PID" 2>/dev/null || true
    wait "$DISPLAY_PID" 2>/dev/null || true
    wait "$RECEIVER" 2>/dev/null || true
    if ! grep -q "decoding .* video" "$OUT/receiver.log"; then
        echo "native-video-test: $codec: the receiver decoded no video"
        cat "$OUT/receiver.log" "$OUT/display.log" | tail -30
        failed=1
        continue
    fi
    if ! grep -q "exact: the device shows all" "$OUT/display.log"; then
        echo "native-video-test: $codec: the receiver's check found it not exact, or none came"
        grep -E "exact" "$OUT/display.log" | head -3
        failed=1
    elif cmp -s "$OUT/received.ppm" "$OUT/screen.ppm"; then
        echo "native-video-test: $codec: decoded, then exact once still (its check too)"
    else
        echo "native-video-test: $codec: the received picture differs from the monitor"
        failed=1
    fi
    grep -E "decoding|a video plays|stopped" "$OUT/receiver.log" "$OUT/display.log" | head -6
done
[ "$failed" = 0 ] && echo "native-video-test: PASS" || { echo "native-video-test: FAIL"; exit 1; }
