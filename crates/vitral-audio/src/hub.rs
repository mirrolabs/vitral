// SPDX-License-Identifier: AGPL-3.0-only
//! The audio stream of a sender ([`Hub`]): the sound recorded, coded as it
//! comes and sent to the device its user chose ([`crate::route`]), apart
//! from the frames of the screen.
//!
//! Each link that takes audio has a queue of a few packets and a thread
//! that writes them to the link as soon as they are queued, between the
//! messages of any frame. A packet that finds the queue full, because the
//! link is not taking what it is given, is dropped: played that late, it
//! would only lengthen the buffer of the receiver, which conceals it. The
//! share dropped is the loss the encoder's FEC is set for.

use std::collections::HashMap;
use std::io;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vitral_proto::Message;

use crate::capture::{self, Source};
use crate::encoder::Encoder;
use crate::frames::{Chunk, Framer, Stats};
use crate::route::Route;
use crate::{start_message, Result};

/// Packets a link's queue holds: 40 ms of sound.
const QUEUE: usize = 4;
/// How long the coder waits for sound at most, before the first sound and
/// in a long silence; frames due meanwhile are coded when it wakes.
const QUIET: Duration = Duration::from_millis(100);
/// Without sound for this long, the silence is past the encoder's DTX:
/// nothing is sent, and the coder wakes only every [`QUIET`].
const IDLE: Duration = Duration::from_secs(1);
/// How often the log may say what the framer made up.
const NOTE_EVERY: Duration = Duration::from_secs(30);
/// Packets over which the share dropped is counted.
const LOSS_WINDOW: u64 = 200;
/// Consecutive all-zero frames encoded after DTX silence begins before
/// skipping Opus encoding on pure digital silence.
const SETTLE_SILENCE_FRAMES: u8 = 5;
/// A packet that says silence begins, sent to a link that stops getting
/// sound: the TOC byte of a CELT frame of 10 ms, full band, stereo.
const SILENCE: u8 = 0xf4;

/// Where a link's messages go: its writer.
pub trait Sink: Send {
    /// Sends one message and pushes it out.
    fn send(&mut self, msg: &Message) -> io::Result<()>;
}

/// A link's queue.
struct Queue {
    tx: SyncSender<Message>,
    /// What it was last told of where the sound is.
    told: Option<(u8, String)>,
    /// Whether its stream was started since it last began to play.
    started: bool,
}

/// What the recorder's and the links' threads share.
struct State {
    route: Route,
    queues: HashMap<u64, Queue>,
    next_id: u64,
    /// The link the sound goes to.
    current: Option<u64>,
    /// Packets offered to it, and dropped, in this window.
    offered: u64,
    dropped: u64,
    /// The number and the capture time of the last packet coded.
    last: (u32, u64),
}

/// The audio stream of a sender.
pub struct Hub {
    program: &'static str,
    state: Arc<Mutex<State>>,
}

impl Hub {
    /// Starts recording `source` and coding it, for the links that join.
    /// Fails if the sound cannot be recorded; the sender then sends none.
    pub fn start(program: &'static str, source: Source) -> Result<Arc<Hub>> {
        let first = capture::open(&source)?;
        let mut encoder = Encoder::new()?;
        eprintln!(
            "{program}: audio: records {}, sends Opus at {} kbit/s, {} ms packets, stereo",
            first.name(),
            crate::BITRATE / 1000,
            crate::FRAME_US / 1000
        );
        let hub = Arc::new(Hub {
            program,
            state: Arc::new(Mutex::new(State {
                route: Route::default(),
                queues: HashMap::new(),
                next_id: 1,
                current: None,
                offered: 0,
                dropped: 0,
                last: (0, 0),
            })),
        });
        let (chunks, recorded) = mpsc::sync_channel::<Chunk>(64);
        thread::Builder::new()
            .name("audio-capture".into())
            .spawn(move || record(program, source, first, chunks))?;
        let state = Arc::clone(&hub.state);
        thread::Builder::new()
            .name("audio-encoder".into())
            .spawn(move || code(program, &recorded, &mut encoder, &state))?;
        Ok(hub)
    }

    /// A link of `device` (its identity), named `name`, takes audio
    /// through `sink`. Returns the link's number, for [`Hub::want`] and
    /// [`Hub::leave`].
    pub fn join(&self, device: &str, name: &str, mut sink: Box<dyn Sink>) -> u64 {
        let (tx, rx) = mpsc::sync_channel::<Message>(QUEUE);
        thread::Builder::new()
            .name("audio-send".into())
            .spawn(move || {
                #[cfg(windows)]
                let _pro_audio = vitral_win32::pro_audio::ProAudioGuard::enter();
                while let Ok(msg) = rx.recv() {
                    if sink.send(&msg).is_err() {
                        break;
                    }
                }
            })
            .ok();
        let Ok(mut state) = self.state.lock() else {
            return 0;
        };
        let id = state.next_id;
        state.next_id += 1;
        state.route.join(id, device, name);
        let queue = Queue {
            tx,
            told: None,
            started: false,
        };
        state.queues.insert(id, queue);
        refresh(self.program, &mut state);
        id
    }

