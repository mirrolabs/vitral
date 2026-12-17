#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Fails if a program needs a newer glibc than the given version: a program
# linked on a newer system does not start on an older one, so the Linux
# package is built on the oldest system it supports, and this keeps it so.
# Usage: scripts/check-glibc.sh <version> <program>...

set -euo pipefail

most="$1"
shift
status=0
for program in "$@"; do
  needed=$(objdump -T "$program" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/^GLIBC_//' | sort -uV | tail -n 1)
  if [ "$(printf '%s\n%s\n' "$needed" "$most" | sort -V | tail -n 1)" != "$most" ]; then
    echo "$program needs glibc $needed, newer than $most" >&2
    status=1
  else
    echo "$program: glibc $needed"
  fi
done
exit "$status"
