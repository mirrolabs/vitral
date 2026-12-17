# Architecture

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

## Goals

1. **Send as little as possible.** Content the receiver already has never travels
   again; moving, restacking or scrolling content costs a few bytes.
2. **Low latency.** The cursor never waits behind pixel data, frames are presented as
   soon as they are complete, and nothing is buffered without need.
3. **Small, safe receivers.** A receiver is a cache and a compositor. It must run on a
   phone or a single-board computer and must survive any input a peer can send.
4. **Hardware independence.** The sender works with or without a GPU; hardware
   acceleration is used when available, never required.

## Components

```
                 ┌────────────────────────── sender ───────────────────────────┐
 compositor ───► │ integration ──► vitral-engine ──► vitral-transport (writer) │ ──┐
                 └─────────────────────────────────────────────────────────────┘   │ USB or
                 ┌───────────────────────── receiver ──────────────────────────┐   │ network
 display ◄────── │ application ◄── vitral-receiver-core ◄── vitral-transport   │ ◄─┘
                 └─────────────────────────────────────────────────────────────┘
```

| Crate | Responsibility |
|-------|----------------|
| `vitral-proto` | Message types, encoding, decoding and framing. No I/O policy. |
| `vitral-codec` | Pixel encodings and pixel helpers shared by both sides. |
| `vitral-transport` | Links. Each link exposes a `MessageWriter` and a `MessageReader`. |
| `vitral-engine` | Sender state. Mirrors the receiver cache, finds what changed, queues messages. |
| `vitral-receiver-core` | Receiver state. Layer cache, compositor, cursor, resource limits. |
| `vitral-receiver` | Desktop receiver application (window or headless). |
| `vitral-tools` | Benchmarks, demo sender, synthetic desktop scenes and measurements. |
| `vitral-web` | Receiver for web browsers, compiled to WebAssembly. The link and the receiver core run in a Web Worker; the page draws and takes input. |
| `vitral-display` | A receiver as a monitor of a Linux desktop: GNOME and KDE Plasma 6, recorded through PipeWire; Sway, Hyprland and labwc, recorded through screencopy. |
| `vitral-compositor` | Wayland compositor whose screen is a receiver (Linux). |
| `vitral-sender` | What every sender shares: links to receivers, input, `--stats`; GNOME's interfaces behind the `gnome` feature. |
| `vitral-windows` | A receiver as a monitor of a Windows computer, extended through Vitral's display driver or mirrored. |
| `vitral-win32` | The calls to Windows no safe library offers; the only crate with `unsafe` code. |
| `vitral-video` | Video encoding and decoding for video layers, through the system's codecs: GStreamer on Linux, Media Foundation on Windows. Vitral bundles no codec. |
| `vitral-audio` | The computer's sound, recorded and coded as Opus for the receivers. |
| `vitral-app` | The application, `vitral`, which runs the senders and the desktop receiver. |
| `vitral-fuzz` | Fuzz targets: decoding, the codec, the receiver core, whole sessions, cursor datagrams, the sender's input. |

The engine and the receiver core perform no I/O. They take and return `Message` values,
which keeps them deterministic and easy to test.

## Sender

The engine keeps, for every layer, a mirror of the pixels the receiver holds. A
compositor integration reports the state of each surface:

- `update_layer` with the surface's pixels. The engine compares them with the mirror,
  sends only the bounding box of what differs, and splits large updates into bands.
- `place_layer` with position, stacking order and visibility. Unchanged placements cost
  nothing.
- `copy_within_layer` when content moved inside a surface (scrolling). The integration
  then updates only the newly exposed strip.
- `move_cursor` and `set_cursor_image`, deduplicated like everything else.

`commit` drains the queue. Cursor messages are moved ahead of layer traffic, after any
output configuration they depend on, and a `Commit` closes the frame.

### Pacing a large change, the finger first

A recorded screen (`vitral-sender`, `screen/serve`) sends what changed exactly within
each frame's budget of bytes, which the link's rate sets. A change larger than that goes
in bands, a frame each (`screen/serve/pace.rs`): the first band around the row of the
device's pointer or finger, then the rows below it, then those above; while the screen
keeps changing, what waits above and below gets a band by turns every fourth frame, each
from where the last band of it ended, so that every row gets its turn.

What answers the device's hand goes before the bands (`screen/serve/focus.rs`). Each
receiver keeps a focus: a square of 256 pixels around where its pointer or finger last
was, or around the text cursor when keys are typed and the desktop says where it is
(`CARET`). For 250 ms after a click, a tap or a key, what changes next to the focus joins
it, as a menu that opens there, up to 1024 by 768 pixels; a larger change, a page shown,
is no answer to the hand and leaves the focus as it was. The focus ends 300 ms after the
last input, and while the device scrolls (a wheel turned, a finger that slid, or rows the
engine found moved): a scroll moves the whole view, which the engine copies as it goes.

