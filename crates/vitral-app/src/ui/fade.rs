// SPDX-License-Identifier: AGPL-3.0-only
//! How one screen gives way to the next, a fade through: the screen shown
//! fades out quickly, speeding up, then the new one fades in, in place,
//! slowing down as it arrives; about 0.3 s in all. Where the user turned
//! animations off, the new screen comes at once.

/// How long the screen shown takes to fade out, in seconds.
const OUT: f64 = 0.09;
/// How long the new screen takes to fade in, in seconds.
const IN: f64 = 0.21;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Still,
    /// Fading out since this time.
    Out(f64),
    /// Fading in since this time.
    In(f64),
}

/// The screen shown, and how it changes to the one wanted.
pub struct Fade<T> {
    shown: T,
    phase: Phase,
}

impl<T: Copy + PartialEq> Fade<T> {
    pub fn new(shown: T) -> Self {
        Self {
            shown,
            phase: Phase::Still,
        }
    }

    /// The screen to draw at `time`, in seconds, while `wanted` is the
    /// screen asked for, and how opaque it is, from 0 to 1; without
    /// `animate`, the screen asked for at once.
    pub fn at(&mut self, wanted: T, time: f64, animate: bool) -> (T, f32) {
        if !animate {
            self.shown = wanted;
            self.phase = Phase::Still;
            return (wanted, 1.0);
        }
        match self.phase {
            Phase::Still | Phase::In(_) if wanted != self.shown => {
                self.phase = Phase::Out(time);
                (self.shown, 1.0)
            }
            Phase::Still => (self.shown, 1.0),
            Phase::Out(since) => {
                let t = (time - since) / OUT;
                if t >= 1.0 {
                    self.shown = wanted;
                    self.phase = Phase::In(time);
                    (self.shown, 0.0)
                } else {
                    (self.shown, 1.0 - speeding(t))
                }
            }
            Phase::In(since) => {
                let t = (time - since) / IN;
                if t >= 1.0 {
                    self.phase = Phase::Still;
                    (self.shown, 1.0)
                } else {
                    (self.shown, slowing(t))
                }
            }
        }
    }

    /// True while a screen fades out or in.
    pub fn moving(&self) -> bool {
        self.phase != Phase::Still
    }
}

/// `t` from 0 to 1, starting slowly and speeding up.
fn speeding(t: f64) -> f32 {
    let t = t.clamp(0.0, 1.0) as f32;
    t * t
}

/// `t` from 0 to 1, starting quickly and slowing down.
fn slowing(t: f64) -> f32 {
    let t = t.clamp(0.0, 1.0) as f32;
    1.0 - (1.0 - t).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_fades_out_then_the_next_fades_in() {
        let mut fade = Fade::new(1);
        assert_eq!(fade.at(1, 0.0, true), (1, 1.0));
        assert!(!fade.moving());
        // Screen 2 is asked for: screen 1 fades out first.
        assert_eq!(fade.at(2, 10.0, true), (1, 1.0));
        let (shown, half) = fade.at(2, 10.0 + OUT / 2.0, true);
        assert_eq!(shown, 1);
        assert!((half - 0.75).abs() < 0.01, "{half}");
        // Then screen 2 fades in.
        // (A hair past the end: 10.0 + OUT - 10.0 rounds below OUT.)
        let out = 10.0 + OUT + 1e-9;
        assert_eq!(fade.at(2, out, true), (2, 0.0));
        let (shown, half) = fade.at(2, out + IN / 2.0, true);
        assert_eq!(shown, 2);
        assert!((half - 0.875).abs() < 0.01, "{half}");
        assert_eq!(fade.at(2, 11.0, true), (2, 1.0));
        assert!(!fade.moving());
    }

    #[test]
    fn without_animations_the_screen_comes_at_once() {
        let mut fade = Fade::new(1);
        assert_eq!(fade.at(2, 10.0, false), (2, 1.0));
        assert!(!fade.moving());
    }
}
