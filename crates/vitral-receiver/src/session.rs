// SPDX-License-Identifier: AGPL-3.0-only
//! The network side: accepting senders, the secure session, input sent
//! back, and composing what the sender sends.

use std::io::BufWriter;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use vitral_proto::{caps, Message};
use vitral_receiver_core::{Event, Limits, Receiver};
use vitral_transport::identity::{self, Identity, TrustStore};
use vitral_transport::secure::{self, host_name, Side, TerminalPairing};
use vitral_transport::{MessageReader, MessageWriter};

mod audio;

use crate::check::Checks;
use crate::sound::Sound;
use crate::video::{self, Asked, Videos};
use crate::{screens, Args, Picture, Result, Shared};

/// Whether `--sound here` asked for the sound yet: once, on the first
/// link that takes it.
static ASKED_FOR_SOUND: AtomicBool = AtomicBool::new(false);

/// Accepts senders one after another until a frame limit is reached, or
/// until the first sender leaves with `--once`.
pub(crate) fn serve(
    listener: &TcpListener,
    args: &Args,
    shared: &Mutex<Shared>,
    sound: Option<&Sound>,
) -> Result<()> {
    let dir = args
        .identity_dir
        .clone()
        .or_else(identity::default_dir)
        .ok_or("no directory for the device identity; use --identity-dir")?;
    let me = Identity::load_or_create(&dir)?;
    let mut trust = TrustStore::open(&dir)?;
    if args.forget_devices {
        trust.clear()?;
        eprintln!("vitral-receiver: forgot every paired device");
    }
    eprintln!(
        "vitral-receiver: device {}, {} paired device(s)",
        me.fingerprint(),
        trust.peers().count()
    );
    let mut pairing = TerminalPairing {
        preset: args.pairing_code.clone(),
    };
    let name = host_name();

    let mut outcome = Ok(());
    loop {
        let (stream, addr) = listener.accept()?;
        // A sender on a USB cable, said in the log and the window's title.
        let usb = stream
            .local_addr()
            .is_ok_and(|a| vitral_transport::usb::is_usb(a.ip()));
        let link =
            match secure::establish(stream, Side::Receiver, &me, &mut trust, &mut pairing, &name) {
                Ok(link) => link,
                // After repeated failed pairings the trust store refuses to
                // pair for a while; paired devices connect all the same.
                Err(e) => {
                    eprintln!("vitral-receiver: refused {addr}: {e}");
                    if args.once {
                        outcome = Err(e.into());
                        break;
                    }
                    continue;
                }
            };
        if link.peer.paired_now {
            eprintln!(
                "vitral-receiver: paired with {} ({})",
                link.peer.name, link.peer.fingerprint
            );
        }
        let over = if usb { " over USB" } else { "" };
        eprintln!(
            "vitral-receiver: {} connected over a post-quantum encrypted link \
             (ML-KEM-768 + X25519){over}",
            link.peer.name
        );
        if let Ok(mut state) = shared.lock() {
            state.usb = usb;
            state.wake();
        }
        match session(link.writer, link.reader, args, shared, sound) {
            Ok(true) => break,
            Ok(false) => eprintln!("vitral-receiver: sender disconnected"),
            Err(e) => {
                eprintln!("vitral-receiver: session ended: {e}");
                outcome = Err(e);
            }
        }
        if args.once {
            break;
        }
        outcome = Ok(());
    }
    let state = shared.lock().map_err(|_| "lock poisoned")?;
    if let Some(path) = &args.snapshot {
        // Each output's with several screens; else the one shown, if any.
        let none = Picture::default();
        let written: Vec<(std::path::PathBuf, &Picture)> = if args.several() {
            let each = state.pictures.iter();
            each.map(|(&o, p)| (screens::snapshot_path(path, o), p))
                .collect()
        } else {
            let shown = state.output.and_then(|o| state.pictures.get(&o));
            vec![(path.clone(), shown.unwrap_or(&none))]
        };
        for (path, p) in written {
            let mut out = BufWriter::new(std::fs::File::create(&path)?);
            vitral_codec::write_ppm(&mut out, &p.composed, p.width, p.height)?;
            eprintln!("vitral-receiver: wrote {}", path.display());
        }
    }
    drop(state);
    let mut state = shared.lock().map_err(|_| "lock poisoned")?;
    state.finished = true;
    state.wake();
    outcome
}

