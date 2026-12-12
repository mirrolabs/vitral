// SPDX-License-Identifier: AGPL-3.0-only
//! Hands each receiver that arrives to a screen ([`vitral_sender::screen`]).
//!
//! Without `--mirror`, every device gets a monitor of its own, added for it
//! when it first connects and sized to its screen, landscape however the
//! device is held ([`vitral_sender::layout::landscape`]), unless `--width` and
//! `--height` say otherwise; a device that comes back gets the same one. A
//! device with several screens (spec section 5.19) gets a monitor for each,
//! right of the one of its main screen ([`vitral_sender::split`]).
//! With `--mirror`, every device shows the same monitor at once. Either way
//! Vitral's application may have a device mirror a monitor of its choice
//! instead (`mode DEVICE mirror MONITOR`), one command serves every device,
//! and a second tab or window of a device takes its screen back from the
//! first.

use std::collections::HashMap;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use clap::Parser;
use vitral_sender::device_mode::{Choices, Shows};
use vitral_sender::gnome::Source;
use vitral_sender::screen::Serving;
use vitral_sender::split::Extra;
use vitral_sender::video::{VideoArgs, VideoSettings};
use vitral_sender::{LinkArgs, Links, Result};

use crate::wlr::{self, Compositor};
use vitral_sender::command::{self, Command};

mod desktop;
mod monitors;
mod primary;
mod running;

use desktop::Desktop;

use monitors::{by_screen, monitor_size, scale};
use running::{
    finish, mirror_screen, reap_dead, reap_idle, remove_device, start_screen, windows_desk,
    Running, Wakers,
};
use vitral_sender::layout::landscape;

use crate::PROGRAM;

/// Size of a monitor added for a device that does not say its screen size.
const DEFAULT_SIZE: (u32, u32) = (1920, 1080);
/// How long a new device has to say its screen size.
const SIZE_WAIT: Duration = Duration::from_secs(1);

#[derive(Parser, Debug)]
#[command(
    version,
    about = "Turn Vitral receivers into monitors of this Linux desktop (GNOME, KDE Plasma, Sway, \
             Hyprland), \
             or mirrors of it (labwc and other wlroots compositors)"
)]
pub struct Args {
    #[command(flatten)]
    link: LinkArgs,
    /// Width of the monitors added for devices, in pixels. By default each
    /// device gets the size of its own screen.
    #[arg(long, requires = "height")]
    width: Option<u32>,
    /// Height of the monitors added for devices, in pixels.
    #[arg(long, requires = "width")]
    height: Option<u32>,
    /// Refresh rate of the added monitors, in pictures per second. A higher
    /// rate shortens the wait for the next picture, for more work when the
    /// screen changes.
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..=240))]
    refresh: u32,
    /// Show an existing monitor on every device instead of adding one per
    /// device: the primary monitor, or the one on `--connector`.
    #[arg(long, conflicts_with_all = ["width", "height"])]
    mirror: bool,
    /// Connector of the monitor to mirror, such as eDP-1 or HDMI-1.
    #[arg(long, requires = "mirror")]
    connector: Option<String>,
    /// List the monitors of this desktop, which a device may mirror, and
    /// exit.
    #[arg(long)]
    list_monitors: bool,
    #[command(flatten)]
    video: VideoArgs,
    /// Install Vitral's GNOME Shell extension for this user and exit. It
    /// tells this program where GNOME's windows are, so that a device
    /// copies a moved window instead of receiving it again; read-only, it
    /// runs once you log out and back in.
    #[arg(long)]
    install_gnome_extension: bool,
    /// Install or update Vitral's GNOME Shell extension where the copy
    /// installed is missing or older, and exit, saying in one line what was
    /// done and whether GNOME runs it. A copy written is enabled unless the
    /// user turned it, or every extension, off, or GNOME Shell is a version
    /// it does not list. Vitral's application runs this on GNOME.
    #[arg(long, conflicts_with = "install_gnome_extension")]
    update_gnome_extension: bool,
}

