// SPDX-License-Identifier: AGPL-3.0-only
//! What the receiver sends back to the demo: acknowledgements, requests
//! for key frames and for the windows, read in the background.

use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use vitral_proto::Message;
use vitral_tools::sound::DemoSound;
use vitral_transport::secure::SecureReader;
use vitral_transport::MessageReader;

/// What the receiver sends back.
pub(crate) enum Inbound {
    /// Frame `seq` was shown, after this round trip in microseconds.
    Ack {
        seq: u64,
        round_trip: u64,
    },
    KeyframeRequest {
        layer: u32,
    },
}

/// Reads what the receiver sends, in the background: acknowledgements and
/// requests for key frames. Input, which the demo accepts only with
/// `--accept-input`, is ignored, or printed with `print_input`.
pub(crate) fn read_acks(
    mut reader: SecureReader,
    clock: Instant,
    print_input: bool,
    sound: Option<DemoSound>,
) -> mpsc::Receiver<Inbound> {
    let (acks, ack_rx) = mpsc::channel();
    thread::spawn(move || {
        while let Ok(Some(msg)) = reader.recv() {
            let inbound = match msg {
                Message::Ack { seq, sent_us, .. } => {
                    let now = clock.elapsed().as_micros() as u64;
                    Inbound::Ack {
                        seq,
                        round_trip: now.saturating_sub(sent_us),
                    }
                }
                Message::VideoKeyframeRequest { layer } => Inbound::KeyframeRequest { layer },
                Message::Report { text } => {
                    eprintln!("vitral-demo: the receiver says: {text}");
                    continue;
                }
                Message::Features { caps } => {
                    let names = vitral_proto::caps::more::names(caps).join(", ");
                    eprintln!("vitral-demo: the receiver's second word of features: {names}");
                    continue;
                }
                // Only with --windows-after-login, where it asks for the
                // list.
                Message::WindowRequest { action, .. } => {
                    eprintln!("vitral-demo: the receiver asks for the windows (action {action})");
                    continue;
                }
                Message::AudioWant { play } => {
                    sound.iter().for_each(|s| s.want(play));
                    continue;
                }
                Message::PointerMotion { .. }
                | Message::PointerButton { .. }
                | Message::PointerAxis { .. }
                | Message::Key { .. }
                | Message::Touch { .. }
                | Message::FingerScroll { .. }
                | Message::Pen { .. }
                | Message::Text { .. } => {
                    if print_input {
                        eprintln!("vitral-demo: input {msg:?}");
                    }
                    continue;
                }
                _ => continue,
            };
            if acks.send(inbound).is_err() {
                break;
            }
        }
    });
    ack_rx
}
