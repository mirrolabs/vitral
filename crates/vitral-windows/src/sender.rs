// SPDX-License-Identifier: AGPL-3.0-only
//! Records the chosen monitor and hands each receiver that arrives to the
//! screen that serves it ([`vitral_sender::screen`]).

use std::collections::HashMap;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;
use vitral_sender::device_mode::{Choices, Shows};
use vitral_sender::screen::Serving;
use vitral_sender::split::Extra;
use vitral_sender::video::{VideoArgs, VideoSettings};
use vitral_sender::{LinkArgs, Links, Result};

use crate::capture::{self, Method, Shown};
use crate::check;
use crate::driver;
use crate::extend;
use crate::firewall;
use crate::uninstall;

mod choose;
mod encoders;
mod monitors;
mod parts;
mod running;
mod teardown;
use choose::screen_for;
use encoders::Encoders;
use monitors::{describe, mirror_screen};
use running::{start_screen, LatestList, Running};
use vitral_sender::command::{self, Command};
use vitral_sender::layout::landscape;

use crate::PROGRAM;

#[derive(Parser, Debug)]
#[command(version, about = "Show a monitor of this computer on Vitral receivers")]
pub struct Args {
    #[command(flatten)]
    link: LinkArgs,
    /// The monitor to show, by its number in --list-monitors; the primary
    /// one by default. Vitral's application may have a device mirror
    /// another (`mode DEVICE mirror MONITOR`).
    #[arg(long, default_value_t = 0)]
    monitor: usize,
    /// How many times a second the screen is read. More makes motion
    /// smoother and the screen quicker to answer, for more processor time;
    /// 120 suits a fast network and computer.
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..=240))]
    fps: u32,
    /// How the screen is taken: handed over by the system when it changes
    /// (graphics, the default on Windows), or read at a steady pace (read).
    #[arg(long, value_enum, default_value_t = Method::default())]
    capture: Method,
    /// List the monitors of this computer and exit.
    #[arg(long)]
    list_monitors: bool,
    /// Show a new monitor that extends the desktop, instead of one that
    /// exists: the virtual display driver adds it while the program runs
    /// (docs/windows.md, Extending the desktop).
    #[arg(long, conflicts_with = "monitor")]
    extend: bool,
    /// Say whether the desktop can be extended here ("yes" or "no") and
    /// exit.
    #[arg(long)]
    can_extend: bool,
    /// Install the virtual display driver that comes with this program
    /// (its `driver` folder), and let devices through the firewall, as an
    /// administrator, and exit.
    #[arg(long)]
    install_driver: bool,
    /// Let devices reach this program and the receiver beside it through
    /// Windows' firewall, on private networks only, as an administrator,
    /// and exit.
    #[arg(long)]
    allow_network: bool,
    /// Remove what Vitral installed on this computer (the virtual display
    /// driver, its certificate, the firewall's rules), as an administrator,
    /// and exit.
    #[arg(long)]
    uninstall: bool,
    /// Code a few pictures with the system's video encoder, say how it
    /// went, and exit.
    #[arg(long)]
    check_video: bool,
    /// Work the system's video encoders the ways this program does, one
    /// step at a time, each said before it is taken, and exit: the last
    /// line written names a step that stopped the program.
    #[arg(long)]
    stress_video: bool,
    #[command(flatten)]
    video: VideoArgs,
}

pub fn run(args: Args) -> Result<()> {
    if args.video.list_if_asked() {
        return Ok(());
    }
    if args.check_video {
        return check::video();
    }
    if args.stress_video {
        return check::stress::video();
    }
    if args.allow_network {
        if firewall::allow()? {
            println!("allowed on private and public networks");
        } else {
            println!("allowed on private networks");
        }
        fast_lane();
        return Ok(());
    }
    if args.install_driver {
        // The same permission lets devices through the firewall.
        if let Err(e) = firewall::allow() {
            crate::admin_log::say(&e.to_string());
        }
        fast_lane();
        let dir =
            driver::bundled().ok_or("the virtual display driver does not come with this copy")?;
        if driver::install(&dir)? {
            // As Windows' installers say a restart is needed.
            crate::admin_log::say("installed; Windows asks to restart");
            std::process::exit(3010);
        }
        println!("installed");
        return Ok(());
    }
    if args.uninstall {
        if uninstall::run()? {
            crate::admin_log::say("removed; Windows finishes after a restart");
            std::process::exit(3010);
        }
        return Ok(());
    }
    if args.can_extend {
        println!("{}", if extend::available() { "yes" } else { "no" });
        return Ok(());
    }
    let mut monitors = capture::monitors()?;
    if args.list_monitors {
        let shown: Vec<Shown> = monitors.into_iter().map(|(_, s)| s).collect();
        monitors::list(&shown);
        return Ok(());
    }
    vitral_sender::screen::reserve_system_headroom();
    if args.extend {
        let before: Vec<Shown> = monitors.into_iter().map(|(_, s)| s).collect();
        let shared = share(&args, Target::Extend(before));
        extend::remove();
        return shared;
    }
    if args.monitor >= monitors.len() {
        return Err(format!(
            "there is no monitor {} (this computer has {}); see --list-monitors",
            args.monitor,
            monitors.len()
        )
        .into());
    }
    let (_, shown) = monitors.swap_remove(args.monitor);
    share(&args, Target::Monitor(shown))
}

