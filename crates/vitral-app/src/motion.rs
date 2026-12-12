// SPDX-License-Identifier: AGPL-3.0-only
//! Whether the user wants the window to move: Windows' animation effects
//! (Settings, Accessibility, Visual effects), read when asked, or GNOME's or
//! KDE Plasma's animations, read once at start in the background (through
//! `gsettings` or `kreadconfig6`).
//! When they are off, screens change at once.

#[cfg(not(windows))]
use std::sync::atomic::{AtomicBool, Ordering};

/// Set when the desktop says animations are off.
#[cfg(not(windows))]
static STILL: AtomicBool = AtomicBool::new(false);

/// Starts reading the desktop's setting, where it is read once.
pub fn start() {
    #[cfg(target_os = "linux")]
    {
        let _ = std::thread::Builder::new()
            .name("animations".into())
            .spawn(|| STILL.store(animations_off(), Ordering::Relaxed));
    }
}

/// Whether the desktop's animations are off: KDE Plasma's speed set to
/// instant (`AnimationDurationFactor` 0 in `kdeglobals`), or GNOME's off.
#[cfg(target_os = "linux")]
fn animations_off() -> bool {
    let read = |program: &str, args: &[&str]| {
        std::process::Command::new(program)
            .args(args)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if desktop.split(':').any(|d| d.eq_ignore_ascii_case("KDE")) {
        let factor = read(
            "kreadconfig6",
            &[
                "--file",
                "kdeglobals",
                "--group",
                "KDE",
                "--key",
                "AnimationDurationFactor",
            ],
        );
        return instant(&factor);
    }
    read(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "enable-animations"],
    ) == "false"
}

/// True for KDE's animation speed factor `factor` when it is 0: instant.
#[cfg(target_os = "linux")]
fn instant(factor: &str) -> bool {
    factor.parse::<f64>().is_ok_and(|f| f == 0.0)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::instant;

    #[test]
    fn kde_animations_are_off_only_at_instant_speed() {
        assert!(instant("0"));
        assert!(!instant("0.5"));
        assert!(!instant(""));
    }
}

/// True unless the user turned animations off.
pub fn wanted() -> bool {
    #[cfg(windows)]
    {
        vitral_win32::settings::animations()
    }
    #[cfg(not(windows))]
    {
        !STILL.load(Ordering::Relaxed)
    }
}
