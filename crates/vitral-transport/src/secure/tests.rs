// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::*;
use std::net::TcpListener;
use std::thread;

use crate::testing::Code;

/// Connects a sender and a receiver; returns both results and stores.
fn link(
    sender: (&Identity, TrustStore, &'static str),
    receiver: (&Identity, TrustStore, &'static str),
) -> (
    io::Result<SecureLink>,
    io::Result<SecureLink>,
    TrustStore,
    TrustStore,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (r_id, mut r_trust, r_code) = (receiver.0.clone(), receiver.1, receiver.2);
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let result = establish(
            stream,
            Side::Receiver,
            &r_id,
            &mut r_trust,
            &mut Code(r_code),
            "receiver",
        );
        (result, r_trust)
    });
    let (s_id, mut s_trust, s_code) = sender;
    let stream = TcpStream::connect(addr).unwrap();
    let result = establish(
        stream,
        Side::Sender,
        s_id,
        &mut s_trust,
        &mut Code(s_code),
        "sender",
    );
    let (r_result, r_trust) = server.join().unwrap();
    (result, r_result, s_trust, r_trust)
}

#[test]
fn pairing_then_reconnecting_without_a_code() {
    let (s, r) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let (sl, rl, s_trust, r_trust) = link(
        (&s, TrustStore::in_memory(), "123456"),
        (&r, TrustStore::in_memory(), "123 456"),
    );
    let (mut sl, mut rl) = (sl.unwrap(), rl.unwrap());
    assert!(sl.peer.paired_now && rl.peer.paired_now);
    assert_eq!(sl.peer.name, "receiver");
    assert_eq!(rl.peer.fingerprint, s.fingerprint());
    assert!(s_trust.contains(&r.public_key(), Side::Receiver));
    assert!(r_trust.contains(&s.public_key(), Side::Sender));

    // Messages of every size, including ones split across records.
    let big = Message::LayerUpdate {
        layer: 1,
        rect: vitral_proto::Rect::new(0, 0, 400, 100),
        encoding: vitral_proto::Encoding::Raw,
        data: (0..160_000u32).map(|i| i as u8).collect(),
    };
    for msg in [Message::LayerDestroy { layer: 9 }, big] {
        sl.writer.send(&msg).unwrap();
        sl.writer.flush().unwrap();
        assert_eq!(rl.reader.recv().unwrap(), Some(msg));
    }
    sl.writer.close().unwrap();
    assert_eq!(rl.reader.recv().unwrap(), None);

    // Trusted both ways: no code is needed, a wrong one is ignored.
    let (sl, rl, _, _) = link((&s, s_trust, "000000"), (&r, r_trust, "999999"));
    assert!(!sl.unwrap().peer.paired_now);
    assert!(!rl.unwrap().peer.paired_now);
}

