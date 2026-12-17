# Roadmap

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

Each stage ends with measurements that are published in [`benchmarks.md`](benchmarks.md).

## Stage 1: protocol core (complete)

- [x] Protocol version 0 specification
- [x] Wire format with strict validation
- [x] Sender engine with change detection and in-layer copies
- [x] Receiver core with layer cache, compositor and limits
- [x] TCP and in-memory links
- [x] Benchmark against a flat-framebuffer baseline, with pixel-exact verification
- [x] Desktop receiver and demo sender
- [x] Capability negotiation enforced on both sides
- [x] Fuzzing of the decoder and the receiver core

## Stage 2: real applications (complete)

- [x] Wayland compositor that maps each window to a layer (shared-memory clients)
- [x] Damage tracking from the compositor instead of full-surface comparison
- [x] Pairing and encrypted links
- [x] Pointer and keyboard input from the receiver
- [x] Popups (menus, tooltips)
- [x] Subsurfaces, and applications that draw with the GPU (through shared memory)
- [x] Interactive window moves
- [x] Scroll detection in the engine, so real applications scroll with in-layer copies
- [x] Measurements with real applications (browser, editor, terminal)

## Stage 2b: browser receiver (complete)

- [x] Receiver that runs in a web browser (WebAssembly and WebSocket), so any device
      with a browser can act as a display without installing an application
- [x] Pairing, encryption, pointer, touch and keyboard input in the browser
- [x] Measurements against the native receivers

## Stage 2c: monitor for a GNOME desktop (complete)

- [x] `vitral-display`: GNOME adds a virtual monitor, recorded through PipeWire, so a
      receiver extends the desktop like a connected monitor; or mirrors one
- [x] Pointer, touch and keyboard input through GNOME's remote desktop interface
- [x] End-to-end test in a headless GNOME session (`scripts/display-test.sh`)
- [x] Moved windows copied by the receiver, with the window list of Vitral's GNOME Shell
      extension ([`window-moves-gnome.md`](window-moves-gnome.md),
      `scripts/gnome-drag-test.sh`)

The pictures are whole frames: the engine sends what changed and detects scrolling, but
windows are not layers, because GNOME composes them into one picture. A display driver
in the kernel would not change that: desktops decide what goes on which plane, and they
compose windows into one.

## Stage 2d: senders for Windows and macOS

- [x] Windows sender, level 1 (`crates/vitral-windows`, `docs/windows.md`): reads a
      monitor through the system's screen capture, sends what changed and the cursor
      apart, and
      passes the receivers' pointer and keyboard input to the desktop; tested on Windows
      and on X11
- [x] Windows sender on a real Windows computer; video areas through the system's
      encoders (Media Foundation)
- [x] Windows sender, level 2, first step: a window that moves is copied by the
      receiver from what it already has (`scripts/windows-drag-test.sh`)
- [ ] Windows sender, level 2: every window a layer of its own, so that moving one sends
      its position alone
- [x] Windows: a virtual monitor through Vitral's own indirect display driver
      (`drivers/windows`), to extend the desktop
- [ ] macOS sender: the same, with the system's screen recording and accessibility
      permissions
- [ ] The same end-to-end checks as `vitral-display` on each system (on X11 for
      Windows: `scripts/windows-test.sh`)

The protocol, the secure link, pairing and the browser receiver are shared with the
Linux senders; each system needs its own screen capture and input.

## Stage 2e: graphical application (in development)

- [x] Prototype (`crates/vitral-app`, the `vitral` program, Linux and Windows): share this
      screen (extend or mirror, to browsers through a QR code or to a computer at an
      address), type the pairing code a device shows, see the devices and the figures of
      each second; or use this computer as a screen, with its pairing code. It runs
      `vitral-display` and `vitral-receiver`, found next to it
- [x] Sharing on Windows: the application runs `vitral-windows`, which mirrors this
      screen, or extends it with Vitral's display driver
- [x] The list of paired devices with a way to forget one
- [ ] The application drives the libraries directly instead of running the programs
- [x] Installers for Windows and Linux: a command that downloads, checks and installs
      Vitral (`website/public/install.ps1`, `install.sh`)
- [ ] An installer for macOS

## Stage 3: Android devices

- [ ] USB link through Android accessory mode
- [x] Touch and stylus input back to the sender, from the browser receiver
      ([`pen.md`](pen.md))

## Stage 4: single-board computer receiver

- [ ] Linux receiver using DRM/KMS planes for direct scanout
- [x] USB gadget-mode link (`scripts/usb-gadget.sh`, [`usb.md`](usb.md))
- [x] Multiple outputs per receiver (`vitral-receiver --monitors`,
      [`several-screens.md`](several-screens.md))

## Stage 5: every Linux desktop, in user space (complete)

Vitral asks for no kernel module and no administrator rights: each desktop adds the
monitor and records it through its own interfaces.

- [x] GNOME: a virtual monitor through Mutter's screen cast and PipeWire, input through
      its remote desktop interface (`vitral-display`)
- [x] KDE Plasma 6: a virtual monitor through KWin's screen cast
      (`zkde_screencast_unstable_v1`) and PipeWire, input through KWin's fake input
      (`vitral-display`)
- [x] Sway and Hyprland: a headless output created on request, recorded through screen
      copy (`wlr`), input through virtual pointer and keyboard

A Linux display driver (DRM/KMS) was written first and tested in virtual machines. It
was archived and is not part of this repository: a kernel module asks for DKMS and,
with Secure Boot, for signing.

## Stage 6: video layers (in development)

See [`video.md`](video.md).

- [x] Protocol: video layers in AV1, HEVC, VP9 or H.264, with capabilities for each codec
- [x] Encoding with the system's encoders: VA-API (Intel, AMD), NVENC (NVIDIA) and V4L2
      (Raspberry Pi 4) on Linux, Media Foundation on Windows, and software encoders when
      allowed
- [x] Decoding in the browser receiver (WebCodecs), on pages served over HTTPS
- [x] `vitral-display` and `vitral-windows` find where a video plays on the desktop and
      send that area as a video layer
- [x] Measurements over Wi-Fi ([`benchmarks.md`](benchmarks.md))
- [x] Decoding in the desktop receiver: GStreamer on Linux, Media Foundation on Windows
- [ ] Video areas in `vitral-compositor`
- [ ] Passthrough of already-compressed video streams
- [ ] Latency measured glass to glass
