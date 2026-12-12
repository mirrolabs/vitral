// SPDX-License-Identifier: AGPL-3.0-only
//! The wait of the link side for the page to take a decoded picture, before
//! it applies the frame that follows the picture's own.
//!
//! A video picture goes to the page with the exact pixels of its frame's
//! commit. Once the next frame is given to the decoder, the link side waits
//! for that frame's picture, and the picture before it, still held, is
//! closed unseen when the next one comes. A decoder that hands a picture
//! over later than the next frame arrives, as a phone's hardware decoder
//! does, then lost every second picture: a film showed at half its frames.
//! So a held picture goes at its own commit, before the next frame is
//! applied; and where the page cannot take it yet, its last picture not
//! shown, the messages that follow wait for the page, [`WAIT_MS`] at most.

/// How long the messages that follow a held picture wait for the page, in
/// milliseconds: three frames of a 60 Hz screen. A page that answers later
/// is behind, and the picture is closed unseen as the next one comes
/// ([`crate::pace`]), so that the link is never held for the page.
pub const WAIT_MS: i32 = 50;

/// A picture, by its layer and the index of its frame.
pub type Picture = (u32, u64);

/// The picture the link side waits for the page to take, if any.
#[derive(Debug, Default)]
pub struct PageWait {
    waits: Option<Picture>,
    /// The picture last waited for in vain: it is not waited for again.
    gave_up: Option<Picture>,
}

impl PageWait {
    /// True while the messages that follow wait for the page.
    pub fn waiting(&self) -> bool {
        self.waits.is_some()
    }

    /// The page could not take `picture`. Returns true if a wait for the
    /// page begins now, which the caller ends after [`WAIT_MS`]
    /// ([`Self::timed_out`]); false if one is under way, or if the page
    /// was already waited for in vain for this picture.
    pub fn begin(&mut self, picture: Picture) -> bool {
        if self.waits.is_some() || self.gave_up == Some(picture) {
            return false;
        }
        self.waits = Some(picture);
        true
    }

    /// The pictures held went to the page, or a new link began: nothing
    /// waits. Returns true if a wait ended.
    pub fn end(&mut self) -> bool {
        self.waits.take().is_some()
    }

    /// [`WAIT_MS`] passed since the wait for `picture` began. Returns true
    /// if that wait was still under way: it ends, and the messages go on.
    pub fn timed_out(&mut self, picture: Picture) -> bool {
        if self.waits != Some(picture) {
            return false;
        }
        self.waits = None;
        self.gave_up = Some(picture);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_messages_wait_once_for_each_picture_the_page_cannot_take() {
        let mut w = PageWait::default();
        assert!(!w.waiting());
        assert!(w.begin((2, 7)));
        assert!(w.waiting());
        // Asked again while it waits: no second timer.
        assert!(!w.begin((2, 7)));
        // The page took it.
        assert!(w.end());
        assert!(!w.waiting() && !w.end());
        // The next picture waits too; the timer of the last one ends nothing.
        assert!(w.begin((2, 8)));
        assert!(!w.timed_out((2, 7)));
        assert!(w.waiting());
        // A page that does not answer in time is not waited for again for
        // this picture, so the link is never held for it.
        assert!(w.timed_out((2, 8)));
        assert!(!w.waiting());
        assert!(!w.begin((2, 8)));
        assert!(w.begin((2, 9)));
    }
}
