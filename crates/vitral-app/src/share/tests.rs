// SPDX-License-Identifier: AGPL-3.0-only
//! The sender's command line, from the settings.

use super::*;

#[test]
fn settings_make_the_command_line() {
    let display = Settings {
        mode: Mode::Extend,
        ..Settings::default()
    };
    let args = display.args_for(Sender::Display, "").join(" ");
    assert!(args.contains("--web 0.0.0.0:7421"));
    assert!(args.contains("--web-page https://vitral.sh/receiver/"));
    assert!(args.contains("--refresh 120") && args.contains("--video hardware"));
    assert!(!args.contains("--mirror"));
    let local = Settings {
        target: Target::Browsers,
        mode: Mode::Mirror,
        refresh: 60,
        video: Video::Off,
        page: Page::Local,
    };
    let args = local.args_for(Sender::Display, "").join(" ");
    assert!(!args.contains("--web-page") && args.contains("--mirror"));
    assert!(args.contains("--refresh 60") && args.contains("--video off"));
    let computer = Settings {
        target: Target::Computer,
        ..Settings::default()
    };
    let args = computer.args_for(Sender::Display, "192.168.1.13").join(" ");
    assert!(args.contains("--connect 192.168.1.13:7420") && !args.contains("--web"));
    assert!(computer
        .args_for(Sender::Display, "10.0.0.2:9000")
        .join(" ")
        .contains("--connect 10.0.0.2:9000"));
    // A board on a USB cable and on the network: both, the cable's first.
    assert!(computer
        .args_for(Sender::Display, "10.55.0.1, 192.168.1.13")
        .join(" ")
        .contains("--connect 10.55.0.1:7420,192.168.1.13:7420"));
}

#[test]
fn windows_mirrors_or_extends_and_reads_the_screen_at_the_chosen_rate() {
    let settings = Settings {
        mode: Mode::Mirror,
        refresh: 120,
        ..Settings::default()
    };
    let args = settings.args_for(Sender::Windows, "").join(" ");
    assert!(args.contains("--fps 120") && !args.contains("--refresh"));
    assert!(!args.contains("--mirror") && args.contains("--until-input-ends"));
    assert!(args.contains("--web-page https://vitral.sh/receiver/"));
    assert!(!Sender::Windows.extends() && Sender::Display.extends());
    let extending = Settings {
        mode: Mode::Extend,
        ..Settings::default()
    };
    let args = extending.args_for(Sender::Windows, "").join(" ");
    assert!(args.contains("--extend") && !args.contains("--mirror"));
    assert_eq!(said_yes(&["yes".to_owned()]), vec![true]);
    assert_eq!(said_yes(&[]), vec![false]);
}

#[test]
fn dropping_or_finishing_share_waits_for_previous_sender_cleanup() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    let cleaned = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cleaned);
    let mut share = Share::default();
    share.stopping = Some(std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        flag.store(true, Ordering::SeqCst);
    }));
    share.finish_stopping();
    assert!(cleaned.load(Ordering::SeqCst));
    assert!(share.stopping.is_none());

    let dropped_clean = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&dropped_clean);
    {
        let mut share = Share::default();
        share.stopping = Some(std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            flag.store(true, Ordering::SeqCst);
        }));
    }
    assert!(dropped_clean.load(Ordering::SeqCst));
}

#[test]
fn a_second_removal_does_not_start_while_one_runs() {
    let mut share = Share::default();
    let (running, finish) = Activation::waiting();
    share.removal = Some(running);
    share.removed = Some(Outcome::Ready);
    share.remove_from_computer(|| {});
    assert!(share.removing());
    assert_eq!(share.removed, Some(Outcome::Ready), "nothing restarted");
    finish.send(Outcome::Failed).unwrap();
    share.follow_removal(|| {});
    assert!(!share.removing());
    assert_eq!(share.removed, Some(Outcome::Failed));
}

#[test]
fn ready_driver_probe_reports_extend_immediately() {
    let mut share = Share::default();
    share.driver = Asking::ready(vec![true]);
    assert!(share.driver_known());
    assert!(share.can_extend());

    share.driver = Asking::ready(vec![false]);
    assert!(share.driver_known());
    assert_eq!(share.can_extend(), Sender::HERE.extends());
}

#[test]
fn automatic_sharing_waits_for_the_cards_and_a_card_set_does_not() {
    let mut share = Share::default();
    // The wait is tested, not the cards of the computer the test runs on: a
    // card the list lacks there is not asked for again.
    share.cards_asked_again = true;
    let (asked, answer) = Asking::later();
    share.gpus = asked;
    assert!(share.awaits_cards(|| {}));
    assert!(share.awaiting_cards());
    // The cards come: sharing starts with them.
    answer
        .send(crate::gpus::cards(&["NVIDIA H.264 Encoder MFT".to_owned()]))
        .unwrap();
    assert!(!share.awaits_cards(|| {}));
    assert!(!share.awaiting_cards());
    // A card remembered is set once the cards come, and starts at once.
    let (asked, answer) = Asking::later();
    share.gpus = asked;
    share.remembered_gpu = Some("nvidia".to_owned());
    assert!(share.awaits_cards(|| {}));
    share.cancel_start();
    assert!(!share.awaiting_cards());
    answer
        .send(crate::gpus::cards(&["NVIDIA H.264 Encoder MFT".to_owned()]))
        .unwrap();
    assert!(!share.awaits_cards(|| {}));
    assert_eq!(share.gpu, 1);
}
