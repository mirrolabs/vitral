#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Puts Vitral's display driver, which extending needs on Windows
# (docs/windows.md, The display driver), beside a Windows package, in a
# `driver` folder: the files the Display driver workflow built
# (drivers/windows), unsigned; vitral-windows signs them for the computer
# that installs them.
#
# With --fingerprints, prints instead what vitral-windows is built with
# (VITRAL_DISPLAY_DRIVER_SHA256): the files' SHA-256 fingerprints, so that the
# program refuses a changed copy.
#
# Usage: scripts/windows-driver.sh <package-dir> <built-driver-dir>
#        scripts/windows-driver.sh --fingerprints <built-driver-dir>
set -euo pipefail

FILES=(VitralDisplay.inf VitralDisplay.dll VitralDisplay.cat)

if [ "${1:-}" = --fingerprints ]; then
  BUILT="$2"
  line=""
  for name in "${FILES[@]}"; do
    sum="$(sha256sum "$BUILT/$name" | cut -d' ' -f1)"
    line="${line:+$line;}$name=$sum"
  done
  echo "$line"
  exit 0
fi

OUT="$1/driver"
BUILT="$2"
mkdir -p "$OUT"
for name in "${FILES[@]}"; do
  [ -f "$BUILT/$name" ] || { echo "windows-driver: $BUILT/$name is missing" >&2; exit 1; }
  cp "$BUILT/$name" "$OUT/$name"
done
echo "windows-driver: the driver is in $OUT"
