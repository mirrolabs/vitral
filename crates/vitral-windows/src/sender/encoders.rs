// SPDX-License-Identifier: AGPL-3.0-only
//! The video encoders, looked for in a thread of their own while the links
//! open, which the QR code waits for: looking takes seconds, and a graphics
//! driver may never answer. Neither the links nor the screens wait for them
//! longer than [`ENCODERS_WITHIN`].

use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use vitral_sender::awaited::Later;
use vitral_sender::video::{Video, VideoArgs};
use vitral_sender::{Result, ENCODERS_WITHIN};
use vitral_video::Acceleration;

/// The search for the encoders.
pub(super) struct Encoders {
    /// The codecs found, as capability bits, for the links.
    pub found: Arc<Later<u32>>,
    looking: JoinHandle<Option<Acceleration>>,
    asked: Option<Acceleration>,
}

impl Encoders {
    /// Starts looking for the encoders `video` asks for, for `program`.
    pub fn look(video: &VideoArgs, program: &'static str) -> Result<Self> {
        let found = Arc::new(Later::default());
        let asked = asked(video.video);
        let (video, setter) = (video.clone(), Arc::clone(&found));
        let looking = thread::Builder::new()
            .name("encoders".into())
            .spawn(move || {
                let chosen = panic::catch_unwind(AssertUnwindSafe(|| video.choose(program)));
                let (acceleration, codecs) = chosen.unwrap_or((None, 0));
                setter.set(vitral_sender::video::link_caps(codecs));
                acceleration
            })?;
        Ok(Self {
            found,
            looking,
            asked,
        })
    }

    /// Which encoders the screens may use: those found, waiting at most
    /// [`ENCODERS_WITHIN`] (or less, if a link waited already). Past it,
    /// those asked for: only links that connect after the search ends are
    /// offered video, as the encoders found allow.
    pub fn acceleration(self, program: &str) -> Option<Acceleration> {
        if self.found.wait_for(ENCODERS_WITHIN).is_none() {
            eprintln!(
                "{program}: the video encoders did not answer within {} s: devices get \
                 every change exactly until they do",
                ENCODERS_WITHIN.as_secs()
            );
            return self.asked;
        }
        // Set: the thread is returning.
        self.looking.join().unwrap_or(None)
    }
}

/// The encoders `video` asks for, before any is looked for.
fn asked(video: Video) -> Option<Acceleration> {
    match video {
        Video::Off => None,
        Video::Hardware => Some(Acceleration::HardwareOnly),
        Video::Software => Some(Acceleration::AllowSoftware),
    }
}
