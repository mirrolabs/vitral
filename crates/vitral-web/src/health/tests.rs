// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the link's health as the page tells it.

use super::*;

#[test]
fn a_link_silent_while_the_page_runs_is_stuck() {
    let mut h = Health::default();
    // Before anything arrived: not stuck, however long.
    h.tick(10_000.0);
    assert!(!h.stalled(10_000.0, false));
    h.arrived(10_000.0);
    h.applied(10_000.0, 0, false);
    h.first_applied = 1.0;
    for t in (10_150..=10_900).step_by(150) {
        h.tick(f64::from(t));
        assert!(!h.stalled(f64::from(t), false));
    }
    h.tick(11_050.0);
    assert!(h.stalled(11_050.0, false));
    assert!(h.notes.last().unwrap().contains("opened again"));
    assert_eq!(h.last_arrived(), 10_000.0);
    // Over WebTransport, a new link is opened beside it.
    assert!(h.stalled(11_800.0, true));
    assert_eq!(
        h.notes.last().unwrap(),
        "nothing arrived for 1.8 s: a new link is opened beside it"
    );
    // A page the browser stopped is not taken for a stuck link.
    let mut h = Health::default();
    h.arrived(1_000.0);
    h.tick(1_000.0);
    assert!(!h.stalled(5_000.0, false));
}

#[test]
fn a_link_read_is_not_silent() {
    let mut h = Health::default();
    // Reads before the link's first record count for nothing.
    h.read(500.0);
    assert!(!h.stalled(5_000.0, false));
    h.arrived(1_000.0);
    h.applied(1_000.0, 0, false);
    h.first_applied = 1.0;
    // A large record read in pieces: none whole for 4 s, but the link
    // was read meanwhile.
    for t in (1_250..=5_000).step_by(250) {
        h.tick(f64::from(t));
        h.read(f64::from(t) - 100.0);
        assert!(!h.stalled(f64::from(t), false));
    }
    // An older read changes nothing.
    h.read(2_000.0);
    for t in (5_250..=8_000).step_by(250) {
        h.tick(f64::from(t));
    }
    assert!(h.stalled(8_000.0, false));
}

#[test]
fn a_link_waiting_for_its_first_picture_is_given_longer() {
    let mut h = Health::default();
    // Greeted, then silent while the sender prepares its screen.
    h.arrived(1_000.0);
    for t in (1_250..=10_750).step_by(250) {
        h.tick(f64::from(t));
        assert!(!h.stalled(f64::from(t), false), "given up at {t} ms");
    }
    h.tick(11_250.0);
    assert!(h.stalled(11_250.0, false));
    assert_eq!(
        h.notes,
        ["nothing arrived for 10.2 s before the first picture: the link is opened again"]
    );
    // Once a frame was applied, STALLED_MS again; and a new link starts over.
    let ticks = |h: &mut Health, from: u32, to: u32| {
        for t in (from..=to).step_by(150) {
            h.tick(f64::from(t));
        }
    };
    h.closed("stuck");
    ticks(&mut h, 11_400, 20_000);
    h.arrived(20_000.0);
    h.applied(20_010.0, 0, false);
    h.first_applied = 1.0;
    ticks(&mut h, 20_000, 21_650);
    assert!(h.stalled(21_650.0, false));
    h.restart();
    ticks(&mut h, 21_800, 30_000);
    h.arrived(30_000.0);
    ticks(&mut h, 30_000, 33_250);
    assert!(!h.stalled(33_250.0, false));
}

