// SPDX-License-Identifier: AGPL-3.0-only
//! The demo's sound ([`DemoSound`]): a tone, sent as a sender sends the
//! computer's sound (`docs/audio.md`), to the device whose user asks for it
//! with the page's sound button.

use std::sync::Arc;

use vitral_audio::{Hub, Source};
use vitral_sender::sound::Writer;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// The tone, and this link's number for it.
pub struct DemoSound {
    hub: Arc<Hub>,
    id: u64,
}

impl DemoSound {
    /// Starts a tone of `hz` for the link of `peer` (its identity and
    /// name), which `writer` writes to.
    pub fn start(hz: f32, peer: &(String, String), writer: &Writer) -> Result<Self> {
        let hub = Hub::start("vitral-demo", Source::Tone(hz))?;
        let id = hub.join(&peer.0, &peer.1, Box::new(writer.clone()));
        Ok(Self { hub, id })
    }

    /// The device asked for the sound (`play`), or muted it.
    pub fn want(&self, play: bool) {
        self.hub.want(self.id, play);
    }
}

impl Drop for DemoSound {
    fn drop(&mut self) {
        self.hub.leave(self.id);
    }
}
