#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Makes the probe streams of crates/vitral-video/src/gst/probes: one key
# frame of each codec, in the form the protocol carries (specification,
# section 5.14), of a 320 by 192 picture of four bands (red, green, blue,
# grey), with which the native receiver checks that a decoder decodes before
# it offers its codec (crates/vitral-video/src/gst/decode/choice.rs): in
# 4:2:0 for every codec, and in 4:4:4 for AV1 (High profile) and HEVC (Main
# 4:4:4). No encoder's banner goes into a stream.
#
# Needs GStreamer with openh264enc, x265enc, av1enc and vp9enc.
# Usage: scripts/video-probes.sh
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=crates/vitral-video/src/gst/probes
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$OUT"
python3 - "$TMP/picture.bgrx" <<'PICTURE'
import sys
bands = [(192, 64, 64), (64, 192, 64), (64, 64, 192), (128, 128, 128)]
row = b"".join(bytes((b, g, r, 0)) * 80 for (r, g, b) in bands)
open(sys.argv[1], "wb").write(row * 192)
PICTURE
# One picture, BGRx in memory, converted as the senders convert (BT.709).
src() {
    echo "filesrc location=$TMP/picture.bgrx blocksize=245760 num-buffers=1 \
        ! rawvideoparse format=bgrx width=320 height=192 framerate=30/1 \
        ! videoconvert ! video/x-raw,format=$1,colorimetry=bt709"
}
encode() {
    # shellcheck disable=SC2046
    gst-launch-1.0 -q $(src "$1") ! $2 ! filesink location="$OUT/$3"
}
H265="h265parse ! video/x-h265,stream-format=byte-stream,alignment=au"
AV1="av1parse ! video/x-av1,stream-format=obu-stream,alignment=tu"
X265="x265enc tune=zerolatency speed-preset=ultrafast option-string=info=0:repeat-headers=1"
AOM="av1enc cpu-used=8 usage-profile=realtime keyframe-max-dist=1"
encode I420 "openh264enc gop-size=1 ! h264parse config-interval=-1 \
    ! video/x-h264,stream-format=byte-stream,alignment=au" h264.bin
encode I420 "$X265 ! $H265" hevc.bin
encode Y444 "$X265 ! $H265" hevc-444.bin
encode I420 "$AOM ! $AV1" av1.bin
encode Y444 "$AOM ! $AV1" av1-444.bin
encode I420 "vp9enc deadline=1 keyframe-max-dist=1 ! vp9parse \
    ! video/x-vp9,alignment=super-frame" vp9.bin
ls -l "$OUT"
