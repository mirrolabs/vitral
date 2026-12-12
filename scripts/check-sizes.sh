#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Fails if a source file has more than 500 lines (CLAUDE.md): each file holds
# one responsibility, small enough to read whole.
# Usage: scripts/check-sizes.sh

set -euo pipefail
cd "$(dirname "$0")/.."

LIMIT=500
status=0
while IFS= read -r file; do
    lines=$(wc -l < "$file")
    if [ "$lines" -gt "$LIMIT" ]; then
        echo "check-sizes: $file has $lines lines, more than $LIMIT"
        status=1
    fi
done < <(git ls-files '*.rs' '*.c' '*.h' '*.js' '*.cjs' '*.ts' '*.astro' '*.py' '*.sh' '*.html' '*.cpp')
[ "$status" -eq 0 ] && echo "check-sizes: every source file has $LIMIT lines or fewer"
exit "$status"
