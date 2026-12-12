// SPDX-License-Identifier: AGPL-3.0-only
//! What can be checked without a compositor: messages, answers, damage and
//! scrolling.

use serde_json::json;
use vitral_proto::Rect;

use super::capture::changed_rows;
use super::input::scroll;
use super::ipc::{hyprland_name, hyprland_outputs, sway_message, sway_outputs, Compositor, Output};
use super::labwc::{chord, config_dir_given, keybind, Chord, Keys};
use super::outputs::{as_output, Described};
use super::plain::is_labwc;
use super::windows::{hyprland_windows, sway_windows};
use vitral_sender::screen::WindowRect;

fn output(name: &str, x: i64, width: i64, focused: bool) -> Output {
    Output {
        name: name.into(),
        x,
        y: 0,
        width,
        height: 1080,
        focused,
    }
}

#[test]
fn a_sway_message_has_the_i3_ipc_header() {
    let message = sway_message(0, "create_output");
    assert_eq!(&message[..6], b"i3-ipc");
    assert_eq!(u32::from_ne_bytes(message[6..10].try_into().unwrap()), 13);
    assert_eq!(u32::from_ne_bytes(message[10..14].try_into().unwrap()), 0);
    assert_eq!(&message[14..], b"create_output");
}

#[test]
fn sways_outputs_are_read_and_inactive_ones_left_out() {
    let answer = json!([
        {"name": "eDP-1", "active": true, "focused": true,
         "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
        {"name": "HDMI-A-1", "active": false,
         "rect": {"x": 0, "y": 0, "width": 0, "height": 0}},
        {"name": "HEADLESS-1", "active": true, "focused": false,
         "rect": {"x": 1920, "y": 0, "width": 1920, "height": 1080}}
    ]);
    assert_eq!(
        sway_outputs(&answer).unwrap(),
        [
            output("eDP-1", 0, 1920, true),
            output("HEADLESS-1", 1920, 1920, false)
        ]
    );
    assert!(sway_outputs(&json!({"error": "no"})).is_err());
}

#[test]
fn hyprlands_monitors_are_read() {
    let answer = r#"[{"name": "DP-1", "x": 0, "y": 0, "width": 2560, "height": 1080,
                     "focused": true, "refreshRate": 144.0}]"#;
    assert_eq!(
        hyprland_outputs(answer).unwrap(),
        [output("DP-1", 0, 2560, true)]
    );
    assert!(hyprland_outputs("unknown request").is_err());
}

#[test]
fn a_new_hyprland_monitor_gets_a_free_name() {
    assert_eq!(hyprland_name(&[output("DP-1", 0, 10, true)]), "VITRAL-1");
    let taken = [
        output("VITRAL-1", 0, 10, true),
        output("VITRAL-2", 10, 10, false),
    ];
    assert_eq!(hyprland_name(&taken), "VITRAL-3");
}

#[test]
fn labwc_is_known_by_its_desktop_name_or_its_pid() {
    let os = |s: &'static str| Some(std::ffi::OsStr::new(s));
    assert!(is_labwc(os("labwc:wlroots"), None));
    assert!(is_labwc(os("LXDE-pi-labwc"), None));
    assert!(is_labwc(None, os("1234")));
    assert!(!is_labwc(os("GNOME"), None));
    assert!(!is_labwc(os("sway"), os("")));
    assert!(!is_labwc(None, None));
}

#[test]
fn only_the_monitors_that_said_their_name_and_size_are_listed() {
    let described = |name: Option<&str>, size| Described {
        name: name.map(str::to_owned),
        at: (1280, 0),
        size,
    };
    let mut hdmi = output("HDMI-A-1", 1280, 1920, false);
    hdmi.height = 1200;
    assert_eq!(
        as_output(described(Some("HDMI-A-1"), Some((1920, 1200)))),
        Some(hdmi)
    );
    assert_eq!(as_output(described(None, Some((1920, 1080)))), None);
    assert_eq!(as_output(described(Some("HEADLESS-1"), None)), None);
}

#[test]
fn compositors_without_a_socket_add_no_monitor() {
    for mirrored in [Compositor::Labwc(None), Compositor::Wlroots] {
        assert!(!mirrored.adds_monitors());
        let refused = mirrored.add((1920, 1080), 60).unwrap_err().to_string();
        assert!(refused.contains("adds no monitors"), "{refused}");
        assert!(mirrored.remove("HEADLESS-1").is_err());
        assert!(mirrored.scale("HEADLESS-1", 150).is_err());
        assert_eq!(mirrored.windows("HEADLESS-1").unwrap(), []);
    }
    assert!(Compositor::Sway("/run/sway.sock".into()).adds_monitors());
    let keys = Keys {
        add: chord("W-F11").unwrap(),
        remove: chord("W-F12").unwrap(),
    };
    let labwc = Compositor::Labwc(Some(keys));
    assert!(labwc.adds_monitors() && labwc.adds_one_monitor());
}