#[test]
fn a_wrong_code_pairs_nothing() {
    let (s, r) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let (sl, rl, s_trust, r_trust) = link(
        (&s, TrustStore::in_memory(), "111111"),
        (&r, TrustStore::in_memory(), "222222"),
    );
    assert_eq!(sl.err().unwrap().kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(rl.err().unwrap().kind(), io::ErrorKind::PermissionDenied);
    assert!(!s_trust.contains(&r.public_key(), Side::Receiver));
    assert!(!r_trust.contains(&s.public_key(), Side::Sender));
}

#[test]
fn failed_pairings_pause_pairing_but_not_paired_devices() {
    let (s, r) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let mut r_trust = TrustStore::in_memory();
    for _ in 0..3 {
        assert_eq!(r_trust.pairing_paused(), None);
        let (_, rl, _, trust) = link(
            (&s, TrustStore::in_memory(), "111111"),
            (&r, r_trust, "222222"),
        );
        assert!(rl.is_err());
        r_trust = trust;
    }
    assert!(r_trust.pairing_paused().is_some());
    // Now even the right code is refused, before any code is tested.
    let (sl, rl, _, mut r_trust) = link(
        (&s, TrustStore::in_memory(), "222222"),
        (&r, r_trust, "222222"),
    );
    assert!(sl.is_err());
    assert!(rl.err().unwrap().to_string().contains("paused"));
    // A device paired earlier connects all the same.
    let mut s_trust = TrustStore::in_memory();
    s_trust
        .add(r.public_key(), Side::Receiver, "receiver")
        .unwrap();
    r_trust.add(s.public_key(), Side::Sender, "sender").unwrap();
    let (sl, rl, _, _) = link((&s, s_trust, "0"), (&r, r_trust, "0"));
    assert!(sl.is_ok() && rl.is_ok());
}

#[test]
fn a_peer_that_leaves_after_seeing_the_proof_has_spent_a_guess() {
    use crate::handshake::Handshake;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    // A sender that guesses a code, reads the receiver's proof and
    // leaves without sending its own.
    let guesser = thread::spawn(move || {
        let stream = TcpStream::connect(addr).unwrap();
        let mut reader = StreamRecords(BufReader::new(Timed::new(
            stream.try_clone().unwrap(),
            None,
        )));
        let mut writer = StreamRecords(BufWriter::new(stream));
        writer.0.write_all(&PREAMBLE).unwrap();
        let mut preamble = [0u8; 8];
        reader.0.read_exact(&mut preamble).unwrap();
        let id = Identity::generate().unwrap();
        let trust = TrustStore::in_memory();
        let mut hs = Handshake::new(Side::Sender, &id, "guesser", None).unwrap();
        while !hs.code_tested() {
            for record in hs.take_output() {
                writer.write_record(&record).unwrap();
            }
            writer.flush().unwrap();
            let record = reader.read_record().unwrap().unwrap();
            if hs.receive(&record, &trust).unwrap() == Status::NeedsCode {
                hs.enter_code("000000").unwrap();
            }
        }
        // Its own proof is never sent.
    });
    let (stream, _) = listener.accept().unwrap();
    let id = Identity::generate().unwrap();
    let mut trust = TrustStore::in_memory();
    trust.pairing_failed();
    trust.pairing_failed();
    let result = establish(
        stream,
        Side::Receiver,
        &id,
        &mut trust,
        &mut Code("123456"),
        "receiver",
    );
    guesser.join().unwrap();
    // The link just ends (how depends on the system), with no wrong
    // proof to refuse: the guess counts all the same.
    assert_ne!(
        result.err().unwrap().kind(),
        io::ErrorKind::PermissionDenied
    );
    assert!(trust.pairing_paused().is_some(), "the guess was counted");
}

#[test]
fn a_silent_peer_is_given_up_at_the_deadline() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let _silent = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (stream, _) = listener.accept().unwrap();
    let deadline = Instant::now() + Duration::from_millis(50);
    let mut timed = Timed::new(stream, Some(deadline));
    let err = timed.read(&mut [0u8; 1]).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    assert!(Instant::now() >= deadline);
}

#[test]
fn an_unknown_device_must_pair_even_if_the_other_side_trusts_it() {
    let (s, r) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let mut r_trust = TrustStore::in_memory();
    r_trust.add(s.public_key(), Side::Sender, "sender").unwrap();
    // The sender forgot the receiver: pairing runs again and needs the code.
    let (sl, rl, _, _) = link(
        (&s, TrustStore::in_memory(), "000000"),
        (&r, r_trust, "123456"),
    );
    assert!(sl.is_err() && rl.is_err());
}

#[test]
fn a_plaintext_peer_is_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let client = thread::spawn(move || {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream.write_all(&[0u8; 64]).unwrap();
    });
    let (stream, _) = listener.accept().unwrap();
    let id = Identity::generate().unwrap();
    let result = establish(
        stream,
        Side::Receiver,
        &id,
        &mut TrustStore::in_memory(),
        &mut Code("123456"),
        "receiver",
    );
    assert!(result.is_err());
    client.join().unwrap();
}

