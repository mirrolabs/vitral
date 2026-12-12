// SPDX-License-Identifier: AGPL-3.0-only
//! Applying the sender's messages: to the receiver core, then to the page,
//! which draws what changed and shows the cursor; and the page's questions
//! about the link, for automated tests.

use super::*;

mod session;
mod windows;

impl Connection {
    /// Handles cursor motion and audio immediately ahead of any queued video
    /// decode, returning `true` only when a frame/control message was queued
    /// or a film ended for the cursor's move: messages are then to apply.
    pub(super) fn arrived(&mut self, msg: Message) -> Result<bool, String> {
        if matches!(msg, Message::CursorMove { .. }) {
            if self.receiver.handle(msg).is_ok() {
                self.post_cursor_at();
                // A film that ends for it is applied with this record.
                return Ok(self.film_cursor());
            }
            return Ok(false);
        }
        // Why the sender closes the link is noted as it arrives: the
        // backlog may wait for a video picture until after the link closed,
        // and a page replaced by another tab would then reconnect by itself.
        if let Message::Goodbye { reason } = msg {
            self.goodbye = Some(reason);
        }
        if !msg.is_audio() {
            self.film_queued(&msg);
            self.backlog.push_back(msg);
            return Ok(true);
        }
        if let Some(event) = self.receiver.handle(msg).map_err(status::refused)? {
            self.audio_event(event);
        }
        Ok(false)
    }

    /// Applies `msg` to the receiver core, then acts on the event it gives.
    pub(super) fn on_message(&mut self, msg: Message) -> Result<(), String> {
        self.reveal.note_message(&msg);
        // What a frame carries shows with its commit: the page hears of a
        // frame whole, or not yet.
        let kind = msg.kind();
        self.in_frame |= ["layer-", "tile-", "video-"]
            .iter()
            .any(|of_frame| kind.starts_with(of_frame));
        let masked = match msg {
            Message::VideoMask { layer, .. } | Message::LayerPlace { layer, .. } => Some(layer),
            _ => None,
        };
        let event = self.receiver.handle(msg).map_err(status::refused)?;
        if let Some(layer) = masked {
            self.sync_need(layer);
        }
        match event {
            Some(Event::Connected { caps: negotiated }) => self.greeted(negotiated),
            Some(Event::OutputConfigured {
                output,
                width,
                height,
                ..
            }) => self.output_configured(output, width, height),
            Some(Event::Frame {
                output,
                seq,
                sent_us,
            }) => {
                self.in_frame = false;
                self.frame_completed(output, seq, sent_us)
            }
            Some(Event::CursorChanged { .. }) => self.post_cursor(),
            Some(Event::CursorShape { name }) => {
                self.post(bridge::SHAPE, &[name.into()], None);
            }
            Some(Event::Caret { area, .. }) => {
                let (x, y, w, h) = area.unwrap_or((0, 0, 0, 0));
                let args = [
                    area.is_some().into(),
                    x.into(),
                    y.into(),
                    w.into(),
                    h.into(),
                ];
                self.post(bridge::CARET, &args, None);
            }
            Some(Event::VideoCreated {
                layer,
                codec,
                chroma,
                width,
                height,
            }) => self.video_created(layer, codec, chroma, width, height),
            Some(Event::VideoFrame {
                layer,
                keyframe,
                data,
            }) => self.video_frame(layer, keyframe, &data),
            Some(Event::VideoDestroyed { layer }) => self.video_destroyed(layer),
            Some(Event::VideoScaled {
                layer,
                width,
                height,
            }) => {
                if let Some(video) = self.videos.get_mut(&layer) {
                    video.resize(width, height);
                }
            }
            Some(Event::Goodbye { reason }) => self.goodbye = Some(reason),
            // The page keeps them with the computer's address.
            Some(
                event @ (Event::AudioStart { .. }
                | Event::AudioPacket { .. }
                | Event::AudioOwner { .. }),
            ) => self.audio_event(event),
            Some(Event::Certificates { hashes }) => {
                let flat: Vec<u8> = hashes.concat();
                let args = [Uint8Array::from(flat.as_slice()).into()];
                self.post(bridge::CERTIFICATES, &args, None);
            }
            Some(Event::CursorLane { key }) => self.cursor_opener.install(&key),
            Some(Event::Features { caps: more }) => self.features(more),
            Some(
                event @ (Event::WindowList { .. }
                | Event::TextFocus { .. }
                | Event::ScreenOptions { .. }),
            ) => self.windows_event(event),
            None => {}
        }
        Ok(())
    }

    /// The page measured how many pictures a second its screen shows: kept
    /// for the next links, and said to the sender now if linked.
    pub(super) fn display_rate(&mut self, hz: f64) {
        if hz.is_finite() && (1.0..=1000.0).contains(&hz.round()) {
            self.device.rate = Some(hz.round() as u16);
            self.send_display_rate();
        }
    }

