# vitral-codec

Pixel encodings of Vitral layer updates, shared by senders and receivers.

Pixels are XRGB8888 values held in `u32`, row-major. `encode` chooses a lossless encoding
for a rectangle (raw, LZ4, LZ4 after a left-neighbour filter, Zstandard, or a packed form
for fills and palettes) within a `Policy`. `decode` reverses it and never allocates more
than the expected pixel count, whatever the data claims.

## Where it fits

Vitral is a layer-based display protocol: a sender describes its screen as layers, and a
receiver caches and composes them, so only changes travel.

| Crate | Role |
|-------|------|
| `vitral-proto` | Message types and wire format |
| `vitral-codec` | Pixel encodings of layer updates |
| `vitral-transport` | Links that carry messages |
| `vitral-engine` | Sender side: mirrors the receiver and emits changes |
| `vitral-receiver-core` | Receiver side: layer cache and compositor |

The specification is [`spec/protocol-v0.md`](https://github.com/mirrolabs/vitral/blob/main/spec/protocol-v0.md).
The applications built on these crates (the `vitral` application, the native and browser
receivers, the senders for Linux and Windows) live in the same
[repository](https://github.com/mirrolabs/vitral).

## License

AGPL-3.0-only. See [`LICENSING.md`](https://github.com/mirrolabs/vitral/blob/main/LICENSING.md).
