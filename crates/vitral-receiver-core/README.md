# vitral-receiver-core

The receiver side of the Vitral protocol: a layer cache and a compositor.

`Receiver::handle` applies one message at a time. Layer changes go to the cache at once,
and an output's picture is recomposed only on `Commit`, so a frame is never shown
half-built. Every message is untrusted input: features are used only once both peers
announced them, and sizes are checked against the cache and configurable memory limits.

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