    /// Says the display's rate to the sender, where it takes it.
    fn send_display_rate(&mut self) {
        let taken = self.receiver.negotiated().unwrap_or(0) & caps::DISPLAY_RATE != 0;
        if let (Some(hz), true) = (self.device.rate, taken) {
            self.send(&[Message::DisplayRate { hz }]);
        }
    }

    /// Sends the page the part of the output that changed since the last
    /// time, in the page's format.
    pub(crate) fn draw(&mut self) {
        let Some(output) = self.output else {
            return;
        };
        // A frame whose video picture is awaited is drawn with it, whole;
        // one whose commit has not come, with its commit; a new output
        // with its first frame, the page showing what it showed until
        // then. Its damage, the whole output, waits.
        if self.waiting.is_some() || self.in_frame || self.pending_output.is_some_and(|p| !p.3) {
            return;
        }
        // While the page has about a screen still to draw, changes wait,
        // merged in the receiver core, until it drew it ([`crate::pace`]).
        let screen = self
            .receiver
            .output(output)
            .map_or(0, |o| u64::from(o.width) * u64::from(o.height));
        if !self.pace.may_draw(screen) {
            self.draw_waits = true;
            return;
        }
        self.post_cursor_at();
        // The decoded pictures that came go first, each with its mask: the
        // exact pixels of their frames follow in the same message.
        self.show_held();
        let mut damage = self.receiver.take_damage(output);
        if damage.is_some() {
            self.health.checks.changed(bridge::now());
        }
        let mut arm_reveal = false;
        if damage.is_some() {
            if let Some((o, w, h, _)) = self.pending_output.take() {
                self.post(bridge::OUTPUT, &[o.into(), w.into(), h.into()], None);
                arm_reveal = true;
            }
        }
        // A video layer hidden, its area resting exactly below it, shows
        // that exact picture when it shows again, until its next decoded
        // picture: its last one is older than what is below it. Its tiles
        // stay closed until then, whatever mask comes with it showing again.
        for (&layer, video) in self.videos.iter_mut() {
            if self.receiver.video_hidden(layer) {
                video.has_picture = false;
                video.stale = true;
                video.frames.hid();
            }
        }
        // A video layer nothing covers is drawn straight once its first
        // picture is decoded; until then, or when replaced by a new video
        // layer that has no picture yet, the composed picture shows below.
        let fresh: Vec<u32> = self
            .videos
            .iter()
            .filter(|(layer, v)| v.has_picture && !self.direct.contains_key(layer))
            .map(|(&layer, _)| layer)
            .collect();
        for layer in fresh {
            if let Some(rect) = self.straight(layer) {
                self.direct.insert(layer, rect);
            }
        }
        // Video layers drawn straight that moved, were replaced, or that
        // something now covers: the page moves them, or drops them and the
        // composed picture is drawn there again. The page hears of it once
        // that picture is drawn: until then, what the page has below a video
        // is as old as the video, and would show for a moment.
        let mut moved = Vec::new();
        for (layer, was) in self.direct.clone() {
            let active = match self.videos.get(&layer) {
                // Made again (its area grew, or its bit rate rose) and
                // waiting for its first picture: the last picture of the
                // layer it replaces stays until then, rather than the
                // older picture below it.
                Some(v) if !v.has_picture => continue,
                Some(_) => self.straight(layer),
                None => None,
            };
            match active {
                Some(now) if now == was => {}
                Some(now) => {
                    self.direct.insert(layer, now);
                    let args = [
                        layer.into(),
                        now.x.into(),
                        now.y.into(),
                        now.w.into(),
                        now.h.into(),
                    ];
                    moved.push((bridge::VIDEO_PLACE, args.to_vec()));
                    damage = Some(damage.map_or(was, |d| d.union(was)));
                }
                None => {
                    self.direct.remove(&layer);
                    moved.push((bridge::VIDEO_GONE, vec![layer.into()]));
                    damage = Some(damage.map_or(was, |d| d.union(was)));
                }
            }
        }
        if let Some(damage) = damage {
            self.draw_outside_videos(output, damage);
            self.flush_reveal_drawn();
        }
        for (tag, args) in moved {
            self.post(tag, &args, None);
        }
        let direct: Vec<u32> = self.direct.keys().copied().collect();
        self.masks.retain(|layer, _| direct.contains(layer));
        for layer in direct {
            self.post_mask(layer);
        }
        if arm_reveal {
            self.arm_reveal();
        }
        self.maybe_reveal();
    }