/// Runs one connection. Returns `Ok(true)` when the frame limit was reached.
fn session(
    writer: impl MessageWriter,
    mut reader: impl MessageReader,
    args: &Args,
    shared: &Mutex<Shared>,
    sound: Option<&Sound>,
) -> Result<bool> {
    let writer = Mutex::new(writer);
    let stop = AtomicBool::new(false);
    let result = thread::scope(|scope| {
        scope.spawn(|| forward_input(&writer, shared, &stop));
        let result = receive(&writer, &mut reader, args, shared, sound);
        stop.store(true, Ordering::Relaxed);
        result
    });
    if let Some(sound) = sound {
        sound.stop();
    }
    if let Ok(mut state) = shared.lock() {
        state.input_enabled = false;
        state.input.clear();
        state.cursor = None;
        state.sound = None;
        state.want = None;
        (state.negotiated, state.announced) = (0, None);
        state.wake();
    }
    result
}

/// Sends the input collected by the window, as long as the session lasts.
fn forward_input(writer: &Mutex<impl MessageWriter>, shared: &Mutex<Shared>, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(4));
        let pending = match shared.lock() {
            Ok(mut state) => {
                // What the speaker button asked goes whether or not input
                // does: only while the sender says where the sound is.
                let want = state.want.take().filter(|_| state.sound.is_some());
                let mut pending = if state.input_enabled {
                    std::mem::take(&mut state.input)
                } else {
                    state.input.clear();
                    Vec::new()
                };
                pending.extend(want.map(|play| Message::AudioWant { play }));
                // The screens, once the link is up and each time they change.
                if let Some((number, list)) = &state.screens {
                    if state.negotiated != 0 && state.announced != Some(*number) {
                        let said = screens::announcement(list, state.negotiated);
                        state.announced = Some(*number);
                        pending.extend(said);
                    }
                }
                pending
            }
            Err(_) => return,
        };
        if pending.is_empty() {
            continue;
        }
        let Ok(mut writer) = writer.lock() else {
            return;
        };
        let sent = pending
            .iter()
            .try_for_each(|msg| writer.send(msg).map(|_| ()))
            .and_then(|()| writer.flush());
        if sent.is_err() {
            return;
        }
    }
}

