// SPDX-License-Identifier: AGPL-3.0-only
//! Video layers: areas sent as a video stream that the caller encodes. The
//! engine checks the calls and queues the messages.

use vitral_proto::{caps, Chroma, Codec, Message};

use crate::{check_size, Engine, EngineError, LayerMirror, VideoState};

impl Engine {
    /// The codec of this link's video layers: the most preferred one both
    /// peers announced and not avoided, or `None`.
    pub fn video_codec(&self) -> Option<Codec> {
        Codec::choose(self.negotiated? & caps::VIDEO & !self.avoided)
    }

    /// Stops using `codec` for this link's video layers, because its encoder
    /// failed to start. [`Engine::video_codec`] then returns the next codec
    /// both peers announced, if any.
    pub fn avoid_codec(&mut self, codec: Codec) {
        self.avoided |= codec.cap();
    }

    /// The chroma subsampling this link's video layers may use: 4:4:4 if
    /// both peers announced it for [`Engine::video_codec`]'s codec and it
    /// was not avoided ([`Engine::avoid_444`]), else 4:2:0. The chroma never
    /// changes which codec the link uses.
    pub fn video_chroma(&self) -> Chroma {
        match (self.video_codec(), self.negotiated) {
            (Some(codec), Some(negotiated)) => Chroma::choose(codec, negotiated & !self.avoided),
            _ => Chroma::Yuv420,
        }
    }

    /// Stops using 4:4:4 for this link's `codec` layers, because its encoder
    /// cannot produce it. [`Engine::video_chroma`] then returns 4:2:0.
    pub fn avoid_444(&mut self, codec: Codec) {
        self.avoided |= codec.cap_444();
    }

    /// Creates a 4:2:0 video layer on `output`, black and hidden until
    /// placed, and returns the codec its frames must use. The size must be
    /// even.
    pub fn create_video_layer(
        &mut self,
        layer: u32,
        output: u16,
        width: u32,
        height: u32,
    ) -> Result<Codec, EngineError> {
        self.create_video_layer_in(layer, output, width, height, Chroma::Yuv420)
    }

    /// Creates a video layer as [`Engine::create_video_layer`] does, with
    /// the chroma subsampling its encoder produces. 4:4:4 is allowed only
    /// where [`Engine::video_chroma`] returns it.
    pub fn create_video_layer_in(
        &mut self,
        layer: u32,
        output: u16,
        width: u32,
        height: u32,
        chroma: Chroma,
    ) -> Result<Codec, EngineError> {
        self.connected()?;
        if chroma == Chroma::Yuv444 && self.video_chroma() != chroma {
            return Err(EngineError::NotNegotiated("4:4:4 video"));
        }
        check_size(width, height)?;
        if width < 2 || height < 2 || width % 2 != 0 || height % 2 != 0 {
            return Err(EngineError::InvalidSize);
        }
        let codec = self
            .video_codec()
            .ok_or(EngineError::NotNegotiated("video codec"))?;
        if !self.outputs.contains_key(&output) {
            return Err(EngineError::UnknownOutput(output));
        }
        if self.layers.contains_key(&layer) {
            return Err(EngineError::LayerExists(layer));
        }
        self.layers.insert(
            layer,
            LayerMirror {
                width,
                height,
                pixels: Vec::new(),
                placement: None,
                video: Some(VideoState { started: false }),
            },
        );
        self.queue.push(Message::VideoCreate {
            layer,
            output,
            width,
            height,
            codec,
            chroma,
        });
        Ok(codec)
    }

    /// Queues one coded picture of video layer `layer`, sent with the next
    /// commit. The first frame of a layer, and the first after
    /// [`Engine::video_scale`], must be a key frame.
    pub fn video_frame(
        &mut self,
        layer: u32,
        keyframe: bool,
        data: Vec<u8>,
    ) -> Result<(), EngineError> {
        self.connected()?;
        let mirror = self
            .layers
            .get_mut(&layer)
            .ok_or(EngineError::UnknownLayer(layer))?;
        let Some(VideoState { started }) = &mut mirror.video else {
            return Err(EngineError::NotVideoLayer(layer));
        };
        if !*started && !keyframe {
            return Err(EngineError::KeyframeRequired(layer));
        }
        *started = true;
        if keyframe {
            self.keyframes.remove(&layer);
        }
        self.queue.push(Message::VideoFrame {
            layer,
            keyframe,
            data,
        });
        Ok(())
    }

