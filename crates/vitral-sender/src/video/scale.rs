// SPDX-License-Identifier: AGPL-3.0-only
//! The bit rate a video's encoder is made at, after the link: lower while
//! it is crowded, higher over a fast, steady one such as a network cable,
//! and when to make the encoder again at another.

use std::time::{Duration, Instant};

use vitral_video::{Acceleration, EncoderConfig};

/// How much larger a share of its bit rate the link must allow, and for how
/// long, before a video's encoder is made again at it: a video found while
/// the link was crowded would otherwise keep a low bit rate to its end.
const RAISE_BY: f64 = 0.25;
const RAISE_AFTER: Duration = Duration::from_secs(3);
/// The least share of its bit rate a video starts at: what crowded the link
/// when it was found was most often that very area going losslessly, which
/// stops once it goes as video; starting low looked blurred, then sharpened
/// with a new encoder and a key frame.
const FIRST_SCALE: f64 = 0.75;
/// The least share of its bit rate a video goes at: a quarter, over a
/// crowded link, of a screen's share of a link split among several
/// ([`crate::rate::Shared`]).
pub(super) const LEAST_SCALE: f64 = 0.05;
/// The most bits a second a video goes at, over the fastest link.
const MOST_BITS: f64 = 40_000_000.0;
/// How long a link must allow [`RAISE_BY`] less than a video's bit rate
/// before its encoder is made again at less: soon, as a crowded link makes
/// the picture stall.
const LOWER_AFTER: Duration = Duration::from_secs(1);

/// The share of its bit rate an encoder is made at, for a link that allows
/// `scale`: at least [`FIRST_SCALE`] for a video that had no layer yet.
pub(super) fn start_scale(scale: f64, first: bool) -> f64 {
    if first {
        scale.max(FIRST_SCALE)
    } else {
        scale
    }
}

/// True once the link has allowed only `scale`, [`RAISE_BY`] less than the
/// encoder was `made` with, for [`LOWER_AFTER`]; `since` keeps when it began.
pub(super) fn lower_due(made: f64, since: &mut Option<Instant>, scale: f64, now: Instant) -> bool {
    if scale > made - RAISE_BY {
        *since = None;
        return false;
    }
    let began = *since.get_or_insert(now);
    now.saturating_duration_since(began) >= LOWER_AFTER
}

/// True once the link has allowed `scale`, [`RAISE_BY`] more than the
/// encoder was `made` with, for [`RAISE_AFTER`]; `since` keeps when it began.
pub(super) fn raise_due(made: f64, since: &mut Option<Instant>, scale: f64, now: Instant) -> bool {
    if scale < made + RAISE_BY {
        *since = None;
        return false;
    }
    let began = *since.get_or_insert(now);
    now.saturating_duration_since(began) >= RAISE_AFTER
}

/// The encoder's settings for an area of `width` by `height` at `fps`, at
/// `scale` times its usual bit rate, within [`MOST_BITS`].
pub(super) fn scaled_config(
    codec: vitral_proto::Codec,
    width: u32,
    height: u32,
    fps: u32,
    acceleration: Acceleration,
    scale: f64,
) -> EncoderConfig {
    let mut config = EncoderConfig::new(codec, width, height, fps, acceleration);
    let most = (f64::from(config.bitrate) * crate::flow::FASTEST).min(MOST_BITS) as u32;
    let scaled =
        (f64::from(config.bitrate) * scale.clamp(LEAST_SCALE, crate::flow::FASTEST)).round();
    config.bitrate = (scaled as u32).clamp(200_000, most.max(200_000));
    config
}

/// Minimum active-area bitrate step before calling live `set_bitrate`.
const AREA_STEP: f64 = 0.15;
/// Floor for active-area bitrate scaling so small video regions stay crisp.
const MIN_AREA_FACTOR: f64 = 0.30;

/// Smooth sublinear bitrate factor for a masked layer whose `shown` of `total`
/// tiles currently display video: scales as `sqrt(coverage)` in `0.30..=1.0`,
/// cutting bandwidth on partial-screen video while keeping bits-per-active-pixel
/// at least as high as full-screen video.
pub(super) fn area_factor(shown: usize, total: usize) -> f64 {
    if total == 0 || shown == 0 {
        return 1.0;
    }
    let coverage = (shown as f64 / total as f64).clamp(0.0, 1.0);
    coverage.sqrt().clamp(MIN_AREA_FACTOR, 1.0)
}

