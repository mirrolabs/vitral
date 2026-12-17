# Embedding Vitral

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

Vitral is a low-latency remote display written in Rust, and its parts are crates that
other programs can use: a sender that turns a screen into messages, a receiver that
turns messages back into a picture, the links between them, and a receiver for web
browsers compiled to WebAssembly. This guide is for integrators: someone building a
WebTransport remote desktop, a kiosk or a device that shows a computer's screen, or
screen streaming for computer-use agents, which watch a desktop and drive it.

What the crates give, in short:

- **Only what changed travels.** The sender keeps a mirror of what the receiver holds
  and sends the difference: a still screen sends nothing, moved or scrolled content is
  copied on the receiver, and video is used only for areas that keep changing.
- **Exact pixels.** Text and still areas arrive lossless, so the receiver's picture is
  the sender's, pixel for pixel, for a person or a vision model to read.
- **Input back.** The receiver sends pointer, keyboard, touch, pen and text input, which
  the senders inject into the desktop they show.
- **An open protocol.** The messages, the wire format and the handshake are specified
  in [`spec/protocol-v0.md`](../spec/protocol-v0.md) (version 0, a draft).
- **No I/O in the core.** The engine and the receiver core take and return `Message`
  values; the program chooses the link and the threads.

## Which crate for what

| Need | Crate | Notes |
|------|-------|-------|
| Messages and their encoding | `vitral-proto` | `Message`, capabilities (`caps`), framing. Every change here is a protocol change. |
| Links | `vitral-transport` | `MessageWriter` and `MessageReader`; `secure` (TCP, encrypted, with pairing), `web` (WebSocket and WebTransport), `memory` (in-process, for tests). |
| Sending a screen you produce | `vitral-engine` | Describe outputs, layers, their pixels, moves and the cursor; it queues the messages that bring the receiver up to date. |
| Sending an existing desktop | `vitral-sender` with `vitral-display`, `vitral-windows` or `vitral-compositor` | Programs, not libraries for now: capture, links to several receivers, input injection. |
| Receiving in a program | `vitral-receiver-core` | Layer cache and compositor: gives the composed picture as XRGB8888 pixels. |
| Receiving in a browser | `vitral-web` | The receiver compiled to WebAssembly; every sender serves it with `--web`. |
| A desktop receiver to start from | `vitral-receiver` | Window or `--headless`; `--snapshot PATH` writes the pictures it composes. |

[`architecture.md`](architecture.md) describes how they fit together.

## Receiving frames and sending input without a browser

`vitral-receiver-core` does not need a window or a browser. A program opens a link,
sends the receiver's greeting, and passes every message it reads to `Receiver::handle`,
which returns an `Event` when there is something to act on:

- `Event::Connected { caps }`: the sender is a compatible peer; `caps` holds the
  features both announced. Input is allowed when `caps & caps::INPUT != 0`.
- `Event::OutputConfigured { output, width, height, .. }`: a screen was declared or
  resized.
- `Event::Frame { output, seq, sent_us }`: a complete new picture. `Receiver::present`
  copies it, cursor included, into a `Vec<u32>` of XRGB8888 pixels, row by row;
  `Receiver::take_damage` and `Receiver::present_rect` give only the area that changed.
  Every frame is answered with `Message::Ack { output, seq, sent_us }`: the sender
  paces itself on these.

Input goes the other way as plain messages: `PointerMotion { output, x, y }`,
`PointerButton { button, pressed }` and `Key { key, pressed }` (Linux input event codes,
such as `0x110` for the left button), `PointerAxis` for scrolling, and, where both sides
announced them, `Touch`, `Pen`, and `Text` for typed text.

[`crates/vitral-receiver-core/examples/headless.rs`](../crates/vitral-receiver-core/examples/headless.rs)
does all of this in about 140 lines: it waits for a sender on a secure link, writes the
newest picture to a PPM file, acknowledges every frame and clicks once in the middle of
the screen. Its core:

```rust,ignore
let link = secure::establish(stream, Side::Receiver, &identity, &mut trust, &mut pairing, "agent")?;
let (mut writer, mut reader) = (link.writer, link.reader);
let mut receiver = Receiver::new(Limits::default());
writer.send(&receiver.hello())?;
writer.flush()?;
while let Some(msg) = reader.recv()? {
    match receiver.handle(msg) {
        Ok(Some(Event::Frame { output, seq, sent_us })) => {
            if let Some((width, height)) = receiver.present(output, &mut picture) {
                // `picture` holds width * height pixels: hand them to the agent.
            }
            writer.send(&Message::Ack { output, seq, sent_us })?;
        }
        Ok(_) => {}
        Err(_) => break, // a protocol violation: close the link
    }
    writer.flush()?;
}
```

