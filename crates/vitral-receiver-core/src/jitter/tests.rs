// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: a player simulated at the sound card's pace.

use super::*;

/// A stream of 10 ms packets, sent as captured over a link of 15 ms, and a
/// player that says what it holds every 10 ms.
struct Sim {
    jitter: Jitter,
    now: f64,
    /// Sound the player holds, in ms, and whether it plays.
    held: f64,
    playing: bool,
    ran_dry: bool,
    /// Packets concealed by their deadline.
    concealed: u32,
}

const LINK_MS: f64 = 15.0;

impl Sim {
    fn new() -> Self {
        Self {
            jitter: Jitter::new(10_000, PAGE_LAG_MS),
            now: 0.0,
            held: 0.0,
            playing: false,
            ran_dry: false,
            concealed: 0,
        }
    }

    /// Lets `ms` pass in steps of 1 ms: the player plays, speaks every 10
    /// ms, and deadlines are kept.
    fn run(&mut self, ms: u32) {
        for _ in 0..ms {
            self.now += 1.0;
            if self.playing {
                self.held -= 1.0;
                if self.held <= 0.0 {
                    (self.held, self.playing, self.ran_dry) = (0.0, false, true);
                }
            } else if self.held >= self.jitter.target_ms() {
                self.playing = true;
            }
            if self.now % 10.0 == 0.0 {
                let ran_dry = std::mem::take(&mut self.ran_dry);
                self.jitter
                    .heard(self.held, self.playing, ran_dry, self.now);
            }
            if self.jitter.due_in(self.now) == Some(0.0) && self.jitter.deadline(self.now) {
                self.concealed += 1;
                self.held += 10.0;
            }
        }
    }

    /// Packet `seq`, captured `seq * 10` ms after the start, arrives now.
    fn arrive(&mut self, seq: u32, len: usize) -> Plan {
        let plan = self
            .jitter
            .packet(seq, u64::from(seq) * 10_000, len, self.now + LINK_MS);
        self.held += 10.0 * f64::from(plan.conceal + u32::from(plan.decode));
        plan
    }

    /// Packets `from..to`, each as it is captured.
    fn steady(&mut self, from: u32, to: u32) {
        for seq in from..to {
            self.run(10);
            assert_eq!(self.arrive(seq, 100), decoded(), "packet {seq}");
        }
    }
}

fn decoded() -> Plan {
    Plan {
        conceal: 0,
        decode: true,
    }
}

#[test]
fn a_steady_stream_plays_without_concealing_and_its_buffer_stays_small() {
    let mut sim = Sim::new();
    sim.steady(0, 1500);
    assert_eq!(sim.concealed, 0);
    assert_eq!(sim.jitter.stats.underruns, 0);
    assert_eq!(sim.jitter.stats.late, 0);
    assert_eq!(sim.jitter.target_ms(), MIN_MS, "shrinks to the least");
    assert!(sim.held <= 40.0, "{} ms held", sim.held);
}

#[test]
fn packets_the_sender_dropped_are_concealed_before_the_next() {
    let mut sim = Sim::new();
    sim.steady(0, 10);
    // Packets 10 and 11 never come; 12 comes in its time. What the player
    // ran short of meanwhile was concealed at its deadline.
    sim.run(30);
    let plan = sim.arrive(12, 100);
    assert!(plan.decode);
    assert_eq!(plan.conceal + sim.concealed, 2);
    assert_eq!(sim.jitter.stats.lost, u64::from(plan.conceal));
    assert_eq!(sim.jitter.stats.underruns, 0);
}

#[test]
fn a_late_packet_is_concealed_in_time_then_played_late_and_the_buffer_grows() {
    let mut sim = Sim::new();
    sim.steady(0, 100);
    // Packet 100 is held up for 60 ms: the player is about to run dry.
    sim.run(70);
    assert!(sim.concealed >= 1, "concealed in time");
    assert_eq!(sim.jitter.stats.underruns, 0, "never ran dry");
    // The packet concealed last comes now and is played late; any older
    // one is dropped.
    let concealed_last = 99 + sim.concealed;
    for seq in 100..concealed_last {
        assert!(!sim.arrive(seq, 100).decode, "packet {seq} dropped");
    }
    assert_eq!(sim.arrive(concealed_last, 100), decoded());
    assert!(sim.jitter.stats.late >= 1);
    assert!(
        sim.jitter.target_ms() >= 60.0,
        "grew to {} ms",
        sim.jitter.target_ms()
    );
    // Then the stream goes on as before.
    assert_eq!(sim.arrive(concealed_last + 1, 100), decoded());
}

