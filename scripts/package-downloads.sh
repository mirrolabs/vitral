#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Packs the downloads the website offers (its Download section) from the
# artifacts of the Binaries workflow, into <out>/download:
#   vitral-windows-x86_64.zip     the application for Windows, with the
#                                 virtual display driver and the web receiver
#   vitral-linux-x86_64.tar.gz    the application for Linux, with
#                                 vitral-display and the web receiver
# Each holds the programs people use (not the demo sender), a short guide
# in Spanish and English ("LEEME - README.txt", from
# scripts/download-readme/) and the licenses.
#   SHA256SUMS                    their SHA-256, to check a download
# Each archive holds one folder, `vitral`. The packages are built by the
# Pages workflow and published with the site, and by the Release workflow
# for a GitHub release (docs/releasing.md), whose installers depend on these
# names; they are never committed.
#
# Usage: scripts/package-downloads.sh <artifacts-dir> <out>
#   <artifacts-dir> holds vitral-windows-x86_64/ and vitral-linux-x86_64/, as
#   actions/download-artifact leaves them.
set -euo pipefail

HERE="$(cd "$(dirname "$0")/.." && pwd)"
ARTIFACTS="$(cd "$1" && pwd)"
OUT="$2/download"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

for platform in windows-x86_64 linux-x86_64; do
    from="$ARTIFACTS/vitral-$platform"
    if [ ! -d "$from" ]; then
        echo "package-downloads: $from is missing" >&2
        exit 1
    fi
    rm -rf "$WORK/vitral"
    cp -R "$from" "$WORK/vitral"
    # A package for people who use Vitral: the demo sender is a tool for
    # measuring, and README.md is the developers' page; a short guide to
    # starting takes its place.
    rm -f "$WORK/vitral/vitral-demo" "$WORK/vitral/vitral-demo.exe" "$WORK/vitral/README.md"
    # The artifact's checksums list what was just left out; the packages'
    # own are in SHA256SUMS beside them.
    rm -f "$WORK/vitral/SHA256SUMS"
    for file in LICENSING.md LICENSES/AGPL-3.0-only.txt THIRD_PARTY_LICENSES.txt; do
        [ -f "$WORK/vitral/$file" ] || { echo "package-downloads: $file is missing" >&2; exit 1; }
    done
    case "$platform" in
        windows-*)
            for program in vitral.exe vitral-windows.exe; do
                [ -f "$WORK/vitral/$program" ] || { echo "package-downloads: $program is missing" >&2; exit 1; }
            done
            # Windows' Notepad and Explorer expect CRLF line endings.
            sed 's/$/\r/' "$HERE/scripts/download-readme/windows.txt" > "$WORK/vitral/LEEME - README.txt"
            (cd "$WORK" && rm -f "$OUT/vitral-$platform.zip" && zip -qr -X "$OUT/vitral-$platform.zip" vitral)
            ;;
        linux-*)
            for program in vitral vitral-display; do
                [ -f "$WORK/vitral/$program" ] || { echo "package-downloads: $program is missing" >&2; exit 1; }
            done
            cp "$HERE/scripts/download-readme/linux.txt" "$WORK/vitral/LEEME - README.txt"
            # Artifacts do not keep the executable bit.
            for program in vitral vitral-display vitral-receiver; do
                if [ -f "$WORK/vitral/$program" ]; then chmod 755 "$WORK/vitral/$program"; fi
            done
            tar -C "$WORK" --owner=0 --group=0 --numeric-owner -czf "$OUT/vitral-$platform.tar.gz" vitral
            ;;
    esac
done
(cd "$OUT" && sha256sum vitral-windows-x86_64.zip vitral-linux-x86_64.tar.gz > SHA256SUMS)
echo "Downloads packed in $OUT:"
(cd "$OUT" && ls -l)