/// Reads the sender's messages until the link closes. True if the frame
/// limit was reached.
fn receive(
    writer: &Mutex<impl MessageWriter>,
    reader: &mut impl MessageReader,
    args: &Args,
    shared: &Mutex<Shared>,
    sound: Option<&Sound>,
) -> Result<bool> {
    let mut session = Session::new(writer, args, shared);
    session.sound = sound;
    session.send(&session.receiver.hello())?;
    while let Some(msg) = reader.recv()? {
        if session.apply(msg)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// One session with a sender: the receiver core, and what is shown.
struct Session<'a, W> {
    writer: &'a Mutex<W>,
    args: &'a Args,
    shared: &'a Mutex<Shared>,
    receiver: Receiver,
    /// The output shown: the first one the sender configured.
    shown: Option<u16>,
    frames: u64,
    /// Frames since `rate_start`, for the rate printed once a second.
    rate_frames: u64,
    rate_start: Instant,
    scratch: Vec<u32>,
    videos: Videos,
    /// When to say what this receiver shows, if the sender takes it.
    checks: Option<Checks>,
    /// Where the computer's sound plays, if this receiver plays it.
    sound: Option<&'a Sound>,
}

impl<'a, W: MessageWriter> Session<'a, W> {
    fn new(writer: &'a Mutex<W>, args: &'a Args, shared: &'a Mutex<Shared>) -> Self {
        Self {
            writer,
            args,
            shared,
            receiver: Receiver::with_caps(Limits::default(), args.caps())
                .with_more_caps(args.more_caps()),
            shown: None,
            frames: 0,
            rate_frames: 0,
            rate_start: Instant::now(),
            scratch: Vec::new(),
            videos: Videos::default(),
            checks: None,
            sound: None,
        }
    }

    fn shared(&self) -> Result<MutexGuard<'a, Shared>> {
        Ok(self.shared.lock().map_err(|_| "lock poisoned")?)
    }

    fn send(&self, msg: &Message) -> Result<()> {
        let mut writer = self.writer.lock().map_err(|_| "lock poisoned")?;
        writer.send(msg)?;
        writer.flush()?;
        Ok(())
    }

    /// Does what a video layer asks: a key frame of the sender, or a link
    /// again in 4:2:0, which ends this session.
    fn asked(&self, asked: Option<Asked>) -> Result<()> {
        match asked {
            None => Ok(()),
            Some(Asked::KeyFrame(layer)) => self.send(&Message::VideoKeyframeRequest { layer }),
            Some(Asked::Link420) => {
                video::give_up_444();
                Err("the 4:4:4 video decoder failed; linking again in 4:2:0".into())
            }
        }
    }

    /// Applies one message from the sender. True once the frame limit is
    /// reached.
    fn apply(&mut self, msg: Message) -> Result<bool> {
        if matches!(msg, Message::Commit { .. }) {
            // Pictures decoded since their frames go with this commit.
            for asked in self.videos.poll(&mut self.receiver) {
                self.asked(Some(asked))?;
            }
        }
        let redraw = match self.receiver.handle(msg)? {
            Some(event) => self.on_event(event)?,
            None => None,
        };
        if let Some(output) = redraw.filter(|&o| self.shows(o)) {
            self.present(output)?;
        }
        self.report_rate();
        Ok(self.args.frames.is_some_and(|limit| self.frames >= limit))
    }

    /// Acts on an event of the receiver core; returns the output to draw
    /// again, if any.
    fn on_event(&mut self, event: Event) -> Result<Option<u16>> {
        match event {
            Event::Connected { caps: negotiated } => self.on_connected(negotiated)?,
            Event::OutputConfigured {
                output,
                width,
                height,
                ..
            } => self.on_output(output, width, height)?,
            Event::Frame {
                output,
                seq,
                sent_us,
            } => {
                self.on_frame(output, seq, sent_us)?;
                return Ok(Some(output));
            }
            Event::CursorChanged { output } => return Ok(Some(output)),
            Event::VideoCreated {
                layer,
                codec,
                chroma,
                width,
                height,
            } => {
                let asked = self.videos.created(layer, codec, chroma, width, height);
                self.asked(asked)?;
            }
            Event::VideoFrame {
                layer,
                keyframe,
                data,
            } => {
                let asked = self
                    .videos
                    .frame(&mut self.receiver, layer, keyframe, &data);
                self.asked(asked)?;
            }
            Event::VideoDestroyed { layer } => self.videos.destroyed(layer),
            Event::VideoScaled { .. } => {}
            Event::Caret { .. } | Event::Certificates { .. } | Event::CursorLane { .. } => {}
            // Not announced: this receiver offers no window list.
            Event::WindowList { .. } | Event::TextFocus { .. } | Event::ScreenOptions { .. } => {}
            Event::Features { caps } => {
                let names = caps::more::names(caps).join(", ");
                eprintln!("vitral-receiver: more features: {names}");
            }
            Event::AudioStart { .. } | Event::AudioPacket { .. } | Event::AudioOwner { .. } => {
                self.on_audio(event)?;
            }
            Event::Goodbye { reason } => {
                let why = if reason == vitral_proto::goodbye::REPLACED {
                    "the sender gave its screen to another receiver"
                } else {
                    "the sender stopped"
                };
                eprintln!("vitral-receiver: {why}");
            }
            Event::CursorShape { name } => {
                let mut state = self.shared()?;
                state.cursor = (name != "default").then_some(name);
                state.wake();
            }
        }
        Ok(None)
    }

    fn on_connected(&mut self, negotiated: u32) -> Result<()> {
        let names = caps::names(negotiated);
        let names = if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        };
        eprintln!("vitral-receiver: negotiated features: {names}");
        // The second word goes right after the greeting, before the screens.
        if let Some(features) = self.receiver.features() {
            self.send(&features)?;
        }
        self.checks = (negotiated & caps::CHECK != 0).then(|| Checks::new(Instant::now()));
        let mut state = self.shared()?;
        state.input_enabled = negotiated & caps::INPUT != 0;
        state.input.clear();
        // The screens go now, before the sender makes any for this device.
        state.negotiated = negotiated;
        Ok(())
    }

    /// Whether `output` is shown: every one with several screens, else the
    /// first configured.
    fn shows(&self, output: u16) -> bool {
        self.args.several() || self.shown == Some(output)
    }

    /// The first output configured is the one shown; with several screens,
    /// each shows its own ([`screens::output_of`]).
    fn on_output(&mut self, output: u16, width: u32, height: u32) -> Result<()> {
        if self.args.several() {
            eprintln!("vitral-receiver: output {output} ({width}x{height})");
        } else if self.shown.is_none() {
            self.shown = Some(output);
            self.shared()?.output = Some(output);
            eprintln!("vitral-receiver: showing output {output} ({width}x{height})");
        }
        Ok(())
    }

    /// Acknowledges a frame, and keeps its picture for `--snapshot`.
    fn on_frame(&mut self, output: u16, seq: u64, sent_us: u64) -> Result<()> {
        self.send(&Message::Ack {
            output,
            seq,
            sent_us,
        })?;
        self.frames += 1;
        self.rate_frames += 1;
        if self.args.snapshot.is_some() && self.shows(output) {
            if let Some(o) = self.receiver.output(output) {
                let mut shared = self.shared()?;
                let picture = shared.pictures.entry(output).or_default();
                picture.composed.clone_from(&o.pixels);
                (picture.width, picture.height) = (o.width, o.height);
            }
        }
        self.check(output, seq)
    }

    /// Says what `output` shows after frame `seq`, when a check is due and
    /// the picture stood still.
    fn check(&mut self, output: u16, seq: u64) -> Result<()> {
        let now = Instant::now();
        if !self.shows(output) {
            return Ok(());
        }
        let Some(checks) = self.checks.as_mut().filter(|c| c.due(now)) else {
            return Ok(());
        };
        let Some(hash) = self.receiver.picture_hash(output) else {
            return Ok(());
        };
        if checks.looked(hash, now) {
            self.send(&Message::Check { output, seq, hash })?;
        }
        Ok(())
    }

    /// Hands the picture of `output`, cursor included, to the window.
    fn present(&mut self, output: u16) -> Result<()> {
        let Some((width, height)) = self.receiver.present(output, &mut self.scratch) else {
            return Ok(());
        };
        let mut state = self.shared.lock().map_err(|_| "lock poisoned")?;
        let picture = state.pictures.entry(output).or_default();
        std::mem::swap(&mut picture.pixels, &mut self.scratch);
        (picture.width, picture.height) = (width, height);
        picture.generation += 1;
        state.wake();
        Ok(())
    }

    /// Prints the frame rate once a second, when running headless.
    fn report_rate(&mut self) {
        if !self.args.headless || self.rate_start.elapsed() < Duration::from_secs(1) {
            return;
        }
        let mib = self.receiver.cache_bytes() as f64 / (1024.0 * 1024.0);
        eprintln!(
            "vitral-receiver: {} frames/s, cache {mib:.1} MiB",
            self.rate_frames
        );
        (self.rate_frames, self.rate_start) = (0, Instant::now());
    }
}

#[cfg(test)]
mod tests;
