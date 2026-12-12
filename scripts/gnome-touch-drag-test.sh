#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Runs scripts/touch-drag-test.cjs in a headless GNOME session (Mutter
# 46 with PipeWire, one 1920x1080 monitor, fractional scales on), at 150 %:
# on the monitor mirrored, on one added for the phone, and with Chromium on
# Wayland, which must scroll with the finger. GNOME runs with its settings
# in memory, so the user's own are not touched. On Sway, which takes no
# fingers, the same script runs with scripts/sway-test.sh (see the .cjs).
#
# Needs what scripts/gnome-test.sh needs.
# Usage: scripts/gnome-touch-drag-test.sh ["VAR=value ..."]
#   one run, with SCALE, VIRTUAL=1 or CHROMIUM=1 (see the .cjs)

set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --quiet -p vitral-display --bin vitral-display --example touch_log
OUT="$(mktemp -d)"
chmod 700 "$OUT"
trap 'rm -rf "$OUT"' EXIT

# Fractional scales, as on a desktop that scales a phone's monitor to 150 %.
mkdir -p "$OUT/schemas"
cp /usr/share/glib-2.0/schemas/*.xml "$OUT/schemas/"
printf "[org.gnome.mutter]\nexperimental-features=['scale-monitor-framebuffer']\n" \
    > "$OUT/schemas/99_vitral-test.gschema.override"
glib-compile-schemas "$OUT/schemas"

RUNS=("VIRTUAL=0" "VIRTUAL=1" "CHROMIUM=1")
if [ "$#" -gt 0 ]; then RUNS=("$*"); fi
{
    echo 'set -uo pipefail'
    echo 'failed=0'
    echo 'pipewire >/dev/null 2>&1 &'
    echo 'sleep 0.5'
    echo 'wireplumber >/dev/null 2>&1 &'
    echo "mutter --headless --wayland --no-x11 --virtual-monitor 1920x1080 > '$OUT/mutter.log' 2>&1 &"
    echo 'for _ in $(seq 1 50); do'
    echo '    busctl --user list 2>/dev/null | grep -q org.gnome.Mutter.ScreenCast && break'
    echo '    sleep 0.2'
    echo 'done'
    for run in "${RUNS[@]}"; do
        echo "env $run node scripts/touch-drag-test.cjs || failed=1"
    done
    echo "[ \$failed = 0 ] || { tail -n 20 '$OUT/mutter.log'; exit 1; }"
} > "$OUT/inside.sh"
GSETTINGS_BACKEND=memory GSETTINGS_SCHEMA_DIR="$OUT/schemas" XDG_RUNTIME_DIR="$OUT" \
    dbus-run-session -- bash "$OUT/inside.sh" 2>&1 | grep -v "fd limit"
exit "${PIPESTATUS[0]}"
