// SPDX-License-Identifier: AGPL-3.0-only
//! Engines connected to a receiver, shared by the crate's tests.

use vitral_proto::{Message, Role, VERSION};

use crate::{Engine, EngineConfig};

/// A receiver's greeting announcing `caps`.
pub(crate) fn receiver_hello(caps: u32) -> Message {
    Message::Hello {
        version: VERSION,
        role: Role::Receiver,
        caps,
    }
}

/// An engine with `config` that accepted a receiver announcing
/// `receiver_caps`.
pub(crate) fn connected(config: EngineConfig, receiver_caps: u32) -> Engine {
    let mut e = Engine::new(config);
    e.accept_hello(&receiver_hello(receiver_caps)).unwrap();
    e
}

/// A default engine connected to a receiver announcing `receiver_caps`,
/// with output 0 and layer 1, both `width` by `height` pixels.
pub(crate) fn engine(receiver_caps: u32, width: u32, height: u32) -> Engine {
    let mut e = connected(EngineConfig::default(), receiver_caps);
    e.add_output(0, width, height, 60_000).unwrap();
    e.create_layer(1, 0, width, height).unwrap();
    e
}
