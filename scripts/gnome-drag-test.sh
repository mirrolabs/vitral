#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# A window dragged on GNOME is copied by the receiver from what it already
# has, once Vitral's GNOME Shell extension lists the windows
# (docs/window-moves-gnome.md). A headless GNOME Shell runs with two
# monitors, Meta-0 and Meta-1 right of it, and the extension. vitral-measure
# plays the receiver and drags a terminal, opened where its pointer is, by
# its title bar: on Meta-1, mirrored (placed by the screen cast's
# parameters), and on a monitor added for it (placed by the display
# configuration), each with the extension on and then off. With it, a drag
# must cost less than a quarter of the bytes, and on the added monitor the
# receiver must end with the same picture as without it. (A mirrored
# monitor of a headless GNOME 46 sends a few pictures a second while the
# pointer moves, and not always the last one of a drag, with or without the
# extension: its last picture is not compared.)
#
# Needs: gnome-shell, pipewire, wireplumber, foot, dbus-daemon, busctl,
# glib-compile-schemas, and the build dependencies of vitral-display. GNOME
# runs with its settings in memory, so the user's own are not touched.
# Usage: scripts/gnome-drag-test.sh

set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --quiet --bin vitral-display --bin vitral-measure
BIN="$PWD/target/release"
EXTENSION=vitral-windows@mirrolabs.com

OUT="$(mktemp -d)"
chmod 700 "$OUT"
cleanup() { rm -rf "$OUT"; }
trap cleanup EXIT
CODE=135790

