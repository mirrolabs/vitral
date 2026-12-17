// SPDX-License-Identifier: AGPL-3.0-only
//! Sharing this screen: the settings, and the sender of this system running
//! with them (`vitral-display` on Linux, `vitral-windows` on Windows), seen
//! through what it says.

use std::collections::VecDeque;
use std::time::Instant;

use crate::activation::{self, Activation, Job, Outcome};
use crate::asking::Asking;
use crate::events::{SoundAt, Stats};
use crate::gpu_preference::{self, Preference};
use crate::gpus::{self, Gpu};
use crate::monitors::{self, Monitor};
use crate::remember::{self, Remembered};
use crate::runner::{self, Runner};

/// The page receivers open over HTTPS, which decodes video.
const WEBSITE_PAGE: &str = "https://vitral.sh/receiver/";
/// Where browsers reach this computer.
const WEB_ADDRESS: &str = "0.0.0.0:7421";
/// Lines of the program's output kept for the log.
pub(super) const LOG_LINES: usize = 200;

/// The programs that share a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sender {
    /// A Linux desktop (GNOME, KDE Plasma, Sway, Hyprland): extends or
    /// mirrors; on labwc, `vitral-display` itself has every device mirror.
    Display,
    /// Windows: mirrors, and extends where the virtual display driver is
    /// installed.
    Windows,
}

/// True in a Linux session on X11, where no desktop lets `vitral-display`
/// add or record monitors: the desktops it serves are Wayland compositors.
pub fn x11_session() -> bool {
    Sender::HERE == Sender::Display
        && std::env::var_os("WAYLAND_DISPLAY").is_none_or(|v| v.is_empty())
        && std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t.eq_ignore_ascii_case("x11"))
}

impl Sender {
    /// The sender of this system.
    pub const HERE: Sender = if cfg!(windows) {
        Sender::Windows
    } else {
        Sender::Display
    };

    pub fn program(self) -> &'static str {
        match self {
            Sender::Display => "vitral-display",
            Sender::Windows => "vitral-windows",
        }
    }

    /// Whether it always can give devices a monitor of their own; Windows'
    /// can where the virtual display driver is installed
    /// ([`Share::can_extend`]).
    pub fn extends(self) -> bool {
        self == Sender::Display
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Each device gets a monitor of its own.
    Extend,
    /// Every device shows this monitor.
    Mirror,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Video {
    Gpu,
    Cpu,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Browsers on tablets, phones and computers, which scan the QR code.
    Browsers,
    /// A computer running Vitral's receiver, at an address.
    Computer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// The published page, over HTTPS: video and WebTransport.
    Website,
    /// The page this computer serves, without the internet.
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub target: Target,
    pub mode: Mode,
    pub refresh: u32,
    pub video: Video,
    pub page: Page,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            target: Target::Browsers,
            mode: if Sender::HERE.extends() {
                Mode::Extend
            } else {
                Mode::Mirror
            },
            refresh: 120,
            video: Video::Gpu,
            page: Page::Website,
        }
    }
}

impl Settings {
    /// The command line of this system's sender for these settings;
    /// `computer` is the receiver's address when sending to a computer.
    pub fn args(&self, computer: &str) -> Vec<String> {
        self.args_for(Sender::HERE, computer)
    }

    /// The command line of `sender` for these settings.
    pub fn args_for(&self, sender: Sender, computer: &str) -> Vec<String> {
        // It ends with the application, however the application ends.
        let mut args = vec!["--until-input-ends".into()];
        match self.target {
            Target::Browsers => {
                args.extend(["--web".into(), WEB_ADDRESS.into()]);
                if self.page == Page::Website {
                    args.extend(["--web-page".into(), WEBSITE_PAGE.into()]);
                }
            }
            Target::Computer => args.extend(["--connect".into(), with_port(computer)]),
        }
        // A GNOME monitor's refresh rate; how often Windows' screen is read
        // where it is read.
        let refresh = match sender {
            Sender::Display => "--refresh",
            Sender::Windows => "--fps",
        };
        args.extend([refresh.into(), self.refresh.to_string(), "--stats".into()]);
        let video = match self.video {
            Video::Gpu => "hardware",
            Video::Cpu => "software",
            Video::Off => "off",
        };
        args.extend(["--video".into(), video.into()]);
        // GNOME's sender extends unless told to mirror; Windows' mirrors
        // unless told to extend.
        match (sender, self.mode) {
            (Sender::Display, Mode::Mirror) => args.push("--mirror".into()),
            (Sender::Windows, Mode::Extend) => args.push("--extend".into()),
            _ => {}
        }
        args
    }
}

