// SPDX-License-Identifier: AGPL-3.0-only
//! Video layers. The application decodes their frames and hands the
//! pictures back, to be shown at the next commit of their output. Where no
//! other layer covers a video layer, the application may instead draw its
//! pictures itself, straight from the decoder
//! ([`Receiver::video_uncovered`]).

use vitral_proto::Rect;

use crate::{Receiver, ReceiverError, VideoState};

impl Receiver {
    /// Sets the decoded picture of video layer `layer`: XRGB8888 pixels,
    /// row-major, of the layer's size. It is shown at the next commit of the
    /// layer's output.
    pub fn set_video_picture(&mut self, layer: u32, pixels: &[u32]) -> Result<(), ReceiverError> {
        let l = self
            .layers
            .get_mut(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        let Some(VideoState { pictured, .. }) = &mut l.video else {
            return Err(ReceiverError::NotVideoLayer(layer));
        };
        if pixels.len() != l.pixels.len() {
            return Err(ReceiverError::OutOfBounds);
        }
        *pictured = true;
        l.pixels.copy_from_slice(pixels);
        if l.visible {
            let (output, x, y, w, h) = (l.output, l.x, l.y, l.width, l.height);
            self.damage(output, x, y, w, h);
        }
        Ok(())
    }

    /// Returns true if `layer` is a hidden video layer. Its pictures need
    /// not be decoded for display, and when it is shown again the layers
    /// below show through until its next decoded picture.
    pub fn video_hidden(&self, layer: u32) -> bool {
        self.layers
            .get(&layer)
            .is_some_and(|l| l.video.is_some() && !l.visible)
    }

    /// The output and rectangle of video layer `layer` when no other layer
    /// covers any part of it.
    ///
    /// The rectangle starts inside the output and may extend past its right
    /// and bottom edges, as a layer rounded up to an encoder's block size
    /// does; the part outside is clipped. The application may then draw the
    /// layer's decoded pictures itself, straight from the decoder, and
    /// leave that rectangle out of the composed picture it draws.
    ///
    /// Returns `None` when the layer is not a video layer, is hidden, starts
    /// outside its output, or is partly covered; its pictures then go
    /// through [`Receiver::set_video_picture`].
    pub fn video_uncovered(&self, layer: u32) -> Option<(u16, Rect)> {
        let l = self.layers.get(&layer)?;
        l.video.as_ref()?;
        let o = self.outputs.get(&l.output)?;
        let (x, y) = (u32::try_from(l.x).ok()?, u32::try_from(l.y).ok()?);
        let rect = Rect::new(x, y, l.width, l.height);
        if !l.visible || rect.is_empty() || x >= o.width || y >= o.height {
            return None;
        }
        let covered = self.layers.iter().any(|(&id, other)| {
            let above = (other.z, id) > (l.z, layer);
            above
                && other.visible
                && other.output == l.output
                && i64::from(other.x) < i64::from(l.x) + i64::from(l.width)
                && i64::from(l.x) < i64::from(other.x) + i64::from(other.width)
                && i64::from(other.y) < i64::from(l.y) + i64::from(l.height)
                && i64::from(l.y) < i64::from(other.y) + i64::from(other.height)
        });
        (!covered).then_some((l.output, rect))
    }
}

#[cfg(test)]
mod tests {
    use vitral_proto::{caps, Codec, Message, Rect, Role, VERSION};

    use crate::{Limits, Receiver};

    fn receiver() -> Receiver {
        let mut r = Receiver::with_caps(Limits::default(), caps::ALL);
        r.handle(Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: caps::VIDEO_VP9 | caps::VIDEO_MASK,
        })
        .unwrap();
        r.handle(Message::OutputConfig {
            output: 0,
            width: 100,
            height: 100,
            refresh_mhz: 0,
        })
        .unwrap();
        r.handle(Message::VideoCreate {
            layer: 7,
            output: 0,
            width: 40,
            height: 20,
            codec: Codec::Vp9,
            chroma: vitral_proto::Chroma::Yuv420,
        })
        .unwrap();
        r
    }

    fn place(r: &mut Receiver, layer: u32, x: i32, y: i32, z: i16) {
        r.handle(Message::LayerPlace {
            layer,
            x,
            y,
            z,
            visible: true,
        })
        .unwrap();
    }

    #[test]
    fn a_video_with_nothing_over_it_is_drawn_straight() {
        let mut r = receiver();
        assert_eq!(r.video_uncovered(7), None, "hidden until placed");
        place(&mut r, 7, 10, 10, 1);
        assert_eq!(r.video_uncovered(7), Some((0, Rect::new(10, 10, 40, 20))));
        // A layer below does not cover it.
        r.handle(Message::LayerCreate {
            layer: 1,
            output: 0,
            width: 100,
            height: 100,
        })
        .unwrap();
        place(&mut r, 1, 0, 0, 0);
        assert!(r.video_uncovered(7).is_some());
        // One above, over part of it, does.
        r.handle(Message::LayerCreate {
            layer: 2,
            output: 0,
            width: 10,
            height: 10,
        })
        .unwrap();
        place(&mut r, 2, 45, 25, 2);
        assert_eq!(r.video_uncovered(7), None);
        // Beside it, it does not.
        place(&mut r, 2, 60, 25, 2);
        assert!(r.video_uncovered(7).is_some());
        // Past the output's right or bottom, it is drawn straight, clipped:
        // a layer rounded up to the encoder's grid covers a whole screen.
        place(&mut r, 7, 80, 90, 1);
        assert_eq!(r.video_uncovered(7), Some((0, Rect::new(80, 90, 40, 20))));
        // Starting off it, it is not.
        place(&mut r, 7, -5, 10, 1);
        assert_eq!(r.video_uncovered(7), None);
        place(&mut r, 7, 100, 10, 1);
        assert_eq!(r.video_uncovered(7), None);
        assert_eq!(r.video_uncovered(1), None, "not a video layer");
    }

