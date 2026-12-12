// SPDX-License-Identifier: AGPL-3.0-only
//! Using this computer as a screen: `vitral-receiver` running, seen through
//! what it says.

use std::net::{IpAddr, UdpSocket};

use crate::events::ProgramEvent;
use crate::runner::{self, Runner};
use crate::troubles::Trouble;

/// Where senders connect to.
pub const PORT: u16 = 7420;

/// `vitral-receiver` running.
pub struct Receiving {
    runner: Runner,
    pub listening: bool,
    /// The code to type on the other computer, while it waits for it.
    pub code: Option<String>,
    /// The computer whose screen this one shows.
    pub showing: Option<String>,
    /// The last problem, and the program's own words.
    pub problem: Option<(Trouble, String)>,
    pub ended: bool,
}

#[derive(Default)]
pub struct Receive {
    pub receiving: Option<Receiving>,
    pub error: Option<String>,
}

impl Receive {
    /// Starts `vitral-receiver`, which opens its own window for the screen.
    pub fn start(&mut self, wake: impl Fn() + Send + Clone + 'static) {
        self.error = None;
        let Some(program) = runner::locate("vitral-receiver") else {
            self.error = Some("vitral-receiver".into());
            return;
        };
        // It ends with the application, however the application ends.
        let args = vec![
            "--until-input-ends".to_owned(),
            "--listen".to_owned(),
            format!("0.0.0.0:{PORT}"),
        ];
        match Runner::start(&program, &args, &[], wake) {
            Ok(runner) => {
                self.receiving = Some(Receiving {
                    runner,
                    listening: false,
                    code: None,
                    showing: None,
                    problem: None,
                    ended: false,
                })
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub fn stop(&mut self) {
        self.receiving = None;
    }

    pub fn update(&mut self) {
        let Some(r) = &mut self.receiving else {
            return;
        };
        for event in r.runner.poll() {
            match event {
                ProgramEvent::Listening(_) => r.listening = true,
                ProgramEvent::ShowCode(code) => r.code = Some(code),
                ProgramEvent::Connected(arrival) => {
                    r.code = None;
                    r.showing = Some(arrival.name);
                }
                ProgramEvent::Left(_) => r.showing = None,
                // A pairing that failed or was given up: its code is over.
                ProgramEvent::Problem(text) => {
                    r.code = None;
                    r.problem = Some((Trouble::of(&text), text));
                }
                ProgramEvent::Ended => r.ended = true,
                _ => {}
            }
        }
    }
}

/// This computer's address on the local network: the one its traffic
/// leaves from. No packet is sent to find it.
pub fn local_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    socket.local_addr().ok().map(|a| a.ip())
}
