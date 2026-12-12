#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# End-to-end test of vitral-display in a headless GNOME session (Mutter with
# PipeWire), with vitral-measure playing the receiver.
#
# 1. Mirror: a terminal runs on the primary monitor; the receiver clicks it and
#    types a line, which must reach the terminal. The receiver must be asked
#    to hide its own cursor, since the desktop's cursor is the one to show.
# 2. Virtual monitor: GNOME adds a monitor of the requested size; the receiver
#    must get pictures of that size, and the pointer it moves must appear.
#
# Needs: mutter, pipewire, wireplumber, foot, dbus-daemon, and the build
# dependencies of vitral-display (libpipewire-0.3-dev, clang).
# Usage: scripts/display-test.sh

set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --quiet --bin vitral-display --bin vitral-measure
BIN="$PWD/target/release"

OUT="$(mktemp -d)"
chmod 700 "$OUT"
cleanup() { rm -rf "$OUT"; }
trap cleanup EXIT
CODE=135790

cat > "$OUT/inside.sh" <<EOF
set -euo pipefail
pipewire >/dev/null 2>&1 &
sleep 0.5
wireplumber >/dev/null 2>&1 &
mutter --headless --wayland --no-x11 --virtual-monitor 1280x720 > "$OUT/mutter.log" 2>&1 &
for _ in \$(seq 1 50); do
    busctl --user list 2>/dev/null | grep -q org.gnome.Mutter.ScreenCast && break
    sleep 0.2
done
WAYLAND_DISPLAY=wayland-0 foot sh -c 'cat > "$OUT/typed.txt"' >/dev/null 2>&1 &
sleep 2

run() { # name, display arguments, script
    printf '%b' "\$3" > "$OUT/\$1.script"
    "$BIN/vitral-measure" --listen 127.0.0.1:47490 --pairing-code $CODE \
        --script "$OUT/\$1.script" --label "\$1" --snapshot "$OUT/\$1.ppm" \\
        2> "$OUT/\$1-receiver.log" &
    local measure=\$!
    sleep 0.5
    "$BIN/vitral-display" \$2 --connect 127.0.0.1:47490 --identity-dir "$OUT/\$1-id" \
        --pairing-code $CODE --once > "$OUT/\$1.log" 2>&1 &
    wait \$measure
    sleep 0.5
}
run mirror "--mirror" 'wait 2500\nmark\nclick 640 360\nwait 500\ntype 10 vitral display\nkey 28\nwait 1500\nend\n'
run virtual "--width 1024 --height 600" 'wait 2500\nmark\nmove 500 300\nwait 1500\nend\n'
EOF
XDG_RUNTIME_DIR="$OUT" dbus-run-session -- bash "$OUT/inside.sh" 2>&1 | grep -v "fd limit" || true

fail() { echo "display-test: FAIL: $*"; cat "$OUT"/*.log; exit 1; }
size() { head -c 32 "$1" | sed -n 2p; }
typed="$(cat "$OUT/typed.txt" 2>/dev/null || true)"
[ "$typed" = "vitral display" ] || fail "the typed line did not reach the terminal (got \"$typed\")"
[ "$(size "$OUT/mirror.ppm")" = "1280 720" ] || fail "the mirrored picture has the wrong size"
[ "$(size "$OUT/virtual.ppm")" = "1024 600" ] || fail "the virtual monitor has the wrong size"
grep -q "Added virtual monitor" "$OUT/mutter.log" || fail "GNOME added no virtual monitor"
[ ! -f "$OUT/failures" ] || fail "$(cat "$OUT/failures")"
for mode in mirror virtual; do
    grep -q 'asked for the cursor "none"' "$OUT/$mode-receiver.log" ||
        fail "the receiver was not asked to hide its own cursor ($mode)"
done
echo "display-test: PASS (mirror with input, virtual monitor 1024x600)"
