# vitral-transport

Links that carry Vitral messages between a sender and a receiver.

Each link has a `MessageWriter` and a `MessageReader` half. The secure link runs over TCP
or WebSocket, encrypted and authenticated with Noise and a post-quantum key exchange, with
pairing by a short code. WebTransport adds datagram lanes for audio and the cursor. An
in-memory link (`memory::pair`) serves tests and examples.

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
