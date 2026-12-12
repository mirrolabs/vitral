#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Runs scripts/labwc-test.cjs in a headless labwc session (software
# rendering, one 1280x720 monitor), as on a Raspberry Pi with Raspberry Pi
# OS. labwc is configured to leave a mark for a key (F12) and for a click on
# the desktop. First without keys for labwc's monitor actions: vitral-display
# mirrors labwc's monitor (MODE=mirror). Then with them bound, as
# docs/raspberry-pi-sender.md says, and labwc reconfigured: vitral-display
# adds a monitor for the page (MODE=extend).
#
# Needs labwc, grim, wlr-randr, a built web receiver (scripts/build-web.sh)
# and Playwright with Chromium; foot, if present, opens a window to type into.
# Another test script given runs instead, once, on labwc's monitor mirrored.
# Usage: scripts/labwc-test.sh [test script]
set -euo pipefail
cd "$(dirname "$0")/.."
[ -n "${NO_BUILD:-}" ] || cargo build --release --quiet --bin vitral-display
OUT="$(mktemp -d)"
chmod 700 "$OUT"
trap 'kill "${LABWC_PID:-0}" 2>/dev/null || true; rm -rf "$OUT"' EXIT
mkdir -p "$OUT/labwc"
# The configuration, with $1 added to its keys.
configure() {
    cat > "$OUT/labwc/rc.xml" <<EOF
<?xml version="1.0"?>
<labwc_config>
  <keyboard>
    <default />
    <keybind key="F12"><action name="Execute" command="touch $OUT/key" /></keybind>
    $1
  </keyboard>
  <mouse>
    <default />
    <context name="Root">
      <mousebind button="Left" action="Press">
        <action name="Execute" command="touch $OUT/click" />
      </mousebind>
    </context>
  </mouse>
</labwc_config>
EOF
}
configure ""
export XDG_RUNTIME_DIR="$OUT" WLR_BACKENDS=headless WLR_RENDERER=pixman \
    WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1
labwc -C "$OUT/labwc" > "$OUT/labwc.log" 2>&1 &
LABWC_PID=$!
for _ in $(seq 1 50); do
    [ -S "$OUT/wayland-0" ] && break
    sleep 0.1
done
# What labwc tells the programs it starts.
export WAYLAND_DISPLAY=wayland-0 XDG_CURRENT_DESKTOP=labwc:wlroots LABWC_PID
export KEY_MARK="$OUT/key" CLICK_MARK="$OUT/click"
if [ -n "${1:-}" ]; then
    node "$1"
    exit
fi
MODE=mirror node scripts/labwc-test.cjs
configure '<keybind key="W-A-S-F11"><action name="VirtualOutputAdd" output_name="VITRAL-1" /></keybind>
    <keybind key="W-A-S-F12"><action name="VirtualOutputRemove" output_name="VITRAL-1" /></keybind>'
labwc --reconfigure
sleep 0.5
MODE=extend node scripts/labwc-test.cjs
