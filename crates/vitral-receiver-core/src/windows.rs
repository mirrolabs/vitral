// SPDX-License-Identifier: AGPL-3.0-only
//! The sender's windows, text-field focus on its screen, and how this device
//! shows the desktop (`WindowList`, `TextFocus`, `ScreenOptions`; spec
//! §5.21).
//!
//! These messages are handed to the application as they arrive, never as
//! part of a frame. The decoder already checked each one whole.

use vitral_proto::{caps, Message};

use crate::{require, Applied, Event, Receiver, ReceiverError};

impl Receiver {
    /// Applies a `WindowList`, `TextFocus` or `ScreenOptions`, allowed once
    /// `caps::more::WINDOWS` was negotiated.
    pub(crate) fn windows(&mut self, msg: Message, negotiated: u32) -> Applied {
        require(negotiated, caps::MORE, "windows")?;
        require(self.negotiated_more(), caps::more::WINDOWS, "windows")?;
        match msg {
            Message::WindowList { screens, windows } => {
                Ok(Some(Event::WindowList { screens, windows }))
            }
            Message::TextFocus { focused } => Ok(Some(Event::TextFocus { focused })),
            Message::ScreenOptions {
                mode,
                screen,
                width,
                height,
                scale,
                flags,
            } => Ok(Some(Event::ScreenOptions {
                mode,
                screen,
                width,
                height,
                scale,
                flags,
            })),
            other => Err(ReceiverError::UnexpectedMessage(other.kind())),
        }
    }
}

#[cfg(test)]
mod tests {
    use vitral_proto::{caps, ListedScreen, ListedWindow, Message, Role, VERSION};

    use crate::{Event, Limits, Receiver, ReceiverError};

    /// A receiver greeted by a sender, both announcing the window list in
    /// the second word (`receiver`, `sender`) or not.
    fn greeted(receiver: u32, sender: u32) -> Receiver {
        let mut r = Receiver::with_caps(Limits::default(), caps::ALL).with_more_caps(receiver);
        let more = if sender == 0 { 0 } else { caps::MORE };
        r.handle(Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: caps::ALL & !caps::MORE | more,
        })
        .unwrap();
        if more != 0 && r.features().is_some() {
            r.handle(Message::Features { caps: sender }).unwrap();
        }
        r
    }

    fn list() -> Message {
        Message::WindowList {
            screens: vec![ListedScreen {
                name: "HDMI-1".into(),
                shown_on: "Tablet".into(),
                here: true,
                primary: false,
                own: true,
            }],
            windows: vec![ListedWindow {
                id: 4,
                title: "Notes".into(),
                app: "gedit".into(),
                screen: 0,
                minimized: false,
                elevated: false,
            }],
        }
    }

    #[test]
    fn windows_and_text_focus_are_handed_over_once_negotiated() {
        let mut r = greeted(caps::more::WINDOWS, caps::more::WINDOWS);
        let Ok(Some(Event::WindowList { screens, windows })) = r.handle(list()) else {
            panic!("the list is handed over");
        };
        assert_eq!((screens[0].here, windows[0].id), (true, 4));
        assert_eq!(
            r.handle(Message::TextFocus { focused: true }),
            Ok(Some(Event::TextFocus { focused: true }))
        );
        let options = Message::ScreenOptions {
            mode: 1,
            screen: 0,
            width: 1920,
            height: 1080,
            scale: 0,
            flags: 0,
        };
        assert!(matches!(
            r.handle(options),
            Ok(Some(Event::ScreenOptions { width: 1920, .. }))
        ));
    }

    #[test]
    fn windows_not_negotiated_are_a_protocol_error() {
        let refused = Err(ReceiverError::NotNegotiated("windows"));
        let mut r = greeted(0, caps::more::WINDOWS);
        assert_eq!(r.handle(list()), refused);
        let mut r = greeted(caps::more::WINDOWS, 0);
        assert_eq!(r.handle(Message::TextFocus { focused: false }), refused);
        // A request only a receiver sends.
        let request = Message::WindowRequest {
            action: 0,
            id: 0,
            screen: 0,
        };
        assert!(greeted(caps::more::ALL, caps::more::ALL)
            .handle(request)
            .is_err());
        let request = Message::ScreenRequest {
            action: 0,
            value: 0,
        };
        assert!(greeted(caps::more::ALL, caps::more::ALL)
            .handle(request)
            .is_err());
    }
}
