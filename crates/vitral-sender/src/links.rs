// SPDX-License-Identifier: AGPL-3.0-only
//! Opening links to receivers in the background, one after another or, with
//! `--web`, as browsers arrive.

use std::collections::HashSet;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use vitral_transport::identity::TrustStore;
use vitral_transport::secure::{SecureLink, TerminalPairing};
use vitral_transport::web;

use crate::{ConnectedReceiver, LinkArgs, Result, Waker};

/// How long the links wait before they try again after a receiver could not
/// be reached or greeted.
const RETRY_AFTER: Duration = Duration::from_secs(2);

/// Where the receivers greeted go: to the sender's loop, through
/// [`Links::try_next`].
type Found = mpsc::Sender<std::result::Result<ConnectedReceiver, String>>;

/// What greeting a receiver takes ([`ConnectedReceiver::greet`]).
#[derive(Clone)]
struct Greeting {
    program: &'static str,
    to: String,
    args: LinkArgs,
    wake: Waker,
    audio: Option<Arc<crate::sound::Hub>>,
    disabled: Arc<Mutex<HashSet<String>>>,
}

impl Greeting {
    /// Greets the receiver at the end of `link`.
    fn greet(&self, link: SecureLink) -> Result<ConnectedReceiver> {
        ConnectedReceiver::greet(
            link,
            self.program,
            &self.to,
            &self.args,
            &self.wake,
            self.audio.as_ref(),
        )
    }

    /// Greets the browser at the end of `link` in a thread of its own and
    /// hands it to `found`: a page slow to greet, or gone before it did,
    /// holds up no other. Two greeted in turn waited for each other, and a
    /// phone's second link showed its picture only when the first one's
    /// greeting ended.
    fn greet_apart(&self, link: SecureLink, found: &Found) {
        if self
            .disabled
            .lock()
            .is_ok_and(|set| set.contains(&link.peer.fingerprint))
        {
            drop(link);
            return;
        }
        let (greeting, found) = (self.clone(), found.clone());
        let spawned = thread::Builder::new()
            .name("greeting".into())
            .spawn(move || match greeting.greet(link) {
                Ok(receiver) => {
                    if found.send(Ok(receiver)).is_ok() {
                        (greeting.wake)();
                    }
                }
                Err(e) => eprintln!("{}: {e}", greeting.program),
            });
        if let Err(e) = spawned {
            eprintln!("{}: a browser was not greeted: {e}", self.program);
        }
    }
}

/// Receivers, opened in the background. A sender that connects to its
/// receiver opens the next link only after the previous receiver left. One
/// that serves browsers (`--web`) keeps accepting them: a browser that
/// arrives while another is connected takes the screen, so that a tab left
/// open or a tablet gone to sleep never keeps a new device waiting. Only a
/// paired browser, or one paired with the code typed here, gets that far.
pub struct Links {
    found: mpsc::Receiver<std::result::Result<ConnectedReceiver, String>>,
    want: mpsc::Sender<()>,
    trust: Arc<Mutex<TrustStore>>,
    /// The computer's sound, if it is sent, and the program, for its log.
    audio: Option<Arc<crate::sound::Hub>>,
    /// Devices paused by the user (`off DEVICE`), whose reconnects are
    /// silently ignored until re-enabled (`on DEVICE`).
    disabled: Arc<Mutex<HashSet<String>>>,
    program: &'static str,
}