#[test]
fn a_stall_longer_than_the_buffer_is_concealed_and_its_burst_resumes_after_it() {
    let mut sim = Sim::new();
    sim.steady(0, 100);
    // The link holds packets 100 on for 150 ms, then delivers them at once.
    sim.run(150);
    assert!(sim.concealed > 6, "{} concealed", sim.concealed);
    assert!(!sim.jitter.silent(), "still awaited");
    assert_eq!(sim.jitter.stats.underruns, 0, "never ran dry");
    let concealed_last = 99 + sim.concealed;
    for seq in 100..concealed_last {
        assert!(!sim.arrive(seq, 100).decode, "packet {seq} dropped");
    }
    for seq in concealed_last..concealed_last + 5 {
        assert_eq!(sim.arrive(seq, 100), decoded(), "packet {seq}");
    }
}

#[test]
fn silence_is_neither_concealed_nor_late() {
    let mut sim = Sim::new();
    sim.steady(0, 50);
    // Silence begins: one packet of a byte, then nothing for 400 ms.
    sim.run(10);
    assert_eq!(sim.arrive(50, 1), decoded());
    assert!(sim.jitter.silent());
    sim.run(400);
    assert_eq!(sim.concealed, 0);
    assert_eq!(sim.jitter.due_in(sim.now), None);
    // The next packet was captured 400 ms later: not late.
    let target = sim.jitter.target_ms();
    let plan = sim.jitter.packet(51, 910_000, 80, sim.now + LINK_MS);
    assert_eq!(plan, decoded());
    assert!(!sim.jitter.silent());
    assert_eq!(sim.jitter.stats.late, 0);
    assert!(sim.jitter.target_ms() <= target);
}

#[test]
fn delayed_dtx_comfort_noise_bursts_do_not_inflate_the_buffer() {
    let mut sim = Sim::new();
    sim.steady(0, 50);
    // Enter silence with a 1-byte DTX packet.
    sim.run(10);
    assert_eq!(sim.arrive(50, 1), decoded());
    assert!(sim.jitter.silent());
    let before = sim.jitter.target_ms();
    let mut seq = 51u32;
    // Simulate periodic Opus DTX comfort-noise updates (3-byte CNG followed
    // 10 ms later by a 1-byte DTX marker) delayed by 90 ms (e.g. sender
    // quiet sleep or Wi-Fi DTIM wakeup) over 12 seconds of silence.
    for _ in 0..30 {
        sim.run(400);
        let cng_captured_us = (sim.now as u64 - 90) * 1000;
        let dtx_captured_us = (sim.now as u64 - 80) * 1000;
        assert_eq!(
            sim.jitter
                .packet(seq, cng_captured_us, 3, sim.now + LINK_MS),
            decoded()
        );
        seq += 1;
        assert_eq!(
            sim.jitter
                .packet(seq, dtx_captured_us, 1, sim.now + LINK_MS),
            decoded()
        );
        seq += 1;
        assert!(sim.jitter.silent());
    }
    assert_eq!(sim.jitter.stats.late, 0);
    assert_eq!(sim.concealed, 0);
    assert_eq!(sim.jitter.stats.underruns, 0);
    assert!(
        sim.jitter.target_ms() <= before,
        "buffer grew from {before} ms to {} ms",
        sim.jitter.target_ms()
    );
}

#[test]
fn the_next_packet_is_due_with_the_fade_and_the_receivers_lag_left() {
    for (lag, low) in [(NATIVE_LAG_MS, 4.0), (PAGE_LAG_MS, 15.0)] {
        let mut j = Jitter::new(10_000, lag);
        j.packet(0, 0, 100, 0.0);
        j.heard(30.0, true, false, 0.0);
        assert_eq!(j.due_in(0.0), Some(30.0 - low));
        assert!(!j.deadline(29.0 - low));
        assert!(j.deadline(30.0 - low));
    }
}

#[test]
fn a_player_that_ran_dry_makes_the_buffer_longer() {
    let mut j = Jitter::new(10_000, PAGE_LAG_MS);
    j.packet(0, 0, 100, 0.0);
    j.heard(0.0, false, true, 10.0);
    assert_eq!(j.target_ms(), START_MS + 10.0);
    assert_eq!(j.stats.underruns, 1);
}

