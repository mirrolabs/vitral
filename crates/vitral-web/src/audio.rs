// SPDX-License-Identifier: AGPL-3.0-only
//! The computer's sound, on the link side: decoded by the browser's own
//! Opus decoder (WebCodecs, through `www/audio.js`) and played by an
//! `AudioWorklet` of the page (`www/audio-worklet.js`), through the
//! adaptive buffer of [`vitral_receiver_core::jitter`].
//!
//! Audio messages are handled as they arrive, before the messages queued
//! behind a video frame being decoded ([`Connection::arrived`]). Each packet
//! is decoded at once, after concealing those the sender dropped; when the
//! player is about to run dry and the next packet has not come, it is
//! concealed then, with the decoder's own concealment. The page's sound
//! (`www/sound.js`, which the corner menu drives) says where the sound
//! plays, and asks for it here or mutes it, as `AudioWant`. Over WebTransport the packets may come
//! on the audio lane instead of the link ([`Lane`]).

use std::cell::RefCell;
use std::rc::Weak;

use vitral_proto::{caps, Message};
use vitral_receiver_core::jitter::{Jitter, PAGE_LAG_MS};
use vitral_receiver_core::Event;
use vitral_transport::lane::{Opener, Records};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::bridge;
use crate::link::Connection;
use crate::video::later;

/// How often the sender's log is told how the sound fares, at most.
const NOTE_EVERY_MS: f64 = 30_000.0;

#[wasm_bindgen(raw_module = "./audio.js")]
extern "C" {
    /// Calls back with whether the browser decodes Opus.
    #[wasm_bindgen(js_name = probeAudio)]
    fn probe_audio(callback: &js_sys::Function);

    /// Takes the port to the page's sound (`www/sound.js`); `on_want` is called with
    /// what its user asked for.
    #[wasm_bindgen(js_name = setSoundPort)]
    fn set_sound_port(port: &JsValue, on_want: &js_sys::Function);

    /// Tells the page's button where the sound is.
    #[wasm_bindgen(js_name = soundOwner)]
    fn sound_owner(state: u8, name: &str);

    type Player;

    #[wasm_bindgen(constructor)]
    fn new(channels: u8, on_heard: &js_sys::Function) -> Player;

    #[wasm_bindgen(method)]
    fn decode(this: &Player, data: &[u8]);

    #[wasm_bindgen(method)]
    fn conceal(this: &Player);

    /// The buffer the player keeps, in ms, and whether silence is played.
    #[wasm_bindgen(method)]
    fn target(this: &Player, ms: f64, silent: bool);

    #[wasm_bindgen(method)]
    fn close(this: &Player);
}

/// Finds whether the browser decodes Opus, then calls `then` with the
/// capability bit, or zero.
pub fn probe(then: impl FnOnce(u32) + 'static) {
    let callback = Closure::once_into_js(move |ok: bool| {
        then(if ok { caps::AUDIO_OPUS } else { 0 });
    });
    probe_audio(callback.unchecked_ref());
}

/// The sound of one link.
#[derive(Default)]
pub struct Audio {
    /// `caps::AUDIO_OPUS` where the browser decodes Opus.
    pub caps: u32,
    playing: Option<Playing>,
    /// Numbers the deadlines set, so that only the last one acts.
    deadline: u64,
    noted_at: f64,
    _on_want: Option<Closure<dyn FnMut(bool)>>,
    /// The audio lane of this link.
    pub(crate) lane: Lane,
}

/// The audio lane of a link (`vitral_transport::lane`): its bytes cut into
/// records, opened with the keys of the link's `AudioStart`s.
#[derive(Default)]
pub(crate) struct Lane {
    records: Records,
    opener: Opener,
}

impl Lane {
    /// The packets that `bytes` of the lane complete; an error if the lane
    /// cannot be trusted.
    pub(crate) fn take(&mut self, bytes: &[u8]) -> Result<Vec<Message>, String> {
        let mut packets = Vec::new();
        for record in self.records.push(bytes).map_err(|e| e.to_string())? {
            packets.extend(self.opener.open(&record).map_err(|e| e.to_string())?);
        }
        Ok(packets)
    }
}

/// A stream being played.
struct Playing {
    player: Player,
    jitter: Jitter,
    /// Whether its packets come on the audio lane.
    on_lane: bool,
    _on_heard: Closure<dyn FnMut(f64, bool, bool)>,
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.player.close();
    }
}

impl Connection {
    /// The page's sound, which the corner menu drives: what its user asks
    /// for goes to the sender.
    pub(crate) fn sound_port(&mut self, port: &JsValue) {
        let this = self.this.clone();
        let on_want = Closure::<dyn FnMut(bool)>::new(move |play: bool| {
            later(&this, move |c| {
                if c.receiver.negotiated().unwrap_or(0) & caps::AUDIO_OPUS != 0 {
                    c.send(&[Message::AudioWant { play }]);
                }
            });
        });
        set_sound_port(port, on_want.as_ref().unchecked_ref());
        self.audio._on_want = Some(on_want);
    }