impl Links {
    /// Starts opening links as `args` says. `program` names the caller in
    /// messages; `wake` is called when a receiver arrives.
    pub fn open(program: &'static str, args: &LinkArgs, wake: Waker) -> Result<Self> {
        let mut links = web::Links::new(
            program,
            &args.connect,
            args.web.as_deref(),
            args.web_root.clone(),
            args.identity_dir.clone(),
            &args.web_page,
        )?;
        if args.until_input_ends {
            crate::stdin::exit_when_input_ends();
        }
        let to = args.web.as_deref().map_or(args.connect.clone(), |a| {
            format!("a web browser through {a}")
        });
        let pairing = TerminalPairing {
            preset: args.pairing_code.clone(),
        };
        let serves_browsers = links.is_web();
        let trust = links.trust();
        let audio = crate::sound::start(program, args.audio);
        let disabled = Arc::new(Mutex::new(HashSet::new()));
        let greeting = Greeting {
            program,
            to,
            args: args.clone(),
            audio: audio.clone(),
            disabled: Arc::clone(&disabled),
            wake,
        };
        let (found, found_rx) = mpsc::channel();
        let (want, wanted) = mpsc::channel::<()>();
        let accepting = move || {
            let mut first = true;
            loop {
                let link = match links.next(&pairing) {
                    Ok(link) => link,
                    Err(_) if !first && !links.is_web() => {
                        thread::sleep(RETRY_AFTER);
                        continue;
                    }
                    Err(e) => {
                        let _ = found.send(Err(e.to_string()));
                        (greeting.wake)();
                        return;
                    }
                };
                if serves_browsers {
                    greeting.greet_apart(link, &found);
                    continue;
                }
                match greeting.greet(link) {
                    Ok(receiver) => {
                        first = false;
                        if found.send(Ok(receiver)).is_err() {
                            return;
                        }
                        (greeting.wake)();
                        if wanted.recv().is_err() {
                            return;
                        }
                    }
                    Err(e) => {
                        say!(program, "{e}");
                        thread::sleep(RETRY_AFTER);
                    }
                }
            }
        };
        // As `thread::spawn` does, with a name.
        thread::Builder::new()
            .name("links".into())
            .spawn(accepting)
            .expect("failed to spawn thread");
        Ok(Self {
            found: found_rx,
            want,
            trust,
            audio,
            disabled,
            program,
        })
    }

    /// The computer's user asked for the sound on `device` (its
    /// fingerprint), with `sound DEVICE here`: it plays there as when the
    /// device's user asks for it with the page's button. The log says so
    /// where no link of the device takes audio, for the application.
    pub fn play_sound_on(&self, device: &str) {
        let found = self
            .audio
            .as_ref()
            .is_some_and(|hub| hub.want_device(device));
        if !found {
            eprintln!(
                "{}: audio: device {device} {}",
                self.program,
                crate::sound::NO_SOUND
            );
        }
    }

    /// The receiver that arrived, if one did. With `--web` one may arrive
    /// while another is connected: it takes the screen (see
    /// [`ConnectedReceiver::replaced`]).
    pub fn try_next(&self) -> Result<Option<ConnectedReceiver>> {
        match self.found.try_recv() {
            Ok(Ok(receiver)) => Ok(Some(receiver)),
            Ok(Err(e)) => Err(e.into()),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err("the link thread stopped".into()),
        }
    }

    /// Forgets the paired device `device` (its fingerprint): it must pair
    /// again, with a new code, to connect; true if it was paired. The
    /// caller lets go of its link, if it has one.
    pub fn forget(&self, device: &str) -> Result<bool> {
        let mut trust = self
            .trust
            .lock()
            .map_err(|_| "the trust store is unusable")?;
        Ok(trust.forget(device)?)
    }

    /// Pauses `device` (`off DEVICE`) so background reconnect attempts from an
    /// open browser tab do not re-create its virtual monitor until [`enable`](Self::enable).
    pub fn disable(&self, device: &str) {
        let mut set = crate::lock(&self.disabled);
        set.insert(device.to_owned());
    }

    /// Re-enables a paused `device` (`on DEVICE`) so it may connect again.
    pub fn enable(&self, device: &str) {
        let mut set = crate::lock(&self.disabled);
        set.remove(device);
    }

    /// Asks for the next receiver, once the current one left.
    pub fn want_next(&self) -> Result<()> {
        self.want
            .send(())
            .map_err(|_| "the link thread stopped".into())
    }
}

#[cfg(test)]
mod tests;
