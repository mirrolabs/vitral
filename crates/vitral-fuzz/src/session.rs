// SPDX-License-Identifier: AGPL-3.0-only
//! The session harness: an engine driven by arbitrary input, its messages
//! applied by a receiver, and a reference model of what must be shown.

use super::*;

/// Drives the engine with arbitrary calls and checks the receiver against an
/// independent model of what the screen should show.
///
/// Layout: three bytes of settings (receiver capabilities, encoding policy
/// and deltas, update size limit), then operations. Each operation is an
/// opcode byte (modulo 13: add output, create, destroy, place, update,
/// copy, cursor image, cursor move, local cursor, create video layer, video
/// frame, commit, nudge), an output byte, a layer byte and its arguments.
/// The engine offers every video codec; the receiver those of the first
/// byte. Returns how many committed frames were checked that showed
/// something other than black.
pub fn session(data: &[u8]) -> usize {
    let mut input = Bytes(data);
    let mut session = Session::new(&mut input);
    while !input.is_empty() {
        let op = input.byte() % 13;
        let output = u16::from(input.byte() % 2);
        let layer = u32::from(input.byte() % 4);
        match op {
            0 => session.add_output(output, &mut input),
            1 => session.create_layer(layer, output, &mut input),
            2 => session.destroy_layer(layer),
            3 => session.place_layer(layer, &mut input),
            4 => session.update_layer(layer, &mut input),
            5 => session.copy_within_layer(layer, &mut input),
            6 => session.cursor_image(&mut input),
            7 => session.move_cursor(output, &mut input),
            // The application starts or stops showing the cursor itself.
            8 => session.receiver.set_cursor_local(input.byte() & 1 == 0),
            9 => session.create_video_layer(layer, output, &mut input),
            10 => session.video_frame(layer, &mut input),
            11 => session.commit(output),
            _ => session.nudge_layer(layer, &mut input),
        }
    }
    session.checked
}

/// An engine, the receiver it feeds, and the model they are checked against.
struct Session {
    engine: Engine,
    receiver: Receiver,
    model: Model,
    /// What an application that redraws only damaged areas shows, per output.
    screens: std::collections::HashMap<u16, Vec<u32>>,
    /// Pixel count of each video layer, as the receiver's events tell it.
    video_sizes: BTreeMap<u32, usize>,
    /// Committed frames checked that showed something other than black.
    checked: usize,
}

impl Session {
    /// A connected engine and receiver, with the settings the first three
    /// bytes of `input` give.
    fn new(input: &mut Bytes<'_>) -> Self {
        let mut receiver_caps = u32::from(input.byte()) & caps::ALL;
        // A receiver that decodes AV1 decodes it in 4:4:4 too.
        if receiver_caps & caps::VIDEO_AV1 != 0 {
            receiver_caps |= caps::VIDEO_AV1_444;
        }
        let settings = input.byte();
        let policy = if settings & 1 == 0 {
            Policy::PreferLz4
        } else {
            Policy::RawOnly
        };
        // The receiver takes deltas, which the engine sends where smaller.
        let more = if settings & 2 == 0 {
            caps::more::DELTA
        } else {
            0
        };
        let max_update_bytes = 4 + usize::from(input.byte()) * 32;
        let mut engine = Engine::new(EngineConfig {
            policy,
            max_update_bytes,
            video: caps::VIDEO,
            ..EngineConfig::default()
        });
        let mut receiver = Receiver::with_caps(LIMITS, receiver_caps).with_more_caps(more);
        receiver.handle(engine.hello()).expect("engine hello");
        engine
            .accept_hello(&receiver.hello())
            .expect("receiver hello");
        if let Some(features) = engine.features() {
            receiver.handle(features).expect("engine features");
        }
        if let Some(Message::Features { caps }) = receiver.features() {
            engine.accept_features(caps).expect("receiver features");
        }
        Self {
            engine,
            receiver,
            model: Model::default(),
            screens: std::collections::HashMap::new(),
            video_sizes: BTreeMap::new(),
            checked: 0,
        }
    }

    fn add_output(&mut self, output: u16, input: &mut Bytes<'_>) {
        let (w, h) = (input.size(), input.size());
        if self.engine.add_output(output, w, h, 60_000).is_ok() {
            self.model.outputs.insert(output, (w, h));
        }
    }

    fn create_layer(&mut self, layer: u32, output: u16, input: &mut Bytes<'_>) {
        let (w, h) = (input.size(), input.size());
        if self.engine.create_layer(layer, output, w, h).is_ok() {
            self.model
                .layers
                .insert(layer, ModelLayer::new(output, w, h));
        }
    }

    fn create_video_layer(&mut self, layer: u32, output: u16, input: &mut Bytes<'_>) {
        let (w, h) = (input.size(), input.size() & !1);
        // The odd bit of the width asks for 4:4:4, where the link has it.
        let chroma = if w & 1 == 1 {
            self.engine.video_chroma()
        } else {
            Chroma::Yuv420
        };
        let created = self
            .engine
            .create_video_layer_in(layer, output, w & !1, h, chroma);
        if created.is_ok() {
            let mut l = ModelLayer::new(output, w & !1, h);
            l.pictured = Some(false);
            self.model.layers.insert(layer, l);
        }
    }

