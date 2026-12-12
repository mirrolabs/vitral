// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

/// The time between two frames of 30 a second, in milliseconds.
const PERIOD: f64 = 1000.0 / 30.0;
/// How long the link takes, in milliseconds, when nothing holds it.
const TRIP: f64 = 20.0;

/// Gives `film` video frames `from..to`, 30 a second, each arriving
/// `TRIP` after its stamp. Returns when the last is due.
fn play(film: &mut Film, from: u32, to: u32) -> Option<f64> {
    let mut due = None;
    for i in from..to {
        let sent = f64::from(i) * PERIOD;
        due = film.frame(sent + TRIP, (sent * 1000.0) as u64, true);
    }
    due
}

#[test]
fn a_film_begins_after_a_second_of_steady_video() {
    let mut film = Film::default();
    assert_eq!(play(&mut film, 0, 30), None, "not a second yet");
    assert!(!film.on());
    assert!(play(&mut film, 30, 32).is_some());
    assert!(film.on());
    assert_eq!(film.entered(), 1);
    // Never, where the page's address says so.
    let mut off = Film::new(true);
    assert_eq!(play(&mut off, 0, 90), None);
}

#[test]
fn no_film_begins_while_the_user_acts_nor_for_a_second_after() {
    let mut film = Film::default();
    assert!(!film.input(900.0));
    assert_eq!(play(&mut film, 0, 56), None, "input 950 ms ago at most");
    assert!(
        play(&mut film, 56, 60).is_some(),
        "a second after the input"
    );
}

#[test]
fn input_ends_the_film_at_once_and_it_takes_a_second_to_begin_again() {
    let mut film = Film::default();
    assert!(play(&mut film, 0, 60).is_some());
    assert!(film.input(2020.0));
    assert!(!film.on());
    assert_eq!(film.delay_ms(), 0.0);
    assert_eq!(play(&mut film, 60, 90), None);
    assert!(play(&mut film, 90, 95).is_some());
    assert_eq!(film.entered(), 2);
}

#[test]
fn a_cursor_moved_at_the_computer_counts_as_input_does() {
    // Moving all along, as while a window is dragged: no film begins.
    let mut film = Film::default();
    for i in 0..90u32 {
        let sent = f64::from(i) * PERIOD;
        assert!(!film.computer(sent + TRIP));
        assert_eq!(film.frame(sent + TRIP, (sent * 1000.0) as u64, true), None);
    }
    // Still for a second: a film; it ends at the next move.
    assert!(play(&mut film, 90, 125).is_some());
    assert!(film.computer(125.0 * PERIOD + TRIP));
    assert!(!film.on());
    assert_eq!(film.left(), "the computer's cursor moved");
}

#[test]
fn few_or_uneven_frames_are_no_film() {
    // 15 a second.
    let mut slow = Film::default();
    for i in 0..60u32 {
        let sent = f64::from(i) * 66.0;
        assert_eq!(slow.frame(sent + TRIP, (sent * 1000.0) as u64, true), None);
    }
    // Bursts, as scrolling makes: three frames 8 ms apart, then 80 ms.
    let mut bursts = Film::default();
    let mut sent = 0.0;
    for i in 0..120u32 {
        sent += if i % 3 == 0 { 80.0 } else { 8.0 };
        let due = bursts.frame(sent + TRIP, (sent * 1000.0) as u64, true);
        assert_eq!(due, None);
    }
    // Frames that carry no video, as a still screen's.
    let mut still = Film::default();
    for i in 0..90u32 {
        let sent = f64::from(i) * PERIOD;
        let due = still.frame(sent + TRIP, (sent * 1000.0) as u64, false);
        assert_eq!(due, None);
    }
    // A film of 24 pictures a second from a 60 Hz screen: 33 and 50 ms.
    let mut pulled = Film::default();
    let (mut sent, mut due) = (0.0, None);
    for i in 0..40u32 {
        sent += if i % 2 == 0 { 33.3 } else { 50.0 };
        due = pulled.frame(sent + TRIP, (sent * 1000.0) as u64, true);
    }
    assert!(due.is_some());
}

#[test]
fn the_delay_grows_little_by_little_to_the_shortest_on_a_steady_link() {
    let mut film = Film::default();
    play(&mut film, 0, 31);
    let first = film.delay_ms();
    assert!(first <= UP * PERIOD + 0.01, "no pause on entering: {first}");
    let due = play(&mut film, 31, 60).unwrap();
    assert!((film.delay_ms() - MIN_MS).abs() < 0.01);
    // Due the delay after its stamp, on the browser's clock.
    assert!((due - (59.0 * PERIOD + TRIP + MIN_MS)).abs() < 0.01);
}

