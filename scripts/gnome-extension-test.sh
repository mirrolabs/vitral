#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The application installs Vitral's GNOME Shell extension by itself, and GNOME
# runs it from the next login (docs/bring-windows.md). In a headless GNOME
# Shell, with a home and settings of its own (dconf's, in a temporary folder):
#
# 1. The application opens on GNOME with no extension installed: the
#    extension must be written into the user's extensions folder, enabled,
#    and the window must say to restart or log out (saved as notice.ppm).
# 2. GNOME Shell starts again, as at a new login: it must run the extension
#    (its name on the session bus), and vitral-display must find it current
#    and running. The extension must answer vitral-display, and refuse
#    another program of the session (gdbus) until that program is listed
#    among its callers.
# 3. The application opens again: it must remember that GNOME runs the
#    extension, and no longer say to log in (saved as after-login.ppm).
# 4. A copy without a version, as `--install-gnome-extension` wrote before,
#    is updated; one the user turned off stays off.
#
# Needs: gnome-shell, Xvfb, dbus-daemon, busctl, gdbus, gsettings and the build
# dependencies of vitral-display and vitral. The pictures are kept in OUT
# (default target/gnome-extension-test).
# Usage: scripts/gnome-extension-test.sh

set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --quiet --bin vitral-display --bin vitral
BIN="$PWD/target/release"
KEEP="${OUT_PICTURES:-$PWD/target/gnome-extension-test}"
EXTENSION=vitral-windows@mirrolabs.com
mkdir -p "$KEEP"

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
fail() { echo "gnome-extension-test: FAIL: \$*"; tail -n 20 "$OUT"/*.log; exit 1; }
pass() { echo "gnome-extension-test: ok: \$*"; }
on_bus() { busctl --user list 2>/dev/null | grep -q "^\$1 "; }
shell() { # log
    gnome-shell --headless --wayland --no-x11 --virtual-monitor 1280x720 > "$OUT/\$1" 2>&1 &
    echo \$! > "$OUT/shell.pid"
    for _ in \$(seq 1 100); do on_bus org.gnome.Shell && return 0; sleep 0.2; done
    fail "GNOME Shell did not start"
}
logout() {
    kill "\$(cat "$OUT/shell.pid")" 2>/dev/null || true
    while kill -0 "\$(cat "$OUT/shell.pid")" 2>/dev/null; do sleep 0.2; done
}
# The window is drawn on an X server of its own: the headless GNOME Shell
# draws no window it does not cast.
Xvfb :77 -screen 0 1280x800x24 > "$OUT/xvfb.log" 2>&1 &
echo \$! > "$OUT/xvfb.pid"
sleep 1
app() { # picture
    rm -f "$OUT/\$1"
    DISPLAY=:77 WAYLAND_DISPLAY= VITRAL_APP_SCREENSHOTS="3:$OUT/\$1" "$BIN/vitral" \
        > "$OUT/app.log" 2>&1 &
    local app=\$!
    for _ in \$(seq 1 100); do [ -s "$OUT/\$1" ] && break; sleep 0.2; done
    sleep 0.5
    kill \$app
    wait \$app 2>/dev/null || true
    [ -s "$OUT/\$1" ] || fail "the application saved no picture"
    cp "$OUT/\$1" "$KEEP/"
}
# How many white pixels the picture has at the bottom right of the window,
# where the notice is; the guide shown the first time has none there.
white() { # picture
    python3 - "$OUT/\$1" <<'PY'
import sys
data = open(sys.argv[1], "rb").read()
fields, at = [], 0
while len(fields) < 4:
    end = data.index(b"\n", at)
    fields += data[at:end].split()
    at = end + 1
width, height = int(fields[1]), int(fields[2])
rgb = data[at:]
count = 0
for y in range(height * 85 // 100, height):
    for x in range(width // 2, width):
        i = (y * width + x) * 3
        count += min(rgb[i:i + 3]) > 200
print(count)
PY
}
data="\$XDG_DATA_HOME/gnome-shell/extensions/$EXTENSION"
state="\$XDG_CONFIG_HOME/vitral/gnome-extension"

# 1. A first login, without the extension.
shell shell-1.log
on_bus com.mirrolabs.Vitral.Windows && fail "the extension runs before it is installed"
app notice.ppm
[ -s "\$data/metadata.json" ] && [ -s "\$data/extension.js" ] || fail "the application did not install the extension"
gsettings get org.gnome.shell enabled-extensions | grep -q "'$EXTENSION'" ||
    fail "the application did not enable the extension: \$(gsettings get org.gnome.shell enabled-extensions; cat "\$state"; cat "$OUT/app.log")"
grep -qx "notice=on" "\$state" || fail "the application does not say to log in again: \$(cat "\$state")"
[ "\$(white notice.ppm)" -gt 100 ] || fail "the window shows no notice"
pass "the application installs and enables the extension, and says to restart or log out"

# 2. The next login.
logout
shell shell-2.log
for _ in \$(seq 1 50); do on_bus com.mirrolabs.Vitral.Windows && break; sleep 0.2; done
on_bus com.mirrolabs.Vitral.Windows || fail "GNOME does not run the extension after the next login"
"$BIN/vitral-display" --update-gnome-extension > "$OUT/update.log"
grep -qx "vitral-display: GNOME Shell extension: current, running" "$OUT/update.log" ||
    fail "vitral-display: \$(cat "$OUT/update.log")"
pass "GNOME runs the extension from the next login"
list() {
    gdbus call --session --dest com.mirrolabs.Vitral.Windows \
        --object-path /com/mirrolabs/Vitral/Windows \
        --method com.mirrolabs.Vitral.Windows.ListWindows "[]" 2>&1 || true
}
list | grep -q "AccessDenied" || fail "the extension answers another program: \$(list)"
timeout 10 "$BIN/vitral-display" --web 127.0.0.1:47496 --identity-dir "$OUT/id" \
    > "$OUT/display.log" 2>&1 || true
grep -q "devices may bring the desktop's windows" "$OUT/display.log" ||
    fail "the extension does not answer vitral-display: \$(cat "$OUT/display.log")"
# The extension reads its callers again at most once a second.
callers="\$XDG_CONFIG_HOME/vitral/gnome-extension-callers"
readlink -f "\$(command -v gdbus)" >> "\$callers"
sleep 1.5
list | grep -q "AccessDenied" && fail "the extension refuses a program listed: \$(list)"
"$BIN/vitral-display" --update-gnome-extension > /dev/null
grep -qxF "$(readlink -f "$BIN/vitral-display")" "\$callers" || fail "vitral-display is not listed: \$(cat "\$callers")"
pass "the extension answers vitral-display, and only the programs listed"

# 3. The application again.
app after-login.ppm
grep -q "notice=on" "\$state" && fail "the application still says to log in again"
grep -q "^version=" "\$state" || fail "the application did not remember the version"
[ "\$(white after-login.ppm)" -lt 10 ] || fail "the window still shows the notice"
pass "the application no longer says to log in again once GNOME runs the extension"

# 4. An older copy is updated; a copy the user turned off stays off.
python3 -c 'import json, sys; m = json.load(open(sys.argv[1])); m.pop("version"); json.dump(m, open(sys.argv[1], "w"))' \
    "\$data/metadata.json"
"$BIN/vitral-display" --update-gnome-extension > "$OUT/update.log"
grep -qx "vitral-display: GNOME Shell extension: updated, running" "$OUT/update.log" ||
    fail "an older copy: \$(cat "$OUT/update.log")"
grep -q '"version"' "\$data/metadata.json" || fail "the older copy was not replaced"
gsettings set org.gnome.shell enabled-extensions "[]"
gsettings set org.gnome.shell disabled-extensions "['$EXTENSION']"
rm -r "\$data"
"$BIN/vitral-display" --update-gnome-extension > "$OUT/update.log"
grep -q "^vitral-display: GNOME Shell extension: not enabled, " "$OUT/update.log" ||
    fail "turned off: \$(cat "$OUT/update.log")"
gsettings get org.gnome.shell enabled-extensions | grep -q "$EXTENSION" &&
    fail "the extension the user turned off was enabled again"
pass "an older copy is updated; one the user turned off stays off"
logout
kill "\$(cat "$OUT/xvfb.pid")" 2>/dev/null || true
kill "\$(cat "$OUT/system_bus.pid")" 2>/dev/null || true
EOF
HOME="$OUT/home" XDG_CONFIG_HOME="$OUT/home/.config" XDG_DATA_HOME="$OUT/home/.local/share" \
    XDG_CURRENT_DESKTOP=GNOME XDG_RUNTIME_DIR="$OUT" \
    dbus-run-session -- bash "$OUT/inside.sh" 2>&1 | grep -v "fd limit\|dbus-daemon\["
status="${PIPESTATUS[0]}"
[ "$status" = 0 ] && echo "gnome-extension-test: PASS (pictures in $KEEP)"
exit "$status"
