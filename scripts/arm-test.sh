#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Runs scripts/web-test.cjs with the browser of an ARM board: Debian's
# Chromium for ARCH, in a Debian root under QEMU's user emulation. arm64
# (the default) is a 64-bit system, as on a Raspberry Pi 3, 4 or 5 or a
# recent Orange Pi; armhf is a 32-bit one, as on an older Raspberry Pi or an
# Orange Pi PC. It shows that the web receiver pairs and shows the sender's
# picture exactly on that architecture; it says nothing of speed, which
# only a real board can tell.
#
# Needs root, qemu-user-static (registered for the architecture with the F
# flag), debootstrap, a built web receiver (scripts/build-web.sh),
# vitral-demo and Playwright. The root is made once in ARM_ROOT (default
# target/arm-root-ARCH) and kept. Emulation is slow: the demo sends more
# frames (FRAMES, default 600) and the test waits longer (SLOW, default 4).
# Usage: sudo [ARCH=armhf] scripts/arm-test.sh
set -euo pipefail
cd "$(dirname "$0")/.."
ARCH="${ARCH:-arm64}"
ROOT="${ARM_ROOT:-target/arm-root-$ARCH}"
PORT_CDP=9333
if [ ! -x "$ROOT/usr/bin/chromium" ]; then
    debootstrap --arch="$ARCH" --variant=minbase \
        --include=chromium,dbus,dbus-x11,ca-certificates,fonts-dejavu-core \
        bookworm "$ROOT" http://deb.debian.org/debian
fi
cargo build --release --quiet --bin vitral-demo
for dir in proc sys dev dev/shm; do
    mountpoint -q "$ROOT/$dir" || mount --bind "/$dir" "$ROOT/$dir"
done
trap 'kill "${CHROME:-0}" 2>/dev/null || true; for d in dev/shm dev sys proc; do umount "$ROOT/$d" 2>/dev/null || true; done' EXIT
chroot "$ROOT" /usr/bin/chromium --headless=new --no-sandbox --no-zygote --in-process-gpu \
    --disable-dev-shm-usage --disable-crash-reporter \
    --remote-debugging-address=127.0.0.1 --remote-debugging-port="$PORT_CDP" \
    --user-data-dir=/tmp/vitral-arm about:blank > "target/arm-chromium-$ARCH.log" 2>&1 &
CHROME=$!
for _ in $(seq 1 300); do
    curl -s "http://127.0.0.1:$PORT_CDP/json/version" > /dev/null && break
    sleep 1
done
chroot "$ROOT" /usr/bin/chromium --version
CDP="http://127.0.0.1:$PORT_CDP" FRAMES="${FRAMES:-600}" SLOW="${SLOW:-4}" node scripts/web-test.cjs