    #[test]
    fn a_video_shown_again_shows_what_is_below_until_its_next_picture() {
        let mut r = receiver();
        r.handle(Message::LayerCreate {
            layer: 1,
            output: 0,
            width: 100,
            height: 100,
        })
        .unwrap();
        r.handle(Message::LayerUpdate {
            layer: 1,
            rect: Rect::new(0, 0, 100, 100),
            encoding: vitral_proto::Encoding::Raw,
            data: vec![0x11; 100 * 100 * 4],
        })
        .unwrap();
        place(&mut r, 1, 0, 0, 0);
        place(&mut r, 7, 0, 0, 1);
        r.set_video_picture(7, &[0xaa; 40 * 20]).unwrap();
        let commit = |r: &mut Receiver, seq| {
            r.handle(Message::Commit {
                output: 0,
                seq,
                sent_us: 0,
            })
            .unwrap();
            r.output(0).unwrap().pixels[0]
        };
        assert_eq!(commit(&mut r, 1), 0xaa, "the video's picture");
        // Hidden: the layer below shows, and the video is hidden.
        r.handle(Message::LayerPlace {
            layer: 7,
            x: 0,
            y: 0,
            z: 1,
            visible: false,
        })
        .unwrap();
        assert!(r.video_hidden(7));
        assert_eq!(commit(&mut r, 2), 0x1111_1111);
        // Shown again: still what is below, not the old picture...
        place(&mut r, 7, 0, 0, 1);
        assert!(!r.video_hidden(7));
        assert_eq!(commit(&mut r, 3), 0x1111_1111);
        // ...until its next picture.
        r.set_video_picture(7, &[0xbb; 40 * 20]).unwrap();
        assert_eq!(commit(&mut r, 4), 0xbb);
    }

    #[test]
    fn a_masked_video_shows_only_in_its_tiles() {
        let mut r = receiver();
        r.handle(Message::LayerCreate {
            layer: 1,
            output: 0,
            width: 100,
            height: 100,
        })
        .unwrap();
        r.handle(Message::LayerUpdate {
            layer: 1,
            rect: Rect::new(0, 0, 100, 100),
            encoding: vitral_proto::Encoding::Raw,
            data: vec![0x11; 100 * 100 * 4],
        })
        .unwrap();
        place(&mut r, 1, 0, 0, 0);
        place(&mut r, 7, 0, 0, 1);
        r.set_video_picture(7, &[0xaa; 40 * 20]).unwrap();
        // 40 by 20 in tiles of 16: 3 by 2 tiles; only the first shows.
        r.handle(Message::VideoMask {
            layer: 7,
            tile: 16,
            bits: vec![0b1],
        })
        .unwrap();
        r.handle(Message::Commit {
            output: 0,
            seq: 1,
            sent_us: 0,
        })
        .unwrap();
        let pixels = &r.output(0).unwrap().pixels;
        assert_eq!(pixels[0], 0xaa, "in the tile the mask names, the video");
        assert_eq!(pixels[20], 0x1111_1111, "beside it, what is below");
        assert_eq!(pixels[100 * 17], 0x1111_1111);
        assert_eq!(
            r.video_mask(7).map(|(t, c, rows, _)| (t, c, rows)),
            Some((16, 3, 2))
        );
        // A mask of the wrong size is refused.
        assert!(r
            .handle(Message::VideoMask {
                layer: 7,
                tile: 16,
                bits: vec![0, 0],
            })
            .is_err());
    }

    #[test]
    fn video_scale_emits_event_checks_bounds_and_requires_keyframe() {
        let mut r = Receiver::with_caps(Limits::default(), caps::ALL);
        r.handle(Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: caps::VIDEO_VP9 | caps::VIDEO_SCALE,
        })
        .unwrap();
        r.handle(Message::OutputConfig {
            output: 0,
            width: 100,
            height: 100,
            refresh_mhz: 0,
        })
        .unwrap();
        r.handle(Message::VideoCreate {
            layer: 7,
            output: 0,
            width: 80,
            height: 60,
            codec: Codec::Vp9,
            chroma: vitral_proto::Chroma::Yuv420,
        })
        .unwrap();
        r.handle(Message::VideoFrame {
            layer: 7,
            keyframe: true,
            data: vec![1],
        })
        .unwrap();
        // Scaling larger than display size is rejected.
        assert!(r
            .handle(Message::VideoScale {
                layer: 7,
                width: 82,
                height: 60,
            })
            .is_err());
        // Valid downscale emits VideoScaled and enforces keyframe next.
        assert_eq!(
            r.handle(Message::VideoScale {
                layer: 7,
                width: 48,
                height: 36,
            })
            .unwrap(),
            Some(crate::Event::VideoScaled {
                layer: 7,
                width: 48,
                height: 36,
            })
        );
        assert!(r
            .handle(Message::VideoFrame {
                layer: 7,
                keyframe: false,
                data: vec![2],
            })
            .is_err());
        assert!(r
            .handle(Message::VideoFrame {
                layer: 7,
                keyframe: true,
                data: vec![3],
            })
            .is_ok());
    }
}
