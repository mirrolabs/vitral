#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Runs scripts/kde-test.cjs in a headless KDE Plasma 6 session: KWin on its
# virtual backend (one 1280x800 monitor), OpenGL compositing through Mesa's
# software renderer, PipeWire and WirePlumber, on a session bus of its own.
# vitral-display adds a monitor for a browser, which shows it exactly and
# drives it; the window list brings windows to it; it is scaled, and removed
# at the end.
#
# KWin records a screen only with OpenGL compositing, which its virtual
# backend offers only on a DRM render node (/dev/dri/renderD*, vgem will
# do). Without one, as in a container, run scripts/kde-vm.sh instead.
#
# Needs kwin_wayland, kscreen-doctor, pipewire, wireplumber, foot,
# weston-simple-touch, a built web receiver (scripts/build-web.sh) and
# Playwright with Chromium.
# Usage: scripts/kde-test.sh [test script, default scripts/kde-test.cjs]
set -euo pipefail
SCRIPT="${1:-scripts/kde-test.cjs}"
cd "$(dirname "$0")/.."
if ! ls /dev/dri/renderD* /dev/dri/card* >/dev/null 2>&1; then
    echo "kde-test: no DRM device: KWin would draw without OpenGL and record nothing;" \
        "scripts/kde-vm.sh runs the test in a virtual machine" >&2
    exit 2
fi
[ -n "${NO_BUILD:-}" ] || cargo build --release --quiet --bin vitral-display
OUT="$(mktemp -d)"
chmod 700 "$OUT"
trap 'rm -rf "$OUT"' EXIT

cat > "$OUT/inside.sh" <<EOF
set -euo pipefail
export XDG_CURRENT_DESKTOP=KDE XDG_SESSION_TYPE=wayland KDE_FULL_SESSION=true KDE_SESSION_VERSION=6
export HOME="$OUT/home" WAYLAND_DISPLAY=wayland-vitral QT_QPA_PLATFORM=wayland
mkdir -p "\$HOME/.config"
# No lock screen over the monitors, and no input method to wait for.
printf '[Daemon]\nAutolock=false\nLockOnResume=false\n' > "\$HOME/.config/kscreenlockerrc"
printf '[Wayland]\nInputMethod=\n' > "\$HOME/.config/kwinrc"
pipewire >/dev/null 2>&1 &
sleep 0.5
wireplumber >/dev/null 2>&1 &
LIBGL_ALWAYS_SOFTWARE=1 KWIN_COMPOSE=O2 kwin_wayland --virtual --width 1280 --height 800 \
    --socket wayland-vitral > "$OUT/kwin.log" 2>&1 &
for _ in \$(seq 1 100); do
    qdbus6 org.kde.KWin /KWin >/dev/null 2>&1 && break
    sleep 0.2
done
if ! qdbus6 org.kde.KWin /KWin org.kde.KWin.supportInformation | grep -q 'Compositing Type: OpenGL'; then
    echo "kde-test: KWin does not composite with OpenGL; its screen cast would refuse" >&2
    exit 2
fi
TYPED_FILE="$OUT/typed" node "$SCRIPT"
EOF
XDG_RUNTIME_DIR="$OUT" dbus-run-session -- bash "$OUT/inside.sh"