While a focus lasts and what waits takes more than a frame, what changed in the focus
since its last changes went is sent first in each frame, up to three quarters of the
frame's pixels; the bands, and their turns above and below, take what is left. A frame
weighs what it weighed; only the order changes. Where the video layer shows (see
`docs/video.md`), nothing changes: the tiles under the focus that go as video stay video,
and the frame's pixels go to the bands.

A small change where the device shows the exact screen goes before the bands too
(`screen/serve/pace/ahead.rs`). What waits is one rectangle, so a strip that changes
while a large change is paced, a taskbar below the place a minimized window left, would
wait for the bands to reach it. Each frame, the tiles the pictures touched since the
last frame, outside those where the video shows, go first when they are 2560 by 128
pixels at most, whatever a pixel cost of late: that cost is the large change's. What the
sender's watch found behind the screen goes ahead the same way (see `docs/testing.md`,
"Black box"). A larger change goes in bands as before.

What the device shows exactly goes before what refills below the video
(`screen/serve/pace/seen.rs`). The exact pixels of an area that leaves the video go
below it first, and nobody sees them until its tiles leave the video; a row where no
video shows is seen for as long as it is behind. A restored window minimized on a tablet
lost its shadow while its taskbar button changed, in one picture: more than a small
change. The desktop the window uncovered, a photograph, then refilled below the video
from the top, within the bytes the link had room for, and the shadow's rows below it
showed the old shadow as a dark band for 1.2 s. So, on a steady screen while the video
shows in what waits, the parts of what waits where no video shows go first in each
frame, up to 2560 by 512 pixels: the engine sends only what differs, so what did not
change there costs no byte. They take none of the bands' pixels. Where the frame's
bytes ran out, the next frame starts, so every such row has its turn however much
changed above it. In the simulation of that tablet (`screen/serve/sim/shadow.rs`) the
band left after 580 to 760 ms, and leaves after 135 to 170 ms, the time the link takes
to carry it.

### Whole frames, without video

Bands suit a change that ends: a page shown, a window maximized. A change that goes on
without a video layer to carry it, a page scrolled by a receiver whose video cannot
start, showed as a grid of pieces of different moments, and rows away from the finger
stayed old for seconds. For a receiver whose video cannot carry what moves (the sender
has no encoder that starts, or the receiver decodes none of its codecs), frames go whole
instead (`screen/serve/pace/whole.rs`): each takes all that waits, and the receiver,
which composes an output only on its `Commit`, shows every picture whole. A large frame
waits until the one before it is acknowledged, so that the frame rate falls to what the
link carries; the rate controller counts the time such a frame takes to send at the rate
as its own, not as a queue (`rate.rs`). A frame takes at most what the link carries in a
second, since a receiver silent for 8 s is let go: a larger change goes in sweeps from
its top, a band of that size a frame, and what changes meanwhile waits for the next
sweep. Nothing then goes as video: neither what the link cannot carry, nor a scroll whose
copies do not pay, nor a finger's drag (`screen/latest.rs`).

In a simulation of a phone's page (2276 by 1016 pixels at half a byte a pixel) scrolled
for two seconds (`screen/serve/pace/tests/whole.rs`), bands showed rows of two or more
moments in nearly every frame, and a row stayed old for up to 2.2 s at 40 Mbit/s and
3.0 s at 10 Mbit/s; whole frames show one moment each, about 4 a second at 40 Mbit/s,
and no row stays old for more than two frames: 0.5 s at 40 Mbit/s, 1.9 s at 10 Mbit/s.

## Receiver

The receiver core applies layer messages to its cache immediately and recomposes an
output only on `Commit`. Composition draws visible layers in ascending `z` order with
clipping. The cursor is not part of the composed picture: `present` copies the picture
and draws the cursor on top, so cursor movement never triggers recomposition.

Each output tracks damage: a commit recomposes only the areas that layer messages
changed, and `take_damage` returns the area of the screen that changed since the last
call, cursor included. A receiver that redraws only that area (`present_rect`) shows the
same picture as one that redraws everything; the `session` fuzz target checks this.

All input is validated: sizes against protocol maxima and against the layer, compressed
data against its declared size, and total memory against configurable limits.

## Planned components

| Component | Purpose |
|-----------|---------|
| USB links | Android accessory mode. |
| Video layers | Passthrough of already-compressed streams, and video layers made by `vitral-compositor`. |

## Known limitations of version 0

- Composition is done on the CPU. A commit recomposes only the area that changed since
  the previous one, but every layer under that area is drawn again.
- One link carries all the outputs of a receiver. Flow control limits the frames in
  flight per output (spec section 4.3), and the bytes of each frame follow the link's
  delay (`crates/vitral-sender/src/rate.rs`); the link's capacity is not estimated.
