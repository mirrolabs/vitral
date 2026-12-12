// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

/// A packet of 10 ms at device position `index`, recorded when the
/// performance counter read `counter`.
fn info(index: u64, counter: u64, flags: u32) -> BufferInfo {
    BufferInfo::new(flags, index, counter)
}

#[test]
fn packets_are_placed_by_the_device_s_clock_not_when_they_are_read() {
    let start = Instant::now();
    let mut clock = Clock::new(1_000_000, start);
    let read = start + Duration::from_millis(500);
    // Read late, in a burst: each is where the device recorded it.
    let (at, broke) = clock.place(&info(0, 1_000_000, 0), 480, read);
    assert_eq!((at, broke), (start, false));
    let (at, broke) = clock.place(&info(480, 1_100_000, 0), 480, read);
    assert_eq!((at, broke), (start + Duration::from_millis(10), false));
    // The position jumps: a break, placed by its time.
    let (at, broke) = clock.place(&info(4800, 1_900_000, 0), 480, read);
    assert_eq!((at, broke), (start + Duration::from_millis(90), true));
    // WASAPI says so itself.
    let discontinuity = 0x1;
    let (_, broke) = clock.place(&info(5280, 1_950_000, discontinuity), 480, read);
    assert!(broke);
    // No time: when it was read, less its length.
    let (at, _) = clock.place(&info(5760, 0, 0), 480, read);
    assert_eq!(at, read - Duration::from_millis(10));
    // Never later than it could be read.
    let (at, _) = clock.place(&info(6240, 9_000_000, 0), 480, read);
    assert_eq!(at, read - Duration::from_millis(10));
}

#[test]
fn zero_audio_clock_anchors_from_first_packet_and_tightens_on_prompt_reads() {
    let start = Instant::now();
    let mut clock = Clock::new(0, start);
    // A packet with no timestamp leaves the clock unanchored.
    let (at, broke) = clock.place(&info(0, 0, 0), 480, start + Duration::from_millis(12));
    assert_eq!((at, broke), (start + Duration::from_millis(2), false));
    // First timestamped packet read 8 ms late (large boot QPC, e.g. 5000 s).
    let qpc0 = 50_000_000_000u64;
    let (at, broke) = clock.place(&info(480, qpc0, 0), 480, start + Duration::from_millis(18));
    assert_eq!((at, broke), (start + Duration::from_millis(8), false));
    // Second packet (+10 ms) read promptly (1 ms delay): anchor tightens.
    let (at, broke) = clock.place(
        &info(960, qpc0 + 100_000, 0),
        480,
        start + Duration::from_millis(21),
    );
    assert_eq!((at, broke), (start + Duration::from_millis(11), false));
    // Subsequent packets read with heavy polling jitter land on exact 10 ms steps.
    let (at, broke) = clock.place(
        &info(1440, qpc0 + 200_000, 0),
        480,
        start + Duration::from_millis(42),
    );
    assert_eq!((at, broke), (start + Duration::from_millis(21), false));
    let (at, broke) = clock.place(
        &info(1920, qpc0 + 300_000, 0),
        480,
        start + Duration::from_millis(46),
    );
    assert_eq!((at, broke), (start + Duration::from_millis(31), false));
    // An implausible future timestamp clamps without corrupting the anchor.
    let (at, _) = clock.place(
        &info(2400, qpc0 + 5_000_000, 0),
        480,
        start + Duration::from_millis(55),
    );
    assert_eq!(at, start + Duration::from_millis(45));
    let (at, _) = clock.place(
        &info(2880, qpc0 + 400_000, 0),
        480,
        start + Duration::from_millis(65),
    );
    assert_eq!(at, start + Duration::from_millis(41));
}

#[test]
fn inferred_clock_keeps_framer_continuous_under_polling_jitter() {
    let start = Instant::now();
    let mut clock = Clock::new(0, start);
    let mut framer = crate::frames::Framer::default();
    let qpc0 = 2_450_000_000_000u64; // ~68 hours uptime in 100 ns units
    let delays_ms = [8u64, 1, 14, 4, 15, 2, 13, 6, 15, 3, 12, 1, 14, 5, 11, 2];
    for (i, &delay) in delays_ms.iter().enumerate() {
        let index = (i as u64) * 480;
        let qpc = qpc0 + (i as u64) * 100_000;
        let now = start + Duration::from_millis((i as u64) * 10 + 10 + delay);
        let flags = u32::from(i == 0); // WASAPI sets discontinuity on packet 0
        let (at, discontinuity) = clock.place(&info(index, qpc, flags), 480, now);
        framer.push(
            Chunk {
                at,
                samples: vec![0.1; 480 * CHANNELS],
                discontinuity,
            },
            now,
        );
    }
    assert_eq!(framer.stats.placed, 0);
}

#[test]
fn loopback_mode_uses_at_least_100ms_buffer_for_events_and_polling() {
    assert!(matches!(
        loopback_mode(100_000, true),
        StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: BUFFER_HNS,
        }
    ));
    assert!(matches!(
        loopback_mode(100_000, false),
        StreamMode::PollingShared {
            autoconvert: true,
            buffer_duration_hns: BUFFER_HNS,
        }
    ));
    assert!(matches!(
        loopback_mode(2_000_000, true),
        StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 2_000_000,
        }
    ));
    assert!(matches!(
        loopback_mode(0, false),
        StreamMode::PollingShared {
            autoconvert: true,
            buffer_duration_hns: BUFFER_HNS,
        }
    ));
}

#[test]
fn unindexed_process_loopback_clock_keeps_framer_continuous_with_zero_index() {
    let start = Instant::now();
    let mut clock = Clock::unindexed();
    let mut framer = crate::frames::Framer::default();
    let qpc0 = 25_000_000_000u64;
    // Process loopback reports BufferInfo::index == 0 on every packet.
    for i in 0..20u64 {
        let now = start + Duration::from_millis(i * 10 + 12);
        let (at, discontinuity) = clock.place(&info(0, qpc0 + i * 100_000, 0), 480, now);
        assert!(!discontinuity);
        framer.push(
            Chunk {
                at,
                samples: vec![0.1; 480 * CHANNELS],
                discontinuity,
            },
            now,
        );
    }
    assert_eq!(framer.stats.placed, 0);
    // Explicit WASAPI discontinuity flags are still honored.
    let (_, broke) = clock.place(
        &info(0, qpc0 + 2_000_000, 0x1),
        480,
        start + Duration::from_millis(212),
    );
    assert!(broke);
}
