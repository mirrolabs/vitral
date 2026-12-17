# Overview

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

The details that the [README](../README.md) leaves out: how Vitral sends a screen, what it
measures, how the repository is laid out, and how to run each part from source.

**Vitral** turns tablets, phones, spare laptops and small boards such as a Raspberry Pi into
additional monitors for Windows and Linux, over Wi-Fi or a cable. Receiving devices need
nothing installed: they open a page in their browser.

Vitral sends the screen as **layers**: the background, each window, video and the cursor
travel separately, and the receiver keeps every layer in its own cache. Moving a window sends
its new position, not its pixels. Scrolling reuses pixels the receiver already holds. A
static screen sends nothing at all. Where a whole screen is recorded, it is cut into tiles of
32 by 32 pixels: tiles that keep changing go as video, and the rest stay exact
([`video.md`](video.md)).

> **Status:** in development. Windows and Linux computers share their screen, extended or
> mirrored, with several devices at once. The protocol is at version 0 and may change.

## How it works

```
Sender (Windows or Linux PC)                    Receiver (tablet, laptop, board)
┌───────────────────────────────┐              ┌─────────────────────────────────┐
│ Compositor surfaces           │              │ Layer cache                     │
│   └─► vitral-engine           │   Wi-Fi or   │   └─► vitral-receiver-core      │
│        · mirror of the cache  │   cable      │        · applies updates        │
│        · sends only changes   │ ───────────► │        · composes on commit     │
│        · cursor first         │              │        · cursor drawn on top    │
└───────────────────────────────┘              └─────────────────────────────────┘
```

A frame is a batch of messages closed by a `Commit`. Layer creation, placement, pixel
updates and in-layer copies are applied to the cache as they arrive; the picture is
recomposed only on commit, so a frame is never shown half-built. See
[`architecture.md`](architecture.md) and the protocol specification in
[`spec/protocol-v0.md`](../spec/protocol-v0.md).

## Measurements

`vitral-bench` plays common desktop activities on a synthetic 1920×1080 desktop and
compares Vitral with a flat-framebuffer baseline that uses the same diffing and the same
compression. Every frame is checked pixel by pixel on the receiver side.

| Activity     | Vitral (KB/frame) | Flat baseline (KB/frame) | Reduction |
|--------------|------------------:|-------------------------:|----------:|
| Idle         |               0.0 |                      0.0 |        — |
| Typing       |               6.9 |                      6.9 |       0 % |
| Scrolling    |              10.4 |                    176.0 |      94 % |
| Window drag  |               0.1 |                    213.7 |    > 99 % |
| Video        |             932.2 |                    932.2 |       0 % |

Video content is carried by dedicated video layers ([`video.md`](video.md)). Method and
caveats: [`benchmarks.md`](benchmarks.md).

<p align="center">
  <img src="assets/overview/window-drag.gif" alt="A window moving across a block-rendered desktop: a flat display would resend the highlighted area, Vitral sends a 43-byte placement" width="600">
</p>

## Repository layout

