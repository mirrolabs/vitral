// SPDX-License-Identifier: AGPL-3.0-only
//! The sender's screens as the corner menu offers them (spec section 5.21):
//! what each is called, and whether a new list offers the same ones, for
//! the link side (`link::apply::windows`): built for every target, so that
//! it is tested on every system.

use vitral_proto::ListedScreen;

/// What the menu calls a screen of the list: a screen made for a device by
/// that device's name, the others by the sender's name for them.
pub fn called(s: &ListedScreen) -> String {
    match s.own && !s.shown_on.is_empty() {
        true => s.shown_on.clone(),
        false => s.name.clone(),
    }
}

/// True if the menu offers the screens of `old` and `new` alike: the same
/// names, main screen and screen shown.
pub fn same_screens(old: &[ListedScreen], new: &[ListedScreen]) -> bool {
    old.len() == new.len()
        && old
            .iter()
            .zip(new)
            .all(|(a, b)| called(a) == called(b) && a.primary == b.primary && a.here == b.here)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(name: &str, here: bool) -> ListedScreen {
        ListedScreen {
            name: name.into(),
            shown_on: String::new(),
            here,
            primary: false,
            own: false,
        }
    }

    #[test]
    fn a_screen_made_for_a_device_is_called_by_the_device_s_name() {
        let mut s = screen("Meta-0", true);
        assert_eq!(called(&s), "Meta-0");
        (s.own, s.shown_on) = (true, "Phone".into());
        assert_eq!(called(&s), "Phone");
    }

    #[test]
    fn a_list_offers_other_screens_once_one_came_went_moved_or_was_renamed() {
        let one = [screen("eDP-1", false), screen("Meta-0", true)];
        assert!(same_screens(&one, &one.clone()));
        assert!(!same_screens(&one[1..], &one));
        let moved = [screen("eDP-1", true), screen("Meta-0", false)];
        assert!(!same_screens(&one, &moved));
        let mut renamed = one.clone();
        (renamed[1].own, renamed[1].shown_on) = (true, "Phone".into());
        assert!(!same_screens(&one, &renamed));
    }
}