/// How long a device that connects may take to say its screen's size.
const SIZE_WAIT: Duration = Duration::from_millis(500);

/// What is shown: a monitor that exists, or a virtual one that extends the
/// desktop, made while the links open (devices can be paired meanwhile)
/// with what were the monitors until then.
enum Target {
    Monitor(Shown),
    Extend(Vec<Shown>),
}

/// The monitor shown to the first device: one that exists, or a virtual
/// one being added by a thread of its own.
enum FirstMonitor {
    Existing(Shown),
    Adding(thread::JoinHandle<std::result::Result<Shown, String>>),
}

/// Shows `target`: a monitor that exists to every receiver that connects;
/// with a virtual one, every device gets a monitor of its own, the first
/// made at the start, the others as their devices first connect (the
/// monitor of a device that left, if any), and a device that comes back
/// gets the same one unless it went to another meanwhile.
fn share(args: &Args, target: Target) -> Result<()> {
    // The virtual monitor is made while the encoders are looked for and the
    // links open, which the QR code waits for: neither waits for the other.
    let first_monitor = match target {
        Target::Monitor(shown) => FirstMonitor::Existing(shown),
        Target::Extend(before) => FirstMonitor::Adding(
            thread::Builder::new()
                .name("extend".into())
                .spawn(move || extend::add(&before).map_err(|e| e.to_string()))?,
        ),
    };
    let latest_list: LatestList = Arc::default();
    let waker = Arc::clone(&latest_list);
    let encoders = Encoders::look(&args.video, PROGRAM)?;
    let link = LinkArgs {
        video_found: Some(Arc::clone(&encoders.found)),
        // Windows takes fingers as a touch screen.
        touch: crate::fingers::Screen::available(),
        // A pen with its pressure, where Windows makes one for this program.
        pen: crate::pen::available(),
        text: true, // Typed text is typed as it is.
        // Where the text cursor is, as Windows says it.
        caret: cfg!(windows),
        // What a device shows is compared with the screen recorded.
        checks: true,
        // Devices may bring this desktop's windows to their screens.
        windows: crate::bring::start(PROGRAM),
        ..args.link.clone()
    };
    let wake_all = move || {
        if let Ok(all) = waker.lock() {
            for latest in all.iter() {
                latest.wake();
            }
        }
    };
    let links = Links::open(PROGRAM, &link, Arc::new(wake_all))?;
    let (shown, extended) = match first_monitor {
        FirstMonitor::Existing(shown) => (shown, false),
        FirstMonitor::Adding(adding) => {
            match adding.join().unwrap_or_else(|_| Err("it stopped".into())) {
                Ok(shown) => {
                    say!("a new monitor extends the desktop");
                    (shown, true)
                }
                // Devices get the main monitor rather than nothing.
                Err(e) => {
                    say!("cannot extend the desktop, so it is mirrored: {e}");
                    (monitors::primary()?, false)
                }
            }
        }
    };
    let switches = vitral_sender::screen::Switches::read(PROGRAM, true);
    let serving = Serving {
        program: PROGRAM,
        // Desktop duplication leaves the cursor out; it goes apart.
        sends_cursor: true,
        max_in_flight: args.link.max_in_flight,
        stats: args.link.stats,
        once: args.link.once,
        video: VideoSettings {
            acceleration: encoders.acceleration(PROGRAM),
            fps: args.fps,
            steady: switches.steady,
        },
        window_aware: switches.window_aware, // Listed in stacking order (`capture::window_list`).
    };
    let (gone, left) = mpsc::channel();
    let first = start_screen(&shown, args, serving, &latest_list, &gone)?;
    if extended {
        say!(
            "showing {} ({}x{}) to the first device that connects; \
             each other device gets a monitor of its own",
            describe(&shown),
            shown.width,
            shown.height
        );
    } else {
        say!(
            "showing {} ({}x{}) to every device that connects",
            describe(&shown),
            shown.width,
            shown.height
        );
    }
    // With a virtual monitor, the first screen until a device takes it;
    // then the screens by device. The monitors that exist that devices
    // mirror, by monitor ([`monitors::key`]): the one shown, where the
    // desktop is not extended; else the primary, or the one the
    // application chose for the device (`choices`).
    let mut mirrors: HashMap<String, Running> = HashMap::new();
    let (mut spare, default) = if extended {
        (Some(first), None)
    } else {
        mirrors.insert(monitors::key(&shown), first);
        (None, Some(shown.clone()))
    };
    let mut added: HashMap<String, Running> = HashMap::new();
    // The displays of devices' other screens, by device and place.
    let mut extra: Extra<Running> = Extra::default();
    let mut choices = Choices::new(extended);
    let mut last_reap = Instant::now();
    loop {
        // Receivers arrive through the links, which wake the screens; this
        // loop polls every 15 ms (about 66 wakeups a second, also while
        // idle) so that it hands them over within a frame.
        thread::sleep(Duration::from_millis(15));
        if last_reap.elapsed() >= Duration::from_millis(500) {
            last_reap = Instant::now();
            teardown::reap_idle(&mut added, &mut extra, last_reap);
        }
        while left.try_recv().is_ok() {
            links.want_next()?;
        }
        // The application says which devices mirror, and which monitor,
        // and which extend: one that changes is let go of where it is, and
        // comes back to the other.
        for command in vitral_sender::commands() {
            match command::parse(&command) {
                Some(Command::Mode {
                    device,
                    mirror,
                    monitor,
                }) => {
                    if choices.set(&device, mirror, monitor) {
                        spare
                            .iter()
                            .chain(mirrors.values())
                            .chain(added.values())
                            .chain(extra.iter().map(|(_, r)| r))
                            .for_each(|r| r.latest.let_go(&device));
                        if mirror {
                            teardown::forget_and_remove(&device, &mut added, &mut extra);
                        }
                        say_shows(&device, &choices.shows(&device));
                    } else if !mirror && !extended {
                        say!("device {device} goes on mirroring: no monitor is added");
                    }
                }
                Some(Command::Scale { device, percent }) => {
                    crate::bring::desk().inspect(|d| d.chose_scale(&device, percent));
                    if let Some(running) = added.get_mut(&device) {
                        running.rescale(Some(percent));
                    }
                }
                Some(Command::Primary { device, on }) => {
                    let display = added.get(&device).map(|r| r.place.name());
                    crate::primary::set(&device, on, display);
                    // Every monitor may move: each is read again.
                    spare
                        .iter()
                        .chain(mirrors.values())
                        .chain(added.values())
                        .chain(extra.iter().map(|(_, r)| r))
                        .for_each(|r| r.latest.settle());
                }
                Some(Command::Smooth { device, on }) => {
                    crate::refresh::choose(&device, on);
                    if let Some(running) = added.get_mut(&device) {
                        running.suit();
                    }
                }
                Some(Command::Sound { device, on }) => vitral_sender::sound::switch(&device, on),
                Some(Command::SoundHere { device }) => links.play_sound_on(&device),
                Some(Command::Forget { device }) => {
                    links.enable(&device);
                    let screens = spare
                        .iter()
                        .chain(mirrors.values())
                        .chain(added.values())
                        .chain(extra.iter().map(|(_, r)| r))
                        .map(|r| &r.latest);
                    vitral_sender::screen::forget(PROGRAM, &links, &device, screens);
                    teardown::forget_and_remove(&device, &mut added, &mut extra);
                }
                Some(Command::Off { device }) => {
                    links.disable(&device);
                    for latest in mirrors.values().map(|r| &r.latest) {
                        latest.let_go(&device);
                    }
                    let removed = teardown::forget_and_remove(&device, &mut added, &mut extra);
                    say!(
                        "device {device} turned off{}",
                        if removed {
                            " and its virtual display was removed"
                        } else {
                            ""
                        }
                    );
                }
                Some(Command::Unplug { device }) => {
                    if teardown::forget_and_remove(&device, &mut added, &mut extra) {
                        say!("removed virtual display of device {device}");
                    }
                }
                Some(Command::On { device }) => {
                    links.enable(&device);
                    say!("device {device} enabled again");
                }
                Some(Command::Seen) => vitral_sender::screen::mark_seen(),
                Some(Command::Cursor { device, percent }) => {
                    vitral_sender::screen::set_cursor_size(&device, percent);
                    match added.get(&device) {
                        Some(running) => running.latest.wake(),
                        None => mirrors.values().for_each(|r| r.latest.wake()),
                    }
                }
                None => {}
            }
        }
        while let Some(mut receiver) = links.try_next()? {
            // Its display is landscape, however the device is held.
            let size = match receiver.wait_for_screen_size(SIZE_WAIT) {
                Ok(size) => size.map(landscape),
                // It left already.
                Err(_) => {
                    links.want_next()?;
                    continue;
                }
            };
            // A device that mirrors gets the screen of its monitor, shared.
            if let Shows::Mirror(monitor) = choices.shows(&receiver.device) {
                let start = |new: &Shown| start_screen(new, args, serving, &latest_list, &gone);
                let chosen = monitors::mirrored(PROGRAM, monitor.as_deref(), default.as_ref());
                match chosen.and_then(|shown| mirror_screen(&mut mirrors, &shown, start)) {
                    Ok(running) => running.take(receiver, size, false),
                    Err(e) => {
                        say!("{}: cannot mirror: {e}", receiver.name);
                        links.want_next()?;
                    }
                }
                continue;
            }
            // A device that extends the desktop with several screens gets a
            // display for each ([`parts`]).
            let mut all = receiver.split()?.into_iter();
            receiver = all.next().ok_or("no main screen")?;
            let rest: Vec<_> = all.collect();
            let start = |new: &Shown| start_screen(new, args, serving, &latest_list, &gone);
            let mut used: Vec<String> = spare
                .iter()
                .chain(added.values())
                .map(|r| r.shown.model.clone())
                .collect();
            used.extend(extra.iter().map(|(_, r)| r.shown.model.clone()));
            if let Some(running) = added.get_mut(&receiver.device) {
                running.take(receiver, size, true);
                parts::hand_out(rest, running, &mut extra, &mut used, start);
                continue;
            }
            let running = match screen_for(&receiver.device, size, &mut spare, &mut added, start) {
                Ok(running) => running,
                Err(e) => {
                    say!("{}: no monitor of its own: {e}", receiver.name);
                    links.want_next()?;
                    continue;
                }
            };
            crate::remembered::assign(&receiver.device, &running.shown.model);
            let device = receiver.device.clone();
            let main = added.entry(device.clone()).or_insert(running);
            main.take(receiver, size, true);
            teardown::restore_when_ready(&device, 0, &main.place);
            used.push(main.shown.model.clone());
            parts::hand_out(rest, main, &mut extra, &mut used, start);
        }
        // A screen ends when a receiver leaves with --once, or on an error.
        let mut screens = spare.iter().chain(mirrors.values()).chain(added.values());
        let ended = screens.any(|r| r.thread.is_finished());
        if ended || extra.iter().any(|(_, r)| r.thread.is_finished()) {
            let all = spare.into_iter().chain(mirrors.into_values());
            let all = all.chain(added.into_values());
            return finish(all.chain(extra.into_values()));
        }
    }
}

/// Says what `device` shows from now on.
fn say_shows(device: &str, shows: &Shows) {
    match shows {
        Shows::Own => say!("device {device} extends the desktop from now on"),
        Shows::Mirror(None) => {
            say!("device {device} mirrors the desktop from now on")
        }
        Shows::Mirror(Some(monitor)) => {
            say!("device {device} mirrors {monitor} from now on")
        }
    }
}

/// The outcome of the first screen that ended.
fn finish(screens: impl Iterator<Item = Running>) -> Result<()> {
    for running in screens {
        if running.thread.is_finished() {
            return running.thread.join().map_err(|_| "a screen stopped")?;
        }
    }
    Ok(())
}

/// Asks, in the same step as the firewall's rules, for the Wi-Fi's fast
/// lane ([`crate::qos`]); the sender works as before without it.
fn fast_lane() {
    match crate::qos::mark() {
        Ok(()) => println!("links marked for the Wi-Fi's fast lane"),
        Err(e) => crate::admin_log::say(&e),
    }
}
