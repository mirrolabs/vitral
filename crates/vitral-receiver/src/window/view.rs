// SPDX-License-Identifier: AGPL-3.0-only
//! One window: the output it shows, a copy of its picture, and the surface
//! it is drawn through, at the picture's size or full screen on a monitor.

use std::num::NonZeroU32;
use std::rc::Rc;

use softbuffer::{Context, Surface};
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window};

use crate::button::{self, Owner};
use crate::{input, Result};

/// How a window opens.
pub(super) enum Opening {
    /// A window of this size.
    Sized(u32, u32),
    /// Full screen on this monitor, without borders.
    FullScreen(MonitorHandle),
}

/// A window and what it shows.
pub(super) struct View {
    pub window: Rc<Window>,
    surface: Surface<Rc<Window>, Rc<Window>>,
    /// The screen it is, with several; `None` for the one window.
    pub screen: Option<u16>,
    /// The output it shows, and a copy of its picture, of `size`, as of
    /// the picture's generation `seen`.
    pub output: Option<u16>,
    pub picture: Vec<u32>,
    pub size: (u32, u32),
    pub seen: u64,
    /// Whether it has the keyboard focus.
    pub focused: bool,
}

impl View {
    pub fn open(event_loop: &ActiveEventLoop, screen: Option<u16>, how: Opening) -> Result<Self> {
        let attributes = Window::default_attributes().with_title("Vitral");
        let attributes = match how {
            Opening::Sized(width, height) => {
                attributes.with_inner_size(PhysicalSize::new(width, height))
            }
            Opening::FullScreen(monitor) => attributes
                .with_position(monitor.position())
                .with_fullscreen(Some(Fullscreen::Borderless(Some(monitor)))),
        };
        let window = Rc::new(event_loop.create_window(attributes)?);
        let context = Context::new(Rc::clone(&window)).map_err(|e| e.to_string())?;
        let surface = Surface::new(&context, Rc::clone(&window)).map_err(|e| e.to_string())?;
        Ok(Self {
            window,
            surface,
            screen,
            output: None,
            picture: Vec::new(),
            size: (0, 0),
            seen: 0,
            focused: false,
        })
    }

    /// The window's size inside, in pixels.
    pub fn inner(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width, size.height)
    }

    /// Draws the picture scaled to fit, and the speaker button over it if
    /// `speaker` says where the sound is.
    pub fn draw(&mut self, speaker: Option<&Owner>) -> Result<()> {
        let (width, height) = self.inner();
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Ok(());
        };
        self.surface.resize(w, h).map_err(|e| e.to_string())?;
        let mut buffer = self.surface.buffer_mut().map_err(|e| e.to_string())?;
        input::draw_fitted(&mut buffer, (width, height), &self.picture, self.size);
        if let Some(owner) = speaker {
            let scale = self.window.scale_factor();
            button::draw(&mut buffer, (width, height), scale, owner);
        }
        buffer.present().map_err(|e| e.to_string())?;
        Ok(())
    }
}
