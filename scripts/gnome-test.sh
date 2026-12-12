#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Runs a browser test of vitral-display in a headless GNOME session (Mutter
# with PipeWire, one 1280x720 monitor): scripts/takeover-test.cjs (a second
# tab takes a device's screen back), scripts/tabs-test.cjs (a tab closed gives the
# screen back to the tab it took it from), scripts/devices-test.cjs (several
# devices, each with a monitor of its own), scripts/gnome-touch-test.cjs
# (fingers reach GNOME's touch screen; needs weston-simple-touch),
# scripts/display-video-test.cjs (a video playing on the desktop goes as a
# video layer; needs GStreamer's waylandsink and a software VP9 encoder),
# scripts/app-test.cjs (the application shares the desktop) or, only when
# named, scripts/stale-test.cjs (the page shows no old picture once a window
# stopped animating, and is exact within 400 ms; same needs as the video test). Without an argument, runs
# all but the last.
#
# Needs what scripts/display-test.sh needs, a built web receiver
# (scripts/build-web.sh) and Playwright with Chromium.
# Usage: scripts/gnome-test.sh [script.cjs]

set -euo pipefail
cd "$(dirname "$0")/.."

TESTS="${1:-scripts/takeover-test.cjs scripts/tabs-test.cjs scripts/devices-test.cjs scripts/gnome-touch-test.cjs scripts/display-video-test.cjs scripts/app-test.cjs}"
cargo build --release --quiet --bin vitral-display --bin vitral
OUT="$(mktemp -d)"
chmod 700 "$OUT"
trap 'rm -rf "$OUT"' EXIT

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
for test in $TESTS; do node "\$test" || exit 1; done
EOF
XDG_RUNTIME_DIR="$OUT" dbus-run-session -- bash "$OUT/inside.sh" 2>&1 | grep -v "fd limit"
exit "${PIPESTATUS[0]}"