    /// Sends a frame; the receiver's application decodes it into the
    /// picture [`fake_decode`] gives, which the whole layer then shows.
    fn video_frame(&mut self, layer: u32, input: &mut Bytes<'_>) {
        let keyframe = input.byte() & 1 == 0;
        let data = vec![input.byte(), input.byte()];
        if self
            .engine
            .video_frame(layer, keyframe, data.clone())
            .is_ok()
        {
            let l = self.model.layers.get_mut(&layer).unwrap();
            l.pixels = fake_decode(&data, l.pixels.len());
            l.pictured = Some(true);
        }
    }

    fn destroy_layer(&mut self, layer: u32) {
        if self.engine.destroy_layer(layer).is_ok() {
            self.model.layers.remove(&layer);
        }
    }

    fn place_layer(&mut self, layer: u32, input: &mut Bytes<'_>) {
        let placement = Placement {
            x: i32::from(input.byte() as i8 / 4),
            y: i32::from(input.byte() as i8 / 4),
            z: i16::from(input.byte() as i8 % 4),
            visible: input.byte() % 4 != 0,
        };
        if self.engine.place_layer(layer, placement).is_ok() {
            let l = self.model.layers.get_mut(&layer).unwrap();
            // A video layer shown again shows what is below it until its
            // next picture (specification, `VideoFrame`).
            if l.pictured.is_some() && !l.placement.visible && placement.visible {
                l.pictured = Some(false);
            }
            l.placement = placement;
        }
    }

    fn update_layer(&mut self, layer: u32, input: &mut Bytes<'_>) {
        let rect = input.rect_in(self.model.layers.get(&layer));
        let pixels = pattern(rect.area() as usize, input.byte(), input.byte());
        if self.engine.update_layer(layer, rect, &pixels).is_ok() {
            self.model
                .layers
                .get_mut(&layer)
                .unwrap()
                .write(rect, &pixels);
        }
    }

    /// Moves one pixel in `every` of a rectangle a few levels up, as text
    /// drawn again: an update the engine may send as a delta.
    fn nudge_layer(&mut self, layer: u32, input: &mut Bytes<'_>) {
        let Some(l) = self.model.layers.get(&layer) else {
            return;
        };
        let rect = input.rect_in(Some(l));
        if !rect.fits_in(l.width, l.height) {
            return;
        }
        let step = u32::from(input.byte() % 4 + 1) * 0x0001_0101;
        let every = usize::from(input.byte() % 8) + 1;
        let mut pixels = Vec::with_capacity(rect.area() as usize);
        for y in rect.y..rect.y + rect.h {
            let start = (y * l.width + rect.x) as usize;
            pixels.extend_from_slice(&l.pixels[start..start + rect.w as usize]);
        }
        for p in pixels.iter_mut().step_by(every) {
            *p = p.wrapping_add(step);
        }
        if self.engine.update_layer(layer, rect, &pixels).is_ok() {
            if let Some(l) = self.model.layers.get_mut(&layer) {
                l.write(rect, &pixels);
            }
        }
    }

    fn copy_within_layer(&mut self, layer: u32, input: &mut Bytes<'_>) {
        let src = input.rect_in(self.model.layers.get(&layer));
        let (dst_x, dst_y) = match self.model.layers.get(&layer) {
            Some(l) if src.fits_in(l.width, l.height) => (
                u32::from(input.byte()) % (l.width - src.w + 1),
                u32::from(input.byte()) % (l.height - src.h + 1),
            ),
            _ => (u32::from(input.byte() % 48), u32::from(input.byte() % 48)),
        };
        if self
            .engine
            .copy_within_layer(layer, src, dst_x, dst_y)
            .is_ok()
        {
            let model_layer = self.model.layers.get_mut(&layer).unwrap();
            model_layer.copy(src, dst_x, dst_y);
        }
    }

    fn cursor_image(&mut self, input: &mut Bytes<'_>) {
        let (w, h) = (
            u16::from(input.byte() % 8 + 1),
            u16::from(input.byte() % 8 + 1),
        );
        let pixels = pattern(usize::from(w) * usize::from(h), input.byte(), 3);
        let _ = self.engine.set_cursor_image(w, h, 0, 0, &pixels);
    }

    fn move_cursor(&mut self, output: u16, input: &mut Bytes<'_>) {
        let (x, y) = (i32::from(input.byte()), i32::from(input.byte()));
        let _ = self.engine.move_cursor(output, x, y, input.byte() & 1 == 0);
    }