    /// The user of link `id` asked for the sound there (`play`), or muted
    /// it there.
    pub fn want(&self, id: u64, play: bool) {
        if let Ok(mut state) = self.state.lock() {
            state.route.want(id, play);
            refresh(self.program, &mut state);
        }
    }

    /// The computer's user asked for the sound on `device` (its identity),
    /// in Vitral's application: as when the user of that device's newest
    /// link asks for it there. False if no link of the device takes audio.
    pub fn want_device(&self, device: &str) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        let found = state.route.want_device(device);
        refresh(self.program, &mut state);
        found
    }

    /// Link `id` closed.
    pub fn leave(&self, id: u64) {
        if let Ok(mut state) = self.state.lock() {
            state.route.leave(id);
            state.queues.remove(&id);
            refresh(self.program, &mut state);
        }
    }
}

/// Records `source` for as long as the program runs: when the recording
/// breaks off, it starts again.
fn record(
    program: &str,
    source: Source,
    mut capture: Box<dyn capture::Capture>,
    chunks: SyncSender<Chunk>,
) {
    #[cfg(windows)]
    let _pro_audio = vitral_win32::pro_audio::ProAudioGuard::enter();
    loop {
        loop {
            match capture.next() {
                Ok(Some(chunk)) => {
                    if chunks.send(chunk).is_err() {
                        return;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    eprintln!("{program}: audio: the recording stopped: {e}");
                    break;
                }
            }
        }
        loop {
            thread::sleep(Duration::from_secs(2));
            if let Ok(again) = capture::open(&source) {
                capture = again;
                break;
            }
        }
    }
}

/// Codes what is recorded, one frame each 10 ms from the first sound on
/// ([`Framer`]), and sends each packet to the link that plays.
fn code(
    program: &str,
    recorded: &mpsc::Receiver<Chunk>,
    encoder: &mut Encoder,
    state: &Mutex<State>,
) {
    #[cfg(windows)]
    let _pro_audio = vitral_win32::pro_audio::ProAudioGuard::enter();
    let clock = Instant::now();
    let mut framer = Framer::default();
    let mut packets = Packets::default();
    let mut log = Log::new(clock);
    loop {
        let now = Instant::now();
        let mut wait = framer.due_in(now).unwrap_or(QUIET);
        if framer.quiet_for(now).is_some_and(|q| q >= IDLE) {
            // Nothing is sent in a long silence: no hurry to code it.
            wait = wait.max(QUIET);
        }
        match recorded.recv_timeout(wait) {
            Ok(chunk) => framer.push(chunk, Instant::now()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(chunk) = recorded.try_recv() {
            framer.push(chunk, Instant::now());
        }
        while let Some((frame, at)) = framer.pop(Instant::now()) {
            let has_target = {
                let Ok(mut state) = state.lock() else {
                    return;
                };
                // Each frame, sent or not: a device switched off is told so in
                // silence too.
                refresh(program, &mut state);
                state.current.is_some()
            };
            if !has_target {
                // No receiver is listening: avoid running complexity-10 Opus
                // encoding only to discard the packet.
                packets.note_unrouted();
                continue;
            }
            let all_zero = frame.iter().all(|&s| s == 0.0);
            if packets.skip_digital_silence(all_zero) {
                continue;
            }
            let Ok(data) = encoder.encode(&frame) else {
                continue;
            };
            let captured_us = at.saturating_duration_since(clock).as_micros() as u64;
            let Some(packet) = packets.next_for_input(data, captured_us, all_zero) else {
                continue;
            };
            let Ok(mut state) = state.lock() else {
                return;
            };
            refresh(program, &mut state);
            if let Some(loss) = send(&mut state, packet) {
                if loss != encoder.loss() && encoder.set_loss(loss).is_ok() {
                    eprintln!(
                        "{program}: audio: {loss} % of packets dropped lately: FEC set for it"
                    );
                }
            }
        }
        log.note(program, &framer, Instant::now());
    }
}

/// Says in the log, now and then, how the recording broke off: what the
/// framer filled with silence, and what came too late for its frame.
struct Log {
    at: Instant,
    told: Stats,
}

impl Log {
    fn new(now: Instant) -> Self {
        Self {
            at: now,
            told: Stats::default(),
        }
    }

    /// Every [`NOTE_EVERY`], if the recording broke off or came late since:
    /// a long silence alone is not worth a line.
    fn note(&mut self, program: &str, framer: &Framer, now: Instant) {
        if now.duration_since(self.at) < NOTE_EVERY {
            return;
        }
        self.at = now;
        let (s, told) = (
            framer.stats,
            std::mem::replace(&mut self.told, framer.stats),
        );
        if (s.placed, s.late) == (told.placed, told.late) {
            return;
        }
        eprintln!(
            "{program}: audio: in the last {} s the recording broke off {} times, and {} ms of \
             sound came too late to be sent; frames wait {} ms for their sound",
            NOTE_EVERY.as_secs(),
            s.placed - told.placed,
            (s.late - told.late) * 1000 / u64::from(crate::RATE),
            framer.wait().as_millis()
        );
    }
}

/// Numbers the packets to send: one that says silence begins goes, the
/// others of the silence do not, and take no number.
#[derive(Debug, Default)]
pub struct Packets {
    seq: u32,
    silent: bool,
    zero_streak: u8,
}

impl Packets {
    /// Resets silence tracking while no receiver listens so the next active
    /// route starts cleanly from the encoder.
    pub fn note_unrouted(&mut self) {
        self.silent = false;
        self.zero_streak = 0;
    }

    /// True when the stream is already in settled digital silence and the
    /// next all-zero frame does not need to be fed through Opus.
    pub fn skip_digital_silence(&mut self, all_zero: bool) -> bool {
        if !all_zero {
            self.zero_streak = 0;
            return false;
        }
        if !self.silent {
            return false;
        }
        if self.zero_streak >= SETTLE_SILENCE_FRAMES {
            return true;
        }
        self.zero_streak += 1;
        false
    }

    /// The message for the packet `data`, captured at `captured_us`, if it
    /// is to be sent.
    pub fn next(&mut self, data: &[u8], captured_us: u64) -> Option<Message> {
        self.next_for_input(data, captured_us, false)
    }

    /// Like [`Self::next`], given whether the coded PCM frame was digital
    /// silence (`all_zero`). Once silence has begun, libopus's periodic
    /// comfort-noise updates during digital silence are suppressed so the
    /// link stays quiet until real audio resumes.
    pub fn next_for_input(
        &mut self,
        data: &[u8],
        captured_us: u64,
        all_zero: bool,
    ) -> Option<Message> {
        let silence = data.len() <= 2 || (self.silent && all_zero);
        if !all_zero {
            self.zero_streak = 0;
        }
        if silence && std::mem::replace(&mut self.silent, true) {
            return None;
        }
        self.silent = silence;
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1);
        Some(Message::AudioPacket {
            seq,
            captured_us,
            data: data.to_vec(),
        })
    }
}

/// Sends `packet` to the link that plays; returns the share of packets
/// dropped at the end of each window, in percent.
fn send(state: &mut State, packet: Message) -> Option<i32> {
    if let Message::AudioPacket {
        seq, captured_us, ..
    } = packet
    {
        state.last = (seq, captured_us);
    }
    let queue = state.current.and_then(|id| state.queues.get_mut(&id))?;
    state.offered += 1;
    // The stream starts before its first packet; until the start goes,
    // packets are dropped.
    if !queue.started {
        queue.started = queue.tx.try_send(start_message()).is_ok();
    }
    let sent = if queue.started {
        queue.tx.try_send(packet)
    } else {
        Err(TrySendError::Full(packet))
    };
    match sent {
        Ok(()) | Err(TrySendError::Disconnected(_)) => {}
        Err(TrySendError::Full(_)) => state.dropped += 1,
    }
    if state.offered < LOSS_WINDOW {
        return None;
    }
    let loss = (state.dropped * 100).div_ceil(state.offered) as i32;
    (state.offered, state.dropped) = (0, 0);
    Some(loss)
}

/// Tells every link where the sound is, when that changed for it, and
/// starts the stream on the link that now plays.
fn refresh(program: &str, state: &mut State) {
    state.route.check_switches();
    let ids: Vec<u64> = state.route.ids().collect();
    for id in ids {
        let told = state.route.told(id);
        let Some(queue) = state.queues.get_mut(&id) else {
            continue;
        };
        if told.is_none() || queue.told == told {
            continue;
        }
        if let Some((owner, name)) = told.clone() {
            let msg = Message::AudioOwner { state: owner, name };
            // A full queue is told at the next packet.
            if queue.tx.try_send(msg).is_ok() {
                queue.told = told;
            }
        }
    }
    let target = state.route.target();
    if target == state.current {
        return;
    }
    let (seq, captured_us) = state.last;
    if let Some(old) = state.current.and_then(|id| state.queues.get_mut(&id)) {
        if old.started {
            let _ = old.tx.try_send(Message::AudioPacket {
                seq: seq.wrapping_add(1),
                captured_us: captured_us + u64::from(crate::FRAME_US),
                data: vec![SILENCE],
            });
        }
        old.started = false;
    }
    (state.offered, state.dropped) = (0, 0);
    state.current = target;
    if let Some(queue) = target.and_then(|id| state.queues.get_mut(&id)) {
        queue.started = queue.tx.try_send(start_message()).is_ok();
    }
    eprintln!("{program}: audio: {}", whereabouts(&state.route, target));
}

/// Where the sound is, for the log, which Vitral's application reads: "plays
/// on NAME (DEVICE)", "muted on NAME (DEVICE)", or "plays nowhere", the
/// device by its identity, as when it connected.
pub(crate) fn whereabouts(route: &Route, target: Option<u64>) -> String {
    match route.owner() {
        Some((device, name, false)) if target.is_some() => format!("plays on {name} ({device})"),
        Some((device, name, true)) => format!("muted on {name} ({device})"),
        _ => "plays nowhere".to_owned(),
    }
}