#[test]
fn a_burst_after_a_pause_of_the_link_plays_out_at_the_cadence() {
    let mut film = Film::default();
    play(&mut film, 0, 90);
    // The link holds 100 ms: frames 90 to 92 arrive together.
    let arrive = 92.0 * PERIOD + TRIP;
    let dues: Vec<f64> = (90..93u32)
        .map(|i| {
            let sent = f64::from(i) * PERIOD;
            film.frame(arrive, (sent * 1000.0) as u64, true).unwrap()
        })
        .collect();
    for pair in dues.windows(2) {
        let apart = pair[1] - pair[0];
        // The cadence, stretched while the delay grows to cover the pause.
        let stretched = PERIOD * (1.0 + UP) + 0.01;
        assert!((PERIOD..=stretched).contains(&apart), "{apart} ms apart");
    }
    // The delay then covers what the link did: 67 ms late, and the margin.
    play(&mut film, 93, 150);
    let late = 2.0 * PERIOD;
    assert!((film.delay_ms() - (late + MARGIN_MS)).abs() < 0.5);
}

#[test]
fn the_delay_stays_within_its_bounds_and_follows_the_sound() {
    let mut film = Film::default();
    play(&mut film, 0, 60);
    // A frame 140 ms late: 160 with the margin, the longest at most.
    let sent = 60.0 * PERIOD;
    film.frame(sent + TRIP + 140.0, (sent * 1000.0) as u64, true);
    play(&mut film, 61, 120);
    assert!((film.delay_ms() - MAX_MS).abs() < 0.01);
    // The sound's buffer, where it is longer than the link asks for.
    let mut film = Film::default();
    film.set_audio(Some(110.0));
    play(&mut film, 0, 90);
    assert!((film.delay_ms() - 110.0).abs() < 0.01);
    film.set_audio(None);
    play(&mut film, 90, 180);
    assert!((film.delay_ms() - MIN_MS).abs() < 0.01, "shrinks slowly");
}

#[test]
fn the_delay_allows_for_the_time_the_decoder_takes() {
    let mut film = Film::default();
    assert_eq!(film.lead_ms(), LEAD_MARGIN_MS);
    film.decoded(45.0);
    play(&mut film, 0, 90);
    assert!((film.delay_ms() - (MIN_MS + 45.0)).abs() < 0.01);
    assert_eq!(film.lead_ms(), 45.0 + LEAD_MARGIN_MS);
    // A decoder slow once is not allowed for long, nor without bound.
    film.decoded(400.0);
    assert_eq!(film.lead_ms(), DECODE_MOST_MS + LEAD_MARGIN_MS);
    for _ in 0..200 {
        film.decoded(5.0);
    }
    assert!((film.lead_ms() - (5.0 + LEAD_MARGIN_MS)).abs() < 0.01);
}

#[test]
fn a_pause_longer_than_the_buffer_or_the_end_of_the_video_ends_the_film() {
    let mut film = Film::default();
    play(&mut film, 0, 60);
    // 300 ms late: past what the longest delay covers.
    let sent = 60.0 * PERIOD;
    let due = film.frame(sent + TRIP + 300.0, (sent * 1000.0) as u64, true);
    assert_eq!(due, None);
    assert!(!film.on());
    // The video stops; the still screen's frames go on.
    let mut film = Film::default();
    play(&mut film, 0, 60);
    let last = 59.0 * PERIOD;
    let soon = last + 200.0;
    assert!(film
        .frame(soon + TRIP, (soon * 1000.0) as u64, false)
        .is_some());
    let later = last + 300.0;
    let due = film.frame(later + TRIP, (later * 1000.0) as u64, false);
    assert_eq!(due, None);
    assert!(!film.on());
}

#[test]
fn the_times_given_never_go_back() {
    let mut film = Film::default();
    let mut last = play(&mut film, 0, 60).unwrap();
    // A frame faster than any before moves the fastest trip down.
    for i in 60..120u32 {
        let sent = f64::from(i) * PERIOD;
        let trip = if i == 70 { TRIP - 15.0 } else { TRIP };
        let due = film
            .frame(sent + trip, (sent * 1000.0) as u64, true)
            .unwrap();
        assert!(due >= last, "frame {i}: {due} after {last}");
        last = due;
    }
}
