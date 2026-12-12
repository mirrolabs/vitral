#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# End-to-end test of vitral-windows on X11 (Xvfb), where the same program
# runs as on Windows, with vitral-measure playing the receiver: a terminal
# runs on the screen; the receiver clicks it and types a line, which must
# reach the terminal; the picture must have the screen's size and follow
# the screen, and the receiver must be asked to hide its own cursor.
#
# Needs: Xvfb, xterm, xdotool, and the build dependencies of vitral-windows
# Usage: scripts/windows-test.sh

set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --quiet --bin vitral-windows --bin vitral-measure
BIN="$PWD/target/release"

OUT="$(mktemp -d)"
chmod 700 "$OUT"
DISPLAY_NUMBER=:97
cleanup() {
    kill $(jobs -p) 2>/dev/null || true
    rm -rf "$OUT"
}
trap cleanup EXIT
CODE=135790

Xvfb "$DISPLAY_NUMBER" -screen 0 1280x720x24 -nolisten tcp >/dev/null 2>&1 &
export DISPLAY="$DISPLAY_NUMBER"
for _ in $(seq 1 50); do
    xdotool getdisplaygeometry >/dev/null 2>&1 && break
    sleep 0.1
done
xterm -geometry 200x50+0+0 -e sh -c "cat > '$OUT/typed.txt'" &
sleep 1.5

"$BIN/vitral-windows" --list-monitors > "$OUT/monitors.txt"

printf 'wait 2500\nmark\nclick 640 360\nwait 500\ntype 10 vitral windows\nkey 28\nwait 1500\nend\n' \
    > "$OUT/input.script"
"$BIN/vitral-measure" --listen 127.0.0.1:47491 --pairing-code $CODE \
    --script "$OUT/input.script" --label windows --snapshot "$OUT/screen.ppm" \
    > "$OUT/report.txt" 2> "$OUT/receiver.log" &
measure=$!
sleep 0.5
"$BIN/vitral-windows" --connect 127.0.0.1:47491 --identity-dir "$OUT/id" \
    --capture read --pairing-code $CODE --once > "$OUT/sender.log" 2>&1 &
wait $measure
sleep 1

fail() { echo "windows-test: FAIL: $*"; cat "$OUT"/*.log "$OUT/monitors.txt"; exit 1; }
size() { head -c 32 "$1" | sed -n 2p; }
grep -q "^0: .*1280x720 at 0,0" "$OUT/monitors.txt" || fail "the monitor was not listed"
typed="$(cat "$OUT/typed.txt" 2>/dev/null || true)"
[ "$typed" = "vitral windows" ] || fail "the typed line did not reach the terminal (got \"$typed\")"
[ "$(size "$OUT/screen.ppm")" = "1280 720" ] || fail "the picture has the wrong size"
# The picture must follow the screen, not stay at the first one.
frames="$(grep -oE '^windows +[0-9]+ frames' "$OUT/report.txt" | grep -oE '[0-9]+' || echo 0)"
[ "$frames" -gt 2 ] || fail "the receiver got $frames pictures: the picture did not follow the screen"
grep -q 'asked for the cursor "none"' "$OUT/receiver.log" ||
    fail "the receiver was not asked to hide its own cursor"
echo "windows-test: PASS (screen 1280x720 with input)"