    /// Returns true if the receiver shows video layers only in the tiles a
    /// mask selects ([`Engine::video_mask`]).
    pub fn masks_video(&self) -> bool {
        self.negotiated.is_some_and(|n| n & caps::VIDEO_MASK != 0)
    }

    /// Queues where video layer `layer` is shown, sent with the next commit.
    ///
    /// Bit `i` of `bits`, least significant first, covers the `tile`-pixel
    /// square `i` of the layer, row by row. Where a bit is clear, the layers
    /// below show through. `bits` must hold exactly one bit per square.
    pub fn video_mask(&mut self, layer: u32, tile: u16, bits: Vec<u8>) -> Result<(), EngineError> {
        self.connected()?;
        if !self.masks_video() {
            return Err(EngineError::NotNegotiated("video mask"));
        }
        let mirror = self
            .layers
            .get(&layer)
            .ok_or(EngineError::UnknownLayer(layer))?;
        if mirror.video.is_none() {
            return Err(EngineError::NotVideoLayer(layer));
        }
        let tiles = u64::from(mirror.width.div_ceil(u32::from(tile.max(1))))
            * u64::from(mirror.height.div_ceil(u32::from(tile.max(1))));
        if tile == 0 || bits.len() as u64 != tiles.div_ceil(8) {
            return Err(EngineError::InvalidSize);
        }
        self.queue.push(Message::VideoMask { layer, tile, bits });
        Ok(())
    }

    /// Returns true if the receiver accepts [`Message::VideoScale`], which
    /// changes a video layer's coded size without recreating the layer.
    pub fn scales_video(&self) -> bool {
        self.negotiated.is_some_and(|n| n & caps::VIDEO_SCALE != 0)
    }

    /// Changes the coded size of video layer `layer` to `width` by `height`
    /// (even, at most the layer's display size). The next frame queued for
    /// `layer` must be a key frame.
    pub fn video_scale(&mut self, layer: u32, width: u32, height: u32) -> Result<(), EngineError> {
        self.connected()?;
        if !self.scales_video() {
            return Err(EngineError::NotNegotiated("video-scale"));
        }
        let mirror = self
            .layers
            .get_mut(&layer)
            .ok_or(EngineError::UnknownLayer(layer))?;
        let Some(VideoState { started }) = &mut mirror.video else {
            return Err(EngineError::NotVideoLayer(layer));
        };
        if width < 2
            || height < 2
            || width % 2 != 0
            || height % 2 != 0
            || width > mirror.width
            || height > mirror.height
        {
            return Err(EngineError::InvalidSize);
        }
        *started = false;
        self.queue.push(Message::VideoScale {
            layer,
            width,
            height,
        });
        Ok(())
    }

    /// Records the receiver's request for a key frame of `layer`.
    ///
    /// A request for a layer already destroyed is ignored, since the
    /// receiver may not know yet. A request when no video codec was
    /// negotiated is an error.
    pub fn keyframe_requested(&mut self, layer: u32) -> Result<(), EngineError> {
        self.connected()?;
        if self.video_codec().is_none() {
            return Err(EngineError::NotNegotiated("video codec"));
        }
        if self.layers.get(&layer).is_some_and(|l| l.video.is_some()) {
            self.keyframes.insert(layer);
        }
        Ok(())
    }

    /// Returns true if the receiver asked for a key frame of `layer` that
    /// has not been sent yet.
    pub fn wants_keyframe(&self, layer: u32) -> bool {
        self.keyframes.contains(&layer)
    }
}

#[cfg(test)]
mod tests;
