// SPDX-License-Identifier: AGPL-3.0-only
//! Drives a [`vitral_engine::Engine`] from a [`Scene`], the way a compositor
//! integration would: one layer per surface, positions as placements, and
//! scrolling expressed as an in-layer copy. When a video codec was
//! negotiated, the picture of the video window becomes a video layer.

use vitral_engine::{Engine, EngineConfig, EngineError, Placement};
use vitral_proto::{Message, Rect};
use vitral_video::{Acceleration, Encoder, EncoderConfig};

use crate::scene::{cursor_image, Scene, StepInfo, Window, BACKGROUND_ID, DOCUMENT_ID, VIDEO_ID};

/// Output used by the tools.
pub const OUTPUT: u16 = 0;
const TITLE_BAR: u32 = 28;

/// The video layer over the video window's picture.
const VIDEO_LAYER: u32 = VIDEO_ID + 1000;

/// Layered sender: the approach Vitral is built on.
pub struct LayeredDriver {
    engine: Engine,
    started: bool,
    /// Which video encoders may be used; `None` for no video.
    acceleration: Option<Acceleration>,
    video: Option<VideoArea>,
    /// Where the text cursor is said to be, for tests of receivers.
    caret: Option<(i32, i32, u16, u16)>,
    /// The receiver holds a blank picture as its background ([`Self::blank_frame`]).
    blank: bool,
}

/// The part of the video window sent as a video layer: its picture below
/// the title bar, cut to even sizes.
pub struct VideoArea {
    encoder: Encoder,
    /// The area in the window.
    rect: Rect,
    /// Where it is on the output: x, y, width, height.
    on_output: (i32, i32, u32, u32),
    last: Vec<u32>,
}

impl VideoArea {
    /// Where the video layer is on the output: x, y, width, height.
    pub fn rect_on_output(&self) -> (i32, i32, u32, u32) {
        self.on_output
    }

    /// The system encoder in use.
    pub fn encoder_name(&self) -> &str {
        self.encoder.element()
    }
}

