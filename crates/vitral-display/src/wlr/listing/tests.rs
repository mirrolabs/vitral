// SPDX-License-Identifier: AGPL-3.0-only
//! The windows of Sway's tree and Hyprland's clients, and the commands that
//! move them, from answers as these compositors give them.

use serde_json::{json, Value};

use super::*;

/// Sway's tree with a tiled window ("one") and a floating one ("two", the
/// most recently focused) on HEADLESS-1, an empty workspace on HEADLESS-2,
/// and a window put away in the scratchpad ("three"), as Sway 1.9 gave it.
fn sway_tree() -> Value {
    let rect = |w: i64, h: i64| json!({"x": 0, "y": 0, "width": w, "height": h});
    json!({"type": "root", "id": 1, "name": "root", "focus": [3, 5], "rect": rect(3200, 1080),
      "nodes": [
        {"type": "output", "id": 2147483647, "name": "__i3", "focus": [2147483646],
         "rect": rect(3200, 1080), "nodes": [
          {"type": "workspace", "id": 2147483646, "name": "__i3_scratch", "focus": [9],
           "rect": rect(3200, 1080), "nodes": [], "floating_nodes": [
            {"type": "floating_con", "id": 9, "name": "three", "app_id": "foot",
             "pid": 13942, "focus": [], "rect": rect(644, 567), "nodes": []}]}]},
        {"type": "output", "id": 3, "name": "HEADLESS-1", "focus": [4],
         "rect": rect(1280, 720), "nodes": [
          {"type": "workspace", "id": 4, "name": "1", "focus": [8, 7],
           "rect": rect(1280, 720), "nodes": [
            {"type": "con", "id": 7, "name": "one", "app_id": null,
             "window_properties": {"class": "XTerm"}, "pid": 13882, "focus": [],
             "rect": rect(1280, 695), "nodes": []}],
           "floating_nodes": [
            {"type": "floating_con", "id": 8, "name": "two", "app_id": "foot",
             "pid": 13928, "focus": [], "rect": rect(704, 502), "nodes": []}]}]},
        {"type": "output", "id": 5, "name": "HEADLESS-2", "focus": [6],
         "rect": rect(1920, 1080), "nodes": [
          {"type": "workspace", "id": 6, "name": "2", "focus": [],
           "rect": rect(1920, 1080), "nodes": [], "floating_nodes": []}]}]})
}

fn window(key: u64, title: &str, app: &str, monitor: Option<&str>) -> Window {
    Window {
        key,
        title: title.into(),
        app: app.into(),
        monitor: monitor.map(Into::into),
        minimized: monitor.is_none(),
        elevated: false,
    }
}

#[test]
fn sways_windows_are_listed_most_recent_first_the_scratchpad_minimised() {
    let listed = sway_listed(&sway_tree());
    assert_eq!(
        listed,
        [
            (
                window(8, "two", "foot", Some("HEADLESS-1")),
                Some((704, 502))
            ),
            (window(7, "one", "XTerm", Some("HEADLESS-1")), None),
            (window(9, "three", "foot", None), Some((644, 567))),
        ]
    );
}

#[test]
fn sway_moves_a_window_to_the_shown_workspace_of_a_monitor() {
    let listed = sway_listed(&sway_tree());
    let tiled = &listed[1];
    assert_eq!(
        sway_bring(7, &tiled.0, tiled.1, (1920, 1080), "HEADLESS-2"),
        [
            "[con_id=7] move container to output \"HEADLESS-2\"",
            "[con_id=7] focus"
        ]
    );
    // From the scratchpad, made to fit a small monitor, centred.
    let put_away = &listed[2];
    assert_eq!(
        sway_bring(9, &put_away.0, put_away.1, (640, 480), "HEADLESS-1"),
        [
            "[con_id=9] scratchpad show",
            "[con_id=9] move container to output \"HEADLESS-1\"",
            "[con_id=9] focus",
            "[con_id=9] resize set width 640 px height 480 px",
            "[con_id=9] move position center"
        ]
    );
}

const CLIENTS: &str = r#"[
  {"address": "0x55d1e0a0", "mapped": true, "hidden": false, "floating": false,
   "monitor": 0, "workspace": {"id": 1, "name": "1"}, "class": "firefox",
   "title": "Mail", "focusHistoryID": 1},
  {"address": "0x55d1e0b0", "mapped": true, "hidden": false, "floating": true,
   "monitor": 1, "workspace": {"id": 4, "name": "4"}, "class": "kitty",
   "title": "Shell", "focusHistoryID": 0},
  {"address": "0x55d1e0c0", "mapped": true, "hidden": false, "floating": false,
   "monitor": 0, "workspace": {"id": -98, "name": "special:magic"}, "class": "notes",
   "title": "Notes", "focusHistoryID": 2},
  {"address": "0x55d1e0d0", "mapped": false, "monitor": 0,
   "workspace": {"id": 1, "name": "1"}, "class": "", "title": "", "focusHistoryID": 3}
]"#;
const MONITORS: &str = r#"[
  {"id": 0, "name": "DP-1", "activeWorkspace": {"id": 1, "name": "1"}},
  {"id": 1, "name": "VITRAL-1", "activeWorkspace": {"id": 4, "name": "4"}}
]"#;

#[test]
fn hyprlands_clients_are_listed_most_recent_first_special_ones_minimised() {
    assert_eq!(
        hyprland_listed(CLIENTS, MONITORS).unwrap(),
        [
            window(0x55d1e0b0, "Shell", "kitty", Some("VITRAL-1")),
            window(0x55d1e0a0, "Mail", "firefox", Some("DP-1")),
            window(0x55d1e0c0, "Notes", "notes", None),
        ]
    );
    assert!(hyprland_listed("not json", MONITORS).is_err());
}

#[test]
fn hyprland_moves_a_window_to_the_workspace_shown_on_a_monitor() {
    assert_eq!(
        hyprland_bring(CLIENTS, MONITORS, 0x55d1e0a0, "VITRAL-1").unwrap(),
        [
            "dispatch movetoworkspacesilent 4,address:0x55d1e0a0",
            "dispatch focuswindow address:0x55d1e0a0"
        ]
    );
    // A floating window is centred there too.
    let floating = hyprland_bring(CLIENTS, MONITORS, 0x55d1e0b0, "DP-1").unwrap();
    assert_eq!(floating.last().unwrap(), "dispatch centerwindow");
    assert!(
        hyprland_bring(CLIENTS, MONITORS, 0x1234, "DP-1").is_err(),
        "no such window"
    );
    assert!(hyprland_bring(CLIENTS, MONITORS, 0x55d1e0a0, "HDMI-9").is_err());
}

#[test]
fn only_sway_and_hyprland_list_their_windows() {
    let sway = Compositor::Sway("/run/sway.sock".into());
    assert!(Listing::of(&sway).is_some());
    assert!(Listing::of(&Compositor::Hyprland("/tmp/h.sock".into())).is_some());
    assert!(Listing::of(&Compositor::Labwc(None)).is_none());
    assert!(Listing::of(&Compositor::Wlroots).is_none());
}