    /// Tells the page where video `layer`, drawn straight, shows, if that
    /// changed since it was last told ([`bridge::VIDEO_MASK`]): the size of
    /// its tiles (none where the whole layer shows), their columns and
    /// rows, and their bits.
    pub(crate) fn post_mask(&mut self, layer: u32) {
        // A tile shows once the picture on screen is of a frame given after
        // a mask last added it ([`crate::framed_mask::Need`]).
        let current = self
            .receiver
            .video_mask(layer)
            .map(|(t, c, r, b)| (t, c, r, b.to_vec()));
        let shown = match self.videos.get(&layer) {
            Some(v) => v.frames.need.shown(current, v.frames.on_screen),
            None => current,
        };
        let mut next = shown.unwrap_or((0, 0, 0, Vec::new()));
        if self.waiting.is_some() || self.draw_waits {
            next = crate::framed_mask::hold_removed(next, self.masks.get(&layer));
        }
        let (tile, columns, rows, bits) = next;
        if self.masks.get(&layer).is_some_and(|m| m.3 == bits) {
            return;
        }
        // On a 2D canvas the tiles the video leaves are drawn exact again:
        // the exact pixels kept out of them ([`crate::tile_holes`]) go now.
        if let (true, Some(output), Some(&area)) = (self.rgba, self.output, self.direct.get(&layer))
        {
            let was = self
                .masks
                .get(&layer)
                .map_or((0, 0, 0, &[][..]), |m| (m.0, m.1, m.2, &m.3[..]));
            for r in crate::tile_holes::uncovered(area, was, (tile, columns, rows, &bits)) {
                self.draw_area(output, r);
            }
        }
        let bits_js = js_sys::Uint8Array::from(bits.as_slice());
        self.post(
            bridge::VIDEO_MASK,
            &[
                layer.into(),
                tile.into(),
                columns.into(),
                rows.into(),
                bits_js.into(),
            ],
            None,
        );
        self.masks.insert(layer, (tile, columns, rows, bits));
    }

    /// Draws `damage` of `output`, excluding areas covered by direct videos.
    pub(crate) fn draw_outside_videos(&mut self, output: u16, damage: Rect) {
        let mut parts = vec![damage];
        for (&layer, &area) in &self.direct {
            let posted = self.masks.get(&layer);
            let shown = match posted {
                Some(m) if self.rgba => (m.0, m.1, m.2, &m.3[..]),
                _ if self.rgba || self.receiver.video_mask(layer).is_none() => (0, 0, 0, &[][..]),
                _ => continue,
            };
            parts = parts
                .into_iter()
                .flat_map(|p| crate::tile_holes::outside(p, area, shown))
                .collect();
        }
        for r in parts {
            self.draw_area(output, r);
        }
    }

    /// Draws `r` of the composed picture of `output` on the page.
    pub(crate) fn draw_area(&mut self, output: u16, r: Rect) {
        let t0 = bridge::now();
        // Whole rows, as a first picture's, are taken from the picture as
        // they lie: copying them first cost as long as handing them over.
        let rows = self.receiver.present_rows(output, r);
        if rows.is_none() && !self.receiver.present_rect(output, r, &mut self.scratch) {
            return;
        }
        let t1 = bridge::now();
        let source = rows.unwrap_or(&self.scratch);
        let pixels = if self.rgba {
            convert::to_rgba(source, &mut self.bytes);
            Uint8Array::from(self.bytes.as_slice())
        } else {
            Uint8Array::from(bytemuck::cast_slice::<u32, u8>(source))
        };
        let t = &mut self.timings;
        t[2] += t1 - t0;
        t[3] += bridge::now() - t1;
        t[4] += f64::from(r.w) * f64::from(r.h);
        self.pace.posted(u64::from(r.w) * u64::from(r.h));
        let buffer: JsValue = pixels.buffer().into();
        let args = [
            r.x.into(),
            r.y.into(),
            r.w.into(),
            r.h.into(),
            pixels.into(),
        ];
        self.post(bridge::DRAW, &args, Some(&buffer));
    }

    /// Answers a test's question about the shown output; `extra` comes
    /// with the question.
    pub(super) fn answer(&self, what: &str, extra: &JsValue) -> JsValue {
        let rgba = |pixels: &[u32]| {
            let mut out = Vec::new();
            convert::to_rgba(pixels, &mut out);
            JsValue::from(Uint8Array::from(out.as_slice()))
        };
        match what {
            "picture" => self
                .output
                .and_then(|o| self.receiver.output(o))
                .map_or(JsValue::NULL, |o| rgba(&o.pixels)),
            "presented" => {
                let mut pixels = Vec::new();
                self.output
                    .and_then(|o| {
                        self.receiver
                            .present_with_cursor(o, !self.cursor_local, &mut pixels)
                    })
                    .map_or(JsValue::NULL, |_| rgba(&pixels))
            }
            "video-frames" => JsValue::from_f64(self.decoded as f64),
            "link-state" => self.link_state(),
            "audio" => self.audio_note().map_or(JsValue::NULL, JsValue::from),
            "via" => self.via().into(),
            "transport" => match self.target {
                Target::WebSocket(_) => "websocket".into(),
                Target::WebTransport(..) => "webtransport".into(),
            },
            // When the first picture showed, in ms since the page started,
            // and how many links the page opened.
            "startup" => {
                let first = self.startup.first.map_or(JsValue::NULL, JsValue::from_f64);
                Array::of2(&first, &JsValue::from(self.startup.links)).into()
            }
            "timings" => {
                let timings: Array = self.timings.iter().map(|t| JsValue::from_f64(*t)).collect();
                timings.push(extra);
                timings.into()
            }
            _ => JsValue::NULL,
        }
    }
}