Try it with the demo sender, which draws a synthetic desktop:

```sh
cargo run -p vitral-receiver-core --example headless -- 127.0.0.1:7420 572031 /tmp/screen.ppm
cargo run --bin vitral-demo -- --connect 127.0.0.1:7420 --pairing-code 572031
```

Notes:

- `Receiver::new` announces no video codec, so the sender sends exact tiles only. A
  receiver that decodes video announces it with `Receiver::with_caps`, decodes the
  pictures of `Event::VideoFrame` and hands them back with `Receiver::set_video_picture`
  (`vitral-receiver` does this through the system's codecs).
- Everything the sender sends is untrusted: sizes are checked against `Limits`, and an
  error from `handle` means the link should be closed.
- The example pairs with a fixed code so that no one has to read it. A fixed code lets
  anyone who learns it pair; use it only on links you control, such as the loopback
  inside a sandbox.

## A sender in a sandbox

An agent's sandbox on Linux needs a desktop to show and a sender. Two setups work
without a monitor or a GPU:

**`vitral-compositor`**, a Wayland compositor whose only screen is a receiver: the
programs started inside it draw into it, and each window is sent as a layer of its own.
It needs no other display server.

```sh
vitral-compositor --connect 127.0.0.1:7420 --pairing-code 572031 -- foot
```

It supports programs that draw into shared memory for now; GTK and Qt programs fall back
to it by themselves when no GPU buffer sharing is offered.

**Headless Sway with `vitral-display`**, the setup the repository's own tests use
([`scripts/sway-test.sh`](../scripts/sway-test.sh),
[`scripts/several-screens-test.sh`](../scripts/several-screens-test.sh)): Sway runs with
the headless backend and software rendering, and `vitral-display` adds a monitor for each
receiver, sized to the screen the receiver announces, and injects its input.

```sh
export XDG_RUNTIME_DIR="$(mktemp -d)" WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
sway &
# once Sway is up: SWAYSOCK and WAYLAND_DISPLAY point into $XDG_RUNTIME_DIR
vitral-display --connect 127.0.0.1:7420 --pairing-code 572031
```

Both take the senders' common options: `--connect` (one or more receiver addresses),
`--web` (serve the browser receiver instead), `--identity-dir`, `--view-only` (never
accept input), `--once`, `--stats` and `--audio off`. Run with `--help` for the rest.

To produce the pictures yourself rather than record a desktop, use `vitral-engine`
directly: after the greeting (`Engine::hello`, `Engine::accept_hello`), declare an
output (`add_output`), create layers (`create_layer`), give their pixels
(`update_layer`), place them (`place_layer`), report moves (`copy_within_layer`) and the
cursor (`move_cursor`), then `commit` each frame and pass every `Ack` to `acknowledge`.
The demo sender in [`crates/vitral-tools`](../crates/vitral-tools) is a complete example.

## The browser receiver

Any device with a browser is a receiver without installing anything: a sender started
with `--web 0.0.0.0:7421` serves the page, and the device opens it, usually by scanning
the QR code the sender shows. The page's link and receiver core run in a Web Worker,
compiled from `vitral-web`; the page draws on a canvas and takes input. It connects over
WebSocket, or over WebTransport when it is served over HTTPS (`--web-page`, see
[`browser-link.md`](browser-link.md)), which also carries video layers.
[`scripts/build-web.sh`](../scripts/build-web.sh) builds it.

## Protocol and security, in brief

The sender describes each output as a stack of layers; the receiver keeps every layer's
pixels and composes the picture only when a frame is committed, so it never shows half a
frame. Tiles of 64 by 64 pixels are sent compressed and lossless; areas that keep
changing can be sent as video through the system's codecs, and content that moves is
copied on the receiver.

Every network link is encrypted and authenticated: a Noise handshake with keys from
X25519 and ML-KEM-768 together, and pairing the first time two devices meet (a six-digit
code shown by the receiver and typed on the sender, checked with SPAKE2). Paired devices
remember each other's keys. There is no unencrypted mode on a network; the plain TCP link
in `vitral-transport` is for tests on the loopback only. [`security.md`](security.md)
gives the details and what is not protected yet.

## Licensing

The crates are free software under the [AGPL-3.0-only](../LICENSES/AGPL-3.0-only.txt):
a program built on them, including one offered to users over a network, is under the
same license. For proprietary products, SaaS or cloud services, AI-agent and
computer-use platforms, or OEM devices that cannot meet the AGPL's obligations,
Mirrolabs offers a commercial license: see [LICENSING.md](../LICENSING.md#commercial-licensing),
or write to hola@mirrolabs.com.
