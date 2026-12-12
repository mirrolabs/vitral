// SPDX-License-Identifier: AGPL-3.0-only
//! The display configuration of a laptop, as GNOME's `GetCurrentState` gives
//! it (`org.gnome.Mutter.DisplayConfig`), and the monitors listed from it.

use std::collections::HashMap;

use zbus::zvariant::{OwnedValue, Value};

use super::super::{LogicalMonitor, Mode, Monitor, MonitorSpec, State};
use super::{every_mode_known, listed, screens};

fn properties(flags: &[(&str, bool)]) -> HashMap<String, OwnedValue> {
    flags
        .iter()
        .map(|&(name, on)| {
            let value = OwnedValue::try_from(Value::from(on)).expect("a boolean");
            (name.to_owned(), value)
        })
        .collect()
}

fn mode(id: &str, (width, height): (i32, i32), hz: f64, flags: &[(&str, bool)]) -> Mode {
    (
        id.to_owned(),
        width,
        height,
        hz,
        1.0,
        vec![1.0, 2.0],
        properties(flags),
    )
}

fn spec(connector: &str, vendor: &str, product: &str) -> MonitorSpec {
    let serial = "0x00000000".to_owned();
    (connector.into(), vendor.into(), product.into(), serial)
}

fn logical(x: i32, primary: bool, monitor: MonitorSpec) -> LogicalMonitor {
    (x, 0, 1.0, 0, primary, vec![monitor], HashMap::new())
}

/// A laptop's panel and a monitor added for a phone. The panel runs at a
/// mode GNOME does not mark current, as under some graphics drivers: only
/// its preferred mode is marked.
fn laptop(marked: bool) -> State {
    let panel = spec("eDP-1", "CMN", "0x1521");
    let phone = spec("Meta-0", "MetaVendor", "Virtual remote monitor");
    let current = [("is-current", marked), ("is-preferred", true)];
    let monitors: Vec<Monitor> = vec![
        (
            panel.clone(),
            vec![
                mode("1920x1080@144.000", (1920, 1080), 144.0, &current),
                mode("1920x1080@60.000", (1920, 1080), 60.0, &[]),
            ],
            properties(&[("is-builtin", true)]),
        ),
        (
            phone.clone(),
            vec![mode(
                "2400x1080@60.000",
                (2400, 1080),
                60.0,
                &[("is-current", true), ("is-preferred", true)],
            )],
            HashMap::new(),
        ),
    ];
    let logical_monitors = vec![logical(0, true, panel), logical(1920, false, phone)];
    (7, monitors, logical_monitors, HashMap::new())
}

#[test]
fn a_laptop_s_panel_is_listed_whether_or_not_its_mode_is_marked_current() {
    for marked in [true, false] {
        let monitors = listed(&laptop(marked));
        let ids: Vec<_> = monitors.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["eDP-1", "Meta-0"], "marked current: {marked}");
        let panel = &monitors[0];
        assert!(panel.primary);
        assert_eq!((panel.width, panel.height, panel.x), (1920, 1080, 0));
        assert_eq!(panel.model, "CMN 0x1521");
    }
}

#[test]
fn no_configuration_is_restored_while_a_panel_s_mode_is_not_known() {
    assert!(every_mode_known(&laptop(true)));
    assert!(!every_mode_known(&laptop(false)));
}

#[test]
fn a_monitor_without_any_mode_is_left_out() {
    let mut state = laptop(true);
    state.1[0].1.clear();
    let left: Vec<_> = screens(&state).into_iter().map(|s| s.connector).collect();
    assert_eq!(left, ["Meta-0"]);
}
