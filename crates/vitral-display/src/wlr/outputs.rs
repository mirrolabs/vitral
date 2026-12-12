// SPDX-License-Identifier: AGPL-3.0-only
//! The monitors of the compositor as Wayland tells them: each one's name
//! (such as `HEADLESS-1`, `wl_output` version 4), place and size. Sway and
//! Hyprland also list them through their own sockets; labwc and other
//! wlroots compositors list them only this way.

use wayland_client::globals::{registry_queue_init, GlobalList, GlobalListContents};
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};

use super::ipc::Output;
use super::Result;

/// The globals of a connection, with a queue for the monitors bound to read
/// what they are.
pub struct Outputs {
    pub globals: GlobalList,
    queue: EventQueue<Seen>,
}

/// What one monitor said about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Described {
    pub name: Option<String>,
    /// Its place in the desktop's layout.
    pub at: (i32, i32),
    /// The size of its current mode, in pixels.
    pub size: Option<(i32, i32)>,
}

/// The monitors bound, and what each said, as it arrives.
#[derive(Default)]
pub struct Seen {
    monitors: Vec<(wl_output::WlOutput, Described)>,
}

impl Seen {
    fn of(&mut self, output: &wl_output::WlOutput) -> &mut Described {
        let at = match self.monitors.iter().position(|(o, _)| o == output) {
            Some(at) => at,
            None => {
                let blank = Described {
                    name: None,
                    at: (0, 0),
                    size: None,
                };
                self.monitors.push((output.clone(), blank));
                self.monitors.len() - 1
            }
        };
        &mut self.monitors[at].1
    }
}

impl std::ops::Deref for Outputs {
    type Target = GlobalList;

    fn deref(&self) -> &GlobalList {
        &self.globals
    }
}

impl Outputs {
    /// The globals the compositor offers on `connection`.
    pub fn bind(connection: &Connection) -> Result<Self> {
        let (globals, queue) = registry_queue_init::<Seen>(connection)?;
        Ok(Self { globals, queue })
    }

    /// True if the compositor offers the global `interface`.
    pub fn offers(&self, interface: &str) -> bool {
        self.globals
            .contents()
            .with_list(|list| list.iter().any(|g| g.interface == interface))
    }

    /// Binds every monitor and waits for what each says about itself.
    fn describe(&mut self) -> Result<Vec<(wl_output::WlOutput, Described)>> {
        let qh = self.queue.handle();
        let registry = self.globals.registry().clone();
        let listed = self.globals.contents().clone_list();
        for global in listed.iter().filter(|g| g.interface == "wl_output") {
            if global.version < 4 {
                return Err(
                    "the compositor does not name its monitors (wl_output version 4)".into(),
                );
            }
            registry.bind::<wl_output::WlOutput, _, _>(global.name, 4, &qh, ());
        }
        let mut seen = Seen::default();
        self.queue.roundtrip(&mut seen)?;
        Ok(seen.monitors)
    }
}

/// The monitor named `name`, if the compositor shows it.
pub fn find_output(outputs: &mut Outputs, name: &str) -> Result<Option<wl_output::WlOutput>> {
    Ok(find_mode(outputs, name)?.map(|(output, _)| output))
}

/// A monitor, and the size of its current mode in pixels, which its
/// pictures have, if it said it.
pub type WithMode = (wl_output::WlOutput, Option<(i32, i32)>);

/// The monitor named `name`, if the compositor shows it, with its mode's
/// size.
pub fn find_mode(outputs: &mut Outputs, name: &str) -> Result<Option<WithMode>> {
    let mut found = None;
    for (output, described) in outputs.describe()? {
        if found.is_none() && described.name.as_deref() == Some(name) {
            found = Some((output, described.size));
        } else {
            output.release();
        }
    }
    Ok(found)
}

/// The monitors of the desktop on `connection`, in the order the compositor
/// lists them.
pub fn list_outputs(connection: &Connection) -> Result<Vec<Output>> {
    let mut outputs = Outputs::bind(connection)?;
    let described = outputs.describe()?;
    let mut list = Vec::new();
    for (output, described) in described {
        output.release();
        list.extend(as_output(described));
    }
    Ok(list)
}

/// A monitor that said its name and size, as the desktop's layout has it.
pub(super) fn as_output(described: Described) -> Option<Output> {
    let (width, height) = described.size?;
    Some(Output {
        name: described.name?,
        x: described.at.0.into(),
        y: described.at.1.into(),
        width: width.into(),
        height: height.into(),
        focused: false,
    })
}

impl Dispatch<wl_output::WlOutput, ()> for Seen {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let described = state.of(output);
        match event {
            wl_output::Event::Name { name } => described.name = Some(name),
            wl_output::Event::Geometry { x, y, .. } => described.at = (x, y),
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => described.size = Some((width, height)),
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Seen {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
