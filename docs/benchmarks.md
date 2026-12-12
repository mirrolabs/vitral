# Benchmarks

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

## Method

`vitral-bench` simulates a 1920×1080 desktop with a background, three windows (an
editor, a document and a video area) and a moving cursor. For each activity it runs the
same sequence of frames through two senders:

- **Layered (Vitral):** one layer per surface; positions are placements; scrolling is an
  in-layer copy followed by an update of the exposed strip.
- **Flat baseline:** the whole screen is composed into one picture per frame, the
  changed area is found by comparison with the previous picture, and that area is sent.
  It uses the same engine and the same LZ4 compression, restricted to a single
  full-screen layer and without in-layer copies, as a plain flat display works. The
  cursor is sent separately in both cases.

The layered output is fed to a receiver core, and every frame is compared pixel by pixel
with a reference composition. The first frame, which carries the initial desktop, is
excluded from the averages.

Reproduce with:

```sh
cargo run --release --bin vitral-bench -- --frames 120
```

## Results

Measured with protocol version 0, 120 frames per activity, bandwidth expressed at
60 frames per second.

| Activity | Layered KB/frame | Flat KB/frame | Reduction | Layered Mbit/s | Flat Mbit/s |
|----------|-----------------:|--------------:|----------:|---------------:|------------:|
| Idle | 0.0 | 0.0 | — | 0.02 | 0.02 |
| Typing | 6.9 | 6.9 | 0 % | 3.39 | 3.39 |
| Scrolling | 10.4 | 176.0 | 94 % | 5.10 | 86.53 |
| Window drag | 0.1 | 213.7 | > 99 % | 0.03 | 105.02 |
| Video | 932.2 | 932.2 | 0 % | 458.21 | 458.21 |

Every frame of every activity was reproduced exactly by the receiver.

## Interpretation

- Layering removes the cost of moving and scrolling content, which dominates ordinary
  desktop use.
- When only a small area changes inside one surface (typing), both approaches send the
  same bounding box.
- Video is incompressible for a lossless general-purpose codec. It is out of scope for
  version 0 and will be handled by video layers (stage 6).

## Real applications

`vitral-measure` plays the receiver for `vitral-compositor` running real applications,
and drives them with scripted input. For every frame it counts the bytes Vitral sent and
feeds the same composed picture to two flat senders built on the same engine and codec:

- **Flat:** a plain flat display, which sends the changed area of the picture.
- **Flat + copies:** a flat display that also detects scrolling and sends it as an
  in-layer copy, as the Vitral engine does inside each layer.

Applications: Chromium (browser), Mousepad (GTK text editor) and foot (terminal), on a
1920×1080 output. Bandwidth is the average over the measured part of each scenario.

| Scenario | Vitral | Flat | Less than flat | Flat + copies | Less than flat + copies |
|----------|-------:|-----:|---------------:|--------------:|------------------------:|
| Browser: drag the window | 0.25 Mbit/s | 66.8 Mbit/s | 99.6 % | 66.8 Mbit/s | 99.6 % |
| Editor: drag the window | 0.01 Mbit/s | 6.5 Mbit/s | 99.8 % | 6.5 Mbit/s | 99.8 % |
| Browser: scroll with the wheel | 8.5 Mbit/s | 75.4 Mbit/s | 88.7 % | 8.5 Mbit/s | 0 % |
| Terminal: output scrolling | 1.9 Mbit/s | 2.7 Mbit/s | 31.2 % | 1.9 Mbit/s | 0 % |
| Editor: typing | 1.0 Mbit/s | 1.0 Mbit/s | 0 % | 1.0 Mbit/s | 0 % |
| Terminal: typing | 0.02 Mbit/s | 0.02 Mbit/s | 0 % | 0.02 Mbit/s | 0 % |

- Moving windows is where layers win outright: the flat senders must resend everything
  the window uncovers and covers, while Vitral sends a placement.
- Scrolling is saved by in-layer copies. Applications redraw their whole content when
  they scroll, so the engine finds the rows the receiver already has, shifted, and
  copies them; only the uncovered rows are sent. A flat display that detected scrolling
  the same way would save as much, which the last column shows.
- Typing changes a small area, and every method sends the same pixels.

Applications that draw with the GPU (Chromium, GTK 4) fall back to shared-memory buffers
in `vitral-compositor` and work unchanged; their pixels are read from memory, not from
the GPU.

Reproduce with (needs foot, Mousepad and Chromium):

```sh
CHROMIUM=/path/to/chromium scripts/measure-apps.sh
```

## Browser receiver

`vitral-demo` at 1920×1080 and 60 frames per second, 300 frames per activity, on the
same machine: once to the native receiver (`vitral-receiver --headless`) over TCP, once
to the web receiver in Chromium over WebSocket. The round trip runs from sending a frame
to receiving its acknowledgement, which receivers send once the frame is decoded.

| Activity | Native fps | Native round trip (p50) | Browser fps | Browser round trip (p50) |
|----------|-----------:|------------------------:|------------:|-------------------------:|
| Window drag | 59.6 | 3.2 ms | 59.0 | 3.0 ms |
| Scrolling | 59.6 | 3.8 ms | 59.6 | 4.5 ms |
| Typing | 59.6 | 3.4 ms | 59.6 | 3.3 ms |
| Video (uncompressed, 456 Mbit/s) | 59.6 | 6.7 ms | 54.7 | 34 ms |