impl LayeredDriver {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            engine: Engine::new(config),
            started: false,
            acceleration: None,
            video: None,
            caret: None,
            blank: false,
        }
    }

    /// Says a text cursor at `caret` (x, y, width, height) with each frame,
    /// to receivers that take it.
    pub fn set_caret(&mut self, caret: Option<(i32, i32, u16, u16)>) {
        self.caret = caret;
    }

    /// A driver that offers the video codecs among `codecs` (capability
    /// bits) that the system can encode with.
    pub fn with_video(mut config: EngineConfig, acceleration: Acceleration, codecs: u32) -> Self {
        config.video = vitral_video::encoder_caps(acceleration) & codecs;
        Self {
            acceleration: Some(acceleration),
            ..Self::new(config)
        }
    }

    /// The video layer, once it exists.
    pub fn video(&self) -> Option<&VideoArea> {
        self.video.as_ref()
    }

    /// Records the receiver's request for a key frame.
    pub fn keyframe_requested(&mut self, layer: u32) -> Result<(), EngineError> {
        self.engine.keyframe_requested(layer)
    }

    pub fn hello(&self) -> Message {
        self.engine.hello()
    }

    /// Accepts the receiver's greeting; returns the negotiated features.
    pub fn accept_hello(&mut self, msg: &Message) -> Result<u32, EngineError> {
        self.engine.accept_hello(msg)
    }

    /// The second word of features to send right after the receiver's
    /// greeting, where both announced one (`caps::MORE`).
    pub fn features(&self) -> Option<Message> {
        self.engine.features()
    }

    /// Records that the receiver presented frame `seq`.
    pub fn acknowledge(&mut self, seq: u64) -> Result<(), EngineError> {
        self.engine.acknowledge(OUTPUT, seq)
    }

    /// Frames sent but not yet acknowledged.
    pub fn unacknowledged(&self) -> u64 {
        self.engine.unacknowledged(OUTPUT)
    }

    /// Adds the output and creates the layers of `scene`, once.
    fn start(&mut self, scene: &Scene) -> Result<(), EngineError> {
        if self.started {
            return Ok(());
        }
        self.started = true;
        let e = &mut self.engine;
        e.add_output(OUTPUT, scene.width, scene.height, 60_000)?;
        let (cw, ch, cursor) = cursor_image();
        e.set_cursor_image(cw, ch, 0, 0, &cursor)?;
        e.create_layer(BACKGROUND_ID, OUTPUT, scene.width, scene.height)?;
        self.background(scene, &scene.background)?;
        for w in &scene.windows {
            self.engine.create_layer(w.id, OUTPUT, w.width, w.height)?;
        }
        self.video = self.start_video(scene.window(VIDEO_ID))?;
        Ok(())
    }

    /// Shows `pixels` as the background of `scene`.
    fn background(&mut self, scene: &Scene, pixels: &[u32]) -> Result<(), EngineError> {
        let e = &mut self.engine;
        let whole = Rect::new(0, 0, scene.width, scene.height);
        e.update_layer(BACKGROUND_ID, whole, pixels)?;
        e.place_layer(
            BACKGROUND_ID,
            Placement {
                x: 0,
                y: 0,
                z: i16::MIN,
                visible: true,
            },
        )
    }

    /// Produces the messages of a blank white picture of the size of
    /// `scene`, with no window: what a display just made shows before the
    /// system draws its desktop. The next [`Self::frame`] shows the scene.
    pub fn blank_frame(
        &mut self,
        scene: &Scene,
        sent_us: u64,
    ) -> Result<Vec<Message>, EngineError> {
        self.start(scene)?;
        self.blank = true;
        let white = vec![0x00ff_ffff; (scene.width * scene.height) as usize];
        self.background(scene, &white)?;
        self.engine.commit(OUTPUT, sent_us)
    }

    /// Produces the messages for the current state of `scene`.
    pub fn frame(
        &mut self,
        scene: &Scene,
        info: StepInfo,
        sent_us: u64,
    ) -> Result<Vec<Message>, EngineError> {
        self.start(scene)?;
        if std::mem::take(&mut self.blank) {
            self.background(scene, &scene.background)?;
        }
        let e = &mut self.engine;
        e.place_caret(OUTPUT, self.caret)?;
        if let Some(dy) = info.scrolled_px {
            // After skipped frames the scroll may exceed the window; then
            // nothing reusable is left and the update below resends it all.
            let doc = scene.window(DOCUMENT_ID);
            if TITLE_BAR + dy < doc.height {
                let src = Rect::new(0, TITLE_BAR + dy, doc.width, doc.height - TITLE_BAR - dy);
                e.copy_within_layer(DOCUMENT_ID, src, 0, TITLE_BAR)?;
            }
        }
        for w in &scene.windows {
            let pixels = match &self.video {
                // The video layer covers that area: the window keeps it
                // black, so it is not sent again.
                Some(video) if w.id == VIDEO_ID => without(w, video.rect),
                _ => w.pixels.clone(),
            };
            e.update_layer(w.id, Rect::new(0, 0, w.width, w.height), &pixels)?;
            e.place_layer(
                w.id,
                Placement {
                    x: w.x,
                    y: w.y,
                    z: w.z,
                    visible: true,
                },
            )?;
        }
        self.send_video(scene.window(VIDEO_ID))?;
        let e = &mut self.engine;
        e.move_cursor(OUTPUT, scene.cursor.0, scene.cursor.1, true)?;
        e.commit(OUTPUT, sent_us)
    }

    /// Creates the video layer if a codec was negotiated and the system has
    /// an encoder for it.
    fn start_video(&mut self, window: &Window) -> Result<Option<VideoArea>, EngineError> {
        let (Some(acceleration), Some(codec)) = (self.acceleration, self.engine.video_codec())
        else {
            return Ok(None);
        };
        let rect = Rect::new(
            0,
            TITLE_BAR,
            window.width & !1,
            (window.height - TITLE_BAR) & !1,
        );
        let config = EncoderConfig::new(codec, rect.w, rect.h, 30, acceleration);
        let encoder = match Encoder::new(config) {
            Ok(encoder) => encoder,
            Err(e) => {
                eprintln!("vitral-tools: no video layer: {e}");
                return Ok(None);
            }
        };
        self.engine
            .create_video_layer(VIDEO_LAYER, OUTPUT, rect.w, rect.h)?;
        Ok(Some(VideoArea {
            encoder,
            rect,
            on_output: (window.x, window.y + rect.y as i32, rect.w, rect.h),
            last: Vec::new(),
        }))
    }

    /// Places the video layer over its window and sends its picture, when
    /// it changed or the receiver asked for a key frame.
    fn send_video(&mut self, window: &Window) -> Result<(), EngineError> {
        let Some(video) = &mut self.video else {
            return Ok(());
        };
        let e = &mut self.engine;
        let (x, y) = (
            window.x + video.rect.x as i32,
            window.y + video.rect.y as i32,
        );
        video.on_output = (x, y, video.rect.w, video.rect.h);
        e.place_layer(
            VIDEO_LAYER,
            Placement {
                x,
                y,
                z: window.z,
                visible: true,
            },
        )?;
        let picture = crop(window, video.rect);
        let keyframe = e.wants_keyframe(VIDEO_LAYER);
        if picture == video.last && !keyframe {
            return Ok(());
        }
        // An encoder failure leaves the area as it was; the next picture
        // tries again.
        let frames = video.encoder.encode(&picture, keyframe).unwrap_or_default();
        for frame in frames {
            e.video_frame(VIDEO_LAYER, frame.keyframe, frame.data)?;
        }
        video.last = picture;
        Ok(())
    }
}

/// The pixels of `rect` in `window`.
fn crop(window: &Window, rect: Rect) -> Vec<u32> {
    let mut out = Vec::with_capacity(rect.area() as usize);
    for y in rect.y..rect.y + rect.h {
        let start = (y * window.width + rect.x) as usize;
        out.extend_from_slice(&window.pixels[start..start + rect.w as usize]);
    }
    out
}

/// The window's pixels with `rect` black.
fn without(window: &Window, rect: Rect) -> Vec<u32> {
    let mut out = window.pixels.clone();
    for y in rect.y..rect.y + rect.h {
        let start = (y * window.width + rect.x) as usize;
        out[start..start + rect.w as usize].fill(0);
    }
    out
}
