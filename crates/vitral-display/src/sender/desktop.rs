// SPDX-License-Identifier: AGPL-3.0-only
//! Which desktop this program serves, and what each lets it do.

use crate::kde;
use crate::wlr::Compositor;

/// The desktop of this session.
pub(super) enum Desktop {
    /// GNOME, through its screen cast and remote desktop interfaces.
    Gnome,
    /// KDE Plasma 6, through KWin's screen cast and fake input ([`kde`]).
    Kde,
    /// A wlroots compositor: Sway, Hyprland, labwc or another
    /// ([`crate::wlr`]).
    Wlr(Compositor),
}

impl Desktop {
    /// The desktop of this session, from its environment: KDE Plasma before
    /// the plain wlroots compositor, which KWin is not.
    pub(super) fn detect() -> Self {
        match Compositor::detect() {
            Some(Compositor::Wlroots) | None if kde::detect() => Self::Kde,
            Some(compositor) => Self::Wlr(compositor),
            None => Self::Gnome,
        }
    }

    /// The wlroots compositor, if it is one.
    pub(super) fn compositor(&self) -> Option<&Compositor> {
        match self {
            Self::Wlr(compositor) => Some(compositor),
            Self::Gnome | Self::Kde => None,
        }
    }

    /// The cursor goes apart from the pictures, for the receivers to draw:
    /// GNOME and KWin give it so; wlroots compositors draw it in.
    pub(super) fn sends_cursor(&self) -> bool {
        !matches!(self, Self::Wlr(_))
    }

    /// The desktop takes fingers on a touch screen of its own: GNOME and
    /// KWin do; on wlroots compositors the receivers turn them into the
    /// pointer's clicks and scrolling, as no protocol of theirs makes a
    /// touch screen.
    pub(super) fn touch(&self) -> bool {
        !matches!(self, Self::Wlr(_))
    }

    /// The windows listed with each picture decide where the video shows
    /// ([`vitral_sender::screen::Serving::window_aware`]): on GNOME, whose
    /// extension lists them in stacking order. KWin's script lists them only
    /// when a device asks, and wlroots compositors list them in no stacking
    /// order, so that what covers a window is unknown.
    pub(super) fn window_aware(&self) -> bool {
        matches!(self, Self::Gnome)
    }

    /// A finger's slide scrolls as a touchpad's fingers do, by as far as
    /// it moved: on wlroots compositors, which take no fingers.
    pub(super) fn finger_scroll(&self) -> bool {
        matches!(self, Self::Wlr(_))
    }

    /// This program can add monitors to it; the others' are mirrored.
    pub(super) fn adds_monitors(&self) -> bool {
        self.compositor().is_none_or(Compositor::adds_monitors)
    }

    /// It takes one added monitor at a time (labwc).
    pub(super) fn adds_one_monitor(&self) -> bool {
        self.compositor().is_some_and(Compositor::adds_one_monitor)
    }

    /// Where a monitor added goes, said when it is added.
    pub(super) fn arrange(&self) -> &'static str {
        match self {
            Self::Gnome => "arrange it in Settings, Displays",
            Self::Kde => "arrange it in System Settings, Display Configuration",
            Self::Wlr(_) => "right of the others",
        }
    }
}
