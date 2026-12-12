#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Makes a Raspberry Pi, or any other board or computer with Linux, a desktop
# and Chromium, a screen of a Vitral sender: at every login it opens the
# sender's page full screen, once the sender answers, and opens it again if
# the browser ever closes. Pairing is asked once; the page remembers it.
#
# Run it on the board, as the user that logs in to its desktop, with the
# address the sender prints after "without the website, open":
#
#   scripts/raspberry-pi.sh http://192.168.1.10:7421
#   scripts/raspberry-pi.sh --remove
#
# A board linked to the computer by a USB cable as well (scripts/usb-gadget.sh,
# docs/usb.md) is given the computer's address on the cable first: the page
# opens there whenever the cable answers, and on the network otherwise.
#
#   scripts/raspberry-pi.sh http://10.55.0.2:7421 http://192.168.1.10:7421
#
# The page comes from the sender over the local network. Chromium is told to
# treat that one address as secure, so the page decodes video there as it
# does on the website. See docs/raspberry-pi.md.

set -euo pipefail

NAME=vitral-screen
BIN="$HOME/.local/bin/$NAME"
DESKTOP="$HOME/.config/autostart/$NAME.desktop"
LABWC="$HOME/.config/labwc/autostart"

usage() {
    echo "usage: $0 http://<sender address>:<port>... | --remove" >&2
    exit 2
}

[ $# -ge 1 ] || usage

if [ "$1" = --remove ]; then
    rm -f "$BIN" "$DESKTOP"
    if [ -f "$LABWC" ]; then sed -i "\|$BIN|d" "$LABWC"; fi
    echo "Removed. The page's pairing stays in ~/.config/$NAME (or, with Chromium"
    echo "from a snap, ~/snap/chromium/common/$NAME) until you delete it."
    exit 0
fi

URLS=()
for given in "$@"; do
    URL="${given%/}"
    # Only http addresses of the sender: they go into a command line below.
    ADDRESS='^http://[][A-Za-z0-9.:-]+$'
    if ! [[ "$URL" =~ $ADDRESS ]]; then
        echo "not a sender address: $given (for example http://192.168.1.10:7421)" >&2
        usage
    fi
    URLS+=("$URL")
done
URL="${URLS[0]}"

BROWSER=""
for b in chromium chromium-browser; do
    if command -v "$b" >/dev/null; then BROWSER="$b"; break; fi
done
if [ -z "$BROWSER" ]; then
    echo "Chromium is not installed. Install it first, for example:" >&2
    echo "  sudo apt install chromium   (or chromium-browser on older systems)" >&2
    exit 1
fi
# Chromium from a snap (Ubuntu, and Ubuntu-based board images) cannot keep a
# profile in a hidden folder of the home: it keeps it in its own.
PROFILE='$HOME/.config/'"$NAME"
WHERE="$(command -v "$BROWSER")"
if [ -e /snap/bin/chromium ] && { [[ "$WHERE" == /snap/* ]] ||
    { [ "$(head -c 2 "$WHERE")" = '#!' ] && grep -qs snap "$WHERE"; }; }; then
    PROFILE='$HOME/snap/chromium/common/'"$NAME"
fi

mkdir -p "$(dirname "$BIN")" "$(dirname "$DESKTOP")"
cat > "$BIN" <<EOF
#!/usr/bin/env bash
# Written by scripts/raspberry-pi.sh: shows ${URLS[*]} full screen, the
# first that answers, and the first again once it answers.
set -u
URLS=(${URLS[*]})
PROFILE="$PROFILE"
mkdir -p "\$PROFILE"
# One at a time, however many autostarts call it.
exec 9>"\$PROFILE/lock"
flock -n 9 || exit 0
# The screen stays on.
if [ -n "\${DISPLAY:-}" ] && command -v xset >/dev/null; then
    xset s off -dpms s noblank 2>/dev/null || true
fi
answers() { curl -fsS -o /dev/null --max-time 3 "\$1/"; }
SECURE=\$(IFS=,; echo "\${URLS[*]}")
while true; do
    # Wait for the sender, so the browser never opens on an error page.
    URL=""
    until [ -n "\$URL" ]; do
        for u in "\${URLS[@]}"; do
            if answers "\$u"; then URL="\$u"; break; fi
        done
        [ -n "\$URL" ] || sleep 3
    done
    $BROWSER --kiosk --noerrdialogs --disable-infobars --no-first-run \\
        --disable-session-crashed-bubble --disable-features=Translate \\
        --password-store=basic --autoplay-policy=no-user-gesture-required \\
        --user-data-dir="\$PROFILE" \\
        --unsafely-treat-insecure-origin-as-secure="\$SECURE" \\
        "\$URL/" >/dev/null 2>&1 &
    BROWSER_PID=\$!
    # Shown from a later address, the first is tried now and then: a USB
    # cable plugged in is taken.
    while kill -0 "\$BROWSER_PID" 2>/dev/null; do
        sleep 5
        if [ "\$URL" != "\${URLS[0]}" ] && answers "\${URLS[0]}"; then
            kill "\$BROWSER_PID" 2>/dev/null
        fi
    done
    wait "\$BROWSER_PID" 2>/dev/null
    sleep 2
done
EOF
chmod 755 "$BIN"

cat > "$DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=Vitral screen
Comment=Shows a Vitral sender's screen full screen
Exec=$BIN
X-GNOME-Autostart-enabled=true
EOF

# Raspberry Pi OS with labwc runs its own autostart file.
if [ -d "$(dirname "$LABWC")" ] || command -v labwc >/dev/null; then
    mkdir -p "$(dirname "$LABWC")"
    touch "$LABWC"
    grep -qF "$BIN" "$LABWC" || echo "$BIN &" >> "$LABWC"
fi

command -v curl >/dev/null || echo "Also install curl: sudo apt install curl" >&2
echo "Ready. At the next login this board shows $URL full screen."
echo "The first time, type on the computer the pairing code it shows."
if [ "${#URLS[@]}" -gt 1 ]; then
    # The page keeps its pairing for each address it is opened at.
    echo "Or, while $URL does not answer, the next that does: ${URLS[*]:1}."
    echo "The page pairs once at each address."
fi
if command -v raspi-config >/dev/null; then
    echo "So the screen never blanks: sudo raspi-config nonint do_blanking 1"
fi
echo "To start now without logging in again: $BIN &"