    /// Handles an audio event of the receiver core.
    pub(crate) fn audio_event(&mut self, event: Event) {
        match event {
            Event::AudioStart {
                channels,
                frame_us,
                key,
                ..
            } => {
                self.audio.lane.opener.start(key.as_ref());
                self.audio_start(channels, frame_us, key.is_some());
            }
            Event::AudioPacket {
                seq,
                captured_us,
                data,
            } => self.audio_packet(seq, captured_us, &data),
            Event::AudioOwner { state, name } => sound_owner(state, &name),
            _ => {}
        }
    }

    fn audio_start(&mut self, channels: u8, frame_us: u32, on_lane: bool) {
        let this = self.this.clone();
        let on_heard = Closure::<dyn FnMut(f64, bool, bool)>::new(
            move |held: f64, playing: bool, ran_dry: bool| {
                later(&this, move |c| c.audio_heard(held, playing, ran_dry));
            },
        );
        let player = Player::new(channels, on_heard.as_ref().unchecked_ref());
        let jitter = Jitter::new(frame_us, PAGE_LAG_MS);
        player.target(jitter.target_ms(), false);
        let way = if on_lane {
            "the audio lane"
        } else {
            "the link"
        };
        self.health.notes.push(format!(
            "vitral: audio: opus, {channels} channels, {} ms packets on {way}, WebCodecs, \
             buffer from {:.0} ms",
            frame_us / 1000,
            jitter.target_ms()
        ));
        // The stream that played before, if any, stops here.
        self.audio.playing = Some(Playing {
            player,
            jitter,
            on_lane,
            _on_heard: on_heard,
        });
        self.audio.noted_at = bridge::now();
    }

    fn audio_packet(&mut self, seq: u32, captured_us: u64, data: &[u8]) {
        let now = bridge::now();
        let Some(p) = &mut self.audio.playing else {
            return;
        };
        let plan = p.jitter.packet(seq, captured_us, data.len(), now);
        for _ in 0..plan.conceal {
            p.player.conceal();
        }
        if plan.decode {
            p.player.decode(data);
        }
        p.player.target(p.jitter.target_ms(), p.jitter.silent());
        // A film's pictures are shown no sooner than its sound is heard.
        let buffer = (!p.jitter.silent()).then(|| p.jitter.target_ms());
        self.film.mode.set_audio(buffer);
        if now - self.audio.noted_at > NOTE_EVERY_MS {
            self.audio.noted_at = now;
            let note = format!("vitral: audio: {}", p.jitter.note());
            self.health.notes.push(note);
        }
        self.audio_deadline();
    }

    /// The player said how much sound it holds.
    fn audio_heard(&mut self, held: f64, playing: bool, ran_dry: bool) {
        let Some(p) = &mut self.audio.playing else {
            return;
        };
        p.jitter.heard(held, playing, ran_dry, bridge::now());
        self.audio_deadline();
    }

    /// Sets the time by which the next packet is concealed if it has not
    /// come.
    fn audio_deadline(&mut self) {
        let Some(p) = &self.audio.playing else {
            return;
        };
        let Some(due) = p.jitter.due_in(bridge::now()) else {
            return;
        };
        self.audio.deadline += 1;
        let number = self.audio.deadline;
        let this: Weak<RefCell<Connection>> = self.this.clone();
        let fire = Closure::once_into_js(move || {
            later(&this, move |c| c.audio_due(number));
        });
        bridge::set_timeout(fire.unchecked_ref(), due.ceil() as i32);
    }

    fn audio_due(&mut self, number: u64) {
        if number != self.audio.deadline {
            return;
        }
        let Some(p) = &mut self.audio.playing else {
            return;
        };
        if p.jitter.deadline(bridge::now()) {
            p.player.conceal();
        }
        // After the longest concealment, silence plays: running dry is then no
        // underrun, as on the native receiver.
        p.player.target(p.jitter.target_ms(), p.jitter.silent());
        self.audio_deadline();
    }

    /// How the sound being played fares, and the way it comes.
    pub(crate) fn audio_note(&self) -> Option<String> {
        let p = self.audio.playing.as_ref()?;
        let way = if p.on_lane { "audio lane" } else { "link" };
        Some(format!("{}, on the {way}", p.jitter.note()))
    }

    /// The link closed: the sound stops, and the button goes until the
    /// next link says where the sound is.
    pub(crate) fn audio_stop(&mut self) {
        self.audio.playing = None;
        self.film.mode.set_audio(None);
        sound_owner(vitral_proto::audio_owner::OFF, "");
    }
}