#[test]
fn packet_numbers_wrap_and_far_jumps_start_again() {
    let mut j = Jitter::new(10_000, PAGE_LAG_MS);
    assert_eq!(j.packet(u32::MAX, 0, 100, 0.0), decoded());
    assert_eq!(j.packet(0, 10_000, 100, 10.0), decoded(), "wraps");
    assert_eq!(j.packet(5000, 20_000, 100, 20.0), decoded(), "a new start");
    assert_eq!(j.packet(5001, 30_000, 100, 30.0), decoded());
    assert_eq!(j.stats.lost, 0);
}

#[test]
fn a_sender_gone_quiet_is_concealed_only_briefly() {
    let mut sim = Sim::new();
    sim.steady(0, 50);
    sim.run(500);
    assert_eq!(sim.concealed, MAX_CONCEALED);
    assert!(sim.jitter.silent());
}

#[test]
fn the_buffer_never_grows_past_its_longest() {
    let mut j = Jitter::new(10_000, PAGE_LAG_MS);
    j.packet(0, 0, 100, 0.0);
    j.packet(1, 10_000, 100, 5000.0);
    assert_eq!(j.target_ms(), MAX_MS);
    for _ in 0..100 {
        j.heard(0.0, false, true, 6000.0);
    }
    assert_eq!(j.target_ms(), MAX_MS);
}

#[test]
fn the_note_says_the_buffer_and_what_was_concealed() {
    let mut j = Jitter::new(10_000, PAGE_LAG_MS);
    j.packet(0, 0, 100, 0.0);
    j.packet(3, 30_000, 100, 30.0);
    assert_eq!(
        j.note(),
        "buffer 30 ms, 2 packets, 2 lost and 0 late concealed, 0 came late, 0 underruns"
    );
}

#[test]
fn a_high_buffer_recovers_quickly_once_the_link_settles() {
    let mut sim = Sim::new();
    sim.steady(0, 50);
    // An isolated 180 ms Wi-Fi spike inflates the jitter target near MAX_MS.
    sim.run(10);
    sim.jitter
        .packet(50, 500_000, 100, sim.now + LINK_MS + 180.0);
    assert!(
        sim.jitter.target_ms() >= 180.0,
        "expected spike target >= 180 ms, got {}",
        sim.jitter.target_ms()
    );
    // After 25 s of steady on-time packets, the buffer recovers back to <= 50 ms
    // instead of lingering above 150 ms for minutes.
    sim.steady(51, 2551);
    assert!(
        sim.jitter.target_ms() <= 50.0,
        "buffer should recover within 25 s, still {} ms",
        sim.jitter.target_ms()
    );
}

#[test]
fn recurring_wifi_jitter_raises_floor_and_stops_underrun_sawtooth() {
    let mut sim = Sim::new();
    sim.steady(0, 50);
    // First 70 ms burst: grows buffer, no floor yet (could be isolated).
    sim.run(10);
    sim.jitter
        .packet(50, 500_000, 100, sim.now + LINK_MS + 70.0);
    // Steady for 10 s: shrinks back down toward 45 ms.
    sim.steady(51, 1051);
    // Second 70 ms burst within 30 s: raises adaptive floor to ~75 ms.
    sim.run(10);
    sim.jitter
        .packet(1051, 10_510_000, 100, sim.now + LINK_MS + 70.0);
    let late_after_two = sim.jitter.stats.late;
    // Subsequent 70 ms bursts every 10 s are absorbed without plunging back to 45 ms!
    let mut seq = 1052u32;
    for _ in 0..4 {
        sim.steady(seq, seq + 999);
        seq += 999;
        assert!(
            sim.jitter.target_ms() >= 70.0 && sim.jitter.target_ms() <= FLOOR_CAP_MS,
            "adaptive floor should hold target around 75 ms, got {}",
            sim.jitter.target_ms()
        );
        sim.run(10);
        sim.jitter
            .packet(seq, u64::from(seq) * 10_000, 100, sim.now + LINK_MS + 70.0);
        seq += 1;
    }
    assert_eq!(
        sim.jitter.stats.late, late_after_two,
        "recurring bursts should be absorbed cleanly by adaptive floor"
    );
    // Once the link stays quiet for 2 minutes, the floor decays back down to MIN_MS.
    sim.steady(seq, seq + 18_000);
    assert_eq!(sim.jitter.target_ms(), MIN_MS);
}

mod wifi;
