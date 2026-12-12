// SPDX-License-Identifier: AGPL-3.0-only
//! Shared parts of Vitral's screen senders: `vitral-compositor`, `vitral-display`, `vitral-windows`.
//!
//! [`Links`] accepts receivers in the background and reopens a link when a
//! device leaves. With `--web`, the newest receiver takes the screen. Each
//! [`ConnectedReceiver`] holds the engine that mirrors one receiver
//! (`vitral-engine`) and the sending half of its link (`vitral-transport`).
//! The crate also handles the greeting, checks the receivers' input and
//! forwards it with pointer motions coalesced, and sends frames within flow
//! control ([`flow`], [`rate`]). With the `video` feature, `screen` serves a
//! recorded screen to every receiver. [`sound`] carries the computer's sound,
//! and [`Stats`] collects the timings that `--stats` prints.

/// Writes one line to the log (standard error) after the name of the
/// program that writes it: `say!(program, "{x} left")` writes
/// `vitral-display: tablet left`.
#[macro_export]
macro_rules! say {
    ($program:expr, $($arg:tt)+) => {
        ::std::eprintln!("{}: {}", $program, ::std::format_args!($($arg)+))
    };
}

mod args;
pub use args::LinkArgs;
mod at_once;
use at_once::Came;
pub mod awaited;
pub mod bring;
mod check;
pub use check::Check;
pub mod command;
pub mod device_mode;
pub mod disconnect;
pub mod flow;
#[cfg(all(target_os = "linux", feature = "gnome"))]
pub mod gnome;
mod held;
pub use held::Held;
mod incoming;
mod inflight;
pub mod keep_alive;
pub mod layout;
mod link_writer;
pub use link_writer::LinkWriter;
mod link_state;
use link_state::{Liveness, Pacing, Timing};
mod links;
mod lock;
mod presume;
pub use lock::lock;
pub mod rate;
pub mod reap;
pub use links::Links;
pub mod motion;
pub mod played;
#[cfg(feature = "video")]
pub mod screen;
pub mod sound;
pub mod split;
mod stats;
pub use stats::Stats;
pub mod stdin;
pub mod stopping;
pub mod touch_log;
#[cfg(feature = "video")]
pub mod video;
#[cfg(feature = "video")]
mod windows_map;

// The modules under their earlier names.
pub use awaited as later;
pub use device_mode as shows;
pub use disconnect as ended;
pub use keep_alive as alive;

use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use vitral_engine::{Engine, EngineConfig};
use vitral_proto::{caps, Message};
use vitral_transport::log_lines;
use vitral_transport::secure::SecureLink;
use vitral_transport::{MessageReader, MessageWriter};

/// How long a receiver may leave a frame unacknowledged before it is let
/// go ([`ConnectedReceiver::check_answering`]); a still screen sends an
/// empty frame every second ([`keep_alive`]), so that it is soon seen. Long
/// enough for a phone's Wi-Fi that pauses for a few seconds.
pub const SILENT: Duration = Duration::from_secs(8);
/// The same until the receiver acknowledged its first frame: a page that
/// just opened makes its decoders and takes the whole screen at once.
pub const SILENT_AT_FIRST: Duration = Duration::from_secs(15);

/// How long a receiver may take to greet once its link is secure: a page
/// greets at once, and one that does not is let go.
#[cfg(not(test))]
pub const GREETING_WITHIN: Duration = Duration::from_secs(10);
#[cfg(test)]
pub const GREETING_WITHIN: Duration = Duration::from_secs(1);

/// How long a link waits for the sender's video encoders, looked for
/// while its links open ([`LinkArgs::video_found`]); past it, the link goes
/// without video, every change sent exactly, and the links after it do not
/// wait again ([`awaited::Later`]).
pub const ENCODERS_WITHIN: Duration = Duration::from_secs(5);

