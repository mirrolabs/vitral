// SPDX-License-Identifier: AGPL-3.0-only
//! Where a layer is shown on its output ([`crate::Message::LayerPlace`]).

/// The position, stacking order and visibility of a layer on its output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// Horizontal position of the layer's top-left corner on the output,
    /// in pixels; may be negative or beyond the output.
    pub x: i32,
    /// Vertical position of the layer's top-left corner on the output, in
    /// pixels; may be negative or beyond the output.
    pub y: i32,
    /// Stacking order: layers with a higher `z` are drawn on top. Layers
    /// with the same `z` are stacked by identifier.
    pub z: i16,
    /// Whether the layer is drawn at all.
    pub visible: bool,
}
