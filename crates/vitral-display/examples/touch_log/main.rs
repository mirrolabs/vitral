// SPDX-License-Identifier: AGPL-3.0-only
//! A full-screen window that prints each touch and pointer event the
//! compositor gives it, one line each, with the compositor's time in
//! milliseconds: `down TIME ID X Y`, `motion TIME ID X Y`, `up TIME ID`,
//! `cancel`, `frame`, and `pointer TIME X Y`, `button TIME CODE STATE` or
//! `axis TIME AXIS VALUE` (0 vertical, 1 horizontal), with the scroll's
//! `source SOURCE` (0 wheel, 1 finger), `discrete AXIS STEPS` and
//! `stop TIME AXIS`.
//! Coordinates are the window's own, which is the monitor's, logical.
//! scripts/touch-drag-test.cjs reads them to check what an
//! application gets of a finger dragged on a device.
//!
//! ```text
//! cargo run --release -p vitral-display --example touch_log
//! ```

#[cfg(target_os = "linux")]
mod window;

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    window::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {}
