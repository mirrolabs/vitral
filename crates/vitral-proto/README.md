# vitral-proto

Message types and wire format of the Vitral protocol, version 0.

The crate defines every `Message`, encodes it and decodes it. Decoding treats its input as
hostile: every length and value is checked, and malformed input returns a `DecodeError`
rather than panicking. Every message travels as `[u32 little-endian payload length][payload]`,
and every payload starts with a one-byte message type.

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
