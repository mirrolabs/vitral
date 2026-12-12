#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Measures real applications running in vitral-compositor against a
# flat-framebuffer display (see crates/vitral-tools/src/bin/vitral-measure.rs).
# For every scenario, vitral-measure plays the receiver, drives the session
# with scripted input and reports the bytes Vitral sent next to the bytes a
# flat display would have sent for the same pictures.
#
# Needs: foot, mousepad and Chromium (set CHROMIUM to its path).
# Usage: scripts/measure-apps.sh [scenario...]
# Environment: WIDTH x HEIGHT (default 1920x1080), PORT (default 47430),
#              JSON (optional file that collects one result per line),
#              SNAPSHOTS (optional directory for the last picture of each one).

set -euo pipefail
cd "$(dirname "$0")/.."

WIDTH="${WIDTH:-1920}"
HEIGHT="${HEIGHT:-1080}"
PORT="${PORT:-47430}"
CHROMIUM="${CHROMIUM:-chromium}"
CODE=135790

OUT="$(mktemp -d)"
chmod 700 "$OUT"
export XDG_RUNTIME_DIR="$OUT/runtime"
mkdir -m 700 "$XDG_RUNTIME_DIR"
cleanup() { rm -rf "$OUT"; }
trap cleanup EXIT

cargo build --release --quiet --bin vitral-compositor --bin vitral-measure
BIN=target/release

# A long page for the browser scenarios.
PAGE="$OUT/page.html"
{
    echo '<!doctype html><meta charset="utf-8"><title>Article</title>'
    echo '<body style="font:18px/1.6 sans-serif;max-width:46em;margin:2em auto;padding:0 1em">'
    echo '<h1>An article to scroll</h1>'
    for i in $(seq 1 120); do
        echo "<p>Paragraph $i. Layers let a display keep what it has already received and"
        echo "apply only what changed, so moving or scrolling content costs a fraction of"
        echo "resending the picture. <a href=\"#\">A link</a>, <b>bold text</b> and an image:</p>"
        echo "<div style=\"height:60px;background:linear-gradient(90deg,hsl($((i * 37 % 360)),60%,60%),#fff)\"></div>"
    done
} > "$PAGE"

browser() {
    echo "$CHROMIUM" --ozone-platform=wayland --no-sandbox --no-first-run \
        --user-data-dir="$OUT/chromium" --window-size=1200,860 ${BROWSER_FLAGS:-} "file://$PAGE"
}

# name | application | script
scenario() {
    local name="$1" app="$2" script="$3"
    printf '%s\n' "$script" > "$OUT/$name.script"
    "$BIN/vitral-measure" --listen "127.0.0.1:$PORT" --pairing-code "$CODE" \
        --script "$OUT/$name.script" --label "$name" ${JSON:+--json "$JSON"} \
        ${SNAPSHOTS:+--snapshot "$SNAPSHOTS/$name.ppm"} &
    local measure=$!
    sleep 0.5
    "$BIN/vitral-compositor" --connect "127.0.0.1:$PORT" --width "$WIDTH" --height "$HEIGHT" \
        --identity-dir "$OUT/sender" --pairing-code "$CODE" --once -- sh -c "exec $app" \
        > "$OUT/$name.log" 2>&1 &
    local compositor=$!
    wait "$measure" || { cat "$OUT/$name.log"; exit 1; }
    kill "$compositor" 2>/dev/null || true
    wait "$compositor" 2>/dev/null || true
    rm -rf "$OUT/sender" "$OUT/chromium"
}

TEXT="Layers let a display keep what it already has and apply only what changed. "

run() {
    case "$1" in
    terminal-output)
        scenario "$1" "foot sh -c 'sleep 3; seq -f \"%g lorem ipsum dolor sit amet, consectetur adipiscing elit\" 1 100000 | while read -r l; do echo \"\$l\"; sleep 0.005; done'" \
            "wait 4000
mark
wait 10000
end" ;;
    terminal-typing)
        scenario "$1" "foot cat" \
            "wait 2000
click 400 300
mark
type 8 $TEXT$TEXT
end" ;;
    editor-typing)
        scenario "$1" "mousepad" \
            "wait 3000
click 400 300
mark
type 8 $TEXT$TEXT
end" ;;
    browser-scrolling)
        scenario "$1" "$(browser)" \
            "wait 10000
move 600 600
mark
wheel 1 80 100
end" ;;
    window-drag)
        scenario "$1" "mousepad" \
            "wait 3000
mark
drag 300 66 1100 600 3000
wait 500
end" ;;
    browser-window-drag)
        scenario "$1" "$(browser)" \
            "wait 10000
mark
drag 700 68 1300 400 3000
wait 500
end" ;;
    *) echo "unknown scenario: $1" >&2; exit 1 ;;
    esac
}

ALL=(terminal-output terminal-typing editor-typing browser-scrolling window-drag browser-window-drag)
for s in "${@:-${ALL[@]}}"; do
    run "$s"
done
