// SPDX-License-Identifier: AGPL-3.0-only
//! KWin's monitors: each one's name, where it lies on the desktop and how
//! large it is there, in logical pixels (`zxdg_output_v1`), and its size in
//! pixels and model (`wl_output`). Read again as they change, as when a
//! monitor is moved or scaled in the display settings.

use std::time::{Duration, Instant};

use vitral_sender::command::Monitor;
use wayland_client::globals::{registry_queue_init, GlobalList, GlobalListContents};
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::ZxdgOutputManagerV1,
    zxdg_output_v1::{self, ZxdgOutputV1},
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

use super::{kscreen, Result};

/// A monitor of the desktop.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Area {
    pub name: String,
    /// Its model, as the monitor says it.
    pub model: String,
    /// The `wl_output` global it was listed under.
    pub global: u32,
    /// Its logical position and size.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Its size in pixels.
    pub pixels: (i32, i32),
}

/// The monitors, as they arrive, by the order they were listed in.
#[derive(Default)]
pub struct Monitors {
    pub areas: Vec<Area>,
}

impl Monitors {
    pub fn find(&self, name: &str) -> Option<&Area> {
        self.areas.iter().find(|a| a.name == name)
    }
}

/// The monitors on `connection`, with the queue that reads their changes,
/// and the connection's globals for other uses.
pub fn list(connection: &Connection) -> Result<(EventQueue<Monitors>, Monitors, GlobalList)> {
    let (globals, mut queue) = registry_queue_init::<Monitors>(connection)?;
    let qh = queue.handle();
    let manager: ZxdgOutputManagerV1 = globals
        .bind(&qh, 2..=3, ())
        .map_err(|_| "KWin says not where its monitors are (zxdg_output_manager_v1)")?;
    let mut monitors = Monitors::default();
    for global in globals.contents().clone_list() {
        if global.interface == "wl_output" {
            let index = monitors.areas.len() as u32;
            monitors.areas.push(Area {
                global: global.name,
                ..Area::default()
            });
            let output: wl_output::WlOutput =
                globals
                    .registry()
                    .bind(global.name, global.version.min(4), &qh, index);
            manager.get_xdg_output(&output, &qh, index);
        }
    }
    queue.roundtrip(&mut monitors)?;
    queue.roundtrip(&mut monitors)?;
    Ok((queue, monitors, globals))
}

/// The name of the monitor KWin calls `name`, once it shows it to other
/// programs, within `within`.
pub fn named(name: &str, within: Duration) -> Result<String> {
    let connection = Connection::connect_to_env()?;
    let started = Instant::now();
    loop {
        let (_, monitors, _) = list(&connection)?;
        if let Some(found) = monitors.find(name) {
            return Ok(found.name.clone());
        }
        if started.elapsed() > within {
            return Err(format!("KWin shows no monitor {name}").into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The monitor on `connector`, or the main one: its `wl_output` global, its
/// name and its size in pixels.
pub fn chosen(connector: Option<&str>) -> Result<(u32, String, (u32, u32))> {
    let connection = Connection::connect_to_env()?;
    let (_, monitors, _) = list(&connection)?;
    let name = match connector {
        Some(name) => Some(name.to_owned()),
        None => kscreen::primary(),
    };
    let found = match &name {
        Some(name) => monitors.find(name),
        None => monitors.areas.first(),
    };
    let area = found.ok_or_else(|| match &name {
        Some(name) => format!("KWin shows no monitor {name}"),
        None => "KWin shows no monitor".into(),
    })?;
    let (w, h) = area.pixels;
    Ok((
        area.global,
        area.name.clone(),
        (u32::try_from(w)?, u32::try_from(h)?),
    ))
}

/// The monitors, for `--list-monitors`, the main one marked.
pub fn listed() -> Result<Vec<Monitor>> {
    let connection = Connection::connect_to_env()?;
    let (_, monitors, _) = list(&connection)?;
    let primary = kscreen::primary();
    Ok(monitors
        .areas
        .iter()
        .enumerate()
        .map(|(i, a)| Monitor {
            id: a.name.clone(),
            width: a.pixels.0.max(0) as u32,
            height: a.pixels.1.max(0) as u32,
            x: a.x,
            y: a.y,
            primary: primary.as_ref().map_or(i == 0, |p| *p == a.name),
            model: a.model.clone(),
        })
        .collect())
}

impl Dispatch<ZxdgOutputV1, u32> for Monitors {
    fn event(
        state: &mut Self,
        _: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        index: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(area) = state.areas.get_mut(*index as usize) else {
            return;
        };
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => (area.x, area.y) = (x, y),
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                (area.w, area.h) = (width, height);
            }
            zxdg_output_v1::Event::Name { name } if area.name.is_empty() => area.name = name,
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for Monitors {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        index: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(area) = state.areas.get_mut(*index as usize) else {
            return;
        };
        match event {
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => area.pixels = (width, height),
            wl_output::Event::Geometry { model, .. } => area.model = model,
            wl_output::Event::Name { name } => area.name = name,
            _ => {}
        }
    }
}

macro_rules! ignore_events {
    ($($proxy:ty),*) => {$(
        impl Dispatch<$proxy, ()> for Monitors {
            fn event(
                _: &mut Self,
                _: &$proxy,
                _: <$proxy as Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )*};
}

ignore_events!(OrgKdeKwinFakeInput, ZxdgOutputManagerV1);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Monitors {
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
