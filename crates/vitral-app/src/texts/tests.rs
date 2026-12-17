// SPDX-License-Identifier: AGPL-3.0-only
//! Every language says everything, with the same blanks as English.

use super::*;

/// Every text of `t`, each with its field's name.
fn fields(t: &Texts) -> Vec<(&'static str, &'static str)> {
    macro_rules! list {
        ($($field:ident $(. $part:tt)*),* $(,)?) => {
            vec![$((
                concat!(stringify!($field) $(, ".", stringify!($part))*),
                t.$field $(. $part)*,
            )),*]
        };
    }
    let mut all = list![
        tagline.0,
        tagline.1,
        share_title,
        share_body,
        receive_title,
        receive_body,
        share_soon,
        share_body_mirror,
        back,
        how,
        target,
        target_browsers,
        target_computer,
        computer_address,
        sending_to,
        extend,
        mirror,
        scale_auto,
        cursor_size,
        refresh,
        refresh_standard,
        refresh_smooth,
        device_screen,
        new_screen,
        same_screen,
        size,
        monitor,
        sound,
        sound_here,
        sound_muted,
        play_here,
        sound_none,
        sound_allowed,
        sound_off_here,
        on,
        off,
        screen_off,
        screen_remove,
        screen_on,
        screen_paused_tag,
        forget,
        forget_question,
        forget_confirm,
        forget_yes,
        cancel,
        smoothness,
        video,
        video_gpu,
        video_cpu,
        video_off,
        page,
        page_web,
        page_web_note,
        share_headline.0,
        share_headline.1,
        share_devices,
        more_options,
        menu,
        advanced,
        page_local,
        start_sharing,
        stop,
        scan,
        or_open,
        copy,
        copied,
        waiting_devices,
        devices,
        live,
        starting,
        fps,
        round_trip,
        bandwidth,
        no_encoder,
        video_uncoded,
        pair_label,
        pair_title,
        pair_body,
        allow,
        ignore,
        start_receiving,
        receive_waiting,
        receive_headline.0,
        receive_headline.1,
        receive_ready.0,
        receive_ready.1,
        receive_address,
        receive_command,
        receive_code,
        receive_connected,
        missing,
        ended,
        donate,
        support_question,
        support_body,
        support_yes,
        support_later,
        support_never,
        support_menu,
        report,
        report_saved,
        report_failed,
        report_steps,
        gnome_extension.0,
        gnome_extension.1,
        gpu,
        gpu_auto,
        gpu_auto_note,
        extend_needs_driver,
        extend_get_driver,
        x11_session.0,
        x11_session.1,
        window_failed.0,
        window_failed.1,
        extend_activate,
        extend_activate_note,
        extend_activating,
        extend_repair,
        extend_restart,
        extend_failed,
        network_help,
        network_fix,
        network_checking,
        network_done,
        network_public,
        network_failed,
        network_ready,
        network_missing,
        network_grant,
        usb_tether_ready,
        usb_adb_ready,
        usb_adb_wireless,
        usb_adb_authorize,
        usb_adb_open,
        usb_adb_opening,
        usb_adb_failed,
        usb_phone_missing_adb,
        usb_phone_enable_debug,
        usb_phone_tether_only,
        usb_adb_install,
        usb_adb_installing,
        usb_adb_install_failed,
        gpu_card_note,
        tray_open,
        tray_quit,
        notice_title,
        notice_back,
        notice_connected,
        notice_left,
        sound_moved,
        sound_muted_on,
        screens.0,
        screens.1,
        screens.2,
    ];
    let tr = &t.troubles;
    for (name, (title, body)) in [
        ("port_in_use", tr.port_in_use),
        ("uncoded", tr.uncoded),
        ("stand_in", tr.stand_in),
        ("capture_slow", tr.capture_slow),
        ("unreachable", tr.unreachable),
        ("refused", tr.refused),
        ("no_extend", tr.no_extend),
        ("screen_lost", tr.screen_lost),
        ("other", tr.other),
    ] {
        all.extend([(name, title), (name, body)]);
    }
    let g = &t.guide;
    all.extend([
        ("guide.label", g.label),
        ("guide.headline.0", g.headline.0),
        ("guide.headline.1", g.headline.1),
        ("guide.start", g.start),
        ("guide.again", g.again),
    ]);
    for (title, body) in g.steps {
        all.extend([("guide.steps", title), ("guide.steps", body)]);
    }
    let u = &t.uninstall;
    all.extend([
        ("uninstall.button", u.button),
        ("uninstall.confirm", u.confirm),
        ("uninstall.remove", u.remove),
        ("uninstall.cancel", u.cancel),
        ("uninstall.removing", u.removing),
        ("uninstall.done", u.done),
        ("uninstall.restart", u.restart),
        ("uninstall.failed", u.failed),
    ]);
    all
}

/// The blanks of `text`, such as `{device}`, in order.
fn blanks(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        found.push(&rest[start..=start + end]);
        rest = &rest[start + end + 1..];
    }
    found.sort_unstable();
    found
}

#[test]
fn every_language_says_everything() {
    for language in Language::ALL {
        for (name, text) in fields(language.texts()) {
            assert!(!text.trim().is_empty(), "{language:?}: {name} is empty");
        }
    }
}

#[test]
fn every_language_keeps_the_blanks() {
    let english = fields(Language::En.texts());
    for language in Language::ALL {
        let texts = fields(language.texts());
        assert_eq!(texts.len(), english.len());
        for ((name, text), (_, original)) in texts.iter().zip(&english) {
            assert_eq!(
                blanks(text),
                blanks(original),
                "{language:?}: {name}: {text}"
            );
        }
    }
}

#[test]
fn every_report_says_its_two_steps() {
    for language in Language::ALL {
        let steps = language.texts().report_steps;
        assert!(
            steps.starts_with("1. ") && steps.contains("\n2. "),
            "{language:?}"
        );
    }
}

#[test]
fn every_language_counts_screens() {
    for language in Language::ALL {
        let texts = language.texts();
        assert!(texts.screens_connected(3).contains('3'), "{language:?}");
        assert_ne!(texts.screens_connected(0), texts.screens_connected(1));
    }
}

#[test]
fn every_language_has_a_name_of_its_own() {
    let mut names: Vec<_> = Language::ALL.iter().map(|l| l.name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), Language::ALL.len());
}
