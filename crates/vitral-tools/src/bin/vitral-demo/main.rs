// SPDX-License-Identifier: AGPL-3.0-only
//! Demo sender: streams the synthetic desktop to a `vitral-receiver` over TCP
//! in real time and reports bandwidth and round-trip latency.
//!
//! Flow control: at most `--max-in-flight` frames may wait for their
//! acknowledgement. When the link cannot keep up, the demo skips producing
//! frames instead of queueing them, and the next frame it sends carries every
//! change since the last one. Latency stays bounded; the frame rate drops.

use std::error::Error;
use std::fs::File;
use std::io::{self, BufWriter};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use clap::{Parser, ValueEnum};
use vitral_engine::EngineConfig;
use vitral_proto::{caps, Message};
use vitral_sender::sound::Writer;
use vitral_tools::driver::LayeredDriver;
use vitral_tools::meter::Meter;
use vitral_tools::scene::{Scenario, Scene, StepInfo};
use vitral_tools::sound::DemoSound;
use vitral_transport::secure::{SecureReader, TerminalPairing};
use vitral_transport::web;
use vitral_transport::{MessageReader, MessageWriter};

mod inbound;
use inbound::{read_acks, Inbound};
use vitral_video::Acceleration;

#[derive(Parser)]
#[command(version, about = "Stream a synthetic desktop to a Vitral receiver")]
struct Args {
    /// Receiver address.
    #[arg(long, default_value = "127.0.0.1:7420")]
    connect: String,
    #[arg(long, default_value_t = 1920)]
    width: u32,
    #[arg(long, default_value_t = 1080)]
    height: u32,
    #[arg(long, default_value_t = 60)]
    fps: u32,
    /// Seconds to run. Without it, runs until interrupted.
    #[arg(long)]
    seconds: Option<u64>,
    /// Stop after sending this many frames.
    #[arg(long)]
    frames: Option<u64>,
    /// Frames that may wait for an acknowledgement before the demo starts
    /// skipping frames. 0 disables flow control.
    #[arg(long, default_value_t = 3)]
    max_in_flight: u64,
    /// Directory with this device's identity and its paired devices.
    /// Defaults to the user's configuration directory.
    #[arg(long)]
    identity_dir: Option<std::path::PathBuf>,
    /// Pairing code to use instead of asking for it. For automated tests
    /// only: a fixed code lets anyone who finds it out pair.
    #[arg(long)]
    pairing_code: Option<String>,
    /// Instead of connecting to a receiver, serve the web receiver on this
    /// address (for example 0.0.0.0:7421) and wait for a browser to open it.
    #[arg(long)]
    web: Option<String>,
    /// Directory with the built web receiver (scripts/build-web.sh). Defaults
    /// to `web` next to the program, then crates/vitral-web/dist.
    #[arg(long)]
    web_root: Option<std::path::PathBuf>,
    /// With --web: the address of a receiver page served over HTTPS, which
    /// the QR code opens connected to the demo over WebTransport, or `local`
    /// for the page the demo serves itself (docs/browser-link.md).
    #[arg(long, default_value = web::LOCAL_PAGE)]
    web_page: String,
    /// On exit, write the picture the receiver should be showing, without
    /// the cursor, to this file (binary PPM). Used by automated tests.
    #[arg(long)]
    snapshot: Option<PathBuf>,
    /// Activities to play, in turn, for five seconds each.
    #[arg(long, value_enum, value_delimiter = ',')]
    scenario: Vec<Scenario>,
    /// Accept pointer and keyboard input from the receiver, and ignore it.
    /// For tests of receivers.
    #[arg(long)]
    accept_input: bool,
    /// Print the input the receiver sends, one message a line, for tests
    /// of what a receiver makes of the user's gestures.
    #[arg(long, requires = "accept_input")]
    print_input: bool,
    /// Accept fingers as a touch screen too, as Windows' sender does.
    #[arg(long, requires = "accept_input")]
    accept_touch: bool,
    /// Accept a tablet's pen too, as Windows' sender does.
    #[arg(long, requires = "accept_input")]
    accept_pen: bool,
    /// Accept a finger's slide as its distance, as the sender of a wlroots
    /// desktop does.
    #[arg(long, requires = "accept_input")]
    accept_finger_scroll: bool,
    /// Accept typed text too, as Windows' sender does.
    #[arg(long, requires = "accept_input")]
    accept_text: bool,
    /// Keep the cursor where it starts, as while nobody touches the mouse:
    /// every scenario moves it otherwise. For tests of receivers.
    #[arg(long)]
    still_cursor: bool,
    /// Say a text cursor at X,Y of the output, as Windows' sender does, for
    /// tests of receivers.
    #[arg(long, value_parser = parse_point)]
    caret: Option<(i32, i32)>,
    /// Say there is no text cursor, as Windows' sender does for programs
    /// that draw their own, for tests of receivers.
    #[arg(long, conflicts_with = "caret")]
    no_caret: bool,
    /// Say that the desktop lists its windows only once its user logs in
    /// again, as Vitral's sender does on GNOME before GNOME loads its
    /// extension, and print when the receiver asks for them, for tests of
    /// receivers.
    #[arg(long)]
    windows_after_login: bool,
    /// Video encoders the video window may use: hardware ones only, or
    /// also the system's software ones, which cost processor time. With
    /// none, or when the receiver decodes no codec, it is sent losslessly.
    #[arg(long, value_enum, default_value_t = Video::Hardware)]
    video: Video,
    /// Video codecs to offer; by default every one the system encodes.
    #[arg(long, value_enum, value_delimiter = ',')]
    video_codec: Vec<VideoCodec>,
    /// Send a tone of this many hertz as the computer's sound, to the
    /// device whose user asks for it (docs/audio.md).
    #[arg(long)]
    audio_tone: Option<f32>,
    /// Wait this many milliseconds after the greeting before the first
    /// frame, as a sender that prepares its screen does (Windows adding a
    /// display): for tests of how receivers wait for their first picture.
    #[arg(long, default_value_t = 0)]
    first_picture_after: u64,
    /// Send a blank white picture first, and the scene this many
    /// milliseconds later, as a display just made shows before the system
    /// draws its desktop: for tests of what receivers show meanwhile.
    #[arg(long)]
    blank_first: Option<u64>,
    /// Make the video's window as large as the screen, as a film played
    /// full screen: for tests of receivers.
    #[arg(long)]
    video_fills_screen: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum VideoCodec {
    Av1,
    Hevc,
    Vp9,
    H264,
}

impl VideoCodec {
    fn cap(self) -> u32 {
        match self {
            VideoCodec::Av1 => caps::VIDEO_AV1,
            VideoCodec::Hevc => caps::VIDEO_HEVC,
            VideoCodec::Vp9 => caps::VIDEO_VP9,
            VideoCodec::H264 => caps::VIDEO_H264,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Video {
    Off,
    Hardware,
    Software,
}

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// What the demo is connected to, for messages.
fn link_name(args: &Args) -> String {
    match &args.web {
        Some(addr) => format!("a web browser through {addr}"),
        None => args.connect.clone(),
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("vitral-demo: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args = Args::parse();
    let scenarios = if args.scenario.is_empty() {
        Scenario::ALL.to_vec()
    } else {
        args.scenario.clone()
    };
    let (mut driver, mut writer, reader, sound) = connect(&args)?;
    thread::sleep(Duration::from_millis(args.first_picture_after));
    let clock = Instant::now();
    let acks = read_acks(reader, clock, args.print_input, sound);
    let mut scene = Scene::new(args.width, args.height);
    if args.video_fills_screen {
        scene.fill_with_video();
    }
    if let Some(blank_for) = args.blank_first {
        let sent = clock.elapsed().as_micros() as u64;
        send_frame(&mut writer, &driver.blank_frame(&scene, sent)?)?;
        thread::sleep(Duration::from_millis(blank_for));
    }
    let mut meter = Meter::new();
    let mut next = Instant::now();
    let period = Duration::from_secs_f64(1.0 / f64::from(args.fps.max(1)));
    // Changes made to the scene since the last frame that was sent.
    let mut pending: Option<StepInfo> = None;
    let mut first = true;

    loop {
        let elapsed = clock.elapsed();
        if args.seconds.is_some_and(|s| elapsed.as_secs() >= s)
            || args.frames.is_some_and(|n| meter.sent >= n)
        {
            break;
        }
        let scenario = scenarios[(elapsed.as_secs() / 5) as usize % scenarios.len()];
        // The first frame shows the scene as it starts.
        let step = if first {
            StepInfo::default()
        } else {
            let cursor = scene.cursor;
            let step = scene.step(scenario);
            if args.still_cursor {
                scene.cursor = cursor;
            }
            step
        };
        first = false;
        let info = pending.take().map_or(step, |p| p.merge(step));

        // The receiver's side of the link closed, as a page that
        // disconnects: nothing more is read, and the demo ends.
        loop {
            match acks.try_recv() {
                Ok(Inbound::Ack { seq, round_trip }) => {
                    driver.acknowledge(seq)?;
                    meter.round_trip(round_trip);
                }
                Ok(Inbound::KeyframeRequest { layer }) => driver.keyframe_requested(layer)?,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return receiver_left(&args, &scene),
            }
        }
        if args.max_in_flight > 0 && driver.unacknowledged() >= args.max_in_flight {
            // The link is behind: keep the changes for the next frame.
            pending = Some(info);
            meter.skip();
        } else {
            let Some(bytes) = send_scene(&mut driver, &mut writer, &scene, info, &clock)? else {
                return receiver_left(&args, &scene);
            };
            meter.frame(bytes);
        }
        meter.report_second(scenario);
        report_video(&driver);

        next += period;
        if Instant::now() > next + 2 * period {
            // Far behind schedule: start again from now instead of bursting.
            next = Instant::now();
        }
        wait_until(next);
    }
    // Changes kept back by flow control still have to reach the receiver.
    if let Some(info) = pending.take() {
        let Some(bytes) = send_scene(&mut driver, &mut writer, &scene, info, &clock)? else {
            return receiver_left(&args, &scene);
        };
        meter.frame(bytes);
    }
    writer.close()?;
    meter.report_total();
    finish(&args, &scene)
}

/// Opens the link and exchanges greetings: both sides greet first, and
/// nothing else is sent until the receiver's greeting has been accepted.
fn connect(args: &Args) -> Result<(LayeredDriver, Writer, SecureReader, Option<DemoSound>)> {
    let pairing = TerminalPairing {
        preset: args.pairing_code.clone(),
    };
    let link = web::sender_link(
        "vitral-demo",
        &args.connect,
        args.web.as_deref(),
        args.web_root.clone(),
        args.identity_dir.clone(),
        &args.web_page,
        &pairing,
    )?;
    if link.peer.paired_now {
        eprintln!(
            "vitral-demo: paired with {} ({})",
            link.peer.name, link.peer.fingerprint
        );
    }
    let peer = (link.peer.fingerprint.clone(), link.peer.name.clone());
    let (mut writer, mut reader) = (Writer::new(link.writer), link.reader);
    let (certificates, audio_lane) = (link.certificates, link.audio_lane);
    let usb = link.local.is_some_and(vitral_transport::usb::is_usb);
    let over = if usb { " over USB" } else { "" };
    eprintln!("vitral-demo: connected to {}{over}", link_name(args));
    let config = EngineConfig {
        accept_input: args.accept_input,
        accept_touch: args.accept_touch,
        accept_pen: args.accept_pen,
        accept_finger_scroll: args.accept_finger_scroll,
        accept_text: args.accept_text,
        caret: args.caret.is_some() || args.no_caret,
        windows_after_login: args.windows_after_login,
        audio: args.audio_tone.is_some(),
        audio_lane: audio_lane.is_some(),
        ..EngineConfig::default()
    };
    let codecs = if args.video_codec.is_empty() {
        caps::VIDEO
    } else {
        args.video_codec.iter().fold(0, |bits, c| bits | c.cap())
    };
    let mut driver = match args.video {
        Video::Off => LayeredDriver::new(config),
        Video::Hardware => {
            warn_without_encoder(Acceleration::HardwareOnly, codecs);
            LayeredDriver::with_video(config, Acceleration::HardwareOnly, codecs)
        }
        Video::Software => {
            warn_without_encoder(Acceleration::AllowSoftware, codecs);
            LayeredDriver::with_video(config, Acceleration::AllowSoftware, codecs)
        }
    };
    driver.set_caret(args.caret.map(|(x, y)| (x, y, 2, 18)));
    writer.send(&driver.hello())?;
    writer.flush()?;
    let greeting = reader
        .recv()?
        .ok_or("the receiver closed the link before greeting")?;
    let negotiated = driver.accept_hello(&greeting)?;
    // The second word of features, such as the pen, right after.
    if let Some(features) = driver.features() {
        writer.send(&features)?;
        writer.flush()?;
    }
    eprintln!(
        "vitral-demo: negotiated features: {}",
        feature_list(negotiated)
    );
    // As every sender does over WebTransport (vitral-sender): certificates
    // ahead, and the sound on the audio lane where both ends have one.
    if negotiated & caps::CERTIFICATES != 0 && !certificates.is_empty() {
        writer.send(&Message::Certificates {
            hashes: certificates,
        })?;
        writer.flush()?;
    }
    writer.use_lane("vitral-demo", audio_lane, negotiated);
    let sound = args
        .audio_tone
        .filter(|_| negotiated & caps::AUDIO_OPUS != 0);
    let sound = sound.map(|hz| DemoSound::start(hz, &peer, &writer));
    let sound = sound.transpose().map_err(|e| e.to_string())?;
    Ok((driver, writer, reader, sound))
}

/// Says so when the system has no encoder for any of `codecs`: the video
/// window is then sent losslessly, at a far higher bit rate.
fn warn_without_encoder(acceleration: Acceleration, codecs: u32) {
    if vitral_video::encoder_caps(acceleration) & codecs != 0 {
        return;
    }
    if acceleration == Acceleration::HardwareOnly {
        eprintln!(
            "vitral-demo: no hardware video encoder found (VA-API); the video window is \
             sent losslessly. Try --video software, or see docs/video.md"
        );
    } else {
        eprintln!(
            "vitral-demo: no video encoder found; the video window is sent losslessly \
             (docs/video.md)"
        );
    }
}

/// Says once where the video layer is and which encoder it uses; tests
/// read it.
fn report_video(driver: &LayeredDriver) {
    static REPORTED: std::sync::Once = std::sync::Once::new();
    if let Some(video) = driver.video() {
        REPORTED.call_once(|| {
            let r = video.rect_on_output();
            eprintln!(
                "vitral-demo: video layer at {},{} {}x{} with {}",
                r.0,
                r.1,
                r.2,
                r.3,
                video.encoder_name()
            );
        });
    }
}

/// The receiver closed the link: the demo ends as it would have.
fn receiver_left(args: &Args, scene: &Scene) -> Result<()> {
    eprintln!("vitral-demo: the receiver closed the link");
    finish(args, scene)
}

/// Produces and sends one frame. Returns the bytes sent, or `None` if the
/// receiver has closed the link.
fn send_scene(
    driver: &mut LayeredDriver,
    writer: &mut impl MessageWriter,
    scene: &Scene,
    info: StepInfo,
    clock: &Instant,
) -> Result<Option<u64>> {
    let msgs = driver.frame(scene, info, clock.elapsed().as_micros() as u64)?;
    match send_frame(writer, &msgs) {
        Ok(n) => Ok(Some(n)),
        Err(e) if closed_by_peer(&e) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// A point given as X,Y.
fn parse_point(text: &str) -> std::result::Result<(i32, i32), String> {
    let (x, y) = text.split_once(',').ok_or("expected X,Y")?;
    let number = |v: &str| v.trim().parse::<i32>().map_err(|e| e.to_string());
    Ok((number(x)?, number(y)?))
}

/// Waits until `deadline`. Sleeps until shortly before it and then yields,
/// because the sleep granularity of some systems is several milliseconds.
fn wait_until(deadline: Instant) {
    const MARGIN: Duration = Duration::from_millis(2);
    loop {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let left = deadline - now;
        if left > MARGIN {
            thread::sleep(left - MARGIN);
        } else {
            thread::yield_now();
        }
    }
}

/// Sends every message of one frame and flushes. Returns the bytes sent.
fn send_frame(writer: &mut impl MessageWriter, msgs: &[Message]) -> io::Result<u64> {
    let mut bytes = 0;
    for msg in msgs {
        bytes += writer.send(msg)? as u64;
    }
    writer.flush()?;
    Ok(bytes)
}

/// True for the errors seen when the receiver has gone away.
fn closed_by_peer(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
    )
}

/// Writes the expected picture if `--snapshot` was given.
fn finish(args: &Args, scene: &Scene) -> Result<()> {
    if let Some(path) = &args.snapshot {
        let mut out = BufWriter::new(File::create(path)?);
        vitral_codec::write_ppm(&mut out, &scene.compose(), scene.width, scene.height)?;
        eprintln!("vitral-demo: wrote {}", path.display());
    }
    Ok(())
}

fn feature_list(bits: u32) -> String {
    Some(caps::names(bits).join(", "))
        .filter(|names| !names.is_empty())
        .unwrap_or_else(|| "none".into())
}
