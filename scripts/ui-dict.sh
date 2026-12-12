#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Makes crates/vitral-codec/src/ui_dict.zstd, the Zstandard dictionary that
# packed updates on slow links may use (specification, section 5.6), from
# synthetic interface pictures only: text set in the Geist faces of
# crates/vitral-app/assets/fonts, toolbars, lists, menus, tabs and forms,
# drawn by crates/vitral-tools/src/ui_samples.rs from a fixed seed. No
# screen is captured. The same sources and Cargo.lock give the same file,
# byte for byte. When the file changes, the script compares it with the one
# it replaces on pictures neither was made from.
#
# A dictionary with other content must carry another identifier: raise
# UI_DICT_ID in crates/vitral-codec/src/zstd.rs (and in the specification),
# then run this again.
#
# Usage: scripts/ui-dict.sh
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=crates/vitral-codec/src/ui_dict.zstd
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
tool() { cargo run --quiet -p vitral-tools --bin vitral-ui-dict -- "$@"; }
tool train "$TMP/ui_dict.zstd"
if [ -f "$OUT" ] && cmp -s "$OUT" "$TMP/ui_dict.zstd"; then
    echo "$OUT is up to date"
    exit 0
fi
if [ -f "$OUT" ]; then
    cp "$OUT" "$TMP/previous.zstd"
    tool compare "$TMP/previous.zstd" "$TMP/ui_dict.zstd"
fi
cp "$TMP/ui_dict.zstd" "$OUT"
echo "wrote $OUT"
