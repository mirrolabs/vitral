#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Runs the lab (scripts/lab-test.cjs) in a headless Sway session: two
# devices served at once over WebTransport through a crowded Wi-Fi, while
# windows open and close on their monitors. Needs what scripts/sway-test.sh
# needs, the foot terminal, openssl, and the site built by
# scripts/build-pages.sh (in target/pages, or PAGES).
# Usage: [LINK=40,30,0.005,3] [ROUNDS=8] scripts/lab-test.sh
set -euo pipefail
cd "$(dirname "$0")/.."
exec scripts/sway-test.sh scripts/lab-test.cjs