#[test]
fn a_link_that_just_showed_its_first_picture_is_not_replaced() {
    let ticks = |h: &mut Health, from: u32, to: u32| {
        for t in (from..=to).step_by(150) {
            h.tick(f64::from(t));
        }
    };
    // The first picture at 4.4 s, the sender busy starting its video
    // until 6 s: 1.6 s of silence, during which the page runs.
    let mut h = Health::default();
    h.tick(4_300.0);
    h.arrived(4_400.0);
    h.applied(4_450.0, 0, false);
    for t in (4_450..=5_950).step_by(150) {
        h.tick(f64::from(t));
        assert!(!h.stalled(f64::from(t), true), "replaced at {t} ms");
    }
    assert!(h.notes.is_empty(), "{:?}", h.notes);
    // Frames come again; a second later the link is no longer fresh,
    // and a silence of STALLED_MS is a stall as on any link.
    h.arrived(6_000.0);
    h.applied(6_010.0, 0, false);
    ticks(&mut h, 6_100, 7_450);
    h.arrived(7_500.0);
    h.applied(7_510.0, 0, false);
    ticks(&mut h, 7_600, 8_350);
    assert!(!h.stalled(8_350.0, true));
    ticks(&mut h, 8_500, 8_650);
    assert!(h.stalled(8_650.0, true));
    // A link really silent from its first picture on is found once it
    // is no longer fresh; a new link is fresh again.
    h.restart();
    h.tick(20_000.0);
    h.arrived(20_000.0);
    h.applied(20_050.0, 0, false);
    ticks(&mut h, 20_150, 23_000);
    assert!(!h.stalled(23_000.0, true));
    ticks(&mut h, 23_150, 23_150);
    assert!(h.stalled(23_150.0, true));
    assert_eq!(
        h.notes.last().unwrap(),
        "nothing arrived for 3.1 s: a new link is opened beside it"
    );
}
#[test]
fn the_time_between_two_links_is_no_pause() {
    let mut h = Health::default();
    h.arrived(1000.0);
    h.applied(1010.0, 0, false);
    h.closed("disconnected");
    // The next link's first record, minutes later.
    h.arrived(400_000.0);
    h.applied(400_010.0, 0, false);
    assert_eq!(h.notes, vec!["the link closed: disconnected".to_owned()]);
}

#[test]
fn a_pause_in_arriving_is_told_from_one_in_applying() {
    let mut h = Health::default();
    h.arrived(1000.0);
    h.applied(1010.0, 0, false);
    // Data arrives on time, but no frame is applied for 2 s.
    h.arrived(1100.0);
    h.arrived(2900.0 - 1000.0);
    h.arrived(2900.0);
    h.applied(3010.0, 12, true);
    assert_eq!(h.notes.len(), 1);
    assert!(
        h.notes[0].starts_with("no frame applied for 2.0 s"),
        "{:?}",
        h.notes
    );
    assert!(h.notes[0].contains("12 messages waiting, a video picture awaited"));
    assert!(
        h.notes[0].ends_with("this page ran meanwhile)"),
        "{:?}",
        h.notes
    );
    // Nothing arrives for 3 s.
    h.arrived(6000.0);
    assert!(
        h.notes[1].starts_with("nothing arrived for 3.1 s"),
        "{:?}",
        h.notes
    );
    assert!(
        h.notes[1].ends_with("(this page ran meanwhile)"),
        "{:?}",
        h.notes
    );
    h.closed("the sender\\nclosed it");
    assert_eq!(h.notes[2], "the link closed: the sender\\nclosed it");
}

#[test]
fn a_page_the_browser_stopped_is_told_apart_from_a_quiet_network() {
    let mut h = Health::default();
    h.arrived(1000.0);
    // The page's timer runs on time, then not for 3 s.
    for t in [1250.0, 1500.0, 1750.0, 4750.0] {
        h.tick(t);
    }
    h.arrived(4800.0);
    assert_eq!(
        h.notes,
        vec!["nothing arrived for 3.8 s (this page was itself stopped for 3.0 s)".to_owned()]
    );
    // The timer runs, and nothing arrives: the network.
    for t in (0..12).map(|i| 5000.0 + 250.0 * f64::from(i)) {
        h.tick(t);
    }
    h.arrived(7800.0);
    assert_eq!(
        h.notes[1],
        "nothing arrived for 3.0 s (this page ran meanwhile)"
    );
}

