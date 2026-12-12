// SPDX-License-Identifier: AGPL-3.0-only
//! Applying the sender's messages to the cache, one method per message.
//!
//! Layer changes go to the cache at once and mark the area they cover as
//! damaged; nothing is composed until the output's next commit.

use vitral_proto::{caps, Chroma, Message, Placement, Rect};

use crate::draw::bytes;
use crate::{require, Applied, Event, Layer, Output, Receiver, ReceiverError, VideoState};

impl Receiver {
    /// Applies one message that follows the greeting. `negotiated` holds the
    /// features both peers announced.
    pub(crate) fn apply(&mut self, msg: Message, negotiated: u32) -> Applied {
        let kind = msg.kind();
        match msg {
            Message::Hello { .. } => Err(ReceiverError::UnexpectedMessage("second hello")),
            Message::Features { caps } => self.features_from(caps, negotiated),
            Message::OutputConfig {
                output,
                width,
                height,
                refresh_mhz,
            } => self.configure_output(output, width, height, refresh_mhz),
            Message::LayerCreate {
                layer,
                output,
                width,
                height,
            } => self.create_layer(layer, output, width, height, None),
            Message::LayerDestroy { layer } => self.destroy_layer(layer),
            Message::LayerPlace {
                layer,
                x,
                y,
                z,
                visible,
            } => self.place_layer(layer, Placement { x, y, z, visible }),
            Message::LayerUpdate {
                layer,
                rect,
                encoding,
                data,
            } => self.update_layer(layer, rect, encoding, &data, negotiated),
            Message::LayerCopy {
                layer,
                src,
                dst_x,
                dst_y,
            } => {
                require(negotiated, caps::LAYER_COPY, "layer-copy")?;
                self.copy_in_layer(layer, src, dst_x, dst_y)
            }
            Message::TileKeep { layer, src, slot } => {
                require(negotiated, caps::TILES, "tiles")?;
                self.keep_tile(layer, src, slot)
            }
            Message::TileDraw {
                slot,
                layer,
                dst_x,
                dst_y,
            } => {
                require(negotiated, caps::TILES, "tiles")?;
                self.draw_tile(slot, layer, dst_x, dst_y)
            }
            Message::LayerBlend {
                layer,
                rect,
                alpha,
                beta,
            } => {
                require(negotiated, caps::BLEND, "blend")?;
                self.blend_area(layer, rect, alpha, beta)
            }
            Message::CursorImage {
                width,
                height,
                hot_x,
                hot_y,
                pixels,
            } => self.set_cursor_image((width, height), (hot_x, hot_y), pixels),
            Message::CursorDensity { density } => {
                require(negotiated, caps::CURSOR_DENSITY, "cursor-density")?;
                self.cursor.density = density;
                Ok(None)
            }
            Message::CursorShape { name } => Ok(Some(Event::CursorShape { name })),
            Message::CursorMove {
                output,
                x,
                y,
                visible,
            } => self.move_cursor(output, x, y, visible),
            Message::CursorLane { key } => {
                require(negotiated, caps::CURSOR_DATAGRAMS, "cursor-datagrams")?;
                Ok(Some(Event::CursorLane { key }))
            }
            msg @ Message::Caret { .. } => self.caret(msg, negotiated),
            msg @ (Message::WindowList { .. }
            | Message::TextFocus { .. }
            | Message::ScreenOptions { .. }) => self.windows(msg, negotiated),
            Message::VideoCreate {
                layer,
                output,
                width,
                height,
                codec,
                chroma,
            } => {
                require(negotiated, codec.cap(), "video codec")?;
                if chroma == Chroma::Yuv444 && Chroma::choose(codec, negotiated) != chroma {
                    return Err(ReceiverError::NotNegotiated("4:4:4 video"));
                }
                let video = Some(VideoState::default());
                self.create_layer(layer, output, width, height, video)?;
                Ok(Some(Event::VideoCreated {
                    layer,
                    codec,
                    chroma,
                    width,
                    height,
                }))
            }
            Message::VideoFrame {
                layer,
                keyframe,
                data,
            } => self.video_frame(layer, keyframe, data),
            Message::VideoMask { layer, tile, bits } => {
                require(negotiated, caps::VIDEO_MASK, "video mask")?;
                self.set_video_mask(layer, tile, bits).map(|()| None)
            }
            Message::VideoScale {
                layer,
                width,
                height,
            } => {
                require(negotiated, caps::VIDEO_SCALE, "video-scale")?;
                self.video_scale(layer, width, height)
            }
            Message::AudioStart {
                codec,
                channels,
                frame_us,
                key,
            } => self.audio_start(codec, channels, frame_us, key, negotiated),
            Message::AudioPacket {
                seq,
                captured_us,
                data,
            } => self.audio_packet(seq, captured_us, data, negotiated),
            Message::AudioOwner { state, name } => {
                require(negotiated, caps::AUDIO_OPUS, "audio codec")?;
                Ok(Some(Event::AudioOwner { state, name }))
            }
            Message::Goodbye { reason } => Ok(Some(Event::Goodbye { reason })),
            Message::Certificates { hashes } => {
                require(negotiated, caps::CERTIFICATES, "certificates")?;
                Ok(Some(Event::Certificates { hashes }))
            }
            Message::Commit {
                output,
                seq,
                sent_us,
            } => {
                self.compose(output)?;
                Ok(Some(Event::Frame {
                    output,
                    seq,
                    sent_us,
                }))
            }
            Message::Ack { .. }
            | Message::ScreenSize { .. }
            | Message::DisplayRate { .. }
            | Message::Screens { .. }
            | Message::VideoKeyframeRequest { .. }
            | Message::Report { .. }
            | Message::AudioWant { .. }
            | Message::Check { .. }
            | Message::WindowRequest { .. }
            | Message::ScreenRequest { .. }
            | Message::PointerMotion { .. }
            | Message::PointerButton { .. }
            | Message::PointerAxis { .. }
            // Messages that only a receiver sends are a protocol error here.
            | Message::Key { .. }
            | Message::Touch { .. }
            | Message::FingerScroll { .. }
            | Message::Pen { .. }
            | Message::Text { .. } => Err(ReceiverError::UnexpectedMessage(kind)),
        }
    }