/// The commands of the application that runs the sender, typed on its
/// input, such as `mode DEVICE mirror` ([`stdin`]).
pub use stdin::{commands, order};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Wakes the sender's main loop: called when a receiver sends something or
/// arrives.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// A connected receiver: the engine that mirrors it, the link's sending half
/// and what it sends back.
pub struct ConnectedReceiver {
    pub engine: Engine,
    /// The name the device gave when it paired, such as "iPad · Safari".
    pub name: String,
    /// The device's identity: the fingerprint of its key. A device keeps it
    /// across links; two tabs of one browser share it.
    pub device: String,
    /// The size of the device's screen, once it said it: its main one's,
    /// where it has several; or, of a part of a split link, its own.
    pub screen_size: Option<(u32, u32)>,
    /// How many pictures a second the device's screen shows, once it said.
    pub display_rate: Option<u32>,
    /// The device's screens, once it announced them (`Screens`).
    pub screens: Option<Vec<vitral_proto::Screen>>,
    /// Whether it extends the desktop onto a screen of its own, rather than
    /// mirror one: set by the program as it hands it to a screen.
    pub extends: bool,
    /// Which part of its link this is ([`split`]).
    part: split::Part,
    /// The receiver's greeting and the engine's settings, for the engines
    /// of the parts of a split link; and what wakes the sender.
    greeting: Message,
    config: EngineConfig,
    wake: Waker,
    writer: LinkWriter,
    /// What the receiver sent, each with when it came off the link.
    incoming: mpsc::Receiver<Came>,
    /// Its input played as it comes off the link ([`at_once`]).
    tap: Option<at_once::Tap>,
    /// The computer's sound, if this link takes it, and its number there.
    audio: Option<(Arc<sound::Hub>, u64)>,
    /// The link's clocks.
    timing: Timing,
    pub stats: Stats,
    /// What sizes and paces the frames.
    pacing: Pacing,
    /// Whether timings are gathered (`--stats`).
    timed: bool,
    /// Whether the receiver answers.
    liveness: Liveness,
    /// What the receiver last said it shows, and the last frame that
    /// carried pixels ([`check`]).
    check: Option<Check>,
    last_content: u64,
}

impl Drop for ConnectedReceiver {
    fn drop(&mut self) {
        if let Some((hub, id)) = &self.audio {
            hub.leave(*id);
        }
        // The other parts of a split link go with its main one.
        if self.part.closes {
            let _ = self.writer.close();
        }
    }
}

/// The video codecs to offer receiver `name`: those found, waiting for
/// them at most [`ENCODERS_WITHIN`]; none, said in the log, if not found
/// by then.
fn video_codecs(args: &LinkArgs, program: &str, name: &str) -> u32 {
    let Some(found) = &args.video_found else {
        return args.video;
    };
    let told = found.was_late();
    found.wait_for(ENCODERS_WITHIN).unwrap_or_else(|| {
        if !told {
            say!(
                program,
                "the video encoders did not answer within {} s: {name} \
                 gets every change exactly, without video, as do the devices that \
                 connect before they answer",
                ENCODERS_WITHIN.as_secs()
            );
        }
        0
    })
}

