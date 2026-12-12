// SPDX-License-Identifier: AGPL-3.0-only
//! The handshake: the features this sender announces, and those the link
//! may use once the receiver has answered.

use vitral_codec::Policy;
use vitral_proto::{caps, Message, Role, VERSION};

use crate::{Engine, EngineError};

impl Engine {
    /// The greeting to send before anything else.
    #[must_use]
    pub fn hello(&self) -> Message {
        Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: self.own_caps(),
        }
    }

    /// The features of the first word this sender announces.
    fn own_caps(&self) -> u32 {
        // Every sender logs reports, may send fine cursors and certificates.
        let mut c = caps::LAYER_COPY | caps::TILES | caps::TILES_4K | caps::BLEND | caps::REPORT;
        c |= caps::CURSOR_DENSITY | caps::CERTIFICATES;
        if self.config.policy == Policy::PreferLz4 {
            c |= caps::LZ4 | caps::LZ4_SUB | caps::ZSTD | caps::PACKED | caps::ZSTD_DICT;
        }
        if self.config.checks {
            c |= caps::CHECK;
        }
        if self.config.accept_input {
            c |= caps::INPUT;
            if self.config.accept_touch {
                c |= caps::TOUCH;
            }
            if self.config.accept_text {
                c |= caps::TEXT;
            }
        }
        if self.config.caret {
            c |= caps::CARET;
        }
        // The second word, announced in `Features`, where it has any.
        if self.own_more_caps() != 0 {
            c |= caps::MORE;
        }
        c |= self.config.video & (caps::VIDEO | caps::VIDEO_MASK | caps::VIDEO_SCALE);
        if self.config.audio {
            c |= caps::AUDIO_OPUS;
            if self.config.audio_lane {
                c |= caps::AUDIO_LANE;
            }
        }
        if self.config.cursor_datagrams {
            c |= caps::CURSOR_DATAGRAMS;
        }
        // Every sender accepts the receiver's screen size, screens and
        // refresh rate; senders that create screens for the receiver use
        // them.
        c |= caps::SCREEN_SIZE | caps::SCREENS | caps::DISPLAY_RATE;
        c
    }

    /// Accepts the receiver's greeting and returns the features the link
    /// may use.
    ///
    /// Fails if the message is not a receiver's `Hello` of this protocol
    /// version, or if a greeting was already accepted.
    pub fn accept_hello(&mut self, msg: &Message) -> Result<u32, EngineError> {
        if self.negotiated.is_some() {
            return Err(EngineError::AlreadyConnected);
        }
        let Message::Hello {
            version,
            role,
            caps: offered,
        } = *msg
        else {
            return Err(EngineError::HelloRequired);
        };
        if version != VERSION {
            return Err(EngineError::UnsupportedVersion(version));
        }
        if role != Role::Receiver {
            return Err(EngineError::UnexpectedRole);
        }
        let negotiated = caps::negotiate(self.own_caps(), offered);
        self.negotiated = Some(negotiated);
        self.gate.set_negotiated(negotiated);
        Ok(negotiated)
    }

    /// The features of the second word this sender announces.
    fn own_more_caps(&self) -> u32 {
        let mut c = 0;
        // The windows' titles, and moving them or changing the device's
        // screen, are for a device that may control the desktop: a sender
        // that only shows it offers none of them.
        let controls = self.config.accept_input;
        if controls && self.config.windows {
            c |= caps::more::WINDOWS | caps::more::INTEGER_SCALE;
        } else if controls && self.config.windows_after_login {
            c |= caps::more::WINDOWS_AFTER_LOGIN;
        }
        // A pen is input: offered only with input.
        if self.config.accept_input && self.config.accept_pen {
            c |= caps::more::PEN;
        }
        if self.config.accept_input && self.config.accept_finger_scroll {
            c |= caps::more::FINGER_SCROLL;
        }
        // Deltas are coded with the compressed encodings, which only this
        // policy announces.
        if self.config.policy == Policy::PreferLz4 {
            c |= caps::more::DELTA;
        }
        c
    }

    /// The `Features` message to send right after accepting the receiver's
    /// greeting, or `None` unless both greetings announced `caps::MORE`.
    pub fn features(&self) -> Option<Message> {
        (self.negotiated? & caps::MORE != 0).then(|| Message::Features {
            caps: self.own_more_caps(),
        })
    }

    /// Accepts the receiver's second word of features and returns the
    /// features of that word the link may use.
    ///
    /// Fails unless both greetings announced `caps::MORE`, and on a second
    /// call.
    pub fn accept_features(&mut self, offered: u32) -> Result<u32, EngineError> {
        if self.connected()? & caps::MORE == 0 {
            return Err(EngineError::UnexpectedMessage("features"));
        }
        if self.negotiated_more.is_some() {
            return Err(EngineError::UnexpectedMessage("second features"));
        }
        let negotiated = caps::more::negotiate(self.own_more_caps(), offered);
        self.negotiated_more = Some(negotiated);
        self.gate.set_more(negotiated);
        Ok(negotiated)
    }

    /// The features of the second word the link may use; 0 until the
    /// receiver's `Features` has been accepted.
    pub fn negotiated_more(&self) -> u32 {
        self.negotiated_more.unwrap_or(0)
    }

    /// The encoding policy of layer updates under the `negotiated` features.
    pub(crate) fn policy(&self, negotiated: u32) -> Policy {
        if negotiated & caps::LZ4 == 0 || self.config.policy == Policy::RawOnly {
            Policy::RawOnly
        } else if negotiated & caps::PACKED != 0 {
            if negotiated & caps::ZSTD != 0 && self.compact {
                if negotiated & caps::ZSTD_DICT != 0 {
                    Policy::CompactPackedDict
                } else {
                    Policy::CompactPacked
                }
            } else {
                Policy::PreferPacked
            }
        } else if negotiated & caps::ZSTD != 0 && self.compact {
            Policy::Compact
        } else if negotiated & caps::LZ4_SUB != 0 {
            Policy::PreferFiltered
        } else {
            Policy::PreferLz4
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EngineConfig;

    fn announced(config: EngineConfig) -> u32 {
        let Message::Hello { caps, .. } = Engine::new(config).hello() else {
            panic!("not a hello");
        };
        caps
    }

    #[test]
    fn audio_is_announced_only_by_a_sender_that_sends_it() {
        assert_eq!(announced(EngineConfig::default()) & caps::AUDIO_OPUS, 0);
        let audio = EngineConfig {
            audio: true,
            ..EngineConfig::default()
        };
        assert_ne!(announced(audio) & caps::AUDIO_OPUS, 0);
        assert_eq!(announced(audio) & caps::AUDIO_LANE, 0, "no lane asked");
    }

    #[test]
    fn the_audio_lane_is_announced_only_with_audio_on_a_link_that_has_one() {
        let lane = |audio, audio_lane| {
            announced(EngineConfig {
                audio,
                audio_lane,
                ..EngineConfig::default()
            }) & caps::AUDIO_LANE
        };
        assert_ne!(lane(true, true), 0);
        assert_eq!(lane(false, true), 0, "no sound to send on it");
        assert_eq!(lane(true, false), 0, "a link without a lane");
        // Negotiated only when the receiver reads the lane too.
        let mut engine = Engine::new(EngineConfig {
            audio: true,
            audio_lane: true,
            ..EngineConfig::default()
        });
        let hello = |caps| Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps,
        };
        let both = caps::AUDIO_OPUS | caps::AUDIO_LANE;
        assert_eq!(engine.accept_hello(&hello(both)).unwrap() & both, both);
        let mut engine = Engine::new(EngineConfig {
            audio: true,
            audio_lane: true,
            ..EngineConfig::default()
        });
        let negotiated = engine.accept_hello(&hello(caps::AUDIO_OPUS)).unwrap();
        assert_eq!(negotiated & both, caps::AUDIO_OPUS);
    }

    #[test]
    fn the_receiver_hello_is_validated() {
        let receiver_hello = |caps| Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps,
        };
        let mut e = Engine::new(EngineConfig::default());
        assert_eq!(
            e.accept_hello(&Message::LayerDestroy { layer: 1 }),
            Err(EngineError::HelloRequired)
        );
        assert_eq!(
            e.accept_hello(&Message::Hello {
                version: 7,
                role: Role::Receiver,
                caps: caps::ALL
            }),
            Err(EngineError::UnsupportedVersion(7))
        );
        assert_eq!(
            e.accept_hello(&Message::Hello {
                version: VERSION,
                role: Role::Sender,
                caps: caps::ALL
            }),
            Err(EngineError::UnexpectedRole)
        );
        // Every bit offered: this engine does not accept input, nor list
        // windows; its second word holds deltas.
        assert_eq!(
            e.accept_hello(&receiver_hello(u32::MAX)),
            Ok(caps::MORE
                | caps::LZ4
                | caps::LZ4_SUB
                | caps::ZSTD
                | caps::PACKED
                | caps::ZSTD_DICT
                | caps::LAYER_COPY
                | caps::SCREEN_SIZE
                | caps::SCREENS
                | caps::DISPLAY_RATE
                | caps::TILES
                | caps::TILES_4K
                | caps::BLEND
                | caps::REPORT
                | caps::CURSOR_DENSITY
                | caps::CERTIFICATES)
        );
        assert_eq!(e.check_screen_size(), Ok(()));
        assert_eq!(e.check_screens(), Ok(()));
        assert_eq!(e.check_display_rate(), Ok(()));
        assert_eq!(
            e.accept_hello(&receiver_hello(caps::ALL)),
            Err(EngineError::AlreadyConnected)
        );
    }

    #[test]
    fn windows_go_in_the_second_word_once_both_announced_more() {
        let raw = EngineConfig {
            policy: Policy::RawOnly,
            ..EngineConfig::default()
        };
        assert_eq!(announced(raw) & caps::MORE, 0);
        let config = EngineConfig {
            accept_input: true,
            windows: true,
            ..EngineConfig::default()
        };
        assert_ne!(announced(config) & caps::MORE, 0);
        let hello = |caps| Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps,
        };
        let mut e = Engine::new(config);
        assert_eq!(e.check_windows(&LIST), Err(EngineError::NotConnected));
        e.accept_hello(&hello(caps::ALL)).unwrap();
        let expected = caps::more::WINDOWS | caps::more::INTEGER_SCALE | caps::more::DELTA;
        assert_eq!(e.features(), Some(Message::Features { caps: expected }));
        assert!(e.check_windows(&LIST).is_err(), "not before its features");
        assert_eq!(e.accept_features(u32::MAX), Ok(expected));
        assert_eq!(e.check_windows(&LIST), Ok(()));
        assert!(e.accept_features(1).is_err(), "a second features");
        // A receiver without the second word: no features, no windows.
        let mut e = Engine::new(config);
        e.accept_hello(&hello(caps::ALL & !caps::MORE)).unwrap();
        assert_eq!(e.features(), None);
        assert!(e.accept_features(1).is_err());
        assert!(e.check_windows(&LIST).is_err());
        // A sender without it, one that sends raw pixels only, takes none.
        let mut e = Engine::new(raw);
        e.accept_hello(&hello(caps::ALL)).unwrap();
        assert_eq!(e.features(), None);
        assert!(e.accept_features(1).is_err());
    }

    #[test]
    fn a_sender_that_only_shows_offers_no_windows() {
        // `--view-only`: the windows' titles, and moving them or changing
        // the device's screen, are not offered, with or without a login.
        for (windows, windows_after_login) in [(true, false), (false, true), (true, true)] {
            let config = EngineConfig {
                accept_input: false,
                windows,
                windows_after_login,
                ..EngineConfig::default()
            };
            let mut e = Engine::new(config);
            e.accept_hello(&Message::Hello {
                version: VERSION,
                role: Role::Receiver,
                caps: caps::ALL,
            })
            .unwrap();
            // Its second word holds deltas only.
            let delta = caps::more::DELTA;
            assert_eq!(e.features(), Some(Message::Features { caps: delta }));
            assert_eq!(e.accept_features(u32::MAX), Ok(delta));
            let bring = Message::WindowRequest {
                action: 1,
                id: 3,
                screen: 0,
            };
            let primary = Message::ScreenRequest {
                action: 3,
                value: 1,
            };
            for asked in [&LIST, &bring, &primary] {
                assert!(e.check_windows(asked).is_err(), "{asked:?}");
            }
        }
    }

    /// A receiver asking for the window list.
    const LIST: Message = Message::WindowRequest {
        action: 0,
        id: 0,
        screen: 0,
    };

    #[test]
    fn a_list_after_a_login_takes_only_the_receiver_s_wish_for_it() {
        let hello = Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::ALL,
        };
        let after_login = EngineConfig {
            accept_input: true,
            windows_after_login: true,
            ..EngineConfig::default()
        };
        let mut e = Engine::new(after_login);
        assert_ne!(announced(after_login) & caps::MORE, 0);
        e.accept_hello(&hello).unwrap();
        let more = caps::more::WINDOWS_AFTER_LOGIN | caps::more::DELTA;
        assert_eq!(e.features(), Some(Message::Features { caps: more }));
        assert_eq!(e.accept_features(u32::MAX), Ok(more));
        assert_eq!(e.check_windows(&LIST), Ok(()));
        let bring = Message::WindowRequest {
            action: 1,
            id: 3,
            screen: 0,
        };
        assert!(e.check_windows(&bring).is_err());
        let screen = Message::ScreenRequest {
            action: 0,
            value: 0,
        };
        assert!(e.check_windows(&screen).is_err());
        // A receiver that does not announce it may not ask.
        let mut e = Engine::new(after_login);
        e.accept_hello(&hello).unwrap();
        assert_eq!(e.accept_features(caps::more::WINDOWS), Ok(0));
        assert!(e.check_windows(&LIST).is_err());
        // A desktop that lists its windows announces only the list.
        let both = EngineConfig {
            windows: true,
            ..after_login
        };
        let mut e = Engine::new(both);
        e.accept_hello(&hello).unwrap();
        let windows = caps::more::WINDOWS | caps::more::INTEGER_SCALE | caps::more::DELTA;
        assert_eq!(e.features(), Some(Message::Features { caps: windows }));
        assert_eq!(e.accept_features(u32::MAX), Ok(windows));
        assert_eq!(e.check_windows(&bring), Ok(()));
    }

    #[test]
    fn cursor_datagrams_announced_only_when_transport_supports_them() {
        assert_eq!(
            announced(EngineConfig::default()) & caps::CURSOR_DATAGRAMS,
            0
        );
        let dg = EngineConfig {
            cursor_datagrams: true,
            ..EngineConfig::default()
        };
        assert_ne!(announced(dg) & caps::CURSOR_DATAGRAMS, 0);
    }
}