    /// Creates `output`, or resizes it; either way it starts black and is
    /// shown whole at its next commit.
    fn configure_output(
        &mut self,
        output: u16,
        width: u32,
        height: u32,
        refresh_mhz: u32,
    ) -> Applied {
        let old = self
            .outputs
            .get(&output)
            .map(|o| bytes(o.width, o.height))
            .unwrap_or(0);
        if old == 0 && self.outputs.len() >= self.limits.max_outputs {
            return Err(ReceiverError::LimitExceeded("outputs"));
        }
        self.reserve(bytes(width, height), old)?;
        let pixels = vec![0; (width as usize) * (height as usize)];
        let full = Some(Rect::new(0, 0, width, height));
        self.outputs.insert(
            output,
            Output {
                width,
                height,
                refresh_mhz,
                pixels,
                pending: full,
                shown: full,
            },
        );
        Ok(Some(Event::OutputConfigured {
            output,
            width,
            height,
            refresh_mhz,
        }))
    }

    /// Creates a layer on `output`, black and hidden until it is placed; a
    /// video layer if `video` is set.
    fn create_layer(
        &mut self,
        layer: u32,
        output: u16,
        width: u32,
        height: u32,
        video: Option<VideoState>,
    ) -> Applied {
        if !self.outputs.contains_key(&output) {
            return Err(ReceiverError::UnknownOutput(output));
        }
        if self.layers.contains_key(&layer) {
            return Err(ReceiverError::LayerExists(layer));
        }
        if self.layers.len() >= self.limits.max_layers {
            return Err(ReceiverError::LimitExceeded("layers"));
        }
        self.reserve(bytes(width, height), 0)?;
        let pixels = vec![0; (width as usize) * (height as usize)];
        self.layers.insert(
            layer,
            Layer {
                output,
                width,
                height,
                pixels,
                x: 0,
                y: 0,
                z: 0,
                visible: false,
                video,
                mask: None,
            },
        );
        Ok(None)
    }