The browser keeps up with the native receiver for desktop use. Uncompressed video is
beyond what the browser decodes in time, as expected until video layers (stage 6).

## End-to-end check over TCP

`vitral-demo` streaming to `vitral-receiver --headless` on the same machine (loopback),
1920×1080 at 60 frames per second, sustained 60 frames per second with a median round
trip of about 3 ms, including composition on the receiver. Loopback results do not
include physical link latency: they measure the software alone. The figures the website
gives come from the measurements over Wi-Fi below.

## Over Wi-Fi, with video

Sender: a laptop with Intel UHD Graphics 630 and an NVIDIA GeForce GTX 1050, Ubuntu
24.04, GNOME 46. Receiver: Chrome on a Windows laptop, on the same home Wi-Fi network
(band and distance not recorded). Link: WebTransport, the receiver page loaded from the
published website over HTTPS. Each row is the range of the per-second figures `--stats`
printed over about ten seconds.

The round trip runs from sending a frame to receiving the receiver's acknowledgement,
which the receiver sends once it has applied the frame, decoding included. It does not
include the display's own delay, so it is not the full "glass to glass" latency.

`vitral-demo --scenario video`, a 1920×1080 output with a 652×366 video window:

| Video window sent as                               | Frames/s | Mbit/s  | Round trip, median |
|----------------------------------------------------|---------:|--------:|-------------------:|
| lossless updates (`--video off`)                   | 26–29    | 195–221 | 92–103 ms          |
| AV1 or VP9, processor (`--video software`)         | 43–57    | 6.9–8.9 | 10–32 ms           |
| H.264, Intel GPU (`vah264lpenc`)                   | 47–60    | 1.4–4.3 | 15–41 ms, mostly 15–17 |
| H.264, NVIDIA GPU (`nvh264enc`)                    | 49–60    | 1.3–1.5 | 14–39 ms, mostly 14–27 |

`vitral-display --mirror --refresh 120`, the sender's 1920×1080 desktop with a video
playing in a browser window of about 1312×800: once the area became a video layer
(H.264, Intel GPU), 0.2–2.6 Mbit/s, a round trip median of 13–26 ms and a processing
median (from GNOME's picture to its sending) of 12–17 ms. Before, while the area was
still sent losslessly, up to 210 Mbit/s.

The website rounds these to about 60 frames per second and about 15 ms round trip over
Wi-Fi, with a video on screen.

## Glass to glass

The round trip above stops when the receiver has applied a frame. What a user sees
also includes the receiver's display. To measure the whole of it:

1. On the sender, open `scripts/latency-clock.html` in a browser, full screen, on the
   monitor that is shared (with `vitral-display --mirror`, the primary one). It shows the
   seconds and milliseconds since it opened, and a bar that sweeps once a second.
2. On the receiver, show that monitor. Put the receiver next to the sender's screen.
3. Photograph both screens at once with a fast shutter, or film them in slow motion.
4. In each photo, the sender's reading minus the receiver's is the latency, glass to
   glass. Take at least 20 photos and give the median, with the conditions: devices,
   link, codec, refresh rate.

Each screen shows a new reading once per refresh, every 16.7 ms at 60 Hz, so a single
photo is off by up to that much; the median of many photos is not. The sender's own
display delay counts on its side too, so the result is how much later the receiver
shows a picture than the sender's own screen does. The clock changes every frame over a
large area, so `vitral-display` sends it as a video layer after about a second; with
`--video off` the same measurement covers lossless updates.

## The dictionary of packed updates

On slow links, packed updates of 1 024 to 65 536 pixels may be compressed with a
Zstandard dictionary built into every receiver (`crates/vitral-codec/src/ui_dict.zstd`;
specification, section 5.6). The sender keeps whichever is smaller, with or without
it, so the dictionary can only save bytes.

The dictionary is made from synthetic pictures only, never from captures of a screen:
`crates/vitral-tools/src/ui_samples.rs` draws prose and code in the Geist faces the
application bundles (with grey or subpixel smoothing), toolbars, lists, menus, tabs
and forms, in light and dark themes, from a fixed seed. Of those it keeps the pictures
of more than 16 colours, which packed updates store as planes, and trains a 16 KiB
dictionary on their planes with the Zstandard library pinned in `Cargo.lock`.
`scripts/ui-dict.sh` makes it again, byte for byte, and `vitral-ui-dict show <folder>`
writes the first pictures as PPM files to look at.

`vitral-ui-dict compare` compresses 400 other pictures of the same kinds, which the
dictionary was not made from. With the current dictionary (`0x56540001`), against
Zstandard without a dictionary:

| Pictures | Without | With the dictionary |
|---|---:|---:|
| 1 024 to 4 096 pixels | 52 364 B | 50 839 B (−2.9 %) |
| 4 097 to 16 384 pixels | 517 006 B | 511 912 B (−1.0 %) |
| 16 385 to 65 536 pixels | 2 097 281 B | 2 086 579 B (−0.5 %) |

The gain is largest for small updates, such as a line being typed, where Zstandard
alone has the least to learn from.