/// A "yes" from the sender, as one answer.
#[cfg_attr(windows, allow(dead_code))]
fn said_yes(lines: &[String]) -> Vec<bool> {
    vec![lines.first().is_some_and(|l| l == "yes")]
}

/// `address` with the receiver's port where it has none: one address, or
/// several separated by commas, which the sender tries in order (a USB
/// cable's first, docs/usb.md).
fn with_port(address: &str) -> String {
    let with = |address: &str| {
        let address = address.trim();
        if address.contains(':') {
            address.to_owned()
        } else {
            format!("{address}:{}", crate::receive::PORT)
        }
    };
    let all: Vec<String> = address
        .split(',')
        .filter(|a| !a.trim().is_empty())
        .map(with)
        .collect();
    all.join(",")
}

#[derive(Default)]
pub struct Share {
    pub settings: Settings,
    /// The receiving computer's address, when sending to one.
    pub computer: String,
    pub sharing: Option<Sharing>,
    /// Why sharing could not start.
    pub error: Option<String>,
    /// The graphics cards that encode video here, asked in the background.
    gpus: Asking<Gpu>,
    /// The card chosen: 0 lets the sender choose, else one of `gpus`.
    pub gpu: usize,
    /// The card remembered, until the cards are known.
    remembered_gpu: Option<String>,
    /// Whether Windows' sender can extend here: its virtual display
    /// driver listens.
    driver: Asking<bool>,
    /// The monitors a device may mirror, asked in the background.
    monitors: Asking<Monitor>,
    /// Whether the driver comes with this copy, to be activated.
    pub bundled_driver: bool,
    /// The driver's activation, while it runs, and how the last ended.
    activation: Option<Activation>,
    pub activated: Option<Outcome>,
    /// Letting devices through the firewall, while it runs, how the last
    /// ended, and whether the network is public.
    network: Option<Activation>,
    pub network_done: Option<Outcome>,
    /// What the firewall does with the sender, looked at when sharing
    /// starts and after devices are let through.
    pub network_seen: crate::network_check::Check,
    /// Detected USB tethering links and Android ADB devices for one-click launch.
    pub usb: crate::usb_connect::Monitor,
    /// Times in a row the program ended by itself soon after it started.
    restarts: u32,
    /// Sharing starts again once the extra screens are repaired and the
    /// driver answers ([`Share::repair`]).
    share_when_ready: bool,
    /// When sharing was asked to start in Automatic mode while the cards
    /// were not known yet ([`Share::awaits_cards`]).
    cards_awaited: Option<Instant>,
    /// The cards were asked for again, once, as one the system lists was
    /// missing.
    cards_asked_again: bool,
    /// Background thread waiting for a stopped sender to exit and remove its
    /// virtual monitors, joined before starting another sender or quitting.
    stopping: Option<std::thread::JoinHandle<()>>,
    /// Removing Vitral from this computer, while it runs, and how it ended.
    removal: Option<Activation>,
    pub removed: Option<Outcome>,
}

