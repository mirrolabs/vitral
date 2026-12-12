// SPDX-License-Identifier: AGPL-3.0-only
//! A device's monitors: how many, how large, scaled and placed.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use vitral_sender::bring::{Desk, Monitored};
use vitral_sender::command::{self, monitor_line, Monitor};
use vitral_sender::device_mode::Shows;
use vitral_sender::gnome;
use vitral_sender::layout::landscape;
use vitral_sender::{ConnectedReceiver, Result};

use super::desktop::Desktop;
use super::{Args, DEFAULT_SIZE, SIZE_WAIT};

/// A device's receiver, split in one part for each screen it announced
/// ([`vitral_sender::split`]), unless `--width` and `--height` size the one
/// monitor it gets.
pub(super) fn by_screen(
    args: &Args,
    mut receiver: ConnectedReceiver,
) -> Result<Vec<ConnectedReceiver>> {
    if args.width.is_some() {
        return Ok(vec![receiver]);
    }
    receiver.wait_for_screen_size(SIZE_WAIT)?;
    receiver.split()
}

/// The size of the monitor to add for a device: `--width` and `--height`,
/// or the device's screen made landscape ([`landscape`]), or
/// [`DEFAULT_SIZE`].
pub(super) fn monitor_size(args: &Args, receiver: &mut ConnectedReceiver) -> Result<(u32, u32)> {
    if let (Some(width), Some(height)) = (args.width, args.height) {
        return Ok((width, height));
    }
    Ok(receiver
        .wait_for_screen_size(SIZE_WAIT)?
        .map(landscape)
        .unwrap_or(DEFAULT_SIZE))
}

/// Settle wait before returning windows ejected by Mutter during a live rescale.
const SCALE_RESTORE_DELAY: Duration = Duration::from_millis(300);

/// Applies a device's requested scale (`None` = auto default for its name),
/// remembering and restoring any windows ejected by Mutter during rescale.
pub(super) fn apply_scale(
    desktop: &Desktop,
    device: &str,
    percent: Option<u32>,
    device_name: Option<&str>,
    target: Option<(String, Monitored)>,
    desk: Option<&Desk>,
) {
    let wanted = percent
        .or_else(|| device_name.and_then(command::default_scale))
        .unwrap_or(100);
    let applied = target.and_then(|(name, monitor)| {
        if let Some(d) = desk {
            d.remember_monitor(device, 0, Some(&name));
        }
        let applied = scale(desktop, &name, wanted);
        if let Some(d) = desk {
            if applied.is_some() {
                d.restore_after(device, 0, monitor, SCALE_RESTORE_DELAY);
            } else {
                d.forget_device(device);
            }
        }
        applied
    });
    let reported = percent.map(|p| applied.unwrap_or(p));
    if let Some(d) = desk {
        d.chose_scale(device, reported);
    }
}

/// Scales the monitor `name` added for a device to `percent`, returning the
/// percentage actually applied. On Sway, Hyprland and KDE Plasma the requested
/// percentage is applied directly; on GNOME, temporary `ApplyMonitorsConfig`
/// applies the exact percentage if Mutter supports it (e.g. `125`–`200 %` with
/// fractional scaling enabled) or snaps to the nearest supported integer scale
/// (`100 %` / `200 %`).
pub(super) fn scale(desktop: &Desktop, name: &str, percent: u32) -> Option<u32> {
    match desktop {
        Desktop::Wlr(_) | Desktop::Kde => {
            let done = match desktop {
                Desktop::Wlr(compositor) => compositor.scale(name, percent),
                _ => crate::kde::scale(name, percent),
            };
            match done {
                Ok(()) => {
                    say!("{name} is scaled to {percent} %");
                    Some(percent)
                }
                Err(e) => {
                    say!("{name} was not scaled to {percent} %: {e}");
                    None
                }
            }
        }
        Desktop::Gnome => match gnome::set_scale(name, percent) {
            Ok(applied) if applied == percent => {
                say!("{name} is scaled to {applied} %");
                Some(applied)
            }
            Ok(applied) => {
                say!(
                    "{name} is scaled to {applied} % \
                     (GNOME has no {percent} % without fractional scaling)"
                );
                Some(applied)
            }
            Err(e) => {
                say!("{name} was not scaled to {percent} %: {e}");
                None
            }
        },
    }
}

/// Says how to arrange a monitor GNOME put where it moves the user's screen,
/// re-applies any saved device scale, records its connector for windows on it,
/// and wakes `desk` so any remembered windows restore immediately.
pub(super) fn report_placement(
    before: &gnome::Desktop,
    connector: Arc<OnceLock<String>>,
    desk: Option<Arc<Desk>>,
    saved_scale: Option<u32>,
) {
    // The monitor appears once the recording starts.
    let Ok(Some(added)) = gnome::added_monitor(before, Duration::from_secs(15)) else {
        return;
    };
    let _ = connector.set(added.connector.clone());
    if let Some(percent) = saved_scale {
        let _ = scale(&Desktop::Gnome, &added.connector, percent);
    }
    if let Some(desk) = desk {
        desk.ask();
    }
    if added.misplaced {
        say!(
            "GNOME put the new monitor ({}) left of or above yours, or made it \
             primary, which moves your own screen. Arrange it once in Settings, Displays: \
             drag it to the right of yours and keep yours primary. GNOME remembers it for \
             the next time.",
            added.connector
        );
    }
}

/// Writes the desktop's monitors, one a line
/// ([`vitral_sender::command::monitor_line`]): those of `desktop`.
pub(super) fn list(desktop: &Desktop) -> Result<()> {
    let monitors = match desktop {
        Desktop::Wlr(compositor) => compositor
            .outputs()?
            .into_iter()
            .map(|o| Monitor {
                id: o.name,
                width: o.width.max(0) as u32,
                height: o.height.max(0) as u32,
                x: o.x as i32,
                y: o.y as i32,
                primary: o.focused,
                model: String::new(),
            })
            .collect(),
        Desktop::Kde => crate::kde::monitors()?,
        Desktop::Gnome => gnome::monitors()?,
    };
    for (number, monitor) in monitors.iter().enumerate() {
        println!("{}", monitor_line(number, monitor));
    }
    Ok(())
}

/// Says what `device` shows from now on.
pub(super) fn say_shows(device: &str, shows: &Shows) {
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
