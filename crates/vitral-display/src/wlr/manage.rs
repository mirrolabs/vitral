// SPDX-License-Identifier: AGPL-3.0-only
//! Sizing, placing and scaling a monitor through the output management
//! protocol (`zwlr_output_manager_v1`), which labwc offers, as `wlr-randr`
//! uses it: the whole layout is sent back, every monitor as it is but the
//! one changed.

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols_wlr::output_management::v1::client::{
    zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1,
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::ZwlrOutputModeV1,
};

use super::Result;

/// What to change of a monitor; what is `None` stays as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Change {
    /// Width and height in pixels, and pictures a second.
    pub mode: Option<(u32, u32, u32)>,
    /// Its place in the desktop's layout.
    pub at: Option<(i32, i32)>,
    pub scale: Option<f64>,
}

/// A monitor as the compositor describes it, preserving mode, position,
/// fractional scale, and rotation of every existing head.
struct Head {
    proxy: ZwlrOutputHeadV1,
    name: Option<String>,
    enabled: bool,
    current_mode: Option<ZwlrOutputModeV1>,
    position: Option<(i32, i32)>,
    scale: Option<f64>,
    transform: Option<wl_output::Transform>,
}

/// How the compositor answered a configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Default)]
struct State {
    heads: Vec<Head>,
    serial: Option<u32>,
    answer: Option<Answer>,
}

/// Applies `change` to the monitor `name`.
pub fn configure(name: &str, change: Change) -> Result<()> {
    // A configuration made while the layout changed is cancelled: made
    // again, from the new layout.
    for _ in 0..3 {
        match apply(name, change)? {
            Answer::Succeeded => return Ok(()),
            Answer::Failed => return Err(format!("the compositor refused to change {name}").into()),
            Answer::Cancelled => {}
        }
    }
    Err(format!("the layout kept changing while {name} was changed").into())
}

fn apply(name: &str, change: Change) -> Result<Answer> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
    let qh = queue.handle();
    let manager: ZwlrOutputManagerV1 = globals.bind(&qh, 1..=2, ()).map_err(|_| {
        "the compositor does not let programs arrange its monitors (zwlr_output_manager_v1)"
    })?;
    let mut state = State::default();
    while state.serial.is_none() {
        queue.blocking_dispatch(&mut state)?;
    }
    let serial = state.serial.unwrap_or_default();
    if !state.heads.iter().any(|h| h.name.as_deref() == Some(name)) {
        return Err(format!("the compositor shows no monitor {name}").into());
    }
    let configuration = manager.create_configuration(serial, &qh, ());
    for head in &state.heads {
        if !head.enabled && head.name.as_deref() != Some(name) {
            configuration.disable_head(&head.proxy);
            continue;
        }
        let configured = configuration.enable_head(&head.proxy, &qh, ());
        if head.name.as_deref() == Some(name) {
            if let Some((width, height, refresh)) = change.mode {
                let millihertz = i32::try_from(refresh.saturating_mul(1000)).unwrap_or(0);
                configured.set_custom_mode(width.try_into()?, height.try_into()?, millihertz);
            } else if let Some(mode) = &head.current_mode {
                configured.set_mode(mode);
            }
            if let Some((x, y)) = change.at.or(head.position) {
                configured.set_position(x, y);
            }
            if let Some(scale) = change.scale.or(head.scale) {
                configured.set_scale(scale);
            }
            if let Some(transform) = head.transform {
                configured.set_transform(transform);
            }
        } else {
            // Explicitly preserve every existing monitor's mode (including Hz),
            // position, fractional scale (e.g. 1.25x), and rotation.
            if let Some(mode) = &head.current_mode {
                configured.set_mode(mode);
            }
            if let Some((x, y)) = head.position {
                configured.set_position(x, y);
            }
            if let Some(scale) = head.scale {
                configured.set_scale(scale);
            }
            if let Some(transform) = head.transform {
                configured.set_transform(transform);
            }
        }
    }
    configuration.apply();
    while state.answer.is_none() {
        queue.blocking_dispatch(&mut state)?;
    }
    configuration.destroy();
    manager.stop();
    connection.flush()?;
    Ok(state.answer.unwrap_or(Answer::Failed))
}

impl Dispatch<ZwlrOutputManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrOutputManagerV1,
        event: zwlr_output_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_output_manager_v1::Event::Head { head } => state.heads.push(Head {
                proxy: head,
                name: None,
                enabled: false,
                current_mode: None,
                position: None,
                scale: None,
                transform: None,
            }),
            zwlr_output_manager_v1::Event::Done { serial } => state.serial = Some(serial),
            _ => {}
        }
    }

    event_created_child!(State, ZwlrOutputManagerV1, [
        zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ZwlrOutputHeadV1,
        event: zwlr_output_head_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(head) = state.heads.iter_mut().find(|h| h.proxy.id() == proxy.id()) else {
            return;
        };
        match event {
            zwlr_output_head_v1::Event::Name { name } => head.name = Some(name),
            zwlr_output_head_v1::Event::Enabled { enabled } => head.enabled = enabled != 0,
            zwlr_output_head_v1::Event::CurrentMode { mode } => head.current_mode = Some(mode),
            zwlr_output_head_v1::Event::Position { x, y } => head.position = Some((x, y)),
            zwlr_output_head_v1::Event::Scale { scale } => head.scale = Some(scale),
            zwlr_output_head_v1::Event::Transform {
                transform: WEnum::Value(transform),
            } => head.transform = Some(transform),
            _ => {}
        }
    }

    event_created_child!(State, ZwlrOutputHeadV1, [
        zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputConfigurationV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrOutputConfigurationV1,
        event: zwlr_output_configuration_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.answer = match event {
            zwlr_output_configuration_v1::Event::Succeeded => Some(Answer::Succeeded),
            zwlr_output_configuration_v1::Event::Failed => Some(Answer::Failed),
            zwlr_output_configuration_v1::Event::Cancelled => Some(Answer::Cancelled),
            _ => state.answer,
        };
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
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

wayland_client::delegate_noop!(State: ignore ZwlrOutputModeV1);
wayland_client::delegate_noop!(State: ignore ZwlrOutputConfigurationHeadV1);
