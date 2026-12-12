// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use serde_json::json;

use super::*;

/// Lines of `/proc/PID/maps` for these files.
fn maps(files: &[&str]) -> String {
    files
        .iter()
        .map(|f| format!("7f00-7f10 r--p 00000000 fd:01 42                         {f}\n"))
        .collect()
}

#[test]
fn a_process_s_toolkit_is_named_by_what_it_mapped() {
    let chromium = maps(&[
        "/opt/browser/chrome",
        "/opt/browser/icudtl.dat",
        "/opt/browser/resources.pak",
        // Chromium may load GTK for its dialogs: still Chromium.
        "/usr/lib/x86_64-linux-gnu/libgtk-4.so.1.1400.5",
    ]);
    assert_eq!(Toolkit::of_maps(&chromium), Toolkit::Chromium);
    let gtk4 = maps(&["/usr/bin/python3.12", "/usr/lib/libgtk-4.so.1.1400.5"]);
    assert_eq!(Toolkit::of_maps(&gtk4), Toolkit::Gtk4);
    let gtk3 = maps(&["/usr/lib/libgtk-3.so.0.2400.41", "/usr/lib/libgdk-3.so.0"]);
    assert_eq!(Toolkit::of_maps(&gtk3), Toolkit::Gtk3);
    let other = maps(&["/usr/bin/foot", "/usr/lib/libwayland-client.so.0"]);
    assert_eq!(Toolkit::of_maps(&other), Toolkit::Other);
    assert_eq!(Toolkit::of_maps(""), Toolkit::Other);
}

#[test]
fn each_toolkit_has_the_gain_measured() {
    assert_eq!(Toolkit::Chromium.gain(480.0), 12.0);
    assert_eq!(Toolkit::Gtk4.gain(480.0), 2.35);
    // A view 480 pixels tall: a step of 61.3 pixels for 10 of a touchpad.
    assert!((Toolkit::Gtk3.gain(480.0) - 6.13).abs() < 0.01);
    assert!((Toolkit::Gtk3.gain(1000.0) - 10.0).abs() < 0.01);
    assert_eq!(Toolkit::Gtk3.gain(0.0), 1.0);
    assert_eq!(Toolkit::Gtk3.gain(1e9), 20.0);
    assert_eq!(Toolkit::Other.gain(480.0), OTHER);
}

/// Sway's tree: HEADLESS-1 at 1280,0, 853x480 in the layout, with a tiled
/// window of process 10 under a bar, a floating one of process 11 and a
/// tiled window of the X server; and a hidden workspace.
fn sway_tree() -> serde_json::Value {
    json!({"nodes": [
        {"name": "eDP-1", "rect": {"x": 0, "y": 0, "width": 1280, "height": 720}, "nodes": []},
        {"name": "HEADLESS-1", "rect": {"x": 1280, "y": 0, "width": 853, "height": 480}, "nodes": [
            {"type": "workspace", "nodes": [
                {"type": "con", "pid": 10, "visible": true, "shell": "xdg_shell",
                 "rect": {"x": 1280, "y": 30, "width": 426, "height": 450},
                 "window_rect": {"x": 0, "y": 20, "width": 426, "height": 430}, "nodes": []},
                {"type": "con", "pid": 12, "visible": true, "shell": "xwayland",
                 "rect": {"x": 1706, "y": 30, "width": 427, "height": 450}, "nodes": []}
            ], "floating_nodes": [
                {"type": "floating_con", "pid": 11, "visible": true, "shell": "xdg_shell",
                 "rect": {"x": 1380, "y": 100, "width": 200, "height": 100}, "nodes": []}
            ]},
            {"type": "workspace", "nodes": [
                {"type": "con", "pid": 13, "visible": false,
                 "rect": {"x": 1280, "y": 30, "width": 853, "height": 450}, "nodes": []}
            ]}
        ]}
    ]})
}

