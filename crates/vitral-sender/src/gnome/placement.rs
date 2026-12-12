// SPDX-License-Identifier: AGPL-3.0-only
//! Checks where GNOME put a monitor added for a receiver, through
//! `org.gnome.Mutter.DisplayConfig`. GNOME lets only its own settings
//! rearrange monitors (`ApplyMonitorsConfig` answers "access denied" to
//! other programs), so a monitor placed where it moves the user's own screen,
//! left of it or made primary, is reported, for the user to arrange once in
//! Settings; GNOME then remembers that arrangement ([`crate::layout`]).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use super::preserve::{
    choose_scale, plan_primary, plan_restore, plan_scale, PlannedMonitor, SavedMonitor,
};
use super::{LogicalMonitor, State};
use crate::layout::{self, Screen};
use crate::Result;

/// The `layout-mode` property: monitors laid out in logical pixels.
const LOGICAL_LAYOUT: u32 = 1;

/// The desktop's monitors and their scale, rotation, mode/refresh and primary
/// state, noted before a virtual monitor is added so clobbered settings can be
/// restored without overwriting later user layout edits.
pub struct Desktop {
    connectors: HashSet<String>,
    primary: Option<String>,
    saved: Vec<SavedMonitor>,
}

fn display_config(connection: &Connection) -> Result<Proxy<'_>> {
    Ok(Proxy::new(
        connection,
        "org.gnome.Mutter.DisplayConfig",
        "/org/gnome/Mutter/DisplayConfig",
        "org.gnome.Mutter.DisplayConfig",
    )?)
}

/// The desktop as it is now.
pub fn desktop() -> Result<Desktop> {
    let connection = Connection::session()?;
    let state: State = display_config(&connection)?.call("GetCurrentState", &())?;
    Ok(Desktop {
        connectors: connectors(&state.2).collect(),
        primary: state
            .2
            .iter()
            .find(|l| l.4)
            .and_then(|l| l.5.first())
            .map(|m| m.0.clone()),
        saved: saved_monitors(&state),
    })
}

fn connectors(logical: &[LogicalMonitor]) -> impl Iterator<Item = String> + '_ {
    logical.iter().flat_map(|l| l.5.iter().map(|m| m.0.clone()))
}

/// A monitor added for a receiver, as GNOME placed it.
pub struct AddedMonitor {
    pub connector: String,
    /// True when it moved the user's own screen: placed left of or above
    /// it, or made primary.
    pub misplaced: bool,
}

