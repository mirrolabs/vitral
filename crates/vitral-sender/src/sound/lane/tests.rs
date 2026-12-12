// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use std::sync::{Arc, Mutex};

use vitral_proto::AudioCodec;
use vitral_transport::audio_lane::AudioOpener;

use super::*;

/// A lane that keeps what it is given; it opens unless told not to, and
/// takes records until it is told to fail.
#[derive(Clone, Default)]
struct Fake {
    records: Arc<Mutex<Vec<Vec<u8>>>>,
    opened: Arc<Mutex<u32>>,
    refuse: bool,
    fail_after: Option<usize>,
    /// Takes no record for now.
    full: Arc<Mutex<bool>>,
}

impl AudioLaneLink for Fake {
    fn open(&mut self) -> io::Result<()> {
        if self.refuse {
            return Err(io::Error::other("no stream"));
        }
        *self.opened.lock().unwrap() += 1;
        Ok(())
    }

    fn write_record(&mut self, record: &[u8]) -> io::Result<()> {
        let mut records = self.records.lock().unwrap();
        if self.fail_after.is_some_and(|n| records.len() >= n) {
            return Err(io::Error::other("stream reset"));
        }
        records.push(record.to_vec());
        Ok(())
    }

    fn full(&self) -> bool {
        *self.full.lock().unwrap()
    }
}

/// What `vitral_audio::start_message` gives a link.
fn start() -> Message {
    Message::AudioStart {
        codec: AudioCodec::Opus,
        channels: 2,
        frame_us: 10_000,
        key: None,
    }
}

fn packet(seq: u32) -> Message {
    Message::AudioPacket {
        seq,
        captured_us: u64::from(seq) * 10_000,
        data: vec![0xfc, 1, 2],
    }
}

const BOTH: u32 = caps::AUDIO_OPUS | caps::AUDIO_LANE;

/// Sends `msgs` through `lane`; returns what went on the link.
fn send(lane: &mut Lane, msgs: &[Message]) -> Vec<Message> {
    let mut main = Vec::new();
    for msg in msgs {
        lane.route(msg, &mut |m| {
            main.push(m.clone());
            Ok(())
        })
        .unwrap();
    }
    main
}

/// Opens the records the fake lane holds with the keys of `starts`.
fn opened(fake: &Fake, starts: &[Message]) -> Vec<Message> {
    let mut opener = AudioOpener::default();
    for start in starts {
        if let Message::AudioStart { key, .. } = start {
            opener.start(key.as_ref());
        }
    }
    let records = fake.records.lock().unwrap();
    records
        .iter()
        .filter_map(|r| opener.open(r).unwrap())
        .collect()
}

#[test]
fn packets_go_on_the_lane_under_the_key_of_their_start() {
    let fake = Fake::default();
    let mut lane = Lane::new("test", Some(Box::new(fake.clone())), BOTH);
    let owner = Message::AudioOwner {
        state: vitral_proto::audio_owner::HERE,
        name: "phone".into(),
    };
    let main = send(&mut lane, &[owner.clone(), start(), packet(0), packet(1)]);
    assert_eq!(main.len(), 2, "the owner and the start, on the link");
    assert_eq!(main[0], owner);
    let Message::AudioStart { key: Some(_), .. } = main[1] else {
        panic!("the start carries no key");
    };
    assert_eq!(opened(&fake, &main[1..]), [packet(0), packet(1)]);
}

#[test]
fn each_start_has_a_new_key_and_the_lane_opens_once() {
    let fake = Fake::default();
    let mut lane = Lane::new("test", Some(Box::new(fake.clone())), BOTH);
    let main = send(&mut lane, &[start(), packet(0), start(), packet(1)]);
    let keys: Vec<_> = main
        .iter()
        .filter_map(|m| match m {
            Message::AudioStart { key, .. } => *key,
            _ => None,
        })
        .collect();
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0], keys[1]);
    assert_eq!(
        *fake.opened.lock().unwrap(),
        2,
        "asked each time, opened once"
    );
    assert_eq!(opened(&fake, &main), [packet(1)], "the first, replaced");
    let mut opener = AudioOpener::default();
    opener.start(Some(&keys[0]));
    let first = &fake.records.lock().unwrap()[0];
    assert_eq!(opener.open(first).unwrap(), Some(packet(0)));
}

#[test]
fn without_the_lane_negotiated_the_sound_stays_on_the_link() {
    for (link, negotiated) in [
        (Some(Fake::default()), caps::AUDIO_OPUS),
        (Some(Fake::default()), caps::AUDIO_LANE),
        (None, BOTH),
    ] {
        let mut lane = Lane::new("test", link.map(|f| Box::new(f) as _), negotiated);
        let main = send(&mut lane, &[start(), packet(0)]);
        assert_eq!(main, [start(), packet(0)], "as before the lane");
    }
}

#[test]
fn a_lane_that_does_not_open_leaves_the_sound_on_the_link() {
    let fake = Fake {
        refuse: true,
        ..Fake::default()
    };
    let mut lane = Lane::new("test", Some(Box::new(fake.clone())), BOTH);
    let main = send(&mut lane, &[start(), packet(0), start(), packet(1)]);
    assert_eq!(main, [start(), packet(0), start(), packet(1)]);
    assert!(fake.records.lock().unwrap().is_empty());
}

#[test]
fn a_lane_that_fails_starts_the_stream_again_on_the_link() {
    let fake = Fake {
        fail_after: Some(1),
        ..Fake::default()
    };
    let mut lane = Lane::new("test", Some(Box::new(fake.clone())), BOTH);
    let main = send(&mut lane, &[start(), packet(0), packet(1), packet(2)]);
    assert!(matches!(main[0], Message::AudioStart { key: Some(_), .. }));
    assert_eq!(main[1..], [start(), packet(1), packet(2)]);
    assert_eq!(opened(&fake, &main[..1]), [packet(0)]);
    // A later start stays on the link too.
    assert_eq!(send(&mut lane, &[start()]), [start()]);
}

#[test]
fn a_full_lane_drops_packets_and_keeps_the_stream() {
    let fake = Fake::default();
    let mut lane = Lane::new("test", Some(Box::new(fake.clone())), BOTH);
    let mut main = send(&mut lane, &[start(), packet(0)]);
    *fake.full.lock().unwrap() = true;
    main.extend(send(&mut lane, &[packet(1), packet(2)]));
    *fake.full.lock().unwrap() = false;
    main.extend(send(&mut lane, &[packet(3)]));
    assert_eq!(main.len(), 1, "nothing goes to the link, the lane stays");
    // The packets dropped took no number: those after them still open.
    assert_eq!(opened(&fake, &main), [packet(0), packet(3)]);
}