#[test]
fn codes_are_six_digits() {
    for _ in 0..100 {
        let code = random_code().unwrap();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
    }
}

#[test]
fn stray_lines_do_not_count_as_a_code() {
    let mut input = io::Cursor::new("\n12 34\n123 456\n");
    let mut output = Vec::new();
    assert_eq!(read_code(&mut input, &mut output).unwrap(), "123456");
    let shown = String::from_utf8(output).unwrap();
    assert_eq!(shown.matches("Pairing code").count(), 3);
    assert_eq!(shown.matches("six digits").count(), 1);
    let err = read_code(&mut io::Cursor::new(""), &mut Vec::new()).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn a_peer_of_the_older_handshake_is_refused_without_fallback() {
    for side in [Side::Receiver, Side::Sender] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        // An earlier version sends its preamble, then reads this side's.
        let old = thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).unwrap();
            stream.write_all(b"VTRLSEC1").unwrap();
            let mut theirs = [0u8; 8];
            stream.read_exact(&mut theirs).unwrap();
            theirs
        });
        let (stream, _) = listener.accept().unwrap();
        let id = Identity::generate().unwrap();
        let mut trust = TrustStore::in_memory();
        let err = establish(stream, side, &id, &mut trust, &mut Code("123456"), "new")
            .err()
            .unwrap();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData, "{err}");
        assert_eq!(old.join().unwrap(), PREAMBLE);
    }
}

/// Records over a channel, whose reads time out when nothing came for a
/// moment, as a socket's do at their deadline.
struct Channel(std::sync::mpsc::Receiver<Vec<u8>>);

impl RecordRead for Channel {
    fn read_record(&mut self) -> io::Result<Option<Vec<u8>>> {
        match self.0.recv_timeout(Duration::from_millis(200)) {
            Ok(record) => Ok(Some(record)),
            Err(_) => Err(io::Error::new(io::ErrorKind::TimedOut, "silent")),
        }
    }
}

struct ChannelWrite(std::sync::mpsc::Sender<Vec<u8>>);

impl RecordWrite for ChannelWrite {
    fn write_record(&mut self, record: &[u8]) -> io::Result<()> {
        let _ = self.0.send(record.to_vec());
        Ok(())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn close(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_code_shown_that_nobody_types_counts_as_a_failure() {
    use crate::handshake::Handshake;
    use std::sync::mpsc;
    // A sender that comes as far as the code and then says nothing, as one
    // that only holds the receiver: once the receiver gives up, it counts as
    // a failed pairing, so that pairing pauses after a few and paired
    // senders get through.
    let (to_receiver, from_sender) = mpsc::channel();
    let (to_sender, from_receiver) = mpsc::channel::<Vec<u8>>();
    let (done, finished) = mpsc::channel::<()>();
    let silent = thread::spawn(move || {
        let id = Identity::generate().unwrap();
        let trust = TrustStore::in_memory();
        let mut hs = Handshake::new(Side::Sender, &id, "silent", None).unwrap();
        loop {
            for record in hs.take_output() {
                to_receiver.send(record).unwrap();
            }
            let record = from_receiver.recv().unwrap();
            if hs.receive(&record, &trust).unwrap() == Status::NeedsCode {
                break;
            }
        }
        // Holds the link open, typing nothing.
        let _ = finished.recv();
        drop(to_receiver);
    });
    let id = Identity::generate().unwrap();
    let mut trust = TrustStore::in_memory();
    trust.pairing_failed();
    trust.pairing_failed();
    let local = LocalEnd {
        side: Side::Receiver,
        identity: &id,
        name: "receiver",
    };
    let result = establish_records(
        Box::new(Channel(from_sender)),
        Box::new(ChannelWrite(to_sender)),
        &local,
        &mut trust,
        &mut Code("123456"),
    );
    let _ = done.send(());
    silent.join().unwrap();
    assert_eq!(result.err().unwrap().kind(), io::ErrorKind::TimedOut);
    assert!(trust.pairing_paused().is_some(), "the silence was counted");
}