# GNOME's settings, with the extension enabled; the extension where GNOME
# looks for those of the system.
mkdir -p "$OUT/schemas" "$OUT/data/gnome-shell/extensions"
cp /usr/share/glib-2.0/schemas/*.xml "$OUT/schemas/"
cp /usr/share/glib-2.0/schemas/*.override "$OUT/schemas/" 2>/dev/null || true
printf "[org.gnome.shell]\nenabled-extensions=['%s']\n" "$EXTENSION" \
    > "$OUT/schemas/99_vitral-test.gschema.override"
glib-compile-schemas "$OUT/schemas"
cp -r "crates/vitral-display/gnome-extension/$EXTENSION" "$OUT/data/gnome-shell/extensions/"
# The extension answers only the programs listed among its callers:
# vitral-display adds itself, and the test reads the windows with busctl.
mkdir -p "$OUT/config/vitral"
readlink -f "$(command -v busctl)" > "$OUT/config/vitral/gnome-extension-callers"

cat > "$OUT/inside.sh" <<EOF
set -euo pipefail
# GNOME Shell asks the system bus for the login manager.
dbus-daemon --session --address="unix:path=\$XDG_RUNTIME_DIR/system_bus" --fork \
    --print-pid > "$OUT/system_bus.pid"
export DBUS_SYSTEM_BUS_ADDRESS="unix:path=\$XDG_RUNTIME_DIR/system_bus"
pipewire >/dev/null 2>&1 &
sleep 0.5
wireplumber >/dev/null 2>&1 &
gnome-shell --headless --wayland --no-x11 \
    --virtual-monitor 1280x720 --virtual-monitor 1024x600 > "$OUT/shell.log" 2>&1 &
for _ in \$(seq 1 100); do
    busctl --user list 2>/dev/null | grep -q com.mirrolabs.Vitral.Windows && break
    sleep 0.2
done
windows() {
    busctl --user call com.mirrolabs.Vitral.Windows /com/mirrolabs/Vitral/Windows \
        com.mirrolabs.Vitral.Windows GetWindows x 0
}
terminal() {
    # Its text cursor hidden, which shows whether it has the focus.
    WAYLAND_DISPLAY=wayland-0 foot -W 100x30 \
        sh -c 'ls -la /usr/bin | head -300; printf "\033[?25l"; sleep 600' \
        >/dev/null 2>&1 &
    echo \$! > "$OUT/foot.pid"
}

# Where GNOME puts the terminal on a 1024x600 monitor without the top bar:
# opened while the pointer is on Meta-1. GNOME starts in its overview,
# which Escape leaves.
printf 'wait 2000\nmove 500 300\nkey 1\nwait 3000\nend\n' > "$OUT/probe.script"
"$BIN/vitral-measure" --listen 127.0.0.1:47492 --pairing-code $CODE \
    --script "$OUT/probe.script" --label probe > /dev/null 2> "$OUT/probe-receiver.log" &
measure=\$!
sleep 0.5
"$BIN/vitral-display" --mirror --connector Meta-1 --connect 127.0.0.1:47492 \
    --identity-dir "$OUT/id" --pairing-code $CODE --once > "$OUT/probe.log" 2>&1 &
sleep 3
terminal
sleep 1.5
windows > "$OUT/probe.windows"
wait \$measure
kill "\$(cat "$OUT/foot.pid")"
# The figures after the signature: identifier, x, y, width, height.
read -r _ _ _ x y w _ < "$OUT/probe.windows"
x=\$((x - 1280))
echo "\$x \$y \$w" > "$OUT/probe.place"

drag() { # mode, display arguments, run
    # By its title bar, and away from the monitor's edges, where GNOME holds
    # a window back for a while.
    local from_x=\$((x + w / 2)) from_y=\$((y + 12))
    printf 'wait 2000\nmove 500 300\nwait 3000\nmark\ndrag %d %d %d %d 2000\nwait 1500\nend\n' \
        \$from_x \$from_y \$((from_x + 150)) \$((from_y + 40)) > "$OUT/drag.script"
    "$BIN/vitral-measure" --listen 127.0.0.1:47492 --pairing-code $CODE \
        --script "$OUT/drag.script" --label "\$1-\$3" --json "$OUT/results.json" \
        --snapshot "$OUT/\$1-\$3.ppm" > /dev/null 2> "$OUT/\$1-\$3-receiver.log" &
    local measure=\$!
    sleep 0.5
    "$BIN/vitral-display" \$2 --connect 127.0.0.1:47492 --identity-dir "$OUT/id" \
        --pairing-code $CODE --once --stats > "$OUT/\$1-\$3.log" 2>&1 &
    sleep 3
    terminal
    sleep 1.5
    [ "\$3" = on ] && windows > "$OUT/\$1-\$3.windows"
    wait \$measure
    kill "\$(cat "$OUT/foot.pid")"
    sleep 1
}
for run in on off; do
    if [ \$run = off ]; then
        # As gnome-extensions asks, which here would change only its own
        # settings, kept in its own memory.
        busctl --user call org.gnome.Shell /org/gnome/Shell org.gnome.Shell.Extensions \
            DisableExtension s $EXTENSION > /dev/null
        sleep 1
        if busctl --user list | grep -q com.mirrolabs.Vitral.Windows; then exit 1; fi
    fi
    drag mirror "--mirror --connector Meta-1" \$run
    drag virtual "--width 1024 --height 600" \$run
done
kill "\$(cat "$OUT/system_bus.pid")"
EOF
GSETTINGS_BACKEND=memory GSETTINGS_SCHEMA_DIR="$OUT/schemas" XDG_CONFIG_HOME="$OUT/config" \
    XDG_DATA_DIRS="$OUT/data:/usr/local/share:/usr/share" XDG_RUNTIME_DIR="$OUT" \
    dbus-run-session -- bash "$OUT/inside.sh" 2>&1 | grep -v "fd limit\|dbus-daemon\[" || true

fail() { tail -n 20 "$OUT"/*.log; echo "gnome-drag-test: FAIL: $*"; exit 1; }
[ -s "$OUT/probe.place" ] || fail "the extension listed no terminal"
read -r x y w < "$OUT/probe.place"
bytes() { grep "\"label\":\"$1\"" "$OUT/results.json" | grep -oE '"layered_bytes":[0-9]+' | cut -d: -f2; }
summary=""
for mode in mirror virtual; do
    on="$(bytes "$mode-on")"
    off="$(bytes "$mode-off")"
    [ -n "$on" ] && [ -n "$off" ] || fail "$mode: no measurement"
    # The terminal, opened where the pointer is, sits where the probe found it.
    grep -q " $y $w " "$OUT/$mode-on.windows" || fail "$mode: the extension did not list the terminal"
    [ -f "$OUT/$mode-on.ppm" ] && [ -f "$OUT/$mode-off.ppm" ] || fail "$mode: no picture"
    [ "$mode" = mirror ] || cmp -s "$OUT/$mode-on.ppm" "$OUT/$mode-off.ppm" ||
        fail "$mode: the receiver ends with another picture when windows are copied"
    awk -v a="$on" -v b="$off" 'BEGIN { exit !(b > 0 && a < 0.25 * b) }' ||
        fail "$mode: the drag cost $on bytes with the list, not a quarter of $off without"
    grep -q "GNOME tells no program where its windows are" "$OUT/$mode-off.log" ||
        fail "$mode: without the extension, vitral-display did not say how to get it"
    ! grep -q "GNOME tells no program" "$OUT/$mode-on.log" ||
        fail "$mode: vitral-display found no extension while it ran"
    summary="$summary $mode $on bytes with the list, $off without;"
done
echo "gnome-drag-test: PASS (a 150x40 drag of a terminal:$summary)"