    /// Commits `output` and checks the receiver: its picture equals the
    /// model's, and redrawing only the damaged areas shows what a full
    /// redraw would.
    fn commit(&mut self, output: u16) {
        let Ok(messages) = self.engine.commit(output, 0) else {
            return;
        };
        for msg in messages {
            let bytes = vitral_proto::encode(&msg);
            assert_eq!(vitral_proto::decode(&bytes).as_ref(), Ok(&msg));
            match self.receiver.handle(msg.clone()) {
                Err(e) => panic!("receiver rejected {msg:?}: {e}"),
                Ok(Some(event)) => self.on_event(event),
                Ok(None) => {}
            }
        }
        let shown = &self
            .receiver
            .output(output)
            .expect("committed output")
            .pixels;
        let expected = self.model.compose(output);
        assert!(*shown == expected, "output {output} differs from the model");
        for o in self.receiver.outputs().collect::<Vec<_>>() {
            self.check_damage(o);
        }
        if expected.iter().any(|&p| p != 0) {
            self.checked += 1;
        }
    }

    /// Plays the receiver's application for video layers: it "decodes"
    /// each frame into a picture of the layer's size.
    fn on_event(&mut self, event: Event) {
        match event {
            Event::VideoCreated {
                layer,
                width,
                height,
                ..
            } => {
                self.video_sizes.insert(layer, (width * height) as usize);
            }
            Event::VideoDestroyed { layer } => {
                self.video_sizes.remove(&layer);
            }
            Event::VideoFrame { layer, data, .. } => {
                let picture = fake_decode(&data, self.video_sizes[&layer]);
                self.receiver
                    .set_video_picture(layer, &picture)
                    .expect("a video layer");
            }
            _ => {}
        }
    }

    /// Redraws the damaged area of `output` on the screen kept for it, and
    /// checks that the screen then equals the full picture.
    fn check_damage(&mut self, output: u16) {
        let mut full = Vec::new();
        let (w, h) = self.receiver.present(output, &mut full).expect("output");
        let screen = self.screens.entry(output).or_default();
        if screen.len() != full.len() {
            screen.clear();
            screen.resize(full.len(), 0);
        }
        if let Some(r) = self.receiver.take_damage(output) {
            let mut part = Vec::new();
            assert!(self.receiver.present_rect(output, r, &mut part));
            for row in 0..r.h {
                let start = ((r.y + row) * w + r.x) as usize;
                screen[start..start + r.w as usize]
                    .copy_from_slice(&part[(row * r.w) as usize..((row + 1) * r.w) as usize]);
            }
        }
        assert_eq!(screen.len(), (w * h) as usize);
        assert!(*screen == full, "damage on output {output} missed a change");
    }
}

/// What a correct receiver must show, written independently of the receiver core.
#[derive(Default)]
struct Model {
    outputs: BTreeMap<u16, (u32, u32)>,
    layers: BTreeMap<u32, ModelLayer>,
}

pub(crate) struct ModelLayer {
    output: u16,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pixels: Vec<u32>,
    placement: Placement,
    /// For a video layer, whether it has a picture to show.
    pictured: Option<bool>,
}

impl ModelLayer {
    fn new(output: u16, width: u32, height: u32) -> Self {
        Self {
            output,
            width,
            height,
            pixels: vec![0; (width * height) as usize],
            placement: Placement {
                x: 0,
                y: 0,
                z: 0,
                visible: false,
            },
            pictured: None,
        }
    }

    fn write(&mut self, rect: Rect, pixels: &[u32]) {
        for y in 0..rect.h {
            for x in 0..rect.w {
                let at = ((rect.y + y) * self.width + rect.x + x) as usize;
                self.pixels[at] = pixels[(y * rect.w + x) as usize];
            }
        }
    }

    fn copy(&mut self, src: Rect, dst_x: u32, dst_y: u32) {
        let mut block = Vec::with_capacity(src.area() as usize);
        for y in 0..src.h {
            for x in 0..src.w {
                block.push(self.pixels[((src.y + y) * self.width + src.x + x) as usize]);
            }
        }
        self.write(Rect::new(dst_x, dst_y, src.w, src.h), &block);
    }
}

impl Model {
    fn compose(&self, output: u16) -> Vec<u32> {
        let (width, height) = self.outputs[&output];
        let mut picture = vec![0; (width * height) as usize];
        let mut stack: Vec<(&u32, &ModelLayer)> = self
            .layers
            .iter()
            .filter(|(_, l)| l.output == output && l.placement.visible && l.pictured != Some(false))
            .collect();
        stack.sort_by_key(|(id, l)| (l.placement.z, **id));
        for (_, l) in stack {
            for y in 0..l.height {
                for x in 0..l.width {
                    let px = i64::from(l.placement.x) + i64::from(x);
                    let py = i64::from(l.placement.y) + i64::from(y);
                    if (0..i64::from(width)).contains(&px) && (0..i64::from(height)).contains(&py) {
                        picture[(py * i64::from(width) + px) as usize] =
                            l.pixels[(y * l.width + x) as usize];
                    }
                }
            }
        }
        picture
    }
}