impl ConnectedReceiver {
    fn greet(
        link: SecureLink,
        program: &str,
        to: &str,
        args: &LinkArgs,
        wake: &Waker,
        audio: Option<&Arc<sound::Hub>>,
    ) -> Result<Self> {
        if link.peer.paired_now {
            let paired = log_lines::paired(&link.peer.name, &link.peer.fingerprint);
            say!(program, "{paired}");
        }
        let (name, device) = (link.peer.name.clone(), link.peer.fingerprint.clone());
        let (mut writer, mut reader) = (LinkWriter::new(link.writer), link.reader);
        let config = EngineConfig {
            accept_input: !args.view_only,
            accept_touch: args.touch,
            accept_pen: args.pen,
            accept_finger_scroll: args.finger_scroll,
            accept_text: args.text,
            caret: args.caret,
            checks: args.checks,
            windows: args.windows.as_ref().is_some_and(|desk| desk.works()),
            windows_after_login: args.windows.as_ref().is_some_and(|desk| desk.after_login()),
            video: video_codecs(args, program, &name),
            audio: audio.is_some(),
            audio_lane: link.audio_lane.is_some(),
            cursor_datagrams: link.cursor_lane.is_some(),
            ..EngineConfig::default()
        };
        let mut engine = Engine::new(config);
        writer.send(&engine.hello())?;
        writer.flush()?;
        reader.set_deadline(Some(Instant::now() + GREETING_WITHIN));
        let greeting = reader
            .recv()
            .map_err(|e| format!("the receiver did not greet: {e}"))?
            .ok_or("the receiver closed the link before greeting")?;
        reader.set_deadline(None);
        let negotiated = engine.accept_hello(&greeting)?;
        // The second word of features, right after the greeting.
        if let Some(features) = engine.features() {
            writer.send(&features)?;
            writer.flush()?;
        }
        // A device on a USB cable is said to be: the application marks it.
        let usb = link.local.is_some_and(vitral_transport::usb::is_usb);
        let features = caps::names(negotiated).join(", ");
        let connected = log_lines::connected(&name, &device, to, usb, &features);
        say!(program, "{connected}");
        // A page that reached this sender over WebTransport learns the
        // certificates of the weeks ahead, to reach it again without a new
        // address (docs/browser-link.md).
        if negotiated & caps::CERTIFICATES != 0 && !link.certificates.is_empty() {
            let mut hashes = link.certificates.clone();
            hashes.truncate(vitral_proto::MAX_CERTIFICATES);
            writer.send(&Message::Certificates { hashes })?;
            writer.flush()?;
        }
        // The sound goes to this link if its user asks for it there; its
        // packets on the link's audio lane where both ends have one.
        writer.use_lane(program, link.audio_lane, negotiated);
        writer.use_cursor_lane(program, link.cursor_lane, negotiated)?;
        let audio = audio
            .filter(|_| negotiated & caps::AUDIO_OPUS != 0)
            .map(|hub| {
                let id = hub.join(&device, &name, Box::new(writer.clone()));
                (Arc::clone(hub), id)
            });
        // Bounded: a receiver that sends faster than its input is passed on
        // waits, instead of filling memory.
        let (incoming, incoming_rx) = mpsc::sync_channel(1024);
        // Input and acknowledgements wake the sender at once, as does the
        // end of the link.
        let waker = Arc::clone(wake);
        let reading = move || {
            while let Ok(Some(msg)) = reader.recv() {
                if incoming.send(Came::now(msg)).is_err() {
                    break;
                }
                waker();
            }
            drop(incoming);
            waker();
        };
        // As `thread::spawn` does, with a name.
        thread::Builder::new()
            .name("link-reader".into())
            .spawn(reading)
            .expect("failed to spawn thread");
        let mut receiver = Self::new(
            engine,
            (name, device),
            writer,
            incoming_rx,
            audio,
            args.stats,
        );
        (receiver.greeting, receiver.config, receiver.wake) = (greeting, config, Arc::clone(wake));
        Ok(receiver)
    }

    /// A receiver greeted through `engine`, whose link writes through
    /// `writer` and reads into `incoming`.
    fn new(
        engine: Engine,
        (name, device): (String, String),
        writer: LinkWriter,
        incoming: mpsc::Receiver<Came>,
        audio: Option<(Arc<sound::Hub>, u64)>,
        timed: bool,
    ) -> Self {
        Self {
            engine,
            name,
            device,
            screen_size: None,
            display_rate: None,
            screens: None,
            extends: false,
            part: split::Part::default(),
            greeting: Message::Goodbye { reason: 0 },
            config: EngineConfig::default(),
            wake: Arc::new(|| {}),
            writer,
            incoming,
            tap: None,
            audio,
            timing: Timing::starting_now(),
            liveness: Liveness::default(),
            check: None,
            last_content: 0,
            stats: Stats::default(),
            pacing: Pacing::default(),
            timed,
        }
    }

    /// How long ago the receiver was greeted: what its first picture is
    /// timed from, in the log.
    pub fn since_greeted(&self) -> Duration {
        self.timing.clock.elapsed()
    }

    /// True if the receiver accepts input from its user.
    pub fn sends_input(&self) -> bool {
        self.engine.negotiated().unwrap_or(0) & caps::INPUT != 0
    }

    /// Tells the receiver that another one took the screen, closes its link
    /// and lets go of what it held, through `deliver`.
    pub fn replaced(mut self, deliver: &mut dyn FnMut(Message)) {
        let bye = Message::Goodbye {
            reason: vitral_proto::goodbye::REPLACED,
        };
        let _ = self.writer.send(&bye).and_then(|_| self.writer.close());
        self.release_held(deliver);
    }

    /// Closes the receiver's link without a word, and lets go of what it
    /// held, through `deliver`: it connects again by itself, as after any
    /// cut, to be shown another screen.
    pub fn let_go(mut self, deliver: &mut dyn FnMut(Message)) {
        let _ = self.writer.close();
        self.release_held(deliver);
    }

    /// Hands the release of every key and button the receiver held to
    /// `deliver`: call it when the receiver is gone. Its input is no longer
    /// played as it comes off the link ([`ConnectedReceiver::play_at_once`]).
    pub fn release_held(&mut self, deliver: &mut dyn FnMut(Message)) {
        self.stop_input();
        for release in self.engine.release_held() {
            deliver(release);
        }
    }