/// Sets the bit rate of `layer`'s running encoder to the share `scale` of
/// its own, where the encoder takes it: no new encoder and no key frame, so
/// a link that crowds or clears is followed with no pause. True if done,
/// and then said in `program`'s log: an encoder that stopped the program
/// once did so after its bit rate changed. A steady layer
/// ([`super::VideoSettings::steady`]) goes lower at once, and higher only by
/// the steps of [`adjust_active_bitrate`].
pub(super) fn rescaled(
    layer: &mut super::VideoLayer,
    codec: vitral_proto::Codec,
    settings: super::VideoSettings,
    scale: f64,
    program: &str,
) -> bool {
    let Some(acceleration) = settings.acceleration else {
        return false;
    };
    let factor = layer
        .tiles
        .as_ref()
        .filter(|t| !layer.hidden && !t.is_empty())
        .map_or(1.0, |t| {
            let (shown, total) = t.tile_counts();
            area_factor(shown, total)
        });
    let effective = if settings.steady {
        super::ramp::link_share(layer.active_scale, scale * factor)
    } else {
        scale * factor
    };
    let (w, h) = layer.coded;
    let config = scaled_config(codec, w, h, settings.fps, acceleration, effective);
    let kept = settings.steady && effective >= layer.active_scale;
    if !kept && layer.encoder.set_bitrate(config.bitrate).is_err() {
        return false;
    }
    layer.scale = scale;
    layer.better_since = None;
    layer.worse_since = None;
    layer.smaller_area_since = None;
    if kept {
        // A steady layer rises by the steps of `adjust_active_bitrate`.
        return true;
    }
    layer.active_scale = effective;
    layer.ramp.stepped(Instant::now());
    say!(
        program,
        "the video's bit rate is now {} kbit/s, {effective:.2} of its own, for the link",
        config.bitrate / 1000
    );
    true
}

/// Dynamically adjusts the running encoder's bit rate in place (zero key frame,
/// never restarting the encoder) to match the share of tiles currently showing
/// video: raises immediately when the active area grows, and lowers after
/// [`LOWER_AFTER`] when it stays smaller; a `steady` layer by the steps of
/// [`super::ramp::Ramp`].
pub(super) fn adjust_active_bitrate(
    layer: &mut super::VideoLayer,
    now: Instant,
    program: &str,
    steady: bool,
) {
    if layer.hidden || !layer.started {
        layer.smaller_area_since = None;
        return;
    }
    if steady {
        return ramp_bitrate(layer, now, program);
    }
    let Some(tiles) = &layer.tiles else {
        return;
    };
    let (shown, total) = tiles.tile_counts();
    if shown == 0 {
        layer.smaller_area_since = None;
        return;
    }
    let target = layer.scale * area_factor(shown, total);
    let raise = target >= layer.active_scale + AREA_STEP;
    let lower = if target <= layer.active_scale - AREA_STEP {
        let since = *layer.smaller_area_since.get_or_insert(now);
        now.saturating_duration_since(since) >= LOWER_AFTER
    } else {
        layer.smaller_area_since = None;
        false
    };
    if !raise && !lower {
        return;
    }
    let cfg = *layer.encoder.config();
    let next = scaled_config(
        cfg.codec,
        cfg.width,
        cfg.height,
        cfg.fps,
        cfg.acceleration,
        target,
    );
    if layer.encoder.set_bitrate(next.bitrate).is_ok() {
        layer.active_scale = target;
        layer.smaller_area_since = None;
        say!(
            program,
            "the video's bit rate is now {} kbit/s ({shown}/{total} tiles active)",
            next.bitrate / 1000
        );
    }
}

