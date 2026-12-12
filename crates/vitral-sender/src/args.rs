// SPDX-License-Identifier: AGPL-3.0-only
//! How a sender reaches receivers, and what it allows them: the options
//! every sender takes, and what the program sets of them.

use std::path::PathBuf;
use std::sync::Arc;

use vitral_transport::web;

use crate::{awaited, sound};

/// How a sender reaches receivers, and what it allows them.
#[derive(clap::Args, Debug, Clone)]
pub struct LinkArgs {
    /// Receiver address; several, separated by commas, are tried in order,
    /// as a receiver on a USB cable and on the network (docs/usb.md).
    #[arg(long, default_value = "127.0.0.1:7420")]
    pub connect: String,
    /// Instead of connecting to a receiver, serve the web receiver on this
    /// address (for example 0.0.0.0:7421) and wait for a browser to open it.
    #[arg(long)]
    pub web: Option<String>,
    /// Directory with the built web receiver (scripts/build-web.sh).
    #[arg(long)]
    pub web_root: Option<PathBuf>,
    /// With --web: the address of a receiver page served over HTTPS, which the QR
    /// code opens connected to this sender over WebTransport, or `local` for the
    /// page this sender serves itself, which loads nothing from a website but
    /// shows no video in a browser on another device (docs/browser-link.md).
    #[arg(long, default_value = web::LOCAL_PAGE)]
    pub web_page: String,
    /// Frames that may wait for an acknowledgement before newer pictures
    /// replace the ones not yet sent. 0 disables flow control.
    #[arg(long, default_value_t = 3)]
    pub max_in_flight: u64,
    /// Directory with this device's identity and its paired devices.
    #[arg(long)]
    pub identity_dir: Option<PathBuf>,
    /// Pairing code to use instead of asking for it. For automated tests
    /// only: a fixed code lets anyone who finds it out pair.
    #[arg(long)]
    pub pairing_code: Option<String>,
    /// Exit when the receiver leaves, instead of waiting for it to come back.
    #[arg(long)]
    pub once: bool,
    /// Print, once per second, frames sent, the time from a picture's arrival
    /// to its sending, and the round trip to the receiver.
    #[arg(long)]
    pub stats: bool,
    /// Show only: never accept pointer or keyboard input from the receiver.
    /// Without it, a paired receiver controls this whole desktop.
    #[arg(long)]
    pub view_only: bool,
    /// Exit when standard input ends: for a program that runs this one and
    /// types its pairing codes, such as Vitral's application.
    #[arg(long)]
    pub until_input_ends: bool,
    /// Send this computer's sound to the device whose user asks for it with
    /// the sound button: `on` where it can be recorded, or `off`.
    #[arg(long, value_enum, default_value_t = sound::AudioSwitch::On)]
    pub audio: sound::AudioSwitch,
    /// The video codecs this sender encodes, as capability bits: set by the
    /// program, not on the command line.
    #[arg(skip)]
    pub video: u32,
    /// The same, once found, where the program looks for its encoders while
    /// its links open: a device that connects meanwhile waits for them.
    #[arg(skip)]
    pub video_found: Option<Arc<awaited::Later<u32>>>,
    /// Whether this sender takes fingers as a touch screen: set by the
    /// program, not on the command line.
    #[arg(skip)]
    pub touch: bool,
    /// Whether this sender takes a pen with its pressure: set by the program.
    #[arg(skip)]
    pub pen: bool,
    /// Whether this sender scrolls by a finger's slide as a touchpad's
    /// fingers do, where it takes no fingers as a touch screen: set by the
    /// program, not on the command line.
    #[arg(skip)]
    pub finger_scroll: bool,
    /// Whether this sender types text as it is: set by the program, not on
    /// the command line.
    #[arg(skip)]
    pub text: bool,
    /// Whether this sender says where the text cursor is: set by the
    /// program, not on the command line.
    #[arg(skip)]
    pub caret: bool,
    /// Whether this sender compares what receivers say they show with what
    /// it records (`check`): set by the program.
    #[arg(skip)]
    pub checks: bool,
    /// The desktop's windows, where devices may bring them to their screens
    /// ([`crate::bring`]): set by the program. Devices are offered the list
    /// while it works.
    #[arg(skip)]
    pub windows: Option<Arc<crate::bring::Desk>>,
}
