// SPDX-License-Identifier: AGPL-3.0-only
//! The receiver must reproduce every frame of every scenario exactly, through
//! an in-memory link and through a real TCP connection, whatever optional
//! features the two peers negotiate.

use std::net::TcpListener;
use std::thread;

use vitral_codec::Policy;
use vitral_engine::{EngineConfig, EngineError};
use vitral_proto::{caps, Encoding, Message};
use vitral_receiver_core::{Event, Limits, Receiver, ReceiverError};
use vitral_tools::baseline::FlatDriver;
use vitral_tools::driver::{LayeredDriver, OUTPUT};
use vitral_tools::scene::{Scenario, Scene, StepInfo};
use vitral_transport::{memory, tcp, MessageReader, MessageWriter};

const W: u32 = 640;
const H: u32 = 360;

/// Every combination of optional features a receiver may announce.
const RECEIVER_CAPS: [u32; 4] = [caps::ALL, caps::LZ4, caps::LAYER_COPY, 0];

/// Runs 30 frames of `scenario` and checks every one. Returns how many
/// messages used LZ4, filtered or not, and how many were in-layer copies.
fn run_in_memory(scenario: Scenario, policy: Policy, receiver_caps: u32) -> (usize, usize) {
    let mut scene = Scene::new(W, H);
    let mut driver = LayeredDriver::new(EngineConfig {
        policy,
        max_update_bytes: 64 * 1024,
        ..EngineConfig::default()
    });
    let (mut tx, mut rx) = memory::pair();
    let mut receiver = Receiver::with_caps(Limits::default(), receiver_caps);

    tx.send(&driver.hello()).unwrap();
    let negotiated = driver.accept_hello(&receiver.hello()).unwrap();
    let (mut lz4, mut copies) = (0, 0);
    for frame in 0..30u64 {
        let info = if frame == 0 {
            Default::default()
        } else {
            scene.step(scenario)
        };
        for msg in driver.frame(&scene, info, frame).unwrap() {
            tx.send(&msg).unwrap();
        }
        while let Some(msg) = rx.try_recv().unwrap() {
            match &msg {
                Message::LayerUpdate {
                    encoding: Encoding::Lz4 | Encoding::Lz4Sub | Encoding::Packed,
                    ..
                } => lz4 += 1,
                Message::LayerCopy { .. } => copies += 1,
                _ => {}
            }
            receiver.handle(msg).unwrap();
        }
        assert!(
            receiver.output(OUTPUT).unwrap().pixels == scene.compose(),
            "{scenario} frame {frame} differs (negotiated {negotiated:#x})"
        );
    }
    assert_eq!(receiver.negotiated(), Some(negotiated));
    (lz4, copies)
}

#[test]
fn every_scenario_is_reproduced_exactly() {
    for scenario in Scenario::ALL {
        run_in_memory(scenario, Policy::PreferLz4, caps::ALL);
        run_in_memory(scenario, Policy::RawOnly, caps::ALL);
    }
}

#[test]
fn every_negotiated_feature_set_is_reproduced_exactly() {
    for receiver_caps in RECEIVER_CAPS {
        let (lz4, copies) = run_in_memory(Scenario::Scrolling, Policy::PreferLz4, receiver_caps);
        // Features the receiver declined never appear on the link.
        assert_eq!(lz4 > 0, receiver_caps & caps::LZ4 != 0);
        assert_eq!(copies > 0, receiver_caps & caps::LAYER_COPY != 0);
    }
}

#[test]
fn a_sender_without_lz4_never_sends_lz4() {
    let (lz4, _) = run_in_memory(Scenario::Scrolling, Policy::RawOnly, caps::ALL);
    assert_eq!(lz4, 0);
}

/// Accepts one sender and plays the receiver until the link closes. Returns
/// the last composed picture.
fn serve_one(listener: TcpListener, receiver_caps: u32) -> Result<Vec<u32>, ReceiverError> {
    let (mut writer, mut reader) = tcp::accept_one(&listener).unwrap();
    let mut receiver = Receiver::with_caps(Limits::default(), receiver_caps);
    writer.send(&receiver.hello()).unwrap();
    writer.flush().unwrap();
    let mut last = Vec::new();
    while let Some(msg) = reader.recv().unwrap() {
        if let Some(Event::Frame {
            output,
            seq,
            sent_us,
        }) = receiver.handle(msg)?
        {
            writer
                .send(&Message::Ack {
                    output,
                    seq,
                    sent_us,
                })
                .unwrap();
            writer.flush().unwrap();
            last.clone_from(&receiver.output(output).unwrap().pixels);
        }
    }
    Ok(last)
}