    /// Removes a layer; what it covered is drawn again.
    fn destroy_layer(&mut self, layer: u32) -> Applied {
        let l = self
            .layers
            .remove(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        self.cache_bytes -= bytes(l.width, l.height);
        if l.visible {
            self.damage(l.output, l.x, l.y, l.width, l.height);
        }
        Ok(l.video.map(|_| Event::VideoDestroyed { layer }))
    }

    /// Moves, restacks, shows or hides a layer: its pixels stay as they are,
    /// and only the areas it left and now covers are drawn again.
    fn place_layer(&mut self, layer: u32, placement: Placement) -> Applied {
        let l = self
            .layers
            .get_mut(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        let before = Placement {
            x: l.x,
            y: l.y,
            z: l.z,
            visible: l.visible,
        };
        (l.x, l.y, l.z, l.visible) = (placement.x, placement.y, placement.z, placement.visible);
        // A video layer shown again shows what lies below it until its next
        // decoded picture, not the picture it had when it was hidden.
        if let (Some(video), false, true) = (&mut l.video, before.visible, placement.visible) {
            video.pictured = false;
        }
        let (out, w, h) = (l.output, l.width, l.height);
        if before != placement {
            if before.visible {
                self.damage(out, before.x, before.y, w, h);
            }
            if placement.visible {
                self.damage(out, placement.x, placement.y, w, h);
            }
        }
        Ok(None)
    }

    /// Copies `src` of a layer to (`dst_x`, `dst_y`) of the same layer, as
    /// when its content scrolled.
    fn copy_in_layer(&mut self, layer: u32, src: Rect, dst_x: u32, dst_y: u32) -> Applied {
        let l = self
            .layers
            .get_mut(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        if l.video.is_some() {
            return Err(ReceiverError::IsVideoLayer(layer));
        }
        let dst = Rect::new(dst_x, dst_y, src.w, src.h);
        if !src.fits_in(l.width, l.height) || !dst.fits_in(l.width, l.height) {
            return Err(ReceiverError::OutOfBounds);
        }
        vitral_codec::copy_rect(&mut l.pixels, l.width, src, dst_x, dst_y);
        if l.visible {
            let x = l.x.saturating_add(dst_x as i32);
            let (out, y) = (l.output, l.y.saturating_add(dst_y as i32));
            self.damage(out, x, y, src.w, src.h);
        }
        Ok(None)
    }

    /// Hands a coded picture of a video layer to the application, which
    /// decodes it. Decoding starts at a key frame.
    fn video_frame(&mut self, layer: u32, keyframe: bool, data: Vec<u8>) -> Applied {
        let l = self
            .layers
            .get_mut(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        let Some(VideoState { started, .. }) = &mut l.video else {
            return Err(ReceiverError::NotVideoLayer(layer));
        };
        if !*started && !keyframe {
            return Err(ReceiverError::KeyframeRequired(layer));
        }
        *started = true;
        Ok(Some(Event::VideoFrame {
            layer,
            keyframe,
            data,
        }))
    }

    /// Reconfigures a video layer's coded size; the next frame must be a key frame.
    fn video_scale(&mut self, layer: u32, width: u32, height: u32) -> Applied {
        let l = self
            .layers
            .get_mut(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        let Some(VideoState { started, .. }) = &mut l.video else {
            return Err(ReceiverError::NotVideoLayer(layer));
        };
        if width < 2
            || height < 2
            || width % 2 != 0
            || height % 2 != 0
            || width > l.width
            || height > l.height
        {
            return Err(ReceiverError::OutOfBounds);
        }
        *started = false;
        Ok(Some(Event::VideoScaled {
            layer,
            width,
            height,
        }))
    }

    /// Takes a new cursor picture of `size` with its hot spot at `hot`.
    fn set_cursor_image(&mut self, size: (u16, u16), hot: (u16, u16), pixels: Vec<u32>) -> Applied {
        self.cursor_damage();
        let (size, hot) = (
            (u32::from(size.0), u32::from(size.1)),
            (u32::from(hot.0), u32::from(hot.1)),
        );
        let c = &mut self.cursor;
        let fine = crate::cursor::Fine {
            density: c.density,
            size,
            hot,
            pixels,
        };
        let (shown, fine) = fine.shown();
        ((c.width, c.height), (c.hot_x, c.hot_y), c.pixels) = (shown.size, shown.hot, shown.pixels);
        c.fine = fine;
        self.cursor_serial += 1;
        self.cursor_damage();
        Ok(Some(Event::CursorChanged {
            output: self.cursor.output,
        }))
    }

    /// Moves the cursor, shows or hides it, possibly onto another output.
    fn move_cursor(&mut self, output: u16, x: i32, y: i32, visible: bool) -> Applied {
        if !self.outputs.contains_key(&output) {
            return Err(ReceiverError::UnknownOutput(output));
        }
        let previous = self.cursor.output;
        self.cursor_damage();
        (
            self.cursor.output,
            self.cursor.x,
            self.cursor.y,
            self.cursor.visible,
        ) = (output, x, y, visible);
        self.cursor_damage();
        if previous != output {
            // The cursor left another output; that one needs a redraw too.
            return Ok(Some(Event::CursorChanged { output: previous }));
        }
        Ok(Some(Event::CursorChanged { output }))
    }
}