#[test]
fn transport_detail_formats_ack_and_write_state_within_report_limit() {
    let line = transport_detail(Some(412), true, Some(1536.0), Some(2.0), None);
    assert_eq!(
        line,
        "vitral: link detail: last ack 412, mid-message true, pending 1536 B, 2 writes pending"
    );
    assert!(line.len() <= vitral_proto::MAX_TEXT);

    let batched = transport_detail(Some(412), false, Some(0.0), Some(0.0), Some((420.0, 310.0)));
    assert_eq!(
        batched,
        "vitral: link detail: last ack 412, mid-message false, pending 0 B, 0 writes pending (420 sent in 310 batches)"
    );
    assert!(batched.len() <= vitral_proto::MAX_TEXT);

    let fallback = transport_detail(None, false, None, None, None);
    assert_eq!(
        fallback,
        "vitral: link detail: last ack none, mid-message false, transport counters unavailable"
    );
    assert!(fallback.len() <= vitral_proto::MAX_TEXT);

    let mut h = Health {
        last_ack: Some(99),
        ..Health::default()
    };
    h.restart();
    assert_eq!(h.last_ack, None);
}

#[test]
fn a_link_silent_after_waking_from_sleep_is_detected_as_stalled() {
    let mut h = Health::default();
    h.arrived(1_000.0);
    h.applied(1_010.0, 0, false);
    h.first_applied = 1.0;
    h.tick(1_000.0);
    h.tick(1_150.0);
    // The phone sleeps for 60 s: waking does not immediately call it stuck.
    h.tick(61_150.0);
    assert!(!h.stalled(61_150.0, false));
    // Still silent while running normally for 0.9 s: not yet stuck.
    for t in (61_300..=62_050).step_by(150) {
        h.tick(f64::from(t));
        assert!(
            !h.stalled(f64::from(t), false),
            "stalled too soon at {t} ms"
        );
    }
    // Past STALLED_MS of continuous ticks since waking: detected as stuck.
    h.tick(62_300.0);
    assert!(h.stalled(62_300.0, false));
    assert!(h.notes.last().unwrap().contains("opened again"));

    // A second sleep resets the awake clock rather than triggering at once.
    let mut h = Health::default();
    h.arrived(1_000.0);
    h.applied(1_010.0, 0, false);
    h.first_applied = 1.0;
    h.tick(1_000.0);
    h.tick(10_000.0);
    for t in (10_150..=11_050).step_by(150) {
        h.tick(f64::from(t));
    }
    h.tick(30_000.0);
    assert!(!h.stalled(30_000.0, false));
    for t in (30_150..=30_900).step_by(150) {
        h.tick(f64::from(t));
        assert!(!h.stalled(f64::from(t), false));
    }
    for t in (31_050..=31_200).step_by(150) {
        h.tick(f64::from(t));
    }
    assert!(h.stalled(31_200.0, false));
}

#[test]
fn a_link_that_brought_data_of_late_is_alive() {
    let mut h = Health::default();
    assert!(!h.alive(5_000.0), "nothing arrived yet");
    h.arrived(5_000.0);
    assert!(h.alive(5_050.0));
    assert!(h.alive(5_999.0));
    // Silent for a second, as the link of a phone that slept.
    assert!(!h.alive(6_000.0));
    h.arrived(60_000.0);
    assert!(h.alive(60_100.0));
}

#[test]
fn a_link_stopped_in_the_middle_of_a_message_is_given_longer() {
    let mut h = Health::default();
    h.tick(10_000.0);
    h.arrived(10_000.0);
    h.applied(10_000.0, 0, false);
    h.first_applied = 1.0;
    h.mid_message(true);
    for t in (10_150..=12_950).step_by(150) {
        h.tick(f64::from(t));
        assert!(
            !h.stalled(f64::from(t), true),
            "taken for stalled at {t} ms"
        );
    }
    h.tick(13_100.0);
    assert!(h.stalled(13_100.0, true));
    assert_eq!(
        h.notes.last().unwrap(),
        "nothing arrived for 3.1 s in the middle of a message: a new link is opened beside it"
    );
    // Between messages, after a second, as before.
    let mut h = Health::default();
    h.tick(10_000.0);
    h.arrived(10_000.0);
    h.applied(10_000.0, 0, false);
    h.first_applied = 1.0;
    h.mid_message(false);
    for t in (10_150..=11_050).step_by(150) {
        h.tick(f64::from(t));
    }
    assert!(h.stalled(11_050.0, true));
}
