# Video layers in 4:4:4

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** implemented as far as it can be tested without a GPU: the protocol, the
browser's offer, the choice on the sender and the Linux GStreamer path. Not yet
verified on an NVIDIA or Intel GPU, nor on Windows, which stays 4:2:0
([What needs a GPU](#what-needs-a-gpu)). See [`video.md`](video.md) for video layers in
general.

## Why

Video layers are coded in 4:2:0: one chroma sample for each block of 2 by 2 pixels.
A film does not suffer from it; a screen does. Coloured text, thin coloured lines and
the sub-pixel edges of glyphs that pass under a video layer while something moves
(a page scrolled, a window dragged) bleed their colour into the pixels around them,
and look blurred until the exact picture replaces the video. In 4:4:4 every pixel keeps
its chroma, so text that moves under the video stays sharp.

## The rule

4:4:4 is used only where both sides code it in hardware, and 4:2:0 everywhere else:

- A receiver offers 4:4:4 for a codec only when its decoder for the 4:4:4 stream is a
  hardware one, and that codec's 4:2:0 decoder is a hardware one too. A 4:4:4 offer
  never changes which codec a link takes: the codec is chosen first, as before (AV1,
  HEVC, VP9, H.264); 4:4:4 is then used only if it was negotiated for that codec.
- A sender offers 4:4:4 for a codec only when the hardware encoder it would use for that
  codec in 4:2:0 takes 4:4:4 pictures. It never switches to another encoder, another
  GPU or the processor to get 4:4:4.
- The bit rate is the same as for 4:2:0: 4:4:4 never sends more bits.
- A step that refuses 4:4:4 (the encoder, its caps negotiation, the decoder) falls back
  to 4:2:0 for the link, never to software.

The cost that remains is the size of the pictures handed to the encoder: a 4:4:4
picture of 8 bits is 3 bytes a pixel, against 1.5 for NV12 or I420. That is a memory
copy, not coding, but it must be measured on a real GPU before the default is decided
(see [What needs a GPU](#what-needs-a-gpu)).

## Codec strings

Only 8 bits per sample, as for 4:2:0. The level stays the one used for 4:2:0
(5.1, which covers 4K).

| Codec | 4:2:0 (as now) | 4:4:4 |
|-------|----------------|-------|
| AV1 | `av01.0.13M.08` (Main) | `av01.1.13M.08.0.000.01.01.01.0` (High profile, `seq_profile` 1) |
| HEVC | `hvc1.1.6.L153.B0` (Main) | `hvc1.4.10.L153.9E.08` (Format Range Extensions, Main 4:4:4) |

- **AV1** (AV1-ISOBMFF, section 5, "codecs parameter string"): profile `1` is High,
  which is 4:4:4 only. The optional fields are all or none; they are given, so that
  `chromaSubsampling` says `000` (4:4:4) rather than the default `110` (4:2:0), with
  BT.709 colours in limited range, as the senders convert the pictures.
- **HEVC** (ISO/IEC 14496-15, section E.3): `general_profile_idc` 4 (Range Extensions),
  compatibility flag 4 (`10` in the reversed-bit hexadecimal form), Main tier, level
  153 (5.1). The constraint bytes say which RExt profile: `9E` is
  progressive, frame-only, and `general_max_12bit`, `max_10bit` and `max_8bit` set with
  `max_422chroma` clear; `08` has `max_420chroma` and `max_monochrome` clear and
  `lower_bit_rate` set. That is Main 4:4:4 (8 bits), as in table A.2 of H.265. Chromium
  parses this form into the RExt profile, 8 bits, 4:4:4
  (`media/base/video_codec_string_parsers.cc`, with the same constraint bytes in its
  tests at level 93).

VP9 profile 1 and H.264 High 4:4:4 Predictive also code 4:4:4, but no GPU that Vitral's
senders use encodes them in hardware: they are left out.

## Negotiation

The smallest change that keeps every existing peer working:

- **Two capability bits** (section 4.2 of the specification): bit 20 `VIDEO_AV1_444`
  and bit 21 `VIDEO_HEVC_444`. Receiver: it decodes 4:4:4 streams of that codec.
  Sender: it may encode them. Each is used only together with the codec's own bit.
  Peers that do not know them send them as zero and ignore them, as for any reserved
  bit.
- **The layer says its chroma**: the highest bit of `VideoCreate`'s `codec` byte (section
  5.14). Clear, the stream is 4:2:0, as before; set, it is 4:4:4. A sender sets it only
  if the codec's 4:4:4 bit was negotiated; a receiver treats it otherwise, or with VP9
  or H.264, as a protocol error. No message grows, and no existing value changes
  meaning.

The receiver must know the chroma before the first frame, because a browser's decoder is
configured with a codec string, and a hardware decoder set up for Main may refuse a
Range Extensions stream. The stream alone cannot tell it in time. The layer says it
rather than the link, because an encoder may refuse 4:4:4 when it starts (see below),
after the link has negotiated it: that layer then goes in 4:2:0 with the bit clear.

## How the sender chooses

1. **At start**, `vitral_video::encoder_caps_444()` gives the 4:4:4 bits of the codecs
   whose first hardware encoder (the one 4:2:0 would use) takes a 4:4:4 picture. On
   Linux that is read from the GStreamer element's sink pad template, which NVIDIA's
   and VA-API's elements build from what the GPU and its driver say:
   - NVIDIA (`nvcudah265enc`, `nvautogpuh265enc`, and the older `nvh265enc`) lists `Y444`
     only where the GPU's NVENC reports `yuv444_encode`, and codes it in the HEVC
     Range Extensions profile when the caps after it ask for `main-444`
     (`sys/nvcodec/gstnvh265encoder.cpp`). NVIDIA's AV1 element codes the Main profile
     only (`gstnvav1encoder.cpp`: "main profile only for now"), so NVIDIA offers 4:4:4
     for HEVC only.
   - VA-API (`vah265enc`, `vah265lpenc`, `vaav1enc`, `vaav1lpenc`) lists the surface
     formats of every profile the driver offers on that entry point. A 4:4:4 profile
     (`VAProfileHEVCMain444`, `VAProfileAV1Profile1`) brings a 4:4:4 format, `VUYA`
     (VA's `AYUV`) on Intel, and the element chooses the 4:4:4 profile when given such
     a picture and `main-444` or `high` is asked after it (`sys/va/gstvah265enc.c`,
     `gstvaav1enc.c`). Whether a GPU does is what its driver lists (`vainfo` shows
     `VAProfileHEVCMain444` with an encoding entry point): some recent Intel GPUs do,
     for HEVC; a GPU or driver that offers no 4:4:4 encoding profile, as AMD's and old
     ones, lists no 4:4:4 format and stays 4:2:0.
   - Software encoders (`x265enc`, `av1enc`) take 4:4:4 too, but are never used for it.
   - Windows stays 4:2:0 (see [Windows](#windows)).
2. **In `Hello`**, the sender adds those bits to its codecs (`--video-444 off` leaves
   them out).
3. **For each layer**, the engine gives the chroma: 4:4:4 if the codec chosen for the
   link has its 4:4:4 bit negotiated and has not been given up for this link
   (`Engine::video_chroma`). The encoder is asked for it.
4. **The encoder starts in 4:4:4 or says it did not.** If the element does not take a
   4:4:4 picture, the pipeline does not link, the caps are refused, or the first picture
   does not come out as a 4:4:4 stream (the parser's `chroma-format`), the same element
   is started again in 4:2:0. `Encoder::chroma()` says what it codes.
5. **The layer is made with the encoder's chroma**, so the bit in `VideoCreate` always
   matches the stream. An encoder that fell back makes the sender give up 4:4:4 for
   that codec on that link (`Engine::avoid_444`), so later layers do not try again.

## How frames are converted

Pictures are XRGB8888, as everywhere in Vitral.

- **Linux.** A caps filter after `videoconvert` says the pictures the encoder is given:
  in 4:2:0, `video/x-raw,format={NV12,I420}`; in 4:4:4,

  ```text
  appsrc (BGRx) ! videoconvert ! video/x-raw,format=Y444 ! <encoder> ! video/x-h265,profile=main-444 ! h265parse ! ...
  ```

  with the first 4:4:4 format the element's template lists (`Y444` for NVIDIA, `VUYA` for
  Intel's VA-API), and `profile=high` for AV1. `videoconvert` converts BGRx to it on the
  processor, as it converts to NV12. A 4:4:4 picture has no chroma to average; it is
  twice the bytes of a 4:2:0 one. (Before this, the 4:2:0 pipeline named no format,
  and x265, which lists `Y444` first, coded HEVC Range Extensions for receivers told
  Main: the 4:2:0 filter fixes that.)
- **Browser.** Nothing changes: the decoder hands a `VideoFrame` in whatever format it
  decodes to, and the page draws it as it draws 4:2:0 pictures.
- **Windows** (when it comes): a hardware encoder would be offered Media Foundation's
  packed 4:4:4 input type, `MFVideoFormat_AYUV`, with the
  `eAVEncH265VProfile_Main_444_8` or `eAVEncAV1VProfile_High_444_8` profile; the
  conversion from XRGB would be a per-pixel matrix like the one to NV12
  (`vitral-win32::nv12`), without the averaging. Whether the encoders take it is the
  check described under [Windows](#windows).

## The browser

- `probeCodecs` (`crates/vitral-web/www/decoders.js`) asks
  `VideoDecoder.isConfigSupported` for the 4:4:4 string with
  `hardwareAcceleration: 'prefer-hardware'` only. The 4:4:4 bit is offered when that
  answer is `supported: true` and the codec's 4:2:0 string was supported with
  `prefer-hardware` as well. The fallback without a preference, which accepts software
  decoding, is never tried for 4:4:4, nor is `?video=software`'s `prefer-software`.
  `?video=<codec>` and `?video=off` limit 4:4:4 as they limit the codecs, and
  `?without=hevc-444` (or `av1-444`) leaves it out.
- A 4:4:4 layer's decoder is configured with `prefer-hardware`, and keeps it: where a
  4:2:0 decoder that fails is started again without a preference, a 4:4:4 one is not.
  If it cannot be configured, or fails three times in a row, the page stops offering
  4:4:4 and links again, so that the sender goes on in 4:2:0. That costs a new link,
  once; it never costs a software decoder.

## The native receiver

- On Linux, `vitral-receiver` offers a codec's 4:4:4 bit only where the decoder chosen
  for its 4:2:0 layers is a hardware one (`crates/vitral-video/src/gst/decode/choice.rs`)
  and that same decoder decodes the codec's 4:4:4 probe stream (AV1 High, HEVC Main
  4:4:4) back to its picture. A decoder of the processor is never given a 4:4:4 layer.
- If a 4:4:4 layer's decoder does not start or fails once, the receiver offers no 4:4:4
  from then on and ends the link, so that the sender links again in 4:2:0.
- On Windows it offers no 4:4:4: Media Foundation's decoders are given 4:2:0 only.

## Windows

Media Foundation's encoders are set up with an NV12 input type and the Main profile
(`crates/vitral-win32/src/video/setup.rs`, `format.rs`). Whether the hardware encoders
of Intel, AMD and NVIDIA accept a 4:4:4 input type (`MFVideoFormat_AYUV`) with a 4:4:4
profile cannot be checked without a Windows PC, and many hardware encoders do not.
Windows therefore announces no 4:4:4 bit: its encoders always say 4:2:0. The check to
make on a Windows PC: for each hardware encoder `MFTEnumEx` lists, set the output type
with the 4:4:4 profile, then `SetInputType` with `MFVideoFormat_AYUV`; only an encoder
that takes both, and codes a picture that a hardware decoder decodes as 4:4:4, may
offer it, as `vitral-windows --check-video` does for 4:2:0.

## What can be tested where

| What | Where | How |
|------|-------|-----|
| Capability bits, the `VideoCreate` chroma bit, the receiver's checks | anywhere | `cargo test -p vitral-proto -p vitral-receiver-core` |
| The engine's choice (4:4:4 only when both offer it, never with VP9 or H.264) | anywhere | `cargo test -p vitral-engine` |
| The sender's offer and its fallback on an encoder that refuses | anywhere | `cargo test -p vitral-sender` |
| The GStreamer 4:4:4 pipeline, and its fallback when caps are refused | Linux with GStreamer | `cargo test -p vitral-video`: with `x265enc` and `av1enc` (software, used only by the tests for 4:4:4) and an element that takes no 4:4:4 picture (`svtav1enc`) |
| The browser's offer rule | a browser | `node scripts/video-444-test.cjs`, with WebCodecs' answers stubbed |
| The native receiver's offer rule and its link again in 4:2:0 | anywhere | `cargo test -p vitral-video offer` and `cargo test -p vitral-receiver video` |

### What needs a GPU

- **NVIDIA** (a GPU whose NVENC encodes HEVC 4:4:4): that `nvcudah265enc` lists `Y444`,
  starts in `main-444`, keeps the latency and bit rate of 4:2:0, and that the
  processor and GPU load of the sender (the Y444 upload) stays within that of 4:2:0.
- **Intel** (a GPU whose driver lists `VAProfileHEVCMain444` for encoding): that
  `vah265enc` or `vah265lpenc` lists `VUYA` and codes `main-444`; an Intel GPU without
  it, and an AMD one, must stay 4:2:0 by themselves.
- **Receivers**: which browsers and devices answer `supported` for the 4:4:4 strings
  with `prefer-hardware` (Chromium with VA-API, D3D11 or VideoToolbox; phones), and
  that their decoding time and temperature stay those of 4:2:0. A device whose hardware
  decoder is slower in 4:4:4 must be left out, in the page, before the default is on.
- **Native receivers**: which GStreamer decoders decode the 4:4:4 probe streams in
  hardware (`vah265dec` with a driver that lists `VAProfileHEVCMain444` for decoding;
  `nvh265dec` on NVIDIA GPUs whose NVDEC decodes HEVC 4:4:4), and that their pictures
  are those of the stream.
- **Windows**: the check above, on PCs with Intel, AMD and NVIDIA GPUs.
