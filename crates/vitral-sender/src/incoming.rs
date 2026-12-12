// SPDX-License-Identifier: AGPL-3.0-only
//! What a receiver sends back: acknowledgements, reports, checks, its
//! screen's size, the sound it asks for, and input, checked and handed on.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use vitral_proto::{caps, Message};

use crate::at_once::Fate;
use crate::{ConnectedReceiver, Result};

/// A message of the receiver, and when it came off the link.
pub(crate) type Heard = (Instant, Message);

impl ConnectedReceiver {
    /// Handles what the receiver sent: acknowledgements, and input, which is
    /// checked and handed to `deliver`. Pointer motions in a row are merged
    /// into the last one, so a fast mouse never builds a backlog. Fails when
    /// the receiver left or broke the protocol, and for a receiver whose
    /// input is played as it comes off the link ([`Self::play_at_once`]),
    /// which [`Self::pass_input_heard`] passes without playing it twice.
    pub fn pass_input(&mut self, deliver: &mut dyn FnMut(Message)) -> Result<()> {
        if self.tap.is_some() {
            return Err("its input is played as it comes off the link".into());
        }
        self.pass_input_heard(&mut |msg, _, _| deliver(msg))
    }

    /// As [`Self::pass_input`], with when each input message came off the
    /// link, for the log of how long input takes to reach the desktop, and
    /// whether it was already played as it came off the link
    /// ([`Self::play_at_once`]): checked, and only to be taken note of.
    /// Once it fails, no more input is played as it comes off the link.
    pub fn pass_input_heard(
        &mut self,
        deliver: &mut dyn FnMut(Message, Instant, bool),
    ) -> Result<()> {
        let mut holding = 0;
        let passed = self.pass_heard(deliver, &mut holding);
        if let Some(tap) = &self.tap {
            // Closed before what held input back is counted out, so that
            // input after the message that ended the link never plays.
            if passed.is_err() {
                tap.close();
            }
            tap.taken(holding);
        }
        passed
    }