#[test]
fn labwcs_keys_for_its_monitor_actions_are_found_in_its_configuration() {
    let rc = r#"<labwc_config><keyboard>
      <keybind key="W-Return"><action name="Execute" command="foot" /></keybind>
      <keybind key="W-A-S-F11">
        <action name="VirtualOutputAdd" output_name="VITRAL-1" />
      </keybind>
      <keybind key='C-F12'><action name='virtualoutputremove' /></keybind>
    </keyboard></labwc_config>"#;
    assert_eq!(
        keybind(rc, "VirtualOutputAdd").as_deref(),
        Some("W-A-S-F11")
    );
    assert_eq!(keybind(rc, "VirtualOutputRemove").as_deref(), Some("C-F12"));
    assert_eq!(keybind(rc, "ShowMenu"), None);
}

#[test]
fn labwc_keys_are_pressed_with_their_modifiers() {
    assert_eq!(
        chord("W-A-S-F11"),
        Some(Chord {
            modifiers: vec![(125, 64), (56, 8), (42, 1)],
            key: 87
        })
    );
    assert_eq!(chord("F1").map(|c| c.key), Some(59));
    assert_eq!(chord("C-f12").map(|c| c.key), Some(88));
    // Keys this program does not press.
    assert_eq!(chord("W-Return"), None);
    assert_eq!(chord("H-F1"), None);
    assert_eq!(chord("F13"), None);
}

#[test]
fn the_configuration_given_to_labwc_is_read_from_its_command_line() {
    let line = b"labwc\0-C\0/home/pi/.config/kiosk\0-s\0foot\0";
    assert_eq!(
        config_dir_given(line),
        Some("/home/pi/.config/kiosk".into())
    );
    let long = b"labwc\0--config-dir=/etc/labwc-kiosk\0";
    assert_eq!(config_dir_given(long), Some("/etc/labwc-kiosk".into()));
    assert_eq!(config_dir_given(b"labwc\0-m\0"), None);
    assert_eq!(config_dir_given(b"labwc\0-C"), None);
}

#[test]
fn only_the_damaged_rows_are_read_once_each() {
    let damage = [
        Rect::new(0, 10, 50, 20),
        Rect::new(100, 25, 10, 10),
        Rect::new(0, 100, 5, 5),
        Rect::new(0, 1070, 5, 50),
    ];
    assert_eq!(
        changed_rows(&damage, 1080),
        [(10, 35), (100, 105), (1070, 1080)]
    );
    assert_eq!(changed_rows(&[Rect::new(0, 2000, 5, 5)], 1080), []);
}

#[test]
fn wheel_steps_scroll_as_libinput_does() {
    assert_eq!(scroll(120), (15.0, Some(1)));
    assert_eq!(scroll(-240), (-30.0, Some(-2)));
    // A touchpad's fine scrolling is no whole step.
    assert_eq!(scroll(30), (3.75, None));
}

#[test]
fn sway_lists_the_visible_windows_of_a_monitor_in_its_pixels() {
    let tree = json!({"nodes": [
        {"type": "output", "name": "HEADLESS-1", "rect": {"x": 0, "y": 0, "width": 1280, "height": 720}},
        {"type": "output", "name": "HEADLESS-2", "scale": 2.0,
         "rect": {"x": 1280, "y": 0, "width": 640, "height": 400},
         "nodes": [{"type": "workspace", "nodes": [
             {"id": 7, "visible": true, "rect": {"x": 1280, "y": 20, "width": 320, "height": 380}},
             {"id": 8, "visible": false, "rect": {"x": 1600, "y": 20, "width": 320, "height": 380}}
         ], "floating_nodes": [
             {"id": 9, "visible": true, "rect": {"x": 1400, "y": 100, "width": 200, "height": 100}}
         ]}]}
    ]});
    let mut windows = sway_windows(&tree, "HEADLESS-2");
    windows.sort_by_key(|w| w.id);
    assert_eq!(
        windows,
        [
            WindowRect {
                id: 7,
                x: 0,
                y: 40,
                width: 640,
                height: 760
            },
            WindowRect {
                id: 9,
                x: 240,
                y: 200,
                width: 400,
                height: 200
            },
        ]
    );
    assert_eq!(sway_windows(&tree, "DP-9"), []);
}

#[test]
fn hyprland_lists_the_windows_of_the_workspace_shown() {
    let monitors = r#"[{"id": 1, "name": "VITRAL-1", "x": 1920, "y": 0, "scale": 1.0,
                        "activeWorkspace": {"id": 3}}]"#;
    let clients = r#"[
        {"address": "0x1a", "monitor": 1, "workspace": {"id": 3}, "mapped": true,
         "hidden": false, "at": [1930, 40], "size": [800, 600]},
        {"address": "0x1b", "monitor": 1, "workspace": {"id": 4}, "mapped": true,
         "hidden": false, "at": [1930, 40], "size": [800, 600]},
        {"address": "0x1c", "monitor": 0, "workspace": {"id": 3}, "mapped": true,
         "hidden": false, "at": [10, 40], "size": [800, 600]}
    ]"#;
    assert_eq!(
        hyprland_windows(clients, monitors, "VITRAL-1").unwrap(),
        [WindowRect {
            id: 0x1a,
            x: 10,
            y: 40,
            width: 800,
            height: 600
        }]
    );
    assert!(hyprland_windows(clients, monitors, "DP-1").is_err());
}
