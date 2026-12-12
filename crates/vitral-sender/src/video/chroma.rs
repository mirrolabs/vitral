// SPDX-License-Identifier: AGPL-3.0-only
//! The chroma of a receiver's video layer: 4:4:4 only where both sides code
//! it in hardware (`docs/video-444.md`). The engine says what the link takes
//! ([`Engine::video_chroma`]); the encoder says what it codes, which may be
//! 4:2:0 though 4:4:4 was asked, and the layer is made in that.

use vitral_engine::Engine;
use vitral_video::{Chroma, Encoder};

/// What to do with an encoder that was asked for `asked` and codes `coded`,
/// on a link that takes 4:4:4 now or not: the chroma to make its layer in,
/// if any, and whether the link gives 4:4:4 up for the codec.
fn decide(asked: Chroma, coded: Chroma, link_takes_444: bool) -> (Option<Chroma>, bool) {
    // Asked for 4:4:4, it codes 4:2:0: its encoder refused, and the next
    // would too.
    let give_up = asked == Chroma::Yuv444 && coded == Chroma::Yuv420;
    // A 4:4:4 encoder for a link that gave 4:4:4 up meanwhile is not used:
    // another starts.
    let usable = coded == Chroma::Yuv420 || link_takes_444;
    (usable.then_some(coded), give_up)
}

/// The chroma to make `encoder`'s layer in, or `None` if the link no longer
/// takes what it codes. Says in `program`'s log an encoder that would not
/// code 4:4:4, which the link then gives up.
pub(super) fn layer_chroma(
    engine: &mut Engine,
    encoder: &Encoder,
    program: &str,
) -> Option<Chroma> {
    let config = encoder.config();
    let takes = engine.video_chroma() == Chroma::Yuv444;
    let (chroma, give_up) = decide(config.chroma, encoder.chroma(), takes);
    if give_up {
        engine.avoid_444(config.codec);
        say!(
            program,
            "{} would not code 4:4:4: videos go in 4:2:0",
            encoder.element()
        );
    }
    chroma
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_is_made_in_what_its_encoder_codes() {
        use Chroma::{Yuv420, Yuv444};
        // 4:4:4 asked and coded, on a link that takes it.
        assert_eq!(decide(Yuv444, Yuv444, true), (Some(Yuv444), false));
        // 4:2:0 asked: 4:2:0, whatever the link takes.
        assert_eq!(decide(Yuv420, Yuv420, true), (Some(Yuv420), false));
        assert_eq!(decide(Yuv420, Yuv420, false), (Some(Yuv420), false));
        // The encoder refused 4:4:4: its layer goes in 4:2:0, and the link
        // asks no encoder for 4:4:4 again.
        assert_eq!(decide(Yuv444, Yuv420, true), (Some(Yuv420), true));
        // A 4:4:4 encoder ready after the link gave 4:4:4 up: not used.
        assert_eq!(decide(Yuv444, Yuv444, false), (None, false));
    }
}