impl Share {
    /// Checks whether Windows' sender can extend the desktop here.
    ///
    /// On Windows this opens the virtual display driver interface directly
    /// in-process (<1 ms) instead of spawning `vitral-windows --can-extend`,
    /// so the share screen shows Extend immediately on its very first frame
    /// without flickering through Mirror and the driver activation button.
    pub fn find_driver(&mut self, wake: impl Fn() + Send + 'static) {
        if Sender::HERE == Sender::Windows {
            let program = runner::locate(Sender::HERE.program());
            self.bundled_driver = program.as_deref().is_some_and(activation::bundled);
            #[cfg(windows)]
            {
                let available =
                    program.is_some() && vitral_win32::display_driver::Driver::open().is_ok();
                self.driver = Asking::ready(vec![available]);
                wake();
            }
            #[cfg(not(windows))]
            {
                self.driver = Asking::start(program, "--can-extend", said_yes, wake);
            }
        }
    }

    /// Starts asking the sender which monitors this computer has, for a
    /// device to mirror one, in the background.
    pub fn find_monitors(&mut self, wake: impl Fn() + Send + 'static) {
        let program = runner::locate(Sender::HERE.program());
        self.monitors = Asking::start(program, "--list-monitors", monitors::read, wake);
    }

    /// Starts activating the extra screens: installing the driver that
    /// comes with Vitral; Windows asks the user's permission.
    pub fn activate(&mut self, wake: impl Fn() + Send + 'static) {
        if let Some(program) = runner::locate(Sender::HERE.program()) {
            self.activated = None;
            self.activation = Some(Activation::start(program, Job::ExtraScreens, wake));
        }
    }

    /// True while the extra screens are being activated.
    pub fn activating(&self) -> bool {
        self.activation.is_some()
    }

    /// Takes in how an activation ended; once ready, the driver is asked
    /// again, so that Extend is offered.
    pub fn follow_activation(&mut self, wake: impl Fn() + Send + Clone + 'static) {
        self.follow_removal(wake.clone());
        if let Some(outcome) = self.network.as_ref().and_then(Activation::outcome) {
            self.network = None;
            self.network_done = Some(outcome);
            self.check_network(wake.clone());
        }
        let Some(outcome) = self.activation.as_ref().and_then(Activation::outcome) else {
            return;
        };
        self.activation = None;
        self.activated = Some(outcome);
        if outcome == Outcome::Ready {
            self.find_driver(wake);
            if self.can_extend() {
                self.settings.mode = Mode::Extend;
            }
        } else {
            self.share_when_ready = false;
        }
    }

    /// True if devices can get a monitor of their own here.
    pub fn can_extend(&mut self) -> bool {
        Sender::HERE.extends() || self.driver.found().first() == Some(&true)
    }

    /// True once whether this system can extend is known.
    pub fn driver_known(&mut self) -> bool {
        Sender::HERE.extends() || !self.driver.is_pending()
    }

    /// Takes up the settings remembered from the last time.
    pub fn recall(&mut self) {
        let what = remember::load();
        self.settings = what.settings;
        self.computer = what.computer;
        self.remembered_gpu = what.gpu;
    }

    /// Remembers the settings for the next time.
    pub fn remember(&mut self) {
        let gpu = match self.gpu.checked_sub(1) {
            Some(i) => self.gpus().get(i).map(|g| g.value.clone()),
            None => self.remembered_gpu.clone(),
        };
        remember::save(&Remembered {
            settings: self.settings,
            computer: self.computer.clone(),
            gpu,
        });
    }

