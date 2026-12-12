#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Loopback end-to-end test: the real vitral-receiver and vitral-demo programs,
# connected over TCP on this machine.
#
# For every receiver feature set and every scenario, the demo streams a number
# of frames and the receiver exits when the demo disconnects. Both write the
# final picture (without the cursor); the test passes only if the two files are
# identical byte for byte.
#
# Usage: scripts/loopback-test.sh
# Environment: FRAMES (default 120), FPS (default 120), WIDTH x HEIGHT
# (default 1280x720), PORT (default 47420).

set -euo pipefail
cd "$(dirname "$0")/.."

FRAMES="${FRAMES:-120}"
FPS="${FPS:-120}"
WIDTH="${WIDTH:-1280}"
HEIGHT="${HEIGHT:-720}"
PORT="${PORT:-47420}"
ADDR="127.0.0.1:$PORT"

OUT="$(mktemp -d)"
RECEIVER_PID=""
cleanup() {
    [ -n "$RECEIVER_PID" ] && kill "$RECEIVER_PID" 2>/dev/null || true
    rm -rf "$OUT"
}
trap cleanup EXIT

# Each side gets its own identity, created on first use. The first connection
# pairs them with a fixed code; the others reconnect as trusted devices.
CODE=246810
RECEIVER_ID="$OUT/receiver-id"
SENDER_ID="$OUT/sender-id"

echo "Building release binaries..."
cargo build --release --quiet --bin vitral-receiver --bin vitral-demo
BIN="target/release"

passed=0
failed=0
printf '%-16s %-12s %-6s %s\n' "declined" "scenario" "result" "sender statistics"

for declined in none lz4 layer-copy lz4,layer-copy; do
    disable=()
    [ "$declined" != none ] && disable=(--disable "$declined")
    for scenario in idle typing scrolling drag video; do
        rm -f "$OUT"/*.ppm
        "$BIN/vitral-receiver" --headless --once --listen "$ADDR" \
            --identity-dir "$RECEIVER_ID" --pairing-code "$CODE" \
            --snapshot "$OUT/received.ppm" ${disable[@]+"${disable[@]}"} 2>"$OUT/receiver.log" &
        RECEIVER_PID=$!
        for _ in $(seq 100); do
            grep -q "listening" "$OUT/receiver.log" && break
            sleep 0.05
        done

        demo_ok=true
        "$BIN/vitral-demo" --connect "$ADDR" --width "$WIDTH" --height "$HEIGHT" \
            --fps "$FPS" --frames "$FRAMES" --scenario "$scenario" \
            --identity-dir "$SENDER_ID" --pairing-code "$CODE" \
            --snapshot "$OUT/expected.ppm" 2>"$OUT/demo.log" || demo_ok=false
        receiver_ok=true
        wait "$RECEIVER_PID" || receiver_ok=false
        RECEIVER_PID=""

        stats="$(grep -E '^vitral-demo: total' "$OUT/demo.log" | sed -E 's/^vitral-demo: total //' || true)"
        if $demo_ok && $receiver_ok && cmp -s "$OUT/expected.ppm" "$OUT/received.ppm"; then
            result=PASS
            passed=$((passed + 1))
        else
            result=FAIL
            failed=$((failed + 1))
            echo "--- receiver log" && cat "$OUT/receiver.log"
            echo "--- sender log" && cat "$OUT/demo.log"
        fi
        printf '%-16s %-12s %-6s %s\n' "$declined" "$scenario" "$result" "$stats"
    done
done

echo
echo "$passed passed, $failed failed"
[ "$failed" -eq 0 ]
