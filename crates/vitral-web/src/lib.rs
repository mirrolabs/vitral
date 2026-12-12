// SPDX-License-Identifier: AGPL-3.0-only
//! Vitral receiver for web browsers, compiled to WebAssembly.
//!
//! It runs the same receiver core (`vitral-receiver-core`) and secure link
//! (`vitral-transport`) as the native receivers. The page connects back to
//! the sender that served it over a WebSocket (spec §3.2), pairs with a code
//! shown on the page, draws the received outputs on a canvas, and sends
//! pointer, touch, pen and keyboard input. The device identity and the paired
//! senders are kept in the browser's local storage.
//!
//! Where the browser has Web Workers, the link and the receiver core run in a
//! worker (`link`) and the canvas and input stay on the page (`page`). Video
//! layers are decoded by the browser's own decoders (`video`), and so is the
//! computer's sound (`audio`). Those modules exist only on `wasm32`. The
//! modules compiled on every target hold the logic that needs no browser, so
//! that native `cargo test` covers it. The page's JavaScript is in `www/`.

// Much of the code compiled on every target is used only by the modules
// that exist on `wasm32`: elsewhere it is built for its tests.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

mod ack_again;
pub mod address;
mod auto_keyboard;
pub mod cadence;
mod check;
pub mod convert;
mod decoder_caps;
mod film;
pub mod fit;
mod framed_mask;
mod frames;
mod health;
pub mod lang;
mod options;
pub mod pace;
pub mod page_wait;
mod pairing;
pub mod pen;
mod playout;
mod recovery;
mod response_time;
mod reveal;
pub mod routes;
pub mod scan;
mod screens;
mod shaders;
mod standby;
mod startup;
mod status;
mod tabs;
pub mod tap_slop;
mod texts;
mod throttle;
mod tile_holes;
pub mod touch;
pub mod typing;
pub mod view;

#[cfg(target_arch = "wasm32")]
mod audio;
#[cfg(target_arch = "wasm32")]
mod bridge;
#[cfg(target_arch = "wasm32")]
mod gl;
#[cfg(target_arch = "wasm32")]
mod link;
#[cfg(target_arch = "wasm32")]
mod page;
#[cfg(target_arch = "wasm32")]
mod socket;
#[cfg(target_arch = "wasm32")]
mod video;

#[cfg(target_arch = "wasm32")]
pub use link::worker_main;
#[cfg(target_arch = "wasm32")]
pub use page::{
    display_rate, engine_place, kept_awake, link_state, local_network, page_language, picture,
    presented, renderer, served_via, shown, start, startup, timings, transport_kind, video_frames,
};
