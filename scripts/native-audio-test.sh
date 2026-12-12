#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The native receiver plays the computer's sound: vitral-demo sends a tone of
# 440 Hz (--audio-tone) to vitral-receiver, headless, which asks for the sound
# (--sound here) and plays it on the stand-in output that writes what it plays
# to a file (VITRAL_AUDIO_OUTPUT=file:...), as CI has no sound card. The file
# must hold the tone: about 440 rises through zero a second of sound, at about
# the loudness sent.
#
# Usage: scripts/native-audio-test.sh   (BUILD=debug to use a debug build)

set -euo pipefail
cd "$(dirname "$0")/.."
BUILD="${BUILD:-release}"
if [ "$BUILD" = release ]; then
    cargo build --release --quiet --bin vitral-receiver --bin vitral-demo
else
    cargo build --quiet --bin vitral-receiver --bin vitral-demo
fi
BIN="target/$BUILD"
OUT="$(mktemp -d)"
chmod 700 "$OUT"
trap '[ -n "${RECEIVER:-}" ] && kill "$RECEIVER" 2>/dev/null; rm -rf "$OUT"' EXIT
PORT=47433
CODE=318274

VITRAL_AUDIO_OUTPUT="file:$OUT/played.raw" "$BIN/vitral-receiver" --headless --once \
    --listen "127.0.0.1:$PORT" --identity-dir "$OUT/receiver" --pairing-code "$CODE" \
    --sound here > "$OUT/receiver.log" 2>&1 &
RECEIVER=$!
for _ in $(seq 100); do
    grep -q "listening" "$OUT/receiver.log" && break
    sleep 0.05
done
"$BIN/vitral-demo" --connect "127.0.0.1:$PORT" --width 640 --height 360 --fps 30 \
    --frames 120 --scenario idle --identity-dir "$OUT/sender" --pairing-code "$CODE" \
    --audio-tone 440 > "$OUT/demo.log" 2>&1
wait "$RECEIVER" || true
RECEIVER=""

if ! grep -q "audio: playing on" "$OUT/receiver.log"; then
    echo "native-audio-test: the receiver played nothing"
    cat "$OUT/receiver.log" "$OUT/demo.log" | tail -30
    exit 1
fi
python3 - "$OUT/played.raw" <<'CHECK'
import struct, sys

data = open(sys.argv[1], "rb").read()
left = [s[0] for s in struct.iter_unpack("<ff", data)]
sounding = [s for s in left if abs(s) > 1e-4]
if len(sounding) < 48000:
    sys.exit(f"native-audio-test: only {len(sounding) / 48:.0f} ms of sound played")
rises = sum(1 for a, b in zip(sounding, sounding[1:]) if a < 0 <= b)
hz = rises * 48000 / len(sounding)
rms = (sum(s * s for s in sounding) / len(sounding)) ** 0.5
print(f"native-audio-test: {len(sounding) / 48:.0f} ms of sound, {hz:.0f} Hz, rms {rms:.3f}")
if not 420 <= hz <= 460 or rms < 0.05:
    sys.exit("native-audio-test: the sound played is not the tone sent")
CHECK
grep -E "audio:" "$OUT/receiver.log" | head -5
