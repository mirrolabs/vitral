// SPDX-License-Identifier: AGPL-3.0-only
//! Shared parts of the Vitral tools: benchmarks, the demo sender and test scenes.
//!
//! - [`scene`]: a synthetic desktop that changes from frame to frame.
//! - [`driver`]: drives a `vitral_engine::Engine` from a scene.
//! - [`baseline`]: a flat-framebuffer sender, the comparison in benchmarks.
//! - [`meter`]: byte and time counters for the benchmarks.
//! - [`sound`]: a tone sent as the computer's sound.
//! - [`ui_samples`]: synthetic interface pictures, from which the codec's
//!   Zstandard dictionary is trained.

pub mod baseline;
pub mod driver;
pub mod meter;
pub mod scene;
pub mod sound;
pub mod ui_samples;
