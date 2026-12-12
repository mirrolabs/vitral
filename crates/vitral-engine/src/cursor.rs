// SPDX-License-Identifier: AGPL-3.0-only
//! The cursor and the text cursor: picture, shape, position and caret, sent
//! ahead of the frame.

use vitral_proto::{caps, Message};

use crate::{Engine, EngineError};

impl Engine {
    /// Sets the cursor picture: `width * height` ARGB8888 pixels with the
    /// hotspot at (`hot_x`, `hot_y`). Costs nothing if unchanged.
    pub fn set_cursor_image(
        &mut self,
        width: u16,
        height: u16,
        hot_x: u16,
        hot_y: u16,
        pixels: &[u32],
    ) -> Result<(), EngineError> {
        self.set_fine_cursor_image(1, (width, height), (hot_x, hot_y), pixels)
    }

    /// Returns true if the receiver accepts cursor pictures at a higher
    /// resolution than the output ([`Engine::set_fine_cursor_image`]).
    pub fn takes_fine_cursor(&self) -> bool {
        self.negotiated.unwrap_or(0) & caps::CURSOR_DENSITY != 0
    }

    /// Sets the cursor picture at `density` picture pixels per output pixel
    /// along each side, 1 to [`vitral_proto::MAX_CURSOR_DENSITY`]. Costs
    /// nothing if unchanged.
    ///
    /// `size` and `hot` are the picture's width and height and its hotspot,
    /// in picture pixels; `pixels` are ARGB8888. A density above 1 needs a
    /// receiver that [takes fine cursors](Engine::takes_fine_cursor).
    pub fn set_fine_cursor_image(
        &mut self,
        density: u8,
        size: (u16, u16),
        hot: (u16, u16),
        pixels: &[u32],
    ) -> Result<(), EngineError> {
        let ((width, height), (hot_x, hot_y)) = (size, hot);
        self.connected()?;
        let fine = density != 1;
        if !(1..=vitral_proto::MAX_CURSOR_DENSITY).contains(&density)
            || (fine && !self.takes_fine_cursor())
        {
            return Err(EngineError::InvalidSize);
        }
        if width == 0 || height == 0 || hot_x >= width || hot_y >= height {
            return Err(EngineError::InvalidSize);
        }
        let expected = usize::from(width) * usize::from(height);
        if pixels.len() != expected {
            return Err(EngineError::PixelCount {
                expected,
                found: pixels.len(),
            });
        }
        let last = self.cursor.image.as_ref();
        // Compared before the pixels are copied, so an unchanged cursor
        // costs no allocation.
        let unchanged = last.is_some_and(|(d, last)| {
            *d == density
                && matches!(last, Message::CursorImage {
                    width: w, height: h, hot_x: hx, hot_y: hy, pixels: p,
                } if (*w, *h, *hx, *hy) == (width, height, hot_x, hot_y) && p == pixels)
        });
        if unchanged {
            return Ok(());
        }
        let image = Message::CursorImage {
            width,
            height,
            hot_x,
            hot_y,
            pixels: pixels.to_vec(),
        };
        // Send the density only when it differs from the last one sent; the
        // receiver starts at 1.
        if density != last.map_or(1, |(d, _)| *d) {
            self.queue.push(Message::CursorDensity { density });
        }
        self.queue.push(image.clone());
        self.cursor.image = Some((density, image));
        Ok(())
    }

    /// Asks the receiver to show one of its own cursors, by CSS name
    /// (`default`, `text`, `pointer`, ...), or `none` to hide it. Costs
    /// nothing if unchanged.
    pub fn set_cursor_shape(&mut self, name: &str) -> Result<(), EngineError> {
        self.connected()?;
        if !vitral_proto::valid_cursor_name(name) {
            return Err(EngineError::InvalidCursorName);
        }
        if self.cursor.shape.as_deref() == Some(name) {
            return Ok(());
        }
        self.cursor.shape = Some(name.to_owned());
        self.queue.push(Message::CursorShape {
            name: name.to_owned(),
        });
        Ok(())
    }

    /// Moves the cursor to (`x`, `y`) on `output`, and shows or hides it.
    /// Costs nothing if unchanged.
    pub fn move_cursor(
        &mut self,
        output: u16,
        x: i32,
        y: i32,
        visible: bool,
    ) -> Result<(), EngineError> {
        self.connected()?;
        if !self.outputs.contains_key(&output) {
            return Err(EngineError::UnknownOutput(output));
        }
        let position = Message::CursorMove {
            output,
            x,
            y,
            visible,
        };
        if self.cursor.position.as_ref() == Some(&position) {
            return Ok(());
        }
        self.queue.push(position.clone());
        self.cursor.position = Some(position);
        Ok(())
    }

    /// Sets the text cursor on `output` to `area` (x, y, width, height), or
    /// to none. Costs nothing if unchanged, and does nothing unless
    /// `caps::CARET` was negotiated.
    pub fn place_caret(
        &mut self,
        output: u16,
        area: Option<(i32, i32, u16, u16)>,
    ) -> Result<(), EngineError> {
        if self.connected()? & caps::CARET == 0 {
            return Ok(());
        }
        if !self.outputs.contains_key(&output) {
            return Err(EngineError::UnknownOutput(output));
        }
        let (x, y, width, height) = area.unwrap_or((0, 0, 0, 0));
        let caret = Message::Caret {
            output,
            x,
            y,
            width,
            height,
        };
        if self.cursor.caret.as_ref() == Some(&caret) {
            return Ok(());
        }
        self.queue.push(caret.clone());
        self.cursor.caret = Some(caret);
        Ok(())
    }

