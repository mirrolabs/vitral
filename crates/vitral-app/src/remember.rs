// SPDX-License-Identifier: AGPL-3.0-only
//! The sharing settings, remembered from one use to the next in the file
//! `sharing` ([`crate::config`]): one `name=value` a line. What cannot be
//! read keeps its default, so an old or damaged file is harmless.

use crate::share::{Mode, Page, Settings, Target, Video};

/// What is remembered of sharing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Remembered {
    pub settings: Settings,
    /// The receiving computer's address.
    pub computer: String,
    /// The graphics card chosen, by what the sender is told; `None` for
    /// the automatic choice.
    pub gpu: Option<String>,
}

const FILE: &str = "sharing";

/// What was remembered, or the defaults.
pub fn load() -> Remembered {
    crate::config::file(FILE)
        .and_then(|f| crate::config::read(&f))
        .map(|text| parse(&text))
        .unwrap_or_default()
}

/// Remembers `what` for the next time.
pub fn save(what: &Remembered) {
    if let Some(file) = crate::config::file(FILE) {
        crate::config::write(&file, &text(what));
    }
}

fn text(what: &Remembered) -> String {
    let s = &what.settings;
    let target = match s.target {
        Target::Browsers => "browsers",
        Target::Computer => "computer",
    };
    let mode = match s.mode {
        Mode::Extend => "extend",
        Mode::Mirror => "mirror",
    };
    let video = match s.video {
        Video::Gpu => "gpu",
        Video::Cpu => "cpu",
        Video::Off => "off",
    };
    let page = match s.page {
        Page::Website => "website",
        Page::Local => "local",
    };
    let mut lines = vec![
        format!("target={target}"),
        format!("mode={mode}"),
        format!("refresh={}", s.refresh),
        format!("video={video}"),
        format!("page={page}"),
        format!("computer={}", one_line(&what.computer)),
    ];
    if let Some(gpu) = &what.gpu {
        lines.push(format!("gpu={}", one_line(gpu)));
    }
    lines.join("\n") + "\n"
}

fn parse(text: &str) -> Remembered {
    let mut what = Remembered::default();
    let s = &mut what.settings;
    for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
        let value = value.trim();
        match (name.trim(), value) {
            ("target", "browsers") => s.target = Target::Browsers,
            ("target", "computer") => s.target = Target::Computer,
            ("mode", "extend") => s.mode = Mode::Extend,
            ("mode", "mirror") => s.mode = Mode::Mirror,
            ("refresh", "60") => s.refresh = 60,
            ("refresh", "120") => s.refresh = 120,
            ("video", "gpu") => s.video = Video::Gpu,
            ("video", "cpu") => s.video = Video::Cpu,
            ("video", "off") => s.video = Video::Off,
            ("page", "website") => s.page = Page::Website,
            ("page", "local") => s.page = Page::Local,
            ("computer", address) => what.computer = address.chars().take(255).collect(),
            ("gpu", gpu) if !gpu.is_empty() => what.gpu = Some(gpu.chars().take(64).collect()),
            _ => {}
        }
    }
    what
}

/// `text` without line ends, which would end its line in the file.
fn one_line(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// What was chosen for one device, by its fingerprint: whether it mirrors
/// a monitor that exists rather than extending the desktop, which monitor
/// (`None` for the sender's choice), whether it may play the sound, and
/// whether its own monitor runs smooth (120 Hz).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceChoice {
    pub mirror: bool,
    pub monitor: Option<String>,
    pub sound: bool,
    pub smooth: bool,
}

impl Default for DeviceChoice {
    fn default() -> Self {
        Self {
            mirror: false,
            monitor: None,
            sound: true,
            smooth: false,
        }
    }
}

/// The file of the devices' choices: a line a device,
/// `FINGERPRINT mode=mirror monitor=HDMI-1 sound=off refresh=smooth`.
const DEVICES: &str = "devices";

/// The choices remembered for each device.
pub fn devices() -> Vec<(String, DeviceChoice)> {
    crate::config::file(DEVICES)
        .and_then(|f| crate::config::read(&f))
        .map(|text| parse_devices(&text))
        .unwrap_or_default()
}

/// The choice remembered for device `id`, or the default.
pub fn device(id: &str) -> DeviceChoice {
    devices()
        .into_iter()
        .find(|(device, _)| device == id)
        .map(|(_, choice)| choice)
        .unwrap_or_default()
}