#[test]
fn sway_says_which_window_is_under_a_point() {
    let tree = sway_tree();
    let under = |x, y| sway_under(&tree, "HEADLESS-1", (x, y));
    // The tiled window, as tall as its content.
    assert_eq!(
        under(10.0, 400.0),
        Some(Under {
            pid: Some(10),
            height: 430.0
        })
    );
    // The floating window over it.
    assert_eq!(
        under(150.0, 150.0),
        Some(Under {
            pid: Some(11),
            height: 100.0
        })
    );
    // A window of the X server: no process to ask.
    assert_eq!(
        under(600.0, 200.0),
        Some(Under {
            pid: None,
            height: 450.0
        })
    );
    // The bar, and another monitor.
    assert_eq!(under(10.0, 10.0), None);
    assert_eq!(sway_under(&tree, "DP-9", (10.0, 400.0)), None);
}

#[test]
fn hyprland_says_which_window_is_under_a_point() {
    let monitors = r#"[{"id": 1, "name": "HEADLESS-2", "x": 1920, "y": 0,
        "activeWorkspace": {"id": 4}}]"#;
    let clients = r#"[
        {"pid": 20, "at": [1920, 0], "size": [853, 480], "monitor": 1,
         "workspace": {"id": 4}, "floating": false, "focusHistoryID": 0},
        {"pid": 21, "at": [2000, 100], "size": [300, 200], "monitor": 1,
         "workspace": {"id": 4}, "floating": true, "focusHistoryID": 1},
        {"pid": 22, "at": [1920, 0], "size": [853, 480], "monitor": 1,
         "workspace": {"id": 5}, "floating": false, "focusHistoryID": 2},
        {"pid": 23, "at": [2400, 0], "size": [373, 480], "monitor": 1,
         "workspace": {"id": 4}, "floating": true, "xwayland": true, "focusHistoryID": 3}
    ]"#;
    let under = |x, y| hyprland_under(clients, monitors, "HEADLESS-2", (x, y));
    assert_eq!(
        under(10.0, 10.0),
        Some(Under {
            pid: Some(20),
            height: 480.0
        })
    );
    assert_eq!(
        under(150.0, 150.0),
        Some(Under {
            pid: Some(21),
            height: 200.0
        })
    );
    assert_eq!(
        under(600.0, 10.0),
        Some(Under {
            pid: None,
            height: 480.0
        })
    );
    assert_eq!(under(900.0, 10.0), None);
}

#[test]
fn a_compositor_that_does_not_say_gets_the_middle_gain() {
    let mut programs = Programs::new(Compositor::Wlroots, "HEADLESS-1");
    assert_eq!(programs.gain_at((100, 100), 1.5), OTHER);
}

#[test]
fn a_process_id_given_again_is_another_program() {
    let mut toolkits = Toolkits::default();
    assert_eq!(
        toolkits.of(42, 1000, || Toolkit::Chromium),
        Toolkit::Chromium
    );
    // Known: not read again.
    assert_eq!(toolkits.of(42, 1000, || unreachable!()), Toolkit::Chromium);
    // The same ID for a process started later: read again.
    assert_eq!(toolkits.of(42, 5000, || Toolkit::Gtk4), Toolkit::Gtk4);
}

#[test]
fn the_toolkits_kept_are_bounded() {
    let mut toolkits = Toolkits::default();
    for pid in 0..10 * KEPT as u32 {
        toolkits.of(pid, 1, || Toolkit::Other);
        assert!(toolkits.len() <= KEPT);
    }
}

#[test]
fn a_process_s_start_time_is_read_after_its_name() {
    let stat = "9566 (a) b (c)) R 9563 9566 9563 0 -1 4194304 87 0 0 0 0 0 0 0 20 0 1 0 \
                2318446 2928640 364 18446744073709551615";
    assert_eq!(start_time(stat), Some(2_318_446));
    assert_eq!(start_time("9566 (cat) R 1 2"), None);
    assert_eq!(start_time("no name"), None);
    // This process's own.
    let own = fs::read_to_string("/proc/self/stat").unwrap();
    assert!(start_time(&own).is_some());
}
