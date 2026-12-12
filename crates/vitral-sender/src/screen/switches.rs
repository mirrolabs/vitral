// SPDX-License-Identifier: AGPL-3.0-only
//! Switches a sender reads from its environment once at start, to compare
//! its video's rules on a device without rebuilding it (docs/windows.md,
//! "Switches for tests"):
//!
//! - `VITRAL_STEADY=0` turns the steady screen off
//!   ([`crate::video::VideoSettings::steady`]);
//! - `VITRAL_WINDOW_AWARE=0` has the windows no longer decide where the
//!   video shows ([`super::Serving::window_aware`]).
//!
//! Any other value, or none, leaves the rule on.

/// The variable that turns the steady screen off.
const STEADY: &str = "VITRAL_STEADY";
/// The variable that has the windows no longer decide where the video shows.
const WINDOW_AWARE: &str = "VITRAL_WINDOW_AWARE";

/// The video's rules a sender runs with, as its environment switches them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switches {
    pub steady: bool,
    pub window_aware: bool,
}

impl Switches {
    /// Reads the switches from the environment, for a sender whose recorder
    /// lists the windows in stacking order if `listed`, and says the
    /// values it runs with in the log.
    pub fn read(program: &str, listed: bool) -> Self {
        let switches = Self::from_values(|name| std::env::var(name).ok(), listed);
        let on = |b: bool| if b { "on" } else { "off" };
        say!(
            program,
            "video rules: steady {} ({STEADY}), window-aware {} ({WINDOW_AWARE}{})",
            on(switches.steady),
            on(switches.window_aware),
            if listed {
                ""
            } else {
                "; no window list in stacking order"
            }
        );
        switches
    }

    /// The switches from the variables `get` gives: each rule on unless
    /// its variable says `0`, `off`, `false` or `no`, and window-aware only
    /// where the windows are `listed` in stacking order.
    fn from_values(get: impl Fn(&str) -> Option<String>, listed: bool) -> Self {
        let on = |name: &str| {
            get(name).is_none_or(|v| {
                !matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "0" | "off" | "false" | "no"
                )
            })
        };
        Self {
            steady: on(STEADY),
            window_aware: listed && on(WINDOW_AWARE),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn switches(steady: Option<&str>, aware: Option<&str>, listed: bool) -> Switches {
        let get = |name: &str| match name {
            STEADY => steady.map(String::from),
            WINDOW_AWARE => aware.map(String::from),
            _ => None,
        };
        Switches::from_values(get, listed)
    }

    #[test]
    fn each_rule_stays_on_unless_its_variable_turns_it_off() {
        let both = Switches {
            steady: true,
            window_aware: true,
        };
        assert_eq!(switches(None, None, true), both);
        assert_eq!(switches(Some("1"), Some(""), true), both);
        let off = switches(Some("0"), None, true);
        assert_eq!((off.steady, off.window_aware), (false, true));
        let off = switches(None, Some(" Off "), true);
        assert_eq!((off.steady, off.window_aware), (true, false));
        // Without a window list in stacking order, never window-aware.
        assert!(!switches(None, None, false).window_aware);
    }
}