/// [`adjust_active_bitrate`] for a steady layer, masked or not.
fn ramp_bitrate(layer: &mut super::VideoLayer, now: Instant, program: &str) {
    let (shown, total) = layer.tiles.as_ref().map_or((1, 1), |t| t.tile_counts());
    if shown == 0 {
        return;
    }
    let wanted = layer.scale * area_factor(shown, total);
    let Some(next) = layer.ramp.next(layer.active_scale, wanted, now) else {
        return;
    };
    let cfg = *layer.encoder.config();
    let (codec, fps, acceleration) = (cfg.codec, cfg.fps, cfg.acceleration);
    let config = scaled_config(codec, cfg.width, cfg.height, fps, acceleration, next);
    if layer.encoder.set_bitrate(config.bitrate).is_ok() {
        layer.active_scale = next;
        say!(
            program,
            "the video's bit rate is now {} kbit/s ({shown}/{total} tiles active, {:.2} of its own for the link)",
            config.bitrate / 1000,
            layer.scale
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_gets_a_smaller_bit_rate_soon_once_the_link_is_crowded() {
        let start = Instant::now();
        let mut since = None;
        assert!(!lower_due(2.0, &mut since, 1.0, start));
        assert!(lower_due(2.0, &mut since, 1.0, start + LOWER_AFTER));
        // A small dip does not remake the encoder.
        let mut since = None;
        assert!(!lower_due(1.0, &mut since, 0.9, start + LOWER_AFTER * 5));
    }

    #[test]
    fn a_fast_link_doubles_the_bit_rate_within_a_limit() {
        let codec = vitral_proto::Codec::H264;
        let plain = scaled_config(codec, 1920, 1080, 30, Acceleration::HardwareOnly, 1.0).bitrate;
        let fast = scaled_config(codec, 1920, 1080, 30, Acceleration::HardwareOnly, 2.0).bitrate;
        assert_eq!(fast, plain * 2);
        let big = scaled_config(codec, 3840, 2160, 120, Acceleration::HardwareOnly, 2.0).bitrate;
        assert!(f64::from(big) <= MOST_BITS);
    }

    #[test]
    fn the_videos_of_a_split_link_share_its_bit_rate() {
        let codec = vitral_proto::Codec::H264;
        let config =
            |scale| scaled_config(codec, 1920, 1080, 30, Acceleration::HardwareOnly, scale);
        let whole = config(1.0).bitrate;
        // Two screens: half each; three over a crowded link: below what one
        // screen's crowded link allows it.
        assert_eq!(config(0.5).bitrate, whole / 2);
        let crowded = config(0.25).bitrate;
        assert!(config(0.25 / 3.0).bitrate < crowded);
    }

    #[test]
    fn a_new_video_starts_sharp_however_crowded_the_link_was() {
        assert_eq!(start_scale(0.25, true), FIRST_SCALE);
        assert_eq!(start_scale(1.0, true), 1.0);
        // A layer already playing follows the link.
        assert_eq!(start_scale(0.25, false), 0.25);
    }

    #[test]
    fn a_video_gets_a_larger_bit_rate_once_the_link_allows_it_a_while() {
        let start = Instant::now();
        let mut since = None;
        // Made while the link was crowded, at a quarter.
        assert!(!raise_due(0.25, &mut since, 1.0, start));
        assert!(!raise_due(
            0.25,
            &mut since,
            1.0,
            start + Duration::from_secs(2)
        ));
        assert!(raise_due(0.25, &mut since, 1.0, start + RAISE_AFTER));
        // A crowded moment starts the wait again.
        let mut since = None;
        assert!(!raise_due(0.25, &mut since, 1.0, start));
        assert!(!raise_due(
            0.25,
            &mut since,
            0.25,
            start + Duration::from_secs(2)
        ));
        assert!(!raise_due(0.25, &mut since, 1.0, start + RAISE_AFTER));
        // Already at its full rate, or a little more allowed: kept.
        let mut since = None;
        assert!(!raise_due(
            1.0,
            &mut since,
            1.0,
            start + Duration::from_secs(60)
        ));
        assert!(!raise_due(0.75, &mut since, 0.9, start));
    }

    #[test]
    fn active_area_factor_scales_sublinearly_and_floors_cleanly() {
        assert_eq!(area_factor(0, 4000), 1.0);
        assert_eq!(area_factor(4000, 4000), 1.0);
        // Half-screen video (~49%): 0.70x bitrate (+43% bits per active pixel).
        assert!((area_factor(1960, 4000) - 0.70).abs() < 0.01);
        // Quarter-screen video (25%): 0.50x bitrate (2x bits per active pixel).
        assert!((area_factor(1000, 4000) - 0.50).abs() < 0.01);
        // Tiny PiP video (<9%): floored at 0.30x so edges stay sharp.
        assert_eq!(area_factor(100, 4000), MIN_AREA_FACTOR);
    }
}
