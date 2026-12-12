// SPDX-License-Identifier: AGPL-3.0-only
//! Desktop receiver: accepts a Vitral sender over TCP and shows its first
//! output in a window (or runs headless for tests and measurements).

#[cfg(feature = "window")]
mod button;
mod check;
#[cfg(feature = "window")]
mod input;
mod screens;
mod session;
#[cfg(feature = "sound")]
mod sound;
mod video;

use session::serve;
#[cfg(feature = "window")]
mod window;

use std::collections::BTreeMap;
use std::error::Error;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use clap::Parser;
use vitral_proto::{caps, Message, Screen};

#[derive(Parser, Clone)]
#[command(version, about = "Show a Vitral output received over the network")]
struct Args {
    /// Address and port to listen on.
    #[arg(long, default_value = "0.0.0.0:7420")]
    listen: String,
    /// Do not open a window; print statistics instead.
    #[arg(long)]
    headless: bool,
    /// Exit after this many frames (useful for automated tests).
    #[arg(long)]
    frames: Option<u64>,
    /// Exit when the first sender disconnects, instead of waiting for another.
    #[arg(long)]
    once: bool,
    /// On exit, write the last composed picture of the shown output, without
    /// the cursor, to this file (binary PPM). Used by automated tests.
    #[arg(long)]
    snapshot: Option<PathBuf>,
    /// Optional features not to announce, to test senders without them.
    #[arg(long, value_enum, value_delimiter = ',')]
    disable: Vec<Feature>,
    /// Directory with this device's identity and its paired devices.
    /// Defaults to the user's configuration directory.
    #[arg(long)]
    identity_dir: Option<PathBuf>,
    /// Use this pairing code instead of a random one. For automated tests
    /// only: a fixed code lets anyone who knows it pair.
    #[arg(long)]
    pairing_code: Option<String>,
    /// Forget every paired device before starting.
    #[arg(long)]
    forget_devices: bool,
    /// Exit when standard input ends: for a program that runs this one,
    /// such as Vitral's application.
    #[arg(long)]
    until_input_ends: bool,
    /// Show only: never send pointer or keyboard input to the sender.
    #[arg(long)]
    view_only: bool,
    /// The computer's sound: `ask` plays it once the window's speaker
    /// button asks for it here; `here` asks for it as soon as a computer
    /// connects (a device whose only job is to be a screen and speakers);
    /// `off` never plays it.
    #[arg(long, value_enum, default_value_t = SoundChoice::Ask)]
    sound: SoundChoice,
    /// Be a screen of the sender on every monitor attached, as a display
    /// adapter with several ports is: one window full screen on each,
    /// showing an output of its own. Monitors plugged in or out are
    /// followed (docs/several-screens.md).
    #[arg(long, conflicts_with_all = ["screens", "headless"])]
    monitors: bool,
    /// Be these screens of the sender, instead of the monitors': sizes,
    /// with an optional scale and position, separated by commas, such as
    /// `1920x1080,1280x1024@125%+1920+0`. Each shows in a window of its
    /// own, or, with --headless, nowhere; --snapshot then writes each.
    #[arg(long)]
    screens: Option<String>,
}

/// Whether and when this receiver asks for the computer's sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug, clap::ValueEnum)]
enum SoundChoice {
    Ask,
    Here,
    Off,
}

/// Optional protocol features a receiver can decline.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum Feature {
    Lz4,
    LayerCopy,
    /// Video layers: every change goes exactly.
    Video,
    /// Updates as their difference from the pixels shown: every update
    /// goes whole.
    Delta,
}

impl Args {
    /// Whether this receiver is several screens of the sender.
    fn several(&self) -> bool {
        self.monitors || self.screens.is_some()
    }

    /// Features this receiver announces.
    fn caps(&self) -> u32 {
        // Input needs a window to come from, and the user's consent. Video
        // layers in the codecs this system decodes; fingers, a pen and typed text
        // are not sent, and the text cursor is not followed.
        let video = if self.disable.contains(&Feature::Video) {
            0
        } else {
            video::caps()
        };
        // The sound only where there is somewhere to play it.
        let audio = if self.sound != SoundChoice::Off && sound::available() {
            caps::AUDIO_OPUS
        } else {
            0
        };
        // Several screens are announced only by a receiver of several.
        let screens = if self.several() { caps::SCREENS } else { 0 };
        // Its links are TCP: the sound comes on the link, never on an
        // audio lane, which only WebTransport links have.
        let unused = caps::VIDEO
            | caps::VIDEO_SCALE
            | caps::TOUCH
            | caps::TEXT
            | caps::CARET
            | caps::AUDIO_OPUS
            | caps::AUDIO_LANE
            | caps::SCREENS
            | caps::CURSOR_DATAGRAMS;
        let all = (caps::ALL & !unused) | video | audio | screens;
        let base = if self.headless || self.view_only || !window::AVAILABLE {
            all & !caps::INPUT
        } else {
            all
        };
        self.disable.iter().fold(base, |bits, f| {
            bits & !match f {
                Feature::Lz4 => caps::LZ4,
                Feature::LayerCopy => caps::LAYER_COPY,
                Feature::Video => caps::VIDEO,
                Feature::Delta => 0,
            }
        })
    }

