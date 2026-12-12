// SPDX-License-Identifier: AGPL-3.0-only
//! The application's commands to a sender, one a line on its input
//! ([`crate::commands`]), and the scale a device's monitor starts with.

/// A command of the application.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// `mode DEVICE mirror`, `mode DEVICE mirror MONITOR` or `mode DEVICE
    /// extend`: whether the device mirrors a monitor that exists or extends
    /// the desktop; mirroring, which monitor, by its identity in
    /// `--list-monitors` ([`monitor_line`]), or the sender's own choice
    /// (`None`).
    Mode {
        device: String,
        mirror: bool,
        monitor: Option<String>,
    },
    /// `scale DEVICE 175` or `scale DEVICE auto`: the scale, in percent, of
    /// the device's monitor, or the one chosen for its kind of device.
    Scale {
        device: String,
        percent: Option<u32>,
    },
    /// `cursor DEVICE 150`: the computer's cursor as the device shows it,
    /// in percent of its own size, from [`CURSOR_PERCENT`].
    Cursor { device: String, percent: u32 },
    /// `sound DEVICE on` or `sound DEVICE off`: whether the device may play
    /// the computer's sound; off, it is never chosen to.
    Sound { device: String, on: bool },
    /// `sound DEVICE here`: the sound plays on the device, as when its user
    /// asks for it with the page's button (`AudioWant` with `play`).
    SoundHere { device: String },
    /// `smooth DEVICE on` or `smooth DEVICE off`: whether the device's own
    /// monitor runs at 120 pictures a second where its screen shows as many
    /// (`DisplayRate`), or at 60, which costs the computer's graphics card
    /// half as much.
    Smooth { device: String, on: bool },
    /// `primary DEVICE on` or `primary DEVICE off`: whether the device's own
    /// monitor is the main display (its taskbar and Start menu there), as
    /// its user asks from the device (`ScreenRequest`); off, the main
    /// display is the one it was before.
    Primary { device: String, on: bool },
    /// `forget DEVICE`: the device is no longer paired; its link closes,
    /// and it must pair again, with a new code, to connect.
    Forget { device: String },
    /// `off DEVICE`: disconnect `device`, remove its virtual monitor now, and
    /// ignore automatic reconnects until `on DEVICE`.
    Off { device: String },
    /// `unplug DEVICE`: remove any idle virtual monitor held for `device`
    /// without blocking future connections.
    Unplug { device: String },
    /// `on DEVICE`: allow a disabled `device` to connect again.
    On { device: String },
    /// `seen`: the user reports a visual fault on a device. At its next pass
    /// the sender logs, for every device, which parts of the screen that
    /// device has not been sent yet ([`crate::screen::mark_seen`]).
    Seen,
}

/// The sizes the cursor may be shown at, in percent of its own.
pub const CURSOR_PERCENT: std::ops::RangeInclusive<u32> = 50..=400;

/// The command `line` says, if it is one.
pub fn parse(line: &str) -> Option<Command> {
    let mut words = line.split_whitespace();
    let verb = words.next()?;
    if verb == "seen" {
        return words.next().is_none().then_some(Command::Seen);
    }
    let device = words.next()?.to_owned();
    if verb == "forget" {
        return words.next().is_none().then_some(Command::Forget { device });
    }
    if verb == "off" {
        return words.next().is_none().then_some(Command::Off { device });
    }
    if verb == "unplug" {
        return words.next().is_none().then_some(Command::Unplug { device });
    }
    if verb == "on" {
        return words.next().is_none().then_some(Command::On { device });
    }
    let value = words.next()?;
    // Only a device that mirrors names a monitor.
    let monitor = match words.next() {
        Some(monitor) if verb == "mode" && value == "mirror" => Some(monitor),
        Some(_) => return None,
        None => None,
    };
    if words.next().is_some() {
        return None;
    }
    match verb {
        "mode" => {
            let mirror = match value {
                "mirror" => true,
                "extend" => false,
                _ => return None,
            };
            let monitor = monitor.map(str::to_owned);
            Some(Command::Mode {
                device,
                mirror,
                monitor,
            })
        }
        "scale" => {
            let percent = match value {
                "auto" => None,
                n => Some(n.parse().ok()?),
            };
            Some(Command::Scale { device, percent })
        }
        "sound" => {
            let on = match value {
                "on" => true,
                "off" => false,
                "here" => return Some(Command::SoundHere { device }),
                _ => return None,
            };
            Some(Command::Sound { device, on })
        }
        "smooth" | "primary" => {
            let on = match value {
                "on" => true,
                "off" => false,
                _ => return None,
            };
            Some(match verb {
                "smooth" => Command::Smooth { device, on },
                _ => Command::Primary { device, on },
            })
        }
        "cursor" => {
            let percent: u32 = value.parse().ok()?;
            let percent = percent.clamp(*CURSOR_PERCENT.start(), *CURSOR_PERCENT.end());
            Some(Command::Cursor { device, percent })
        }
        _ => None,
    }
}