    /// Starts this system's sender; `wake` redraws the window when it
    /// speaks.
    pub fn start(&mut self, wake: impl Fn() + Send + Clone + 'static) {
        self.error = None;
        // Automatic mode chooses among the cards once they are known.
        if self.awaits_cards(wake.clone()) {
            return;
        }
        self.remember();
        let name = Sender::HERE.program();
        let Some(program) = runner::locate(name) else {
            self.error = Some(name.into());
            return;
        };
        if self.settings.target == Target::Computer && self.computer.trim().is_empty() {
            return;
        }
        let (chosen, said) = self.card_for_start();
        // On a laptop with two cards, Windows wakes the one chosen for the
        // sender only if asked, before it starts.
        let preference = Preference::for_card(chosen.as_ref(), self.gpus.found());
        if let Ok(path) = std::path::absolute(&program) {
            gpu_preference::apply(&path, preference);
        }
        let env: Vec<(&str, String)> = chosen
            .map(|gpu| (gpus::VARIABLE, gpu.value))
            .into_iter()
            .collect();
        // Extending where it cannot be done would fail: mirror instead.
        let mut settings = self.settings;
        if settings.mode == Mode::Extend && !self.can_extend() {
            settings.mode = Mode::Mirror;
        }
        // Wait for any previous sender to finish exiting and removing its
        // virtual monitors so it cannot remove a display the new one adds.
        if let Some(previous) = self.sharing.take() {
            self.finish_stopping();
            self.stopping = previous.runner.stop_in_background();
        }
        self.finish_stopping();
        self.check_network(wake.clone());
        match Runner::start(&program, &settings.args(&self.computer), &env, wake) {
            Ok(runner) => {
                let computer = self.settings.target == Target::Computer;
                let mut sharing = Sharing {
                    runner,
                    target: self.settings.target,
                    // A computer's address is known; browsers' comes with
                    // the QR code.
                    address: computer.then(|| with_port(&self.computer)),
                    qr: None,
                    asking: false,
                    code: String::new(),
                    devices: Vec::new(),
                    stats: Stats::default(),
                    codecs: None,
                    video_playing: false,
                    video_uncoded: false,
                    problem: None,
                    started: Instant::now(),
                    ended: None,
                    log: VecDeque::new(),
                    coders: Vec::new(),
                    extends: settings.mode == Mode::Extend,
                    sound_at: SoundAt::Nowhere,
                    monitors: self.monitors.found().to_vec(),
                    windows_listed: None,
                    windows_after_login: false,
                };
                // What was chosen for each device holds from its first
                // connection.
                sharing.recall_devices();
                sharing.runner.note(&said);
                sharing.keep(format!("vitral: {said}"));
                self.sharing = Some(sharing);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Stops sharing: the sender exits cleanly and removes any virtual
    /// monitors it added, without blocking the window thread.
    pub fn stop(&mut self) {
        if let Some(sharing) = self.sharing.take() {
            self.finish_stopping();
            self.stopping = sharing.runner.stop_in_background();
        }
        self.usb.reset();
        self.restarts = 0;
        self.cards_awaited = None;
    }

    /// Waits for a previously stopped sender to finish exiting and cleaning up
    /// its virtual monitors.
    pub(super) fn finish_stopping(&mut self) {
        if let Some(handle) = self.stopping.take() {
            let _ = handle.join();
        }
    }

    /// Takes in what the program said.
    pub fn update(&mut self) {
        let page = self.settings.page;
        let monitors = self.monitors.found();
        if let Some(sharing) = &mut self.sharing {
            if sharing.monitors.is_empty() && !monitors.is_empty() {
                sharing.monitors = monitors.to_vec();
            }
            let was_ended = sharing.ended.is_some();
            for event in sharing.runner.poll() {
                sharing.apply(event, page);
            }
            // If the sender crashed after exhausting all automatic restarts,
            // clean up any virtual monitors it could not remove on exit.
            if !was_ended && sharing.ended.is_some() && self.restarts >= again::TRIES {
                runner::remove_leftover_displays();
            }
        }
    }
}

impl Drop for Share {
    /// Ensures any running or stopping sender finishes removing its virtual
    /// monitors before the application exits.
    fn drop(&mut self) {
        self.stop();
        self.finish_stopping();
    }
}

mod again;
mod card;
pub use card::LOOK_AGAIN as CARDS_LOOK_AGAIN;
pub mod asked;
pub use again::AFTER as AGAIN_AFTER;
mod sharing;
pub use sharing::Sharing;
pub mod sound;
pub use sound::Sound;
pub mod devices;
pub use devices::Device;
mod network;
mod removal;
#[cfg(test)]
mod tests;
