// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the audio lane's records.

use super::*;
use crate::identity::hex;
use crate::new_lane_key;

/// The key of the test vector of the specification (section 5.18.1): the
/// bytes 0 to 31.
fn vector_key() -> [u8; KEY_LEN] {
    std::array::from_fn(|i| i as u8)
}

fn packet(seq: u32) -> Message {
    Message::AudioPacket {
        seq,
        captured_us: 10_000 * u64::from(seq),
        data: vec![0xfc, 0xff, 0xfe],
    }
}

#[test]
fn records_match_the_test_vector_of_the_specification() {
    let mut sealer = AudioSealer::new(0, &vector_key());
    let first = framed(&sealer.seal(&packet(1)).unwrap()).unwrap();
    let second = framed(&sealer.seal(&packet(2)).unwrap()).unwrap();
    assert_eq!(
        hex(&first),
        "26000000000079b94231adf681d113615c61af404edb074f36ed5a142a7fa32e887a0dc96c022425"
    );
    assert_eq!(
        hex(&second),
        "260000000000fe55f35fb50ae11829b6ae5c5296997b3a832a1e720080fd83a39a3c0f9156336764"
    );
}

#[test]
fn sealed_packets_open_in_order() {
    let key = new_lane_key().unwrap();
    assert_ne!(key, new_lane_key().unwrap(), "each key is new");
    let mut sealer = AudioSealer::new(0, &key);
    let mut opener = AudioOpener::default();
    opener.start(Some(&key));
    for seq in 0..5 {
        let record = sealer.seal(&packet(seq)).unwrap();
        assert_eq!(opener.open(&record).unwrap(), Some(packet(seq)));
    }
    assert!(sealer.seal(&Message::AudioWant { play: true }).is_err());
}

#[test]
fn the_counter_is_implicit_so_a_record_out_of_place_does_not_open() {
    let key = vector_key();
    let mut sealer = AudioSealer::new(0, &key);
    let (a, b) = (
        sealer.seal(&packet(1)).unwrap(),
        sealer.seal(&packet(2)).unwrap(),
    );
    let mut opener = AudioOpener::default();
    opener.start(Some(&key));
    assert!(opener.open(&b).is_err(), "sealed with counter 1, read as 0");
    let mut opener = AudioOpener::default();
    opener.start(Some(&key));
    opener.open(&a).unwrap();
    assert!(opener.open(&a).is_err(), "the same record again");
}

#[test]
fn a_record_altered_or_under_another_key_ends_the_lane() {
    let key = vector_key();
    let record = AudioSealer::new(0, &key).seal(&packet(1)).unwrap();
    for at in [0, 4, record.len() - 1] {
        let mut altered = record.clone();
        altered[at] ^= 1;
        let mut opener = AudioOpener::default();
        opener.start(Some(&key));
        // Its start number changed names a start not received yet: the
        // record is dropped unopened. Any other byte changed fails.
        match at {
            0 => assert_eq!(opener.open(&altered).unwrap(), None),
            _ => assert!(opener.open(&altered).is_err(), "byte {at}"),
        }
    }
    let mut opener = AudioOpener::default();
    opener.start(Some(&new_lane_key().unwrap()));
    assert!(opener.open(&record).is_err());
    let mut opener = AudioOpener::default();
    opener.start(Some(&key));
    assert!(opener.open(&record[..HEADER + TAG]).is_err(), "too short");
    assert!(opener.open(&vec![0; MAX_RECORD + 1]).is_err(), "too long");
}

#[test]
fn each_start_has_its_key_and_its_counter_from_zero() {
    let (first, second) = (new_lane_key().unwrap(), new_lane_key().unwrap());
    let mut old = AudioSealer::new(0, &first);
    let mut new = AudioSealer::new(1, &second);
    let mut opener = AudioOpener::default();
    opener.start(Some(&first));
    assert_eq!(
        opener.open(&old.seal(&packet(0)).unwrap()).unwrap(),
        Some(packet(0))
    );
    // The second stream's first records come before its start: dropped,
    // and counted, so that the counter still matches once it arrives.
    assert_eq!(opener.open(&new.seal(&packet(0)).unwrap()).unwrap(), None);
    assert_eq!(opener.open(&new.seal(&packet(1)).unwrap()).unwrap(), None);
    opener.start(Some(&second));
    assert_eq!(
        opener.open(&new.seal(&packet(2)).unwrap()).unwrap(),
        Some(packet(2))
    );
    // A record of the first stream after the second began went back.
    assert!(opener.open(&old.seal(&packet(1)).unwrap()).is_err());
}

#[test]
fn records_of_a_stream_already_replaced_are_dropped() {
    let (first, second) = (new_lane_key().unwrap(), new_lane_key().unwrap());
    let mut old = AudioSealer::new(0, &first);
    let mut opener = AudioOpener::default();
    opener.start(Some(&first));
    opener.open(&old.seal(&packet(0)).unwrap()).unwrap();
    // Its start arrives on the link while its packets are still on the
    // lane: they are of a stream that ended.
    opener.start(Some(&second));
    assert_eq!(opener.open(&old.seal(&packet(1)).unwrap()).unwrap(), None);
    // A start without a key: the packets come on the link again.
    let mut new = AudioSealer::new(1, &second);
    opener.start(None);
    assert_eq!(opener.open(&new.seal(&packet(0)).unwrap()).unwrap(), None);
}

#[test]
fn the_lane_is_cut_into_records_however_its_bytes_arrive() {
    let key = vector_key();
    let mut sealer = AudioSealer::new(0, &key);
    let mut stream = PREAMBLE.to_vec();
    for seq in 0..3 {
        stream.extend(framed(&sealer.seal(&packet(seq)).unwrap()).unwrap());
    }
    for step in [1, 2, 7, 40, stream.len()] {
        let mut records = Records::default();
        let mut opener = AudioOpener::default();
        opener.start(Some(&key));
        let mut got = Vec::new();
        for chunk in stream.chunks(step) {
            for record in records.push(chunk).unwrap() {
                got.extend(opener.open(&record).unwrap());
            }
        }
        assert_eq!(got, (0..3).map(packet).collect::<Vec<_>>(), "{step}");
    }
    assert!(Records::default().push(b"VTRLSEC1").is_err());
    let mut records = Records::default();
    records.push(&PREAMBLE).unwrap();
    assert!(records.push(&[0, 0]).is_err(), "an empty record");
    let mut records = Records::default();
    records.push(&PREAMBLE).unwrap();
    assert!(
        records.push(&[0xff, 0xff]).is_err(),
        "longer than any packet"
    );
}
