// SPDX-License-Identifier: AGPL-3.0-only
//! The computer's sound, played as the browser receiver plays it
//! (`docs/audio.md`, spec section 5.18): Opus decoded by libopus, through
//! the adaptive buffer of [`vitral_receiver_core::jitter`], played by the
//! system's output device ([`output`]).
//!
//! The network side hands each audio message to a thread of its own as it
//! arrives ([`Sound`]), never with a frame: that thread decodes, conceals
//! what has not come in time, and feeds the [`player::Player`] that the
//! output device pulls from. The output device is opened when a stream
//! starts and closed when it ends, so that a receiver the sound is not on
//! holds no device.
//!
//! Where the sound plays is the sender's to say (`AudioOwner`); this
//! receiver asks for it only when its user does, with the speaker button
//! of its window ([`crate::button`]) or `--sound here`.

pub mod output;
pub mod player;
mod stream;
#[cfg(test)]
mod tests;

use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use output::{Open, Output};
use player::Player;
use stream::Stream;

/// How often the log says how the sound fares, at most.
const NOTE_EVERY: Duration = Duration::from_secs(30);
/// The longest the thread waits without looking at the player.
const LOOK_EVERY: Duration = Duration::from_millis(5);

/// What the network side hands the sound's thread.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Start {
        channels: u8,
        frame_us: u32,
    },
    Packet {
        seq: u32,
        captured_us: u64,
        data: Vec<u8>,
    },
    Stop,
}

/// Whether this system has somewhere to play, found once: an output device
/// (or the stand-in `VITRAL_AUDIO_OUTPUT` names).
pub fn available() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let found = Output::from_env().exists();
        if !found {
            eprintln!("vitral-receiver: audio: no output device, so no sound is asked for");
        }
        found
    })
}

/// The sound's thread, as the network side sees it.
pub struct Sound {
    commands: mpsc::Sender<Command>,
}

impl Sound {
    /// Starts the thread that plays on `output`.
    pub fn start(output: Output) -> Self {
        let (commands, received) = mpsc::channel();
        let player = Arc::new(Mutex::new(Player::default()));
        let spawned = thread::Builder::new()
            .name("audio".into())
            .spawn(move || run(&received, &output, &player));
        if let Err(e) = spawned {
            eprintln!("vitral-receiver: audio: {e}");
        }
        Self { commands }
    }

    /// A stream starts, or starts again (`AudioStart`).
    pub fn begin(&self, channels: u8, frame_us: u32) {
        self.send(Command::Start { channels, frame_us });
    }

    /// A packet arrived (`AudioPacket`).
    pub fn packet(&self, seq: u32, captured_us: u64, data: Vec<u8>) {
        self.send(Command::Packet {
            seq,
            captured_us,
            data,
        });
    }

    /// The stream ends: the link closed, or the sound went elsewhere.
    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    fn send(&self, command: Command) {
        // Fails only if the thread ended, when nothing plays anyway.
        let _ = self.commands.send(command);
    }
}

/// The thread: plays what it is handed until the network side is gone.
fn run(commands: &mpsc::Receiver<Command>, output: &Output, player: &Arc<Mutex<Player>>) {
    let clock = Instant::now();
    let now = || clock.elapsed().as_secs_f64() * 1000.0;
    let mut playing = Playing::default();
    loop {
        // Without a stream nothing is due: the next command is awaited.
        let command = match &playing.stream {
            None => match commands.recv() {
                Ok(c) => Some(c),
                Err(_) => return,
            },
            Some(stream) => {
                let due = stream.due_in(now());
                let wait = due.map_or(LOOK_EVERY, |ms| Duration::from_secs_f64(ms / 1000.0));
                match commands.recv_timeout(wait.min(LOOK_EVERY)) {
                    Ok(c) => Some(c),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        };
        let Ok(mut p) = player.lock() else {
            return;
        };
        if let Some(command) = command {
            playing.handle(command, &mut p, output, player, now());
        }
        if let Some(stream) = &mut playing.stream {
            stream.deadline(&mut p, now());
            if playing.noted_at.elapsed() > NOTE_EVERY {
                playing.noted_at = Instant::now();
                eprintln!("vitral-receiver: audio: {}", stream.jitter.note());
            }
        }
    }
}

/// The stream being played, and the device it plays on.
struct Playing {
    stream: Option<Stream>,
    device: Option<Open>,
    noted_at: Instant,
}

impl Default for Playing {
    fn default() -> Self {
        Self {
            stream: None,
            device: None,
            noted_at: Instant::now(),
        }
    }
}

impl Playing {
    fn handle(
        &mut self,
        command: Command,
        p: &mut Player,
        output: &Output,
        player: &Arc<Mutex<Player>>,
        now_ms: f64,
    ) {
        match command {
            Command::Start { channels, frame_us } => {
                p.reset();
                self.stream = match Stream::new(channels, frame_us) {
                    Ok(stream) => Some(stream),
                    Err(e) => {
                        eprintln!("vitral-receiver: audio: {e}");
                        None
                    }
                };
                let Some(stream) = &self.stream else {
                    return;
                };
                p.set_target(stream.jitter.target_ms(), false);
                eprintln!(
                    "vitral-receiver: audio: opus, {channels} channels, {} ms packets, \
                     libopus, buffer from {:.0} ms",
                    frame_us / 1000,
                    stream.jitter.target_ms()
                );
                if self.device.is_none() {
                    match output.open(Arc::clone(player)) {
                        Ok((open, name)) => {
                            eprintln!("vitral-receiver: audio: playing on {name}");
                            self.device = Some(open);
                        }
                        Err(e) => eprintln!("vitral-receiver: audio: cannot play: {e}"),
                    }
                }
                self.noted_at = Instant::now();
            }
            Command::Packet {
                seq,
                captured_us,
                data,
            } => {
                if let Some(stream) = &mut self.stream {
                    stream.packet(p, seq, captured_us, &data, now_ms);
                }
            }
            Command::Stop => {
                if let Some(stream) = self.stream.take() {
                    eprintln!("vitral-receiver: audio: stopped: {}", stream.jitter.note());
                }
                self.device = None;
                p.reset();
            }
        }
    }
}
