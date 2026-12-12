#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Builds what vitral.sh serves (docs/browser-link.md, Publishing): the website
# at the root and the browser receiver under /receiver/, with
# /receiver/files.sha256 listing the SHA-256 of every file of the receiver, so
# that anyone can compare the published page with a build of the same commit,
# and /CNAME naming the domain GitHub Pages serves it at.
#
# Needs what scripts/build-web.sh needs, and Node.js 22 for the website.
#
# Usage: scripts/build-pages.sh [output directory, default target/pages]

set -euo pipefail
cd "$(dirname "$0")/.."
OUT="${1:-target/pages}"
DOMAIN=vitral.sh

scripts/build-web.sh
(cd website && npm ci --silent && npm run build --silent)

rm -rf "$OUT"
mkdir -p "$OUT"
cp -R website/dist/. "$OUT/"
if [ -e "$OUT/receiver" ]; then
    echo "the website already has a /receiver/ path" >&2
    exit 1
fi
cp -R crates/vitral-web/dist "$OUT/receiver"
(cd "$OUT/receiver" && find . -type f ! -name files.sha256 | sed 's|^\./||' | LC_ALL=C sort \
    | xargs sha256sum > files.sha256)
echo "$DOMAIN" > "$OUT/CNAME"
echo "Site for $DOMAIN built in $OUT; the receiver's file hashes are in $OUT/receiver/files.sha256"