    /// Removes the queued cursor messages from the queue and returns them,
    /// to send at once.
    ///
    /// Receivers apply cursor messages without waiting for a commit, so the
    /// cursor need not wait for the next frame. Returns nothing while an
    /// `OutputConfig` is queued, since the cursor messages may refer to it.
    pub fn take_cursor(&mut self) -> Vec<Message> {
        if self
            .queue
            .iter()
            .any(|m| matches!(m, Message::OutputConfig { .. }))
        {
            return Vec::new();
        }
        let (cursor, rest): (Vec<_>, Vec<_>) = self.queue.drain(..).partition(Message::is_cursor);
        self.queue = rest;
        cursor
    }
}

#[cfg(test)]
mod tests {
    use vitral_proto::{caps, Message};

    use crate::{Engine, EngineConfig};

    fn engine(caret: bool, receiver: u32) -> Engine {
        let config = EngineConfig {
            caret,
            ..EngineConfig::default()
        };
        let mut e = crate::testing::connected(config, receiver);
        e.add_output(0, 100, 100, 60_000).unwrap();
        // The output's description goes first, with a frame.
        e.commit(0, 0).unwrap();
        e
    }

    fn carets(e: &mut Engine) -> usize {
        e.take_cursor()
            .iter()
            .filter(|m| matches!(m, Message::Caret { .. }))
            .count()
    }

    #[test]
    fn the_caret_goes_once_when_it_moves() {
        let mut e = engine(true, caps::ALL);
        e.place_caret(0, Some((10, 20, 2, 16))).unwrap();
        e.place_caret(0, Some((10, 20, 2, 16))).unwrap();
        assert_eq!(carets(&mut e), 1);
        e.place_caret(0, None).unwrap();
        assert_eq!(carets(&mut e), 1, "gone is said too");
    }

    #[test]
    fn the_caret_goes_only_where_it_was_agreed() {
        let mut e = engine(false, caps::ALL);
        e.place_caret(0, Some((1, 1, 2, 16))).unwrap();
        assert_eq!(carets(&mut e), 0, "a sender that does not offer it");
        let mut e = engine(true, caps::ALL & !caps::CARET);
        e.place_caret(0, Some((1, 1, 2, 16))).unwrap();
        assert_eq!(carets(&mut e), 0, "a receiver that does not take it");
    }

    #[test]
    fn a_cursor_image_goes_again_only_when_something_changed() {
        let mut e = engine(false, caps::ALL);
        let images = |e: &mut Engine| -> usize {
            e.take_cursor()
                .iter()
                .filter(|m| matches!(m, Message::CursorImage { .. }))
                .count()
        };
        let mut pixels = vec![0xFF00_0000; 16];
        e.set_cursor_image(4, 4, 1, 1, &pixels).unwrap();
        assert_eq!(images(&mut e), 1);
        e.set_cursor_image(4, 4, 1, 1, &pixels).unwrap();
        assert_eq!(images(&mut e), 0, "unchanged");
        e.set_cursor_image(4, 4, 2, 1, &pixels).unwrap();
        assert_eq!(images(&mut e), 1, "another hotspot");
        e.set_cursor_image(2, 8, 1, 1, &pixels).unwrap();
        assert_eq!(images(&mut e), 1, "another size, the same pixels");
        pixels[3] = 0xFFFF_FFFF;
        e.set_cursor_image(2, 8, 1, 1, &pixels).unwrap();
        assert_eq!(images(&mut e), 1, "another pixel");
    }

    #[test]
    fn a_fine_cursor_says_its_density_when_it_changes() {
        let mut e = engine(false, caps::ALL);
        let kinds = |e: &mut Engine| -> Vec<&'static str> {
            e.take_cursor().iter().map(Message::kind).collect()
        };
        let fine = vec![0xFF00_0000; 16];
        e.set_fine_cursor_image(2, (4, 4), (1, 1), &fine).unwrap();
        assert_eq!(kinds(&mut e), ["cursor-density", "cursor-image"]);
        e.set_fine_cursor_image(2, (4, 4), (1, 1), &fine).unwrap();
        assert!(kinds(&mut e).is_empty(), "unchanged");
        e.set_cursor_image(2, 2, 0, 0, &fine[..4]).unwrap();
        assert_eq!(kinds(&mut e), ["cursor-density", "cursor-image"]);
        // A receiver that does not take them gets none.
        let mut e = engine(false, caps::ALL & !caps::CURSOR_DENSITY);
        assert!(e.set_fine_cursor_image(2, (4, 4), (1, 1), &fine).is_err());
        e.set_cursor_image(2, 2, 0, 0, &fine[..4]).unwrap();
        assert_eq!(kinds(&mut e), ["cursor-image"]);
    }
}
