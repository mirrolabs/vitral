# vitral-engine

The sender side of the Vitral protocol.

`Engine` keeps a mirror of what the receiver has cached for every layer. The caller
describes the current screen; the engine queues only the messages that bring the receiver
up to date, and `Engine::commit` closes each frame. The engine performs no I/O.

`examples/loopback.rs` runs an engine and a receiver in one process, joined by in-memory
links:

```sh
cargo run -p vitral-engine --example loopback
```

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
