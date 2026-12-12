// SPDX-License-Identifier: AGPL-3.0-only
//! Random bytes from the operating system, and the keys of the lanes.

use std::io;

/// Bytes of the key of a lane ([`crate::audio_lane`], [`crate::cursor_lane`]).
pub const LANE_KEY_LEN: usize = 32;

/// Fills `bytes` from the operating system's random number generator.
pub(crate) fn fill(bytes: &mut [u8]) -> io::Result<()> {
    getrandom::fill(bytes).map_err(|e| io::Error::other(e.to_string()))
}

/// A fresh random key for a lane: the key an `AudioStart` carries for the
/// audio lane, or a `CursorLane` for the cursor lane.
pub fn new_lane_key() -> io::Result<[u8; LANE_KEY_LEN]> {
    let mut key = [0u8; LANE_KEY_LEN];
    fill(&mut key)?;
    Ok(key)
}