/// A monitor of the computer, as a sender lists it (`--list-monitors`),
/// for the user to choose one a device mirrors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// What `mode DEVICE mirror MONITOR` names it by: one word, such as
    /// `eDP-1` or `\\.\DISPLAY2`.
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
    /// What the monitor says it is (its EDID), if it says: "DELL U2720Q".
    pub model: String,
}

/// The line `--list-monitors` writes for `monitor`, number `number` in
/// the list: `1: HDMI-1 (primary) 2560x1440 at 1920,0 · DELL U2720Q`; the
/// primary mark and the model only where they apply. The application reads
/// it.
pub fn monitor_line(number: usize, monitor: &Monitor) -> String {
    let primary = if monitor.primary { " (primary)" } else { "" };
    let model = match monitor.model.trim() {
        "" => String::new(),
        model => format!(" · {model}"),
    };
    format!(
        "{number}: {}{primary} {}x{} at {},{}{model}",
        monitor.id, monitor.width, monitor.height, monitor.x, monitor.y
    )
}

/// The scale a device's monitor starts with, by the kind of device its
/// name says ([`crate::ConnectedReceiver`]'s name, as "Android
/// tablet … · Chrome"): 175 % on a tablet, 150 % on a phone, where text at
/// Windows' own scale is small and soft; `None`, Windows' own, elsewhere.
pub fn default_scale(device: &str) -> Option<u32> {
    let is = |word: &str| device.split_whitespace().any(|w| w == word);
    if is("tablet") || is("iPad") {
        Some(175)
    } else if is("Android") || is("iPhone") {
        Some(150)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tablets_and_phones_get_a_larger_scale() {
        assert_eq!(
            default_scale("Android tablet 21051182G · Chrome"),
            Some(175)
        );
        assert_eq!(default_scale("iPad · Safari"), Some(175));
        assert_eq!(default_scale("Android SM-S916B · Chrome"), Some(150));
        assert_eq!(default_scale("iPhone · Safari"), Some(150));
        assert_eq!(default_scale("Windows · Edge"), None);
        assert_eq!(default_scale("Linux · Chrome"), None);
    }

    #[test]
    fn the_application_says_how_each_device_shows_the_desktop() {
        let mode = |device: &str, mirror, monitor: Option<&str>| {
            Some(Command::Mode {
                device: device.into(),
                mirror,
                monitor: monitor.map(str::to_owned),
            })
        };
        assert_eq!(
            parse("mode 03d8-074a-1820-d4e1 mirror"),
            mode("03d8-074a-1820-d4e1", true, None)
        );
        assert_eq!(
            parse("mode 03d8-074a-1820-d4e1 extend"),
            mode("03d8-074a-1820-d4e1", false, None)
        );
        assert_eq!(parse("mode 03d8 sideways"), None);
        assert_eq!(parse("other 03d8 mirror"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn a_device_that_mirrors_may_name_the_monitor() {
        let mirror = |monitor: &str| {
            Some(Command::Mode {
                device: "03d8".into(),
                mirror: true,
                monitor: Some(monitor.into()),
            })
        };
        assert_eq!(parse("mode 03d8 mirror HDMI-1"), mirror("HDMI-1"));
        assert_eq!(
            parse(r"mode 03d8 mirror \\.\DISPLAY2"),
            mirror(r"\\.\DISPLAY2")
        );
        // Extending names none; nor is there room for more.
        assert_eq!(parse("mode 03d8 extend HDMI-1"), None);
        assert_eq!(parse("mode 03d8 mirror HDMI-1 now"), None);
        assert_eq!(parse("scale 03d8 175 HDMI-1"), None);
    }

    #[test]
    fn monitors_are_listed_one_a_line() {
        let mut monitor = Monitor {
            id: "HDMI-1".into(),
            width: 2560,
            height: 1440,
            x: 1920,
            y: 0,
            primary: true,
            model: "DELL U2720Q".into(),
        };
        assert_eq!(
            monitor_line(1, &monitor),
            "1: HDMI-1 (primary) 2560x1440 at 1920,0 · DELL U2720Q"
        );
        (monitor.primary, monitor.model, monitor.x) = (false, " ".into(), -1920);
        assert_eq!(monitor_line(0, &monitor), "0: HDMI-1 2560x1440 at -1920,0");
    }

    #[test]
    fn the_application_forgets_a_device() {
        let forget = Some(Command::Forget {
            device: "03d8".into(),
        });
        assert_eq!(parse("forget 03d8"), forget);
        assert_eq!(parse("forget 03d8 now"), None);
        assert_eq!(parse("forget"), None);
        assert_eq!(parse("seen"), Some(Command::Seen));
        assert_eq!(parse("seen now"), None);
        assert_eq!(
            parse("off 03d8"),
            Some(Command::Off {
                device: "03d8".into()
            })
        );
        assert_eq!(parse("off 03d8 now"), None);
        assert_eq!(parse("off"), None);
        assert_eq!(
            parse("unplug 03d8"),
            Some(Command::Unplug {
                device: "03d8".into()
            })
        );
        assert_eq!(parse("unplug 03d8 now"), None);
        assert_eq!(
            parse("on 03d8"),
            Some(Command::On {
                device: "03d8".into()
            })
        );
        assert_eq!(parse("on 03d8 now"), None);
        assert_eq!(parse("on"), None);
    }

    #[test]
    fn the_application_says_the_scale_of_a_devices_monitor() {
        let scale = |percent| {
            Some(Command::Scale {
                device: "03d8".into(),
                percent,
            })
        };
        assert_eq!(parse("scale 03d8 175"), scale(Some(175)));
        assert_eq!(parse("scale 03d8 auto"), scale(None));
        assert_eq!(parse("scale 03d8 large"), None);
    }

    #[test]
    fn the_application_switches_a_device_s_sound() {
        let sound = |on| {
            Some(Command::Sound {
                device: "03d8".into(),
                on,
            })
        };
        assert_eq!(parse("sound 03d8 off"), sound(false));
        assert_eq!(parse("sound 03d8 on"), sound(true));
        assert_eq!(parse("sound 03d8 loud"), None);
    }

    #[test]
    fn the_application_says_whether_a_device_s_monitor_runs_smooth() {
        let smooth = |on| {
            Some(Command::Smooth {
                device: "03d8".into(),
                on,
            })
        };
        assert_eq!(parse("smooth 03d8 on"), smooth(true));
        assert_eq!(parse("smooth 03d8 off"), smooth(false));
        assert_eq!(parse("smooth 03d8 120"), None);
        assert_eq!(parse("smooth 03d8 on now"), None);
    }

    #[test]
    fn a_device_s_monitor_is_made_the_main_display_and_back() {
        let primary = |on| {
            Some(Command::Primary {
                device: "03d8".into(),
                on,
            })
        };
        assert_eq!(parse("primary 03d8 on"), primary(true));
        assert_eq!(parse("primary 03d8 off"), primary(false));
        assert_eq!(parse("primary 03d8 yes"), None);
    }

    #[test]
    fn the_application_moves_the_sound_to_a_device() {
        let here = Some(Command::SoundHere {
            device: "03d8".into(),
        });
        assert_eq!(parse("sound 03d8 here"), here);
        assert_eq!(parse("sound 03d8 here now"), None);
        assert_eq!(parse("sound here"), None);
    }

    #[test]
    fn the_application_says_how_large_a_device_shows_the_cursor() {
        let cursor = |percent| {
            Some(Command::Cursor {
                device: "03d8".into(),
                percent,
            })
        };
        assert_eq!(parse("cursor 03d8 150"), cursor(150));
        // Kept within what is offered.
        assert_eq!(parse("cursor 03d8 9000"), cursor(400));
        assert_eq!(parse("cursor 03d8 10"), cursor(50));
        assert_eq!(parse("cursor 03d8 big"), None);
    }
}