pub fn run(args: Args) -> Result<()> {
    if args.video.list_if_asked() {
        return Ok(());
    }
    if args.install_gnome_extension {
        return crate::extension::install();
    }
    if args.update_gnome_extension {
        return crate::extension::update();
    }
    let desktop = Desktop::detect();
    if args.list_monitors {
        return monitors::list(&desktop);
    }
    vitral_sender::screen::reserve_system_headroom();
    // labwc without keys for its actions, and other wlroots compositors,
    // add no monitor for this program: every device mirrors one of theirs.
    let mirror_only = !desktop.adds_monitors();
    match desktop.compositor() {
        Some(compositor) if mirror_only => {
            say!(
                "{} adds no monitors for other programs: every device mirrors one \
                 of its monitors",
                compositor.name()
            );
            if args.width.is_some() {
                say!("--width and --height are left out: no monitor is added");
            }
            if matches!(compositor, Compositor::Labwc(None)) {
                say!(
                    "for a device to extend labwc's desktop, bind its \
                     VirtualOutputAdd and VirtualOutputRemove actions to keys \
                     (docs/raspberry-pi-sender.md)"
                );
            }
        }
        Some(compositor) => {
            let how = match compositor {
                Compositor::Labwc(_) => ", one at a time, through the keys bound to its actions",
                _ => "",
            };
            say!("adding monitors to {}{how}", compositor.name());
            wlr::clean_up(compositor);
        }
        None if matches!(desktop, Desktop::Kde) => {
            say!("adding monitors to KDE Plasma");
            crate::kde::prepare();
        }
        // GNOME: its Shell extension is to answer this program.
        None => crate::extension::allow(),
    }
    let wakers = Arc::new(Wakers::default());
    let waker = Arc::clone(&wakers);
    let (acceleration, codecs) = args.video.choose(PROGRAM);
    // Devices may bring the desktop's windows to their screens, where it
    // lists them (docs/bring-windows.md).
    let windows = windows_desk(&desktop);
    let link = LinkArgs {
        video: vitral_sender::video::link_caps(codecs),
        touch: desktop.touch(),
        finger_scroll: desktop.finger_scroll(),
        // What a device shows is compared with the screen recorded.
        checks: true,
        windows: windows.clone(),
        ..args.link.clone()
    };
    // The links first: a sender that cannot listen adds no monitor.
    let links = Links::open(PROGRAM, &link, Arc::new(move || waker.wake()))?;
    let switches = vitral_sender::screen::Switches::read(PROGRAM, desktop.window_aware());
    let serving = Serving {
        program: PROGRAM,
        sends_cursor: desktop.sends_cursor(),
        max_in_flight: args.link.max_in_flight,
        stats: args.link.stats,
        once: args.link.once,
        video: VideoSettings {
            acceleration,
            fps: args.refresh,
            steady: switches.steady,
        },
        // The windows decide where the video shows on GNOME, whose extension
        // lists them in stacking order with each picture; not KWin's script,
        // nor wlroots compositors ([`Desktop::window_aware`]).
        window_aware: switches.window_aware,
    };
    let (gone, left) = mpsc::channel();
    let start = |source: &Source, size, saved_scale| {
        start_screen(
            &desktop,
            source,
            size,
            &args,
            &wakers,
            &gone,
            serving,
            windows.as_ref(),
            saved_scale,
        )
    };
    // The monitors that exist that devices mirror, by connector: with
    // --mirror, the one mirrored to all (`None` for the primary), started
    // at once; and those the application chose for devices (`choices`).
    let global = args.mirror || mirror_only;
    let default = args.connector.clone().filter(|_| global);
    let mut mirrors: HashMap<Option<String>, Running> = HashMap::new();
    if global {
        say!("mirroring a monitor to every device that connects");
        let running = start(&Source::Mirror(default.clone()), None, None)?;
        mirrors.insert(default.clone(), running);
    }
    // Monitors added for devices, by device; how each device shows the
    // desktop, by the application's word.
    let mut added: HashMap<String, Running> = HashMap::new();
    // The monitors of devices' other screens, by device and place.
    let mut extra: Extra<Running> = Extra::default();
    let mut choices = Choices::new(!global);
    // The names of the devices monitors were added for, and any chosen scale.
    let mut shown_on: HashMap<String, String> = HashMap::new();
    let mut chosen_scales: HashMap<String, Option<u32>> = HashMap::new();
    let mut last_reap = Instant::now();
    loop {
        wakers.wait(Duration::from_millis(100));
        reap_dead(
            &desktop,
            &mut mirrors,
            &mut added,
            &mut extra,
            &wakers,
            windows.as_deref(),
        );
        if last_reap.elapsed() >= Duration::from_millis(500) {
            last_reap = Instant::now();
            reap_idle(
                &desktop,
                &mut added,
                &mut extra,
                last_reap,
                windows.as_deref(),
            );
        }
        // A sender that connects to its receiver looks for it again once
        // it left; one that serves browsers keeps accepting them anyway.
        while left.try_recv().is_ok() {
            links.want_next()?;
        }
        // A device that changes how it shows the desktop is let go of where
        // it is, and comes back to the other.
        for command in vitral_sender::commands() {
            match command::parse(&command) {
                Some(Command::Mode {
                    device,
                    mirror,
                    monitor,
                }) => {
                    if choices.set(&device, mirror, monitor) {
                        mirrors
                            .values()
                            .chain(added.values())
                            .chain(extra.iter().map(|(_, r)| r))
                            .for_each(|r| r.latest.let_go(&device));
                        if mirror {
                            remove_device(
                                &desktop,
                                &device,
                                &mut added,
                                &mut extra,
                                windows.as_deref(),
                                true,
                            );
                        }
                        monitors::say_shows(&device, &choices.shows(&device));
                    } else if global && !mirror {
                        say!("device {device} goes on mirroring: no monitor is added here");
                    }
                }
                Some(Command::Scale { device, percent }) => {
                    chosen_scales.insert(device.clone(), percent);
                    let target = added
                        .get(&device)
                        .and_then(|r| r.monitor_name().map(|n| (n, Arc::clone(&r.monitor))));
                    monitors::apply_scale(
                        &desktop,
                        &device,
                        percent,
                        shown_on.get(&device).map(String::as_str),
                        target,
                        windows.as_deref(),
                    );
                }
                Some(Command::Seen) => vitral_sender::screen::mark_seen(),
                Some(Command::Cursor { device, percent }) => {
                    vitral_sender::screen::set_cursor_size(&device, percent);
                    wakers.wake();
                }
                Some(Command::Sound { device, on }) => vitral_sender::sound::switch(&device, on),
                Some(Command::SoundHere { device }) => links.play_sound_on(&device),
                Some(Command::Forget { device }) => {
                    links.enable(&device);
                    chosen_scales.remove(&device);
                    let screens = mirrors
                        .values()
                        .chain(added.values())
                        .chain(extra.iter().map(|(_, r)| r))
                        .map(|r| &r.latest);
                    vitral_sender::screen::forget(PROGRAM, &links, &device, screens);
                    remove_device(
                        &desktop,
                        &device,
                        &mut added,
                        &mut extra,
                        windows.as_deref(),
                        true,
                    );
                }
                Some(Command::Off { device }) => {
                    links.disable(&device);
                    for latest in mirrors.values().map(|r| &r.latest) {
                        latest.let_go(&device);
                    }
                    let removed = remove_device(
                        &desktop,
                        &device,
                        &mut added,
                        &mut extra,
                        windows.as_deref(),
                        true,
                    );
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
                    if remove_device(
                        &desktop,
                        &device,
                        &mut added,
                        &mut extra,
                        windows.as_deref(),
                        true,
                    ) {
                        say!("removed virtual display of device {device}");
                    }
                }
                Some(Command::On { device }) => {
                    links.enable(&device);
                    say!("device {device} enabled again");
                }
                // The monitors it adds keep the rate their desktop gives
                // them; only Windows' are set per device (docs/windows.md).
                Some(Command::Smooth { .. }) => {}
                Some(Command::Primary { device, on }) => {
                    let target = added
                        .get(&device)
                        .and_then(|r| r.monitor_name().map(|n| (n, Arc::clone(&r.monitor))));
                    primary::set(&desktop, &device, on, target, windows.as_deref());
                }
                None => {}
            }
        }
        while let Some(arrived) = links.try_next()? {
            let device = arrived.device.clone();
            // labwc takes one added monitor at a time: other devices mirror.
            let one_monitor = desktop.adds_one_monitor();
            let one_taken = one_monitor && !added.is_empty() && !added.contains_key(&device);
            let shows = choices.shows(&device);
            let mut shares = one_taken || shows != Shows::Own;
            if one_taken && shows == Shows::Own {
                say!(
                    "labwc takes one added monitor at a time: {} mirrors",
                    arrived.name
                );
            }
            // A device that extends the desktop with several screens gets a
            // monitor for each: its main one's first, then the others.
            let parts = match !shares {
                true => match by_screen(&args, arrived) {
                    Ok(parts) => parts,
                    Err(e) => {
                        say!("a device left as it connected: {e}");
                        links.want_next()?;
                        continue;
                    }
                },
                false => vec![arrived],
            };
            let mut parts = parts.into_iter();
            let Some(mut receiver) = parts.next() else {
                continue;
            };
            if !shares && !added.contains_key(&device) {
                let size = monitor_size(&args, &mut receiver)?;
                let arrange = desktop.arrange();
                say!(
                    "adding a {}x{} monitor for {}; {arrange}",
                    size.0,
                    size.1,
                    receiver.name
                );
                let saved_scale = chosen_scales.get(&device).map(|p| {
                    p.or_else(|| command::default_scale(&receiver.name))
                        .unwrap_or(100)
                });
                match start(&Source::Virtual, Some(size), saved_scale) {
                    Ok(running) => {
                        // Scaled for its kind of device, where this program may.
                        shown_on.insert(device.clone(), receiver.name.clone());
                        if let (Some(name), Some(percent)) = (
                            &running.output,
                            saved_scale.or_else(|| command::default_scale(&receiver.name)),
                        ) {
                            scale(&desktop, name, percent);
                        }
                        if let Some(desk) = &windows {
                            desk.restore_when_ready(&device, 0, Arc::clone(&running.monitor));
                        }
                        added.insert(device.clone(), running);
                    }
                    // labwc's keys may be bound to something else than the
                    // user's configuration said: the device mirrors.
                    Err(e) if one_monitor => {
                        say!("no monitor was added ({e}): {} mirrors", receiver.name);
                        shares = true;
                    }
                    Err(e) => return Err(e),
                }
            }
            let target = match shows {
                _ if !shares => added.get_mut(&device).ok_or("no monitor for the device")?,
                Shows::Mirror(Some(connector)) => {
                    mirror_screen(&mut mirrors, Some(connector), &default, start)?
                }
                _ => mirror_screen(&mut mirrors, default.clone(), &default, start)?,
            };
            receiver.extends = !shares;
            let _ = target.arrivals.send(receiver);
            target.latest.wake();
            // labwc adds no second monitor, and a device that mirrors shows
            // one screen: its other screens stay dark.
            if shares || one_monitor {
                if parts.len() > 0 {
                    say!("device {device} shows one screen here");
                }
                continue;
            }
            // Each of the others right of the one before, on Sway and
            // Hyprland; GNOME lets only its settings move monitors.
            let mut left = target.output.clone();
            for part in parts {
                let size = part.screen_size.map(landscape).unwrap_or(DEFAULT_SIZE);
                let (name, place) = (part.name.clone(), part.place());
                let running = extra.screen_for(&part.device, place, || {
                    say!(
                        "adding a {}x{} monitor for {name}, its screen {}; \
                         right of its first",
                        size.0,
                        size.1,
                        place + 1
                    );
                    let running = start(&Source::Virtual, Some(size), None)?;
                    if let Some(desk) = &windows {
                        desk.restore_when_ready(&part.device, place, Arc::clone(&running.monitor));
                    }
                    Ok(running)
                })?;
                if let (Some(compositor), Some(of), Some(name)) =
                    (desktop.compositor(), &left, &running.output)
                {
                    if let Err(e) = compositor.place_right_of(name, of) {
                        say!("{name} stays where it is: {e}");
                    }
                }
                left = running.output.clone();
                let _ = running.arrivals.send(part);
                running.latest.wake();
            }
        }
        // Reap any screen whose capture session closed before checking for fatal exits.
        reap_dead(
            &desktop,
            &mut mirrors,
            &mut added,
            &mut extra,
            &wakers,
            windows.as_deref(),
        );
        // A screen ends when a receiver leaves with --once, or on an error.
        let mut screens = mirrors.values().chain(added.values());
        let ended = screens.any(|running| running.thread.is_finished());
        if ended || extra.iter().any(|(_, r)| r.thread.is_finished()) {
            let all = mirrors.into_values().chain(added.into_values());
            return finish(all.chain(extra.into_values()));
        }
    }
}