/// Remembers `choice` for device `id`; a device forgotten (`None`) leaves
/// the file.
pub fn save_device(id: &str, choice: Option<&DeviceChoice>) {
    if let Some(file) = crate::config::file(DEVICES) {
        let mut all = devices();
        all.retain(|(device, _)| device != id);
        all.extend(choice.map(|c| (id.to_owned(), c.clone())));
        crate::config::write(&file, &devices_text(&all));
    }
}

fn devices_text(all: &[(String, DeviceChoice)]) -> String {
    let mut text = String::new();
    for (id, choice) in all {
        let mode = if choice.mirror { "mirror" } else { "extend" };
        let sound = if choice.sound { "on" } else { "off" };
        text += &format!("{} mode={mode} sound={sound}", word(id));
        if let Some(monitor) = &choice.monitor {
            text += &format!(" monitor={}", word(monitor));
        }
        if choice.smooth {
            text += " refresh=smooth";
        }
        text.push('\n');
    }
    text
}

fn parse_devices(text: &str) -> Vec<(String, DeviceChoice)> {
    let mut all: Vec<(String, DeviceChoice)> = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        // A fingerprint, as the senders give it: "03d8-074a-1820-d4e1".
        let fingerprint = |id: &&str| id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        let Some(id) = words.next().filter(fingerprint) else {
            continue;
        };
        let mut choice = DeviceChoice::default();
        for (name, value) in words.filter_map(|w| w.split_once('=')) {
            match (name, value) {
                ("mode", "mirror") => choice.mirror = true,
                ("sound", "off") => choice.sound = false,
                ("refresh", "smooth") => choice.smooth = true,
                ("monitor", monitor) if !monitor.is_empty() => {
                    choice.monitor = Some(monitor.chars().take(64).collect());
                }
                _ => {}
            }
        }
        all.retain(|(device, _)| device != id);
        all.push((id.chars().take(128).collect(), choice));
    }
    all
}

/// `text` as one word of a line: without spaces or line ends.
fn word(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back_as_saved() {
        let what = Remembered {
            settings: Settings {
                target: Target::Computer,
                mode: Mode::Mirror,
                refresh: 60,
                video: Video::Off,
                page: Page::Local,
            },
            computer: "192.168.1.4".into(),
            gpu: Some("nvidia".into()),
        };
        assert_eq!(parse(&text(&what)), what);
    }

    #[test]
    fn what_cannot_be_read_keeps_its_default() {
        let what = parse("target=moon\nrefresh=7\nvideo\n=\ngpu=\nnoise");
        assert_eq!(what, Remembered::default());
    }

    #[test]
    fn each_device_s_choice_comes_back_as_saved() {
        let all = vec![
            (
                "03d8-074a".to_owned(),
                DeviceChoice {
                    mirror: true,
                    monitor: Some(r"\\.\DISPLAY2".into()),
                    sound: false,
                    smooth: false,
                },
            ),
            ("1b87-109f".to_owned(), DeviceChoice::default()),
            (
                "5077-aa01".to_owned(),
                DeviceChoice {
                    smooth: true,
                    ..DeviceChoice::default()
                },
            ),
        ];
        assert_eq!(parse_devices(&devices_text(&all)), all);
        // What cannot be read keeps its default; a device said twice keeps
        // the last.
        let back =
            parse_devices("noise\nmode=mirror\na1 mode=sideways sound=loud monitor=\na1 sound=off");
        assert_eq!(
            back,
            vec![(
                "a1".to_owned(),
                DeviceChoice {
                    sound: false,
                    ..DeviceChoice::default()
                }
            )]
        );
        // A monitor's name cannot add words or lines.
        let odd = vec![(
            "a1".to_owned(),
            DeviceChoice {
                mirror: true,
                monitor: Some("HDMI 1\nsound=off".into()),
                sound: true,
                smooth: false,
            },
        )];
        let back = parse_devices(&devices_text(&odd));
        assert_eq!(back[0].1.monitor.as_deref(), Some("HDMI1sound=off"));
        assert!(back[0].1.sound);
    }

    #[test]
    fn line_ends_cannot_add_lines() {
        let what = Remembered {
            computer: "10.0.0.1\nvideo=off".into(),
            ..Remembered::default()
        };
        let back = parse(&text(&what));
        assert_eq!(back.settings.video, Settings::default().video);
        assert_eq!(back.computer, "10.0.0.1video=off");
    }
}