| Path | Contents | License |
|------|----------|---------|
| [`spec/`](../spec) | Protocol specification | CC-BY-4.0 |
| [`crates/vitral-proto`](../crates/vitral-proto) | Message types, wire encoding, framing | AGPL-3.0-only |
| [`crates/vitral-codec`](../crates/vitral-codec) | Pixel encodings (raw, LZ4 and Zstandard, with packed and delta forms) | AGPL-3.0-only |
| [`crates/vitral-transport`](../crates/vitral-transport) | Links: encrypted TCP with pairing, WebSocket and WebTransport for browsers, in-memory | AGPL-3.0-only |
| [`crates/vitral-receiver-core`](../crates/vitral-receiver-core) | Layer cache and compositor | AGPL-3.0-only |
| [`crates/vitral-engine`](../crates/vitral-engine) | Sender engine | AGPL-3.0-only |
| [`crates/vitral-receiver`](../crates/vitral-receiver) | Desktop receiver application | AGPL-3.0-only |
| [`crates/vitral-compositor`](../crates/vitral-compositor) | Wayland compositor that shows real applications on a receiver (Linux) | AGPL-3.0-only |
| [`crates/vitral-app`](../crates/vitral-app) | The application, `vitral`: share this screen or use this computer as a screen, without a terminal (Linux, Windows) | AGPL-3.0-only |
| [`crates/vitral-tools`](../crates/vitral-tools) | Benchmark, demo sender, synthetic scenes, measurements | AGPL-3.0-only |
| [`crates/vitral-web`](../crates/vitral-web) | Receiver for web browsers (WebAssembly) | AGPL-3.0-only |
| [`crates/vitral-display`](../crates/vitral-display) | A receiver as a monitor of a Linux desktop: GNOME, KDE Plasma, Sway, Hyprland, labwc | AGPL-3.0-only |
| [`crates/vitral-windows`](../crates/vitral-windows) | A receiver as a monitor of a Windows computer | AGPL-3.0-only |
| [`crates/vitral-win32`](../crates/vitral-win32) | The calls to Windows no safe library offers: the display driver, input, windows, the cursor's picture, video encoding and decoding, sound | AGPL-3.0-only |
| [`crates/vitral-sender`](../crates/vitral-sender) | What every sender shares: links, input, statistics | AGPL-3.0-only |
| [`crates/vitral-video`](../crates/vitral-video) | Video encoding and decoding for video layers, through the system's codecs (GStreamer on Linux, Media Foundation on Windows) | AGPL-3.0-only |
| [`crates/vitral-audio`](../crates/vitral-audio) | The computer's sound, recorded and coded as Opus for the receivers | AGPL-3.0-only |
| [`crates/vitral-fuzz`](../crates/vitral-fuzz) | Fuzzing harnesses for the decoder, the codec, the receiver core, the engine and the input checks | AGPL-3.0-only |
| [`drivers/windows`](../drivers/windows) | Vitral's display driver for Windows (IddCx, user mode) | AGPL-3.0-only |
| [`website/`](../website) | Project website, [vitral.sh](https://vitral.sh) | CC-BY-4.0 |

## Running from source

Requirements: a recent stable Rust toolchain (`rustup` installs it). The window of the
desktop receiver works on Linux (X11 and Wayland), Windows and macOS. On Linux, building
the whole workspace also needs `libxkbcommon-dev`, `libpipewire-0.3-dev`, `clang`,
`libgstreamer1.0-dev`, `libgstreamer-plugins-base1.0-dev`, `libasound2-dev` (the
desktop receiver's sound), `libgbm-dev`, `libwayland-dev` and `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
cargo test --workspace          # unit and end-to-end tests
cargo run --release --bin vitral-bench
```

Run a receiver and stream the synthetic desktop to it:

```sh
# On the receiving machine (or in a second terminal):
cargo run --release --bin vitral-receiver -- --listen 0.0.0.0:7420

# On the sending machine:
cargo run --release --bin vitral-demo -- --connect <receiver-ip>:7420
```

The first time two devices connect they pair: the receiver shows a six-digit code that
you type on the sender. Every network connection is encrypted; see
[`security.md`](security.md).

Any device with a web browser can be the receiver, without installing anything: build
the web receiver once, start the sender with `--web`, and open the address it prints on
the receiving device.

```sh
scripts/build-web.sh            # needs the wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral-demo -- --web 0.0.0.0:7421
# On the tablet, phone or TV: open http://<sender-ip>:7421
```

`--web-page <address>` makes the QR code open a copy of the page served over HTTPS
instead, which connects over WebTransport and can show video layers;
[`browser-link.md`](browser-link.md) explains it and its risks.

### A monitor for a Linux desktop

`vitral-display` turns receivers into monitors of the desktop it runs in, GNOME, KDE
Plasma 6, Sway or Hyprland: the desktop adds a monitor for each device that connects, sized to the device's
screen and landscape however the device is held, which it treats like a connected one, so
windows can be moved onto the tablet or TV. A phone held upright shows that monitor fitted
to its width; on its side, it fills the screen. One command serves every device. `--mirror` shows an existing monitor on every device
instead.

```sh
cargo run --release --bin vitral-display -- --web 0.0.0.0:7421
# On each tablet, phone or TV: open http://<sender-ip>:7421
```

Sway and Hyprland say where each window is, so a window moved is copied by the receiver
from where it was, as on Windows. GNOME delivers the monitor as whole pictures and says
where windows are only through Vitral's small, read-only GNOME Shell extension
(which Vitral's application installs, or `vitral-display --install-gnome-extension`,
then log out and in once; see
[`window-moves-gnome.md`](window-moves-gnome.md)); without it, moving windows costs as
much as on a flat display; KDE Plasma does not say where windows are either, so there
too a moved window is sent again. Typing and scrolling are reduced everywhere. Windows travel as
layers of their own in `vitral-compositor`.

### A monitor of a Windows computer

`vitral-windows` shows a monitor of a Windows computer on every device that connects,
with their pointer and keyboard driving it. Only what changed is sent, and nothing while
the screen stays still. See [`windows.md`](windows.md).

```sh
vitral-windows --web 0.0.0.0:7421
# On each tablet, phone or TV: open http://<sender-ip>:7421
```

### A Raspberry Pi's own screen, shared

On a Raspberry Pi with Raspberry Pi OS, whose desktop is labwc, `vitral-display` mirrors
the Pi's monitor to every device that connects, which drives it with its fingers, mouse
and keyboard; where labwc's monitor actions are bound to keys, a device gets a monitor of
its own. See [`raspberry-pi-sender.md`](raspberry-pi-sender.md).

### A Raspberry Pi as a screen

A Raspberry Pi, or any other board with Linux, a desktop and Chromium, drives a monitor
or a TV over HDMI as one more screen, in place of a USB display adapter. One script sets
it up to open the sender's page full screen at every start. See
[`raspberry-pi.md`](raspberry-pi.md).

```sh
# On the board, with the address the sender prints:
scripts/raspberry-pi.sh http://<sender-ip>:7421
```

### Over a USB cable

A phone or a tablet sharing its connection over USB, or a Raspberry Pi set up as a USB
Ethernet gadget, is linked to the computer by the cable, faster and steadier than
Wi-Fi. The senders find such links by themselves, name them first in the QR code, and
the page takes the cable whenever it answers and shows "USB". No driver is involved. See
[`usb.md`](usb.md).

### In user space only

Vitral needs no kernel module and no administrator rights. An earlier Linux kernel
display driver was archived and is not part of this repository.

The demo sender reports frame rate, bandwidth and round-trip latency once per second.
See [`testing.md`](testing.md) for the full test suite, fuzzing, the loopback test and
testing across two machines.

## Security

A link carries a computer's screen and the keyboard and pointer that control it, so
every network link is protected:

- **Encrypted and authenticated end to end** with the Noise `XXpsk3` handshake
  (X25519, ChaCha20-Poly1305, BLAKE2s), with ML-KEM-768 in a hybrid key exchange.
  There is no unencrypted mode.
- **Pairing with a code.** A new device gets in only with the six-digit code the
  receiver shows. The code never travels over the network (SPAKE2) and is bound to
  that connection.
- **Limited attempts.** Every attempt uses a new code; after three failures pairing
  pauses, longer each time, while paired devices still connect.
- **Trust by role.** A device paired to send pictures cannot use that pairing to see
  or control a screen.
- **Input by permission.** Keyboard and pointer input travels only from paired
  devices, only when both sides negotiated it; `--view-only` shows without accepting
  it.
- **Untrusted input.** Every message is validated before use, with limits on memory
  and time, in Rust code without `unsafe`, with fuzz targets for the decoder, the
  receiver and whole sessions. (`unsafe` is
  allowed only in `vitral-win32`, which calls Windows.)

The cryptography is standard and public; the project designs none of its own. See
[`security.md`](security.md) for the threat model and its limits, and
[`SECURITY.md`](../SECURITY.md) to report a vulnerability.

## Roadmap

Development proceeds in stages, each with its own measurements: see
[`roadmap.md`](roadmap.md).
