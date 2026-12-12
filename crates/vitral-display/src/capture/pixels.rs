// SPDX-License-Identifier: AGPL-3.0-only
//! Copying PipeWire pictures into the monitor, noting what changed.

use pipewire as pw;
use pw::spa::param::video::{VideoFormat, VideoInfoRaw};
use vitral_proto::Rect;
use vitral_sender::screen::pixels::{self, update, update_bgra};

/// Brings `screen`, the whole picture, row-major, up to date with one
/// PipeWire buffer of `info`, and returns the area that changed, if any;
/// `rows` gets, for each row, the first and last column that changed.
/// `None` if the buffer is too short or its format unknown.
pub(super) fn convert(
    info: &VideoInfoRaw,
    bytes: &[u8],
    (offset, stride): (usize, usize),
    screen: &mut [u32],
    rows: &mut Vec<Option<(u32, u32)>>,
) -> Option<Option<Rect>> {
    let layout = (info.size().width as usize, offset, stride);
    // Bytes B, G, R, X in memory are little-endian XRGB.
    match info.format() {
        VideoFormat::BGRx | VideoFormat::BGRA => update_bgra(bytes, layout, screen, rows),
        VideoFormat::RGBx | VideoFormat::RGBA => update(bytes, layout, screen, rows, pixels::rgba),
        _ => None,
    }
}
