#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Runs scripts/sway-test.cjs in a headless Sway session (software
# rendering, one 1280x720 monitor, a bar on each monitor): vitral-display
# adds a monitor for a browser, which shows it exactly, drives it, and sees
# it removed at the end.
#
# Needs Sway, grim, a built web receiver (scripts/build-web.sh) and
# Playwright with Chromium. BAR_STATUS, if set, is the bar's status
# command (default `echo vitral`).
# Usage: scripts/sway-test.sh [test script, default scripts/sway-test.cjs]
set -euo pipefail
SCRIPT="${1:-scripts/sway-test.cjs}"
cd "$(dirname "$0")/.."
[ -n "${NO_BUILD:-}" ] || cargo build --release --quiet --bin vitral-display
OUT="$(mktemp -d)"
chmod 700 "$OUT"
trap 'kill "${SWAY_PID:-0}" 2>/dev/null || true; rm -rf "$OUT"' EXIT
cat > "$OUT/config" <<EOF
output * bg #204060 solid_color
focus_follows_mouse yes
bindsym F12 exec touch $OUT/key
bar {
    position top
    status_command ${BAR_STATUS:-echo vitral}
}
EOF
export XDG_RUNTIME_DIR="$OUT" WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
sway -c "$OUT/config" > "$OUT/sway.log" 2>&1 &
SWAY_PID=$!
for _ in $(seq 1 50); do
    SWAYSOCK="$(ls "$OUT"/sway-ipc.*.sock 2>/dev/null | head -1)" && [ -n "$SWAYSOCK" ] && break
    sleep 0.1
done
export SWAYSOCK WAYLAND_DISPLAY="$(cd "$OUT" && ls wayland-[0-9] | head -1)"
KEY_MARK="$OUT/key" node "$SCRIPT"