/// Waits up to `wait` for a monitor that `before` did not have. `None` if
/// none appeared.
pub fn added_monitor(before: &Desktop, wait: Duration) -> Result<Option<AddedMonitor>> {
    let connection = Connection::session()?;
    let config = display_config(&connection)?;
    let deadline = Instant::now() + wait;
    loop {
        let state: State = config.call("GetCurrentState", &())?;
        let added = connectors(&state.2).find(|c| !before.connectors.contains(c));
        if let Some(connector) = added {
            let current = saved_monitors(&state);
            let mut restored = false;
            let known = every_mode_known(&state);
            if let Some(plan) = plan_restore(&before.saved, &current).filter(|_| known) {
                restored = apply_temporary_config(&config, &state, &plan).is_ok();
                if restored {
                    eprintln!(
                        "vitral-display: restored GNOME monitor scale, rotation and refresh rate"
                    );
                }
            }
            let better = if restored {
                None
            } else {
                layout::place_added(&screens(&state), &connector, before.primary.as_deref())
            };
            return Ok(Some(AddedMonitor {
                connector,
                misplaced: better.is_some(),
            }));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// The desktop's monitors as they are now, for a device to mirror one
/// (`--list-monitors`): where each is, and what it says it is (its EDID's
/// maker and product).
pub fn monitors() -> Result<Vec<crate::command::Monitor>> {
    Ok(monitors_and_fractional_on(&Connection::session()?)?.0)
}

/// The monitors of `connection`, and whether any active monitor's current mode
/// offers fractional scale factors (e.g. `1.25`, `1.5`, `1.75`).
pub(super) fn monitors_and_fractional_on(
    connection: &Connection,
) -> Result<(Vec<crate::command::Monitor>, bool)> {
    let state: State = display_config(connection)?.call("GetCurrentState", &())?;
    Ok((listed(&state), has_fractional_scales(&state)))
}

/// True if any active monitor's current mode in `state` advertises a non-integer
/// scale factor.
fn has_fractional_scales(state: &State) -> bool {
    state.1.iter().any(|(_, modes, _)| {
        modes
            .iter()
            .find(|m| flagged(m, "is-current"))
            .is_some_and(|m| m.5.iter().any(|s| (s - s.round()).abs() > 0.01))
    })
}

/// The monitors of the display configuration `state`, as
/// [`monitors`] lists them.
fn listed(state: &State) -> Vec<crate::command::Monitor> {
    screens(state)
        .into_iter()
        .map(|screen| {
            let spec = state
                .1
                .iter()
                .map(|m| &m.0)
                .find(|s| s.0 == screen.connector);
            let model = spec.map_or(String::new(), |s| format!("{} {}", s.1, s.2));
            crate::command::Monitor {
                width: screen.width.max(0) as u32,
                height: screen.height.max(0) as u32,
                x: screen.x,
                y: screen.y,
                primary: screen.primary,
                model: model.trim().to_owned(),
                id: screen.connector,
            }
        })
        .collect()
}

/// Where the monitor on `connector` is on the desktop, in the compositor's
/// coordinates, as the display configuration says now.
#[cfg(feature = "video")]
pub(super) fn place_of(connection: &Connection, connector: &str) -> Result<Option<Screen>> {
    let state: State = display_config(connection)?.call("GetCurrentState", &())?;
    Ok(screens(&state)
        .into_iter()
        .find(|s| s.connector == connector))
}

/// The scale that divides the pixels of the monitor on `connector` into
/// the compositor's coordinates: its scale where the layout is logical, 1
/// where it is in pixels; `None` if the monitor is not shown.
pub(super) fn scale_of(connection: &Connection, connector: &str) -> Result<Option<f64>> {
    let state: State = display_config(connection)?.call("GetCurrentState", &())?;
    let logical_layout = logical_layout(&state);
    let scale = state
        .2
        .iter()
        .find(|l| l.5.iter().any(|spec| spec.0 == connector))
        .map(|l| {
            if logical_layout && l.2 > 0.0 {
                l.2
            } else {
                1.0
            }
        });
    Ok(scale)
}

/// Scales the monitor on `connector` to `percent` (or the closest scale
/// Mutter offers for its current mode, e.g. `100 %` / `200 %` without
/// fractional scaling, or `125 %`–`200 %` with it) via temporary
/// `ApplyMonitorsConfig` (`method = 1`). Returns the scale actually applied,
/// in percent.
pub fn set_scale(connector: &str, percent: u32) -> Result<u32> {
    let connection = Connection::session()?;
    let config = display_config(&connection)?;
    let state: State = config.call("GetCurrentState", &())?;
    if !every_mode_known(&state) {
        return Err("GNOME reported a monitor without a current mode".into());
    }
    let (phys_size, supported) = current_mode_scales(&state, connector)
        .ok_or_else(|| format!("GNOME has no active monitor {connector}"))?;
    let chosen = choose_scale(f64::from(percent) / 100.0, &supported)
        .ok_or_else(|| format!("GNOME listed no supported scales for {connector}"))?;
    let current = saved_monitors(&state);
    let plan = plan_scale(
        &current,
        connector,
        chosen,
        phys_size,
        logical_layout(&state),
    )
    .ok_or_else(|| format!("GNOME has no logical monitor {connector}"))?;
    apply_temporary_config(&config, &state, &plan)?;
    Ok((chosen * 100.0).round() as u32)
}

/// The connector of the current primary monitor in GNOME, if any.
pub fn primary() -> Option<String> {
    let connection = Connection::session().ok()?;
    let state: State = display_config(&connection)
        .ok()?
        .call("GetCurrentState", &())
        .ok()?;
    state
        .2
        .iter()
        .find(|l| l.4)
        .and_then(|l| l.5.first())
        .map(|m| m.0.clone())
}

/// Makes `connector` the primary monitor in GNOME via temporary
/// `ApplyMonitorsConfig` (`method = 1`), leaving all scales and positions intact.
pub fn set_primary(connector: &str) -> Result<()> {
    let connection = Connection::session()?;
    let config = display_config(&connection)?;
    let state: State = config.call("GetCurrentState", &())?;
    if !every_mode_known(&state) {
        return Err("GNOME reported a monitor without a current mode".into());
    }
    let current = saved_monitors(&state);
    let plan = plan_primary(&current, connector)
        .ok_or_else(|| format!("GNOME has no logical monitor {connector}"))?;
    apply_temporary_config(&config, &state, &plan)
}

/// The physical pixel size and supported scale factors of `connector`'s current mode.
fn current_mode_scales(state: &State, connector: &str) -> Option<((i32, i32), Vec<f64>)> {
    let monitor = state.1.iter().find(|m| m.0 .0 == connector)?;
    let mode = monitor.1.iter().find(|mode| flagged(mode, "is-current"))?;
    Some(((mode.1, mode.2), mode.5.clone()))
}

/// The current mode of `connector`: its identifier and size in pixels.
fn current_mode(state: &State, connector: &str) -> Option<(String, i32, i32)> {
    let monitor = state.1.iter().find(|m| m.0 .0 == connector)?;
    let mode = monitor.1.iter().find(|mode| flagged(mode, "is-current"))?;
    Some((mode.0.clone(), mode.1, mode.2))
}

/// The size `connector` shows, in pixels of its mode: that of the mode GNOME
/// marks current, else of the one it prefers, else of its first. GNOME marks
/// no mode current where the mode the panel runs at is none of those it
/// lists for the monitor, as with a laptop's panel under some graphics
/// drivers; the monitor is on the desktop all the same.
fn shown_size(state: &State, connector: &str) -> Option<(i32, i32)> {
    if let Some((_, width, height)) = current_mode(state, connector) {
        return Some((width, height));
    }
    let monitor = state.1.iter().find(|m| m.0 .0 == connector)?;
    let mode = monitor
        .1
        .iter()
        .find(|mode| flagged(mode, "is-preferred"))
        .or_else(|| monitor.1.first())?;
    Some((mode.1, mode.2))
}

/// True if `mode` has the property `name` set.
fn flagged(mode: &super::Mode, name: &str) -> bool {
    mode.6
        .get(name)
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

/// True if GNOME marks the current mode of every logical monitor's monitor:
/// a configuration restored ([`apply_temporary_config`]) holds only those,
/// and would turn the others off.
fn every_mode_known(state: &State) -> bool {
    saved_monitors(state).len() == state.2.len()
}

/// True if GNOME lays out the monitors of `state` in logical pixels, its
/// default where it does not say: a monitor's scale then divides its size.
fn logical_layout(state: &State) -> bool {
    state
        .3
        .get("layout-mode")
        .and_then(|v| v.downcast_ref::<u32>().ok())
        .is_none_or(|mode| mode == LOGICAL_LAYOUT)
}

/// Captures each logical monitor with its current mode ID, scale, rotation, and primary bit.
fn saved_monitors(state: &State) -> Vec<SavedMonitor> {
    let logical_layout = logical_layout(state);
    state
        .2
        .iter()
        .filter_map(|l| {
            let connector = l.5.first()?.0.clone();
            let (mode_id, mut width, mut height) = current_mode(state, &connector)?;
            if logical_layout && l.2 > 0.0 {
                width = (f64::from(width) / l.2).round() as i32;
                height = (f64::from(height) / l.2).round() as i32;
            }
            if l.3 % 2 == 1 {
                std::mem::swap(&mut width, &mut height);
            }
            Some(SavedMonitor {
                connector,
                mode_id,
                x: l.0,
                y: l.1,
                width,
                height,
                scale: l.2,
                transform: l.3,
                primary: l.4,
            })
        })
        .collect()
}

/// Submits a temporary (`method = 1`) Mutter `ApplyMonitorsConfig` call so
/// clobbered scale/rotation/Hz are restored without touching user's saved
/// `monitors.xml` or later layout edits.
fn apply_temporary_config(
    config: &Proxy<'_>,
    state: &State,
    plan: &[PlannedMonitor],
) -> Result<()> {
    type ConfigMonitor<'a> = (&'a str, &'a str, HashMap<&'a str, Value<'a>>);
    type ConfigLogical<'a> = (i32, i32, f64, u32, bool, Vec<ConfigMonitor<'a>>);
    let logicals: Vec<ConfigLogical<'_>> = plan
        .iter()
        .map(|m| {
            (
                m.x,
                m.y,
                m.scale,
                m.transform,
                m.primary,
                vec![(m.connector.as_str(), m.mode_id.as_str(), HashMap::new())],
            )
        })
        .collect();
    let mut props: HashMap<&str, Value<'_>> = HashMap::new();
    let can_change_layout = state
        .3
        .get("supports-changing-layout-mode")
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(false);
    if can_change_layout {
        if let Some(mode) = state
            .3
            .get("layout-mode")
            .and_then(|v| v.downcast_ref::<u32>().ok())
        {
            props.insert("layout-mode", Value::U32(mode));
        }
    }
    config.call_method("ApplyMonitorsConfig", &(state.0, 1u32, logicals, props))?;
    Ok(())
}

/// Each logical monitor as a rectangle on the desktop, named after its
/// first monitor. One GNOME gives no mode for is left out, and said once in
/// the log.
fn screens(state: &State) -> Vec<Screen> {
    let logical_layout = logical_layout(state);
    state
        .2
        .iter()
        .filter_map(|l| {
            let connector = l.5.first()?.0.clone();
            let Some((mut width, mut height)) = shown_size(state, &connector) else {
                left_out(&connector);
                return None;
            };
            if logical_layout && l.2 > 0.0 {
                width = (f64::from(width) / l.2).round() as i32;
                height = (f64::from(height) / l.2).round() as i32;
            }
            // Turned a quarter, either way, mirrored or not.
            if l.3 % 2 == 1 {
                std::mem::swap(&mut width, &mut height);
            }
            Some(Screen {
                connector,
                x: l.0,
                y: l.1,
                width,
                height,
                primary: l.4,
            })
        })
        .collect()
}

/// Says once that the monitor on `connector` is not listed: GNOME gives no
/// mode for it.
fn left_out(connector: &str) {
    static SAID: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    if crate::lock(&SAID).insert(connector.to_owned()) {
        eprintln!(
            "vitral-display: GNOME's monitor {connector} is not listed: its display \
             configuration gives no mode for it"
        );
    }
}

#[cfg(test)]
mod tests;
