// SPDX-License-Identifier: AGPL-3.0-only
//! Measures a real sender, such as `vitral-compositor` running applications.
//!
//! `vitral-measure` plays the receiver. For every frame it counts the bytes
//! the sender actually sent, and it feeds the same composed picture to two
//! flat-framebuffer engines (one full-screen layer and the same compression,
//! see `baseline.rs`) to count what a flat display would have sent:
//!
//! - a plain flat display, which sends the changed area of the picture;
//! - a flat display with in-layer copies, which also detects scrolling, as
//!   the Vitral engine does inside each layer.
//!
//! A script can drive the session with pointer and keyboard input, so
//! scenarios such as typing, scrolling and dragging a window are repeatable.
//!
//! Script commands, one per line (`#` starts a comment):
//!
//! ```text
//! wait <ms>                         sleep
//! mark                              start measuring from here
//! move <x> <y>                      move the pointer
//! click <x> <y>                     move, press and release the left button
//! drag <x0> <y0> <x1> <y1> <ms>     press at (x0, y0), move to (x1, y1), release
//! type <chars-per-second> <text>    type text (US layout)
//! key <code>                        press and release a key (Linux code)
//! wheel <steps> <times> <ms>        scroll `steps` notches, `times` times
//! end                               stop and report
//! ```

use std::error::Error;
use std::fs::OpenOptions;
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;
use vitral_proto::Message;
use vitral_transport::identity::{Identity, TrustStore};
use vitral_transport::secure::{self, SecureLink, SecureWriter, Side, TerminalPairing};
use vitral_transport::MessageWriter;

mod meter;
mod script;

use meter::{Picture, Totals};
use script::{parse, Command};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Parser)]
#[command(
    version,
    about = "Measure a sender against a flat-framebuffer display, playing the receiver"
)]
struct Args {
    /// Address and port to listen on.
    #[arg(long, default_value = "127.0.0.1:7420")]
    listen: String,
    /// Pairing code the sender will type. Measurements use a fresh identity.
    #[arg(long)]
    pairing_code: String,
    /// Input script; without it, measures `--seconds` after `--warmup`.
    #[arg(long)]
    script: Option<PathBuf>,
    #[arg(long, default_value_t = 3)]
    warmup: u64,
    #[arg(long, default_value_t = 10)]
    seconds: u64,
    /// Name of the scenario in the report.
    #[arg(long, default_value = "scenario")]
    label: String,
    /// Append the result as one JSON line to this file.
    #[arg(long)]
    json: Option<PathBuf>,
    /// At the end, write the last picture to this file (binary PPM), to check
    /// that the scenario did what it should.
    #[arg(long)]
    snapshot: Option<PathBuf>,
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("vitral-measure: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args = Args::parse();
    let script = match &args.script {
        Some(path) => std::fs::read_to_string(path)?,
        None => format!(
            "wait {}\nmark\nwait {}\nend\n",
            args.warmup * 1000,
            args.seconds * 1000
        ),
    };
    let commands = parse(&script)?;
    let link = accept_sender(&args)?;
    let session = Arc::new(Session {
        writer: Mutex::new(link.writer),
        totals: Mutex::new(Totals::default()),
        output: Mutex::new(0),
        closed: AtomicBool::new(false),
        picture: Mutex::new(None),
    });
    {
        let session = Arc::clone(&session);
        let keep_picture = args.snapshot.is_some();
        let mut reader = link.reader;
        thread::spawn(move || {
            if let Err(e) = meter::receive(&mut reader, &session, keep_picture) {
                eprintln!("vitral-measure: {e}");
            }
            session.closed.store(true, Ordering::Relaxed);
        });
    }
    play(&commands, &session)?;
    if let Some(path) = &args.snapshot {
        if let Some((pixels, w, h)) = &*lock(&session.picture)? {
            let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
            vitral_codec::write_ppm(&mut out, pixels, *w, *h)?;
        }
    }
    let totals = lock(&session.totals)?.clone();
    report(&args, &totals)
}

/// What the script and the thread that reads the sender share.
pub(crate) struct Session {
    pub(crate) writer: Mutex<SecureWriter>,
    pub(crate) totals: Mutex<Totals>,
    /// The output the sender shows, for pointer positions.
    pub(crate) output: Mutex<u16>,
    pub(crate) closed: AtomicBool,
    /// The last composed picture, for `--snapshot`.
    pub(crate) picture: Mutex<Option<Picture>>,
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>> {
    Ok(m.lock().map_err(|_| "lock poisoned")?)
}

/// Waits for the sender and pairs with it, with a fresh identity.
fn accept_sender(args: &Args) -> Result<SecureLink> {
    let listener = TcpListener::bind(&args.listen)?;
    eprintln!("vitral-measure: listening on {}", listener.local_addr()?);
    let (stream, _) = listener.accept()?;
    Ok(secure::establish(
        stream,
        Side::Receiver,
        &Identity::generate()?,
        &mut TrustStore::in_memory(),
        &mut TerminalPairing {
            preset: Some(args.pairing_code.clone()),
        },
        "vitral-measure",
    )?)
}

/// Plays the script: waits, starts measuring and sends input.
fn play(commands: &[Command], session: &Session) -> Result<()> {
    for command in commands {
        if session.closed.load(Ordering::Relaxed) {
            return Err("the sender closed the link before the script ended".into());
        }
        let output = *lock(&session.output)?;
        match command {
            Command::Wait(ms) => thread::sleep(Duration::from_millis(*ms)),
            Command::Mark => {
                *lock(&session.totals)? = Totals {
                    since: Some(Instant::now()),
                    ..Totals::default()
                };
            }
            Command::Input(steps) => {
                for (msgs, pause) in steps(output) {
                    send(&session.writer, &msgs)?;
                    thread::sleep(pause);
                }
            }
            Command::End => break,
        }
    }
    Ok(())
}

/// Prints the result, and appends it to `--json` if given.
fn report(args: &Args, t: &Totals) -> Result<()> {
    let seconds = t.since.map_or(0.0, |s| s.elapsed().as_secs_f64()).max(1e-3);
    let saved = |than: u64| {
        if than > 0 {
            100.0 * (1.0 - t.layered as f64 / than as f64)
        } else {
            0.0
        }
    };
    let kbit = |bytes: u64| bytes as f64 * 8.0 / 1000.0 / seconds;
    println!(
        "{:<22} {:>5} frames  layers {:>8.1} kbit/s  flat {:>8.1} kbit/s ({:>5.1} % less)  flat+copies {:>8.1} kbit/s ({:>5.1} % less)",
        args.label,
        t.frames,
        kbit(t.layered),
        kbit(t.flat),
        saved(t.flat),
        kbit(t.flat_copy),
        saved(t.flat_copy),
    );
    if let Some(path) = &args.json {
        let mut f = OpenOptions::new().create(true).append(true).open(path)?;
        writeln!(
            f,
            "{{\"label\":{:?},\"seconds\":{seconds:.2},\"frames\":{},\"layered_bytes\":{},\"flat_bytes\":{},\"flat_copy_bytes\":{}}}",
            args.label, t.frames, t.layered, t.flat, t.flat_copy
        )?;
    }
    Ok(())
}

pub(crate) fn send(writer: &Mutex<SecureWriter>, msgs: &[Message]) -> Result<()> {
    let mut w = lock(writer)?;
    for m in msgs {
        w.send(m)?;
    }
    w.flush()?;
    Ok(())
}