#[test]
fn frames_are_acknowledged_over_tcp_with_every_feature_set() {
    for receiver_caps in RECEIVER_CAPS {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || serve_one(listener, receiver_caps));

        let (mut writer, mut reader) = tcp::connect(addr).unwrap();
        let mut driver = LayeredDriver::new(EngineConfig::default());
        writer.send(&driver.hello()).unwrap();
        writer.flush().unwrap();
        let greeting = reader.recv().unwrap().expect("receiver hello");
        let negotiated = driver.accept_hello(&greeting).unwrap();
        // The demo driver neither accepts input (nor fingers, a pen, nor text),
        // says a text cursor, sends video (nor its masks), takes checks nor
        // sends sound (nor on a lane), nor lists windows, so those bits are
        // never agreed.
        let unused = caps::INPUT
            | caps::VIDEO
            | caps::VIDEO_MASK
            | caps::VIDEO_SCALE
            | caps::TOUCH
            | caps::TEXT
            | caps::CHECK
            | caps::AUDIO_OPUS
            | caps::AUDIO_LANE
            | caps::CURSOR_DATAGRAMS
            | caps::MORE;
        assert_eq!(negotiated, receiver_caps & !unused & !caps::CARET);

        let mut scene = Scene::new(W, H);
        let mut acked = Vec::new();
        for frame in 0..20u64 {
            let info = if frame == 0 {
                Default::default()
            } else {
                scene.step(Scenario::Scrolling)
            };
            for msg in driver.frame(&scene, info, frame).unwrap() {
                writer.send(&msg).unwrap();
            }
            writer.flush().unwrap();
            match reader.recv().unwrap() {
                Some(Message::Ack { seq, sent_us, .. }) => acked.push((seq, sent_us)),
                other => panic!("expected an ack, got {other:?}"),
            }
        }
        writer.close().unwrap();
        assert_eq!(reader.recv().unwrap(), None);
        assert_eq!(acked, (0..20).map(|f| (f + 1, f)).collect::<Vec<_>>());
        assert!(server.join().unwrap().unwrap() == scene.compose());
    }
}

#[test]
fn a_sender_that_skips_the_handshake_is_rejected() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || serve_one(listener, caps::ALL));

    let (mut writer, _reader) = tcp::connect(addr).unwrap();
    writer
        .send(&Message::OutputConfig {
            output: 0,
            width: 64,
            height: 64,
            refresh_mhz: 0,
        })
        .unwrap();
    writer.close().unwrap();
    assert_eq!(server.join().unwrap(), Err(ReceiverError::HelloRequired));
}

#[test]
fn the_engine_waits_for_the_receiver_greeting() {
    let mut driver = LayeredDriver::new(EngineConfig::default());
    let scene = Scene::new(W, H);
    assert_eq!(
        driver.frame(&scene, Default::default(), 0),
        Err(EngineError::NotConnected)
    );
}

#[test]
fn the_flat_baseline_is_reproduced_exactly() {
    let mut scene = Scene::new(W, H);
    let mut flat = FlatDriver::new(EngineConfig::default());
    let mut receiver = Receiver::default();
    receiver.handle(flat.hello()).unwrap();
    flat.accept_hello(&receiver.hello()).unwrap();
    for frame in 0..10u64 {
        if frame > 0 {
            scene.step(Scenario::Drag);
        }
        for msg in flat.frame(&scene, frame).unwrap() {
            receiver.handle(msg).unwrap();
        }
        assert!(receiver.output(OUTPUT).unwrap().pixels == scene.compose());
    }
}

/// A link that delivers frames slower than they are produced: the receiver
/// only gets to read every third tick. With flow control the sender never has
/// more than the allowed frames in flight, skipped frames are folded into the
/// next one, and once the sender flushes the receiver shows the exact scene.
#[test]
fn flow_control_bounds_frames_in_flight_and_keeps_the_picture_exact() {
    const MAX_IN_FLIGHT: u64 = 2;
    for scenario in Scenario::ALL {
        let mut scene = Scene::new(W, H);
        let mut driver = LayeredDriver::new(EngineConfig::default());
        let mut receiver = Receiver::default();
        let (mut tx, mut rx) = memory::pair();
        receiver.handle(driver.hello()).unwrap();
        driver.accept_hello(&receiver.hello()).unwrap();

        let mut pending: Option<StepInfo> = None;
        let (mut sent, mut skipped) = (0, 0);
        let mut first = true;
        for tick in 0..60u64 {
            let step = if first {
                StepInfo::default()
            } else {
                scene.step(scenario)
            };
            first = false;
            let info = pending.take().map_or(step, |p| p.merge(step));
            if driver.unacknowledged() >= MAX_IN_FLIGHT {
                pending = Some(info);
                skipped += 1;
            } else {
                for msg in driver.frame(&scene, info, tick).unwrap() {
                    tx.send(&msg).unwrap();
                }
                sent += 1;
            }
            assert!(driver.unacknowledged() <= MAX_IN_FLIGHT);

            // The slow receiver reads and acknowledges every third tick.
            if tick % 3 == 2 {
                while let Some(msg) = rx.try_recv().unwrap() {
                    if let Some(Event::Frame { seq, .. }) = receiver.handle(msg).unwrap() {
                        driver.acknowledge(seq).unwrap();
                    }
                }
            }
        }
        // Flush what flow control held back, then let the receiver catch up.
        if let Some(info) = pending.take() {
            for msg in driver.frame(&scene, info, 60).unwrap() {
                tx.send(&msg).unwrap();
            }
        }
        while let Some(msg) = rx.try_recv().unwrap() {
            receiver.handle(msg).unwrap();
        }
        assert!(skipped > 0, "{scenario}: the slow link never throttled");
        assert!(sent > 0);
        assert!(
            receiver.output(OUTPUT).unwrap().pixels == scene.compose(),
            "{scenario}: final picture differs after skipping {skipped} frames"
        );
    }
}