    /// Passes what waits, counting in `holding` the messages that held
    /// input back.
    fn pass_heard(
        &mut self,
        deliver: &mut dyn FnMut(Message, Instant, bool),
        holding: &mut usize,
    ) -> Result<()> {
        let mut motion: Option<(Message, Instant)> = None;
        let mut heard = Instant::now();
        loop {
            let next = self.incoming.try_recv().map(|came| {
                heard = came.heard.0;
                (came.heard.1, came.fate)
            });
            let next = match next {
                Ok((_, Fate::Refused(e))) => return Err(e.into()),
                Ok((msg, Fate::Played)) => {
                    if let Some((m, at)) = motion.take() {
                        deliver(m, at, false);
                    }
                    deliver(msg, heard, true);
                    self.heard_now();
                    continue;
                }
                Ok((msg, fate)) => {
                    *holding += usize::from(fate == Fate::Holds);
                    Ok(msg)
                }
                Err(e) => Err(e),
            };
            if next.is_ok() {
                self.heard_now();
            }
            match next {
                Ok(Message::Ack {
                    output,
                    seq,
                    sent_us,
                }) => {
                    // An acknowledgement sent again while the page heard
                    // nothing (`vitral-web`'s `ack_again`) says the
                    // receiver answers, and nothing of the round trip.
                    let again = self
                        .engine
                        .frame_seqs(output)
                        .is_some_and(|(_, acked)| seq <= acked);
                    self.engine.acknowledge(output, seq)?;
                    self.answered();
                    if again {
                        continue;
                    }
                    let freed = self.pacing.in_flight.acked(output, seq);
                    let content = freed.is_some();
                    let now = self.timing.clock.elapsed().as_micros() as u64;
                    let trip = now.saturating_sub(sent_us);
                    if let Some(sent) = freed {
                        let (fps, on_way) =
                            (self.pacing.frame_rate.get(), self.pacing.in_flight.bytes());
                        self.pacing
                            .rate
                            .acked(Instant::now(), trip, sent, fps, on_way);
                    }
                    // The round trip of an empty frame says nothing of
                    // crowding: after a still moment it may be long because
                    // a phone's Wi-Fi dozed, which must not slow the next
                    // animation.
                    if content {
                        self.pacing.flow.record(trip);
                    }
                    if self.timed {
                        self.stats.round_trip.push(trip);
                        if content {
                            self.stats.frame_delay.push(trip);
                        }
                    }
                }
                Ok(Message::VideoKeyframeRequest { layer }) => {
                    self.engine.keyframe_requested(layer)?;
                }
                Ok(Message::Report { text }) => {
                    if self.engine.negotiated().unwrap_or(0) & caps::REPORT == 0 {
                        return Err("a report that was not negotiated".into());
                    }
                    // Checked when decoded: no control characters, short.
                    eprintln!("link: {}: the receiver says: {text}", self.name);
                }
                Ok(Message::Check { output, seq, hash }) => self.checked(output, seq, hash)?,
                Ok(Message::AudioWant { play }) => {
                    if self.engine.negotiated().unwrap_or(0) & caps::AUDIO_OPUS == 0 {
                        return Err("audio asked for, not negotiated".into());
                    }
                    if let Some((hub, id)) = &self.audio {
                        hub.want(*id, play);
                    }
                }
                Ok(Message::ScreenSize { width, height }) => {
                    self.engine.check_screen_size()?;
                    self.screen_size = Some((width, height));
                }
                Ok(Message::DisplayRate { hz }) => {
                    self.engine.check_display_rate()?;
                    self.display_rate = Some(u32::from(hz));
                }
                Ok(Message::Screens { screens }) => self.announced(screens)?,
                Ok(Message::Features { caps }) => {
                    let more = self.engine.accept_features(caps)?;
                    let names = caps::more::names(more).join(", ");
                    eprintln!("link: {}: more features: {names}", self.name);
                }
                // Answered by the screen, from its list ([`crate::bring`]).
                Ok(msg @ (Message::WindowRequest { .. } | Message::ScreenRequest { .. })) => {
                    self.engine.check_windows(&msg)?;
                    deliver(msg, heard, false);
                }
                Ok(msg) => {
                    if !accept_input(&mut self.engine, &msg)? {
                        continue;
                    }
                    if matches!(msg, Message::PointerMotion { .. }) {
                        motion = Some((msg, heard));
                    } else {
                        if let Some((m, at)) = motion.take() {
                            deliver(m, at, false);
                        }
                        deliver(msg, heard, false);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("the receiver closed the link".into());
                }
            }
        }
        if let Some((m, at)) = motion {
            deliver(m, at, false);
        }
        Ok(())
    }

    /// The receiver was heard now: it answers, and an answer is due anew.
    fn heard_now(&mut self) {
        self.timing.answer_due_since = Instant::now();
        self.timing.last_heard = self.timing.answer_due_since;
    }

    /// The receiver announced its screens: the main one's size is its
    /// screen's size. Announced again, other screens than those the link
    /// began with end the link, so that the receiver comes back with them
    /// and its screens are made anew ([`crate::split`]).
    fn announced(&mut self, screens: Vec<vitral_proto::Screen>) -> Result<()> {
        self.engine.check_screens()?;
        if let Some(known) = &self.screens {
            if crate::split::changed(known, &screens) {
                return Err("its screens changed; it connects again with them".into());
            }
        }
        if !self.is_main() {
            return Ok(());
        }
        let main = screens.first().map(|s| (s.width, s.height));
        if self.screens.is_none() || self.screens.as_ref().is_some_and(|s| s.len() == 1) {
            self.screen_size = main.or(self.screen_size);
        }
        self.screens = Some(screens);
        Ok(())
    }

    /// Waits up to `timeout` for the receiver to say its screen size, which
    /// it does right after the greeting if it can. Input that comes first is
    /// dropped: there is no screen yet for it.
    pub fn wait_for_screen_size(&mut self, timeout: Duration) -> Result<Option<(u32, u32)>> {
        let deadline = Instant::now() + timeout;
        while self.screen_size.is_none() && Instant::now() < deadline {
            self.pass_input_heard(&mut |_, _, _| {})?;
            thread::sleep(Duration::from_millis(10));
        }
        Ok(self.screen_size)
    }
}

/// Validates an input message from the receiver. Returns `Ok(false)` when
/// pointer or touch input arrives before the sender has configured its first
/// output (such as a touch sent during a reconnect), so the link is not torn
/// down with `unknown output`.
fn accept_input(engine: &mut vitral_engine::Engine, msg: &Message) -> Result<bool> {
    match engine.check_input(msg) {
        Ok(()) => Ok(true),
        Err(vitral_engine::EngineError::UnknownOutput(_)) if !engine.has_outputs() => Ok(false),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use vitral_engine::{Engine, EngineConfig};
    use vitral_proto::{caps, touch, Message, Role, VERSION};

    use super::accept_input;

    fn greeted(accept_touch: bool) -> Engine {
        let mut engine = Engine::new(EngineConfig {
            accept_input: true,
            accept_touch,
            ..EngineConfig::default()
        });
        engine
            .accept_hello(&Message::Hello {
                version: VERSION,
                role: Role::Receiver,
                caps: caps::ALL,
            })
            .unwrap();
        engine
    }

    #[test]
    fn pointer_and_touch_before_first_output_are_dropped_not_fatal() {
        let mut engine = greeted(true);
        assert!(!engine.has_outputs());
        let pointer = Message::PointerMotion {
            output: 0,
            x: 10,
            y: 20,
        };
        let finger = Message::Touch {
            output: 0,
            id: 1,
            phase: touch::DOWN,
            x: 10,
            y: 20,
            size: 0,
        };
        assert!(!accept_input(&mut engine, &pointer).unwrap());
        assert!(!accept_input(&mut engine, &finger).unwrap());

        // Once the output exists, input for it passes and unknown outputs still fail.
        engine.add_output(0, 1920, 1080, 60_000).unwrap();
        assert!(engine.has_outputs());
        assert!(accept_input(&mut engine, &pointer).unwrap());
        assert!(accept_input(&mut engine, &finger).unwrap());
        let bad_output = Message::Touch {
            output: 7,
            id: 2,
            phase: touch::DOWN,
            x: 0,
            y: 0,
            size: 0,
        };
        assert!(accept_input(&mut engine, &bad_output).is_err());
    }

    #[test]
    fn unnegotiated_touch_before_first_output_is_still_rejected() {
        let mut engine = greeted(false);
        let finger = Message::Touch {
            output: 0,
            id: 1,
            phase: touch::DOWN,
            x: 0,
            y: 0,
            size: 0,
        };
        assert!(accept_input(&mut engine, &finger).is_err());
    }
}
