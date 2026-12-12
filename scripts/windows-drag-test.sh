#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# A window dragged across the screen is copied by the receiver from what it
# already has: vitral-windows runs on X11 (Xvfb, with mutter as the window
# manager, which lists the windows), a terminal is dragged, and the receiver
# runs twice, once copying within layers and once not. The copies must cut
# what is sent, and the receiver must end with the same picture both times.
#
# Needs: Xvfb, mutter, dbus-daemon, xterm, xdotool.
# Usage: scripts/windows-drag-test.sh

set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --quiet --bin vitral-windows --bin vitral-receiver
BIN="$PWD/target/release"

OUT="$(mktemp -d)"
chmod 700 "$OUT"
DISPLAY_NUMBER=:88
cleanup() {
    kill $(jobs -p) 2>/dev/null || true
    rm -rf "$OUT"
}
trap cleanup EXIT
CODE=135790

cat > "$OUT/drag.sh" <<INSIDE
set -u
export DISPLAY=$DISPLAY_NUMBER
mutter --x11 --replace --sm-disable > "$OUT/mutter.log" 2>&1 &
sleep 3
xterm -geometry 150x40+30+30 -bg '#203040' -fg white \
    -e sh -c 'ls -la /usr/bin | head -200; sleep 60' &
sleep 2
WINDOW=\$(xdotool search --class xterm | head -1)
"$BIN/vitral-receiver" --listen 127.0.0.1:47500 --headless --pairing-code $CODE \
    --identity-dir "$OUT/receiver-\$1" --once --snapshot "$OUT/\$1.ppm" "\${@:2}" \
    > "$OUT/receiver-\$1.log" 2>&1 &
RECEIVER=\$!
sleep 0.5
"$BIN/vitral-windows" --connect 127.0.0.1:47500 --identity-dir "$OUT/sender-\$1" \
    --pairing-code $CODE --capture read --stats > "$OUT/sender-\$1.log" 2>&1 &
SENDER=\$!
sleep 4
for i in \$(seq 1 60); do
    xdotool windowmove \$WINDOW \$((30 + i * 4)) \$((30 + i * 2))
    sleep 0.033
done
sleep 2
kill \$SENDER
wait \$RECEIVER
INSIDE

Xvfb "$DISPLAY_NUMBER" -screen 0 1280x720x24 -nolisten tcp >/dev/null 2>&1 &
sleep 1
for run in "copy " "nocopy --disable layer-copy"; do
    # shellcheck disable=SC2086
    dbus-run-session -- bash "$OUT/drag.sh" $run >/dev/null 2>&1 || true
    pkill -f "mutter --x11 --replace" 2>/dev/null || true
    pkill -x xterm 2>/dev/null || true
    sleep 1
done

fail() { echo "windows-drag-test: FAIL: $*"; cat "$OUT"/*.log; exit 1; }
# Megabits sent while the window moved: every second after the first.
sent() { grep -oE '[0-9.]+ Mbit/s' "$1" | tail -n +2 | awk '{ s += $1 } END { printf "%.1f", s }'; }
copy="$(sent "$OUT/sender-copy.log")"
nocopy="$(sent "$OUT/sender-nocopy.log")"
[ -f "$OUT/copy.ppm" ] && [ -f "$OUT/nocopy.ppm" ] || fail "the receiver wrote no picture"
cmp -s "$OUT/copy.ppm" "$OUT/nocopy.ppm" || fail "the receiver ends with another picture when it copies"
awk -v a="$copy" -v b="$nocopy" 'BEGIN { exit !(b > 0 && a < 0.75 * b) }' ||
    fail "copies sent $copy Mbit, not less than without them ($nocopy Mbit)"
echo "windows-drag-test: PASS (dragging a window: $copy Mbit with copies, $nocopy Mbit without)"
