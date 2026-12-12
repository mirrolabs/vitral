#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Builds the web receiver into crates/vitral-web/dist, where senders started
# with --web find it. Needs the wasm32-unknown-unknown target and
# wasm-bindgen-cli of the same version as the wasm-bindgen crate:
#   rustup target add wasm32-unknown-unknown
#   cargo install wasm-bindgen-cli --version 0.2.130
#
# Usage: scripts/build-web.sh [--debug]

set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE=release
FLAGS=(--release)
if [ "${1:-}" = "--debug" ]; then
    PROFILE=debug
    FLAGS=()
fi

cargo build "${FLAGS[@]}" --quiet -p vitral-web --target wasm32-unknown-unknown
OUT=crates/vitral-web/dist
rm -rf "$OUT"
mkdir -p "$OUT"
# A release page leaves out the names of functions and the producers'
# section, about a quarter of the module, so it loads sooner; a debug build
# keeps them for readable stack traces.
STRIP=()
if [ "$PROFILE" = release ]; then
    STRIP=(--remove-name-section --remove-producers-section)
fi
wasm-bindgen --target web --no-typescript "${STRIP[@]}" --out-dir "$OUT" \
    "target/wasm32-unknown-unknown/$PROFILE/vitral_web.wasm"
cp crates/vitral-web/www/* "$OUT/"
# The offline service worker is a classic script, which cannot import
# files.js: the lists it exports go in place of sw.js's `// __FILES__` line.
sed -e '/^\/\/ SPDX-License-Identifier/d' -e 's/^export //' crates/vitral-web/www/files.js \
    > "$OUT/files.sw"
sed -i.bak -e "/^\/\/ __FILES__/{r $OUT/files.sw" -e 'd;}' "$OUT/sw.js" && rm "$OUT/sw.js.bak"
rm "$OUT/files.sw"
grep -q '^const CORE = \[' "$OUT/sw.js" || { echo "sw.js holds no list of files" >&2; exit 1; }
# The page and offline service worker carry the commit they were built from.
BUILD=$(git rev-parse --short=7 HEAD 2>/dev/null || echo dev)
sed -i.bak "s/__BUILD__/$BUILD/" "$OUT/index.html" && rm "$OUT/index.html.bak"
sed -i.bak "s/__BUILD__/$BUILD/" "$OUT/sw.js" && rm "$OUT/sw.js.bak"
# And asks for build.txt past every cache, to load a newer build at once.
echo "$BUILD" > "$OUT/build.txt"
echo "Web receiver built in $OUT ($(du -sh "$OUT" | cut -f1))"