    /// True if flow control lets another frame of `output` go, for a screen
    /// that changes up to `fps` times a second: at least `max_in_flight`
    /// frames may wait for their acknowledgement, more over a long round
    /// trip ([`flow`]); 0 means no flow control.
    pub fn may_send(&self, output: u16, max_in_flight: u64, fps: u32) -> bool {
        self.held(output, max_in_flight, fps).is_none()
    }

    /// Tells the rate controller ([`rate`]) whether the next frame is limited
    /// by the source rather than by the link.
    ///
    /// A frame that carried everything the screen had to send is no evidence
    /// of the link's capacity. Resets to `true` after every frame.
    pub fn set_source_limited(&mut self, limited: bool) {
        self.pacing.source_limited = limited;
    }

    /// The bytes the next frame may carry ([`rate`]): of a part of a split
    /// link, its share of the link's ([`rate::Shared`]).
    pub fn frame_budget(&self) -> usize {
        self.pacing
            .rate
            .frame_budget(self.pacing.frame_rate.get(), Instant::now())
    }

    /// The share of its link's rate this receiver may take: 1 for a link of
    /// one screen; less for a part of a split link while others change
    /// ([`rate::Shared`]). Its video's bit rate follows it.
    pub fn link_share(&self) -> f64 {
        self.pacing.rate.share(Instant::now())
    }

    /// Suggested video bitrate multiplier (`0.25..=1.0`) from recent
    /// round-trip congestion.
    pub fn bitrate_scale(&self) -> f64 {
        self.pacing.flow.bitrate_scale()
    }

    /// True while the link is crowded: large updates then go in their
    /// smallest exact form ([`flow::Window::crowding`]).
    pub fn link_crowded(&self) -> bool {
        self.pacing.flow.crowding() < 1.0
    }

    /// The sending half and output routing for direct cursor datagrams, when
    /// this receiver negotiated `caps::CURSOR_DATAGRAMS`.
    #[cfg(feature = "video")]
    pub(crate) fn fast_cursor(&self) -> Option<(LinkWriter, split::Part, u16)> {
        self.uses_cursor_datagrams()
            .then(|| (self.writer.clone(), self.part.clone(), self.output()))
    }

    /// Sends the queued cursor messages at once, apart from any frame.
    pub fn send_cursor(&mut self) -> Result<()> {
        let msgs = self.engine.take_cursor();
        if msgs.is_empty() {
            return Ok(());
        }
        let mut flushed = false;
        for msg in msgs.iter().filter(|m| self.part.passes(m)) {
            if matches!(msg, Message::CursorMove { .. }) {
                if let Some(bytes) = self.writer.send_cursor_datagram(msg) {
                    self.stats.bytes += bytes;
                    continue;
                }
            }
            self.stats.bytes += self.writer.send(msg)?;
            flushed = true;
        }
        if flushed {
            self.writer.flush()?;
        }
        self.stats.cursor += 1;
        Ok(())
    }

    /// Closes the frame of `output` and sends it, if anything changed.
    /// `since` is when the oldest change it carries arrived, for `--stats`.
    pub fn commit(&mut self, output: u16, since: Option<Instant>) -> Result<()> {
        if !self.engine.has_pending() {
            return Ok(());
        }
        if self.engine.unacknowledged(output) == 0 {
            self.timing.answer_due_since = Instant::now();
        }
        self.timing.sent = Instant::now();
        let sent_us = self.timing.clock.elapsed().as_micros() as u64;
        let mut frame = (0, 0);
        for msg in self.engine.commit(output, sent_us)? {
            if !self.part.passes(&msg) {
                continue;
            }
            let bytes = self.writer.send(&msg)?;
            self.stats.bytes += bytes;
            frame.1 += bytes;
            if let Message::Commit { seq, .. } = msg {
                frame.0 = seq;
            }
        }
        self.writer.flush()?;
        self.last_content = frame.0;
        self.pacing
            .in_flight
            .sent(output, frame.0, frame.1, self.pacing.source_limited);
        let on_way = self.pacing.in_flight.bytes();
        self.pacing
            .rate
            .sent(Instant::now(), frame.1, !self.pacing.source_limited, on_way);
        self.pacing.source_limited = true;
        self.stats.frames += 1;
        if let Some(since) = since.filter(|_| self.timed) {
            self.stats.latency.push(since.elapsed().as_micros() as u64);
        }
        Ok(())
    }
}