    /// Features of the second word this receiver announces: deltas, unless
    /// declined.
    fn more_caps(&self) -> u32 {
        if self.disable.contains(&Feature::Delta) {
            0
        } else {
            caps::more::DELTA
        }
    }
}

/// The picture of one output, cursor included, as last presented, and
/// how many times it was.
#[derive(Default)]
struct Picture {
    pixels: Vec<u32>,
    width: u32,
    height: u32,
    generation: u64,
    /// Last composed picture without the cursor, kept only for `--snapshot`.
    composed: Vec<u32>,
}

/// What the network thread and the windows share.
#[derive(Default)]
struct Shared {
    /// The pictures of the outputs shown, by output.
    pictures: BTreeMap<u16, Picture>,
    finished: bool,
    /// With one screen, the output its window shows.
    output: Option<u16>,
    /// With several, the screens to announce, numbered each time they
    /// change.
    screens: Option<(u64, Vec<Screen>)>,
    /// The features of the link, once it is up, and the number of the
    /// screens it was last told.
    negotiated: u32,
    announced: Option<u64>,
    /// True while connected to a sender that accepts input.
    input_enabled: bool,
    /// Input from the window waiting to be sent.
    input: Vec<Message>,
    /// Cursor the sender asked for, by CSS name; `None` for the default.
    cursor: Option<String>,
    /// True while the sender is linked by a USB cable (docs/usb.md).
    usb: bool,
    /// Where the computer's sound is ([`vitral_proto::audio_owner`]) and
    /// the device it is on, while the sender says so.
    sound: Option<(u8, String)>,
    /// What the window's speaker button asked for, to send as `AudioWant`.
    want: Option<bool>,
    /// Wakes the window after a change; set once the window exists.
    wake: Option<Box<dyn Fn() + Send>>,
}

impl Shared {
    fn wake(&self) {
        if let Some(wake) = &self.wake {
            wake();
        }
    }
}

type BoxError = Box<dyn Error + Send + Sync>;
type Result<T> = std::result::Result<T, BoxError>;

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("vitral-receiver: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args = Args::parse();
    if args.until_input_ends {
        vitral_transport::secure::exit_when_input_ends();
    }
    let given = args.screens.as_deref().map(screens::parse).transpose()?;
    if !args.disable.contains(&Feature::Video) {
        // The system's decoders are tried before the first sender comes.
        thread::spawn(vitral_video::decoder_caps);
    }
    if args.sound != SoundChoice::Off {
        // The output device is looked for before the first sender comes.
        thread::spawn(sound::available);
    }
    let listener = TcpListener::bind(&args.listen)?;
    eprintln!("vitral-receiver: listening on {}", listener.local_addr()?);

    let shared = Arc::new(Mutex::new(Shared {
        screens: given.clone().map(|list| (0, list)),
        ..Shared::default()
    }));
    #[cfg(feature = "sound")]
    let sound = (args.sound != SoundChoice::Off)
        .then(|| sound::Sound::start(sound::output::Output::from_env()));
    #[cfg(not(feature = "sound"))]
    let sound: Option<sound::Sound> = None;
    let net = {
        let (args, shared) = (args.clone(), Arc::clone(&shared));
        thread::spawn(move || serve(&listener, &args, &shared, sound.as_ref()))
    };

    if args.headless || !window::AVAILABLE {
        return net.join().map_err(|_| "network thread panicked")?;
    }
    let windows = match given {
        Some(list) => window::Windows::Given(list),
        None if args.monitors => window::Windows::Monitors,
        None => window::Windows::One,
    };
    window::run(&shared, windows)
}

/// Without sound support: nothing to play on, so no sound is asked for.
#[cfg(not(feature = "sound"))]
mod sound {
    pub fn available() -> bool {
        false
    }

    pub struct Sound;

    impl Sound {
        pub fn begin(&self, _: u8, _: u32) {}
        pub fn packet(&self, _: u32, _: u64, _: Vec<u8>) {}
        pub fn stop(&self) {}
    }
}

#[cfg(not(feature = "window"))]
mod window {
    use std::sync::Mutex;

    use super::{Result, Screen, Shared};

    pub const AVAILABLE: bool = false;

    #[allow(dead_code)]
    pub enum Windows {
        One,
        Given(Vec<Screen>),
        Monitors,
    }

    pub fn run(_: &Mutex<Shared>, _: Windows) -> Result<()> {
        Ok(())
    }
}
