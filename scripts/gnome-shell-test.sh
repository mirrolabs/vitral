#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Runs a browser test of vitral-display in a headless GNOME Shell that runs
# Vitral's extension, as a user's session does once the application
# installed it (docs/bring-windows.md): the desk lists GNOME's windows and
# monitors, and devices are offered the corner menu's "Screen" section.
# GNOME Shell has one 1280x720 monitor, PipeWire and a home and settings of
# its own (dconf's, in a temporary folder). By default it runs
# scripts/gnome-mirror-test.cjs (a phone that extends the desktop mirrors
# GNOME's monitor from its menu, then extends it again).
#
# Needs gnome-shell, pipewire, wireplumber, dbus-daemon, busctl, gsettings,
# the build dependencies of vitral-display, a built web receiver
# (scripts/build-web.sh) and Playwright with Chromium.
# Usage: scripts/gnome-shell-test.sh [script.cjs]

set -euo pipefail
cd "$(dirname "$0")/.."

TESTS="${1:-scripts/gnome-mirror-test.cjs}"
cargo build --release --quiet --bin vitral-display
BIN="$PWD/target/release"
OUT="$(mktemp -d)"
chmod 700 "$OUT"
trap 'rm -rf "$OUT"' EXIT
mkdir -p "$OUT/home"

cat > "$OUT/inside.sh" <<EOF
set -euo pipefail
# GNOME Shell asks the system bus for the login manager.
dbus-daemon --session --address="unix:path=\$XDG_RUNTIME_DIR/system_bus" --fork \
    --print-pid > "$OUT/system_bus.pid"
export DBUS_SYSTEM_BUS_ADDRESS="unix:path=\$XDG_RUNTIME_DIR/system_bus"
on_bus() { busctl --user list 2>/dev/null | grep -q "^\$1 "; }
pipewire >/dev/null 2>&1 &
sleep 0.5
wireplumber >/dev/null 2>&1 &
# The extension, written and enabled before GNOME Shell starts: it runs it.
"$BIN/vitral-display" --install-gnome-extension > "$OUT/install.log" 2>&1 || true
gnome-shell --headless --wayland --no-x11 --virtual-monitor 1280x720 > "$OUT/shell.log" 2>&1 &
for _ in \$(seq 1 100); do on_bus com.mirrolabs.Vitral.Windows && break; sleep 0.2; done
if ! on_bus com.mirrolabs.Vitral.Windows; then
    echo "gnome-shell-test: GNOME Shell does not run Vitral's extension"
    tail -n 20 "$OUT/install.log" "$OUT/shell.log"
    exit 1
fi
for _ in \$(seq 1 50); do on_bus org.gnome.Mutter.ScreenCast && break; sleep 0.2; done
status=0
for test in $TESTS; do node "\$test" || { status=1; break; }; done
kill "\$(cat "$OUT/system_bus.pid")" 2>/dev/null || true
exit \$status
EOF
HOME="$OUT/home" XDG_CONFIG_HOME="$OUT/home/.config" XDG_DATA_HOME="$OUT/home/.local/share" \
    XDG_CURRENT_DESKTOP=GNOME XDG_RUNTIME_DIR="$OUT" \
    dbus-run-session -- bash "$OUT/inside.sh" 2>&1 | grep -v "fd limit\|dbus-daemon\["
exit "${PIPESTATUS[0]}"
