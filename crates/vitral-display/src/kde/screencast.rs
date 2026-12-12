// SPDX-License-Identifier: AGPL-3.0-only
//! A monitor recorded through KWin's screen cast protocol
//! (`zkde_screencast_unstable_v1`): a new virtual monitor, which KWin adds
//! to the desktop like any connected one, or an existing monitor. KWin
//! records it into a PipeWire node, said once the stream is made. The
//! stream lasts as long as this connection: KWin removes a virtual monitor
//! once its stream is closed, also when the program is killed.

use std::time::{Duration, Instant};

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_plasma::screencast::v1::client::{
    zkde_screencast_stream_unstable_v1::{self as stream, ZkdeScreencastStreamUnstableV1},
    zkde_screencast_unstable_v1::ZkdeScreencastUnstableV1,
};

use super::Result;

/// `zkde_screencast_unstable_v1.pointer.metadata`: the cursor goes beside
/// the pictures, as GNOME's does, and is sent as the receivers' own.
const POINTER_METADATA: u32 = 4;
/// How long KWin may take to make the stream.
const WAIT: Duration = Duration::from_secs(10);

/// A stream KWin records, open while this lives.
pub struct Stream {
    connection: Connection,
    stream: ZkdeScreencastStreamUnstableV1,
    /// The PipeWire node of its pictures.
    pub node: u32,
    _queue: EventQueue<State>,
}

/// What KWin said of the stream.
#[derive(Default)]
pub struct State {
    node: Option<u32>,
    failed: Option<String>,
    closed: bool,
}

/// What to record.
pub enum What<'a> {
    /// A new monitor named `name`, which the desktop's settings call
    /// `description`, of `size` logical pixels shown at `scale`.
    Virtual {
        name: &'a str,
        description: &'a str,
        size: (u32, u32),
        scale: f64,
    },
    /// The monitor bound as this connection's `wl_output` of this name.
    Output(u32),
}

impl Stream {
    /// Asks KWin to record `what`, and waits for its PipeWire node.
    pub fn start(what: What<'_>) -> Result<Self> {
        let connection = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
        let qh = queue.handle();
        let casts: ZkdeScreencastUnstableV1 = globals.bind(&qh, 1..=4, ()).map_err(|_| {
            "KWin lets this program record no monitor (zkde_screencast_unstable_v1): \
             it needs the permission vitral-display's .desktop file asks for"
        })?;
        let stream = match what {
            What::Virtual {
                name,
                description,
                size,
                scale,
            } => {
                let (w, h) = (i32::try_from(size.0)?, i32::try_from(size.1)?);
                if casts.version() >= 4 {
                    casts.stream_virtual_output_with_description(
                        name.into(),
                        description.into(),
                        w,
                        h,
                        scale,
                        POINTER_METADATA,
                        &qh,
                        (),
                    )
                } else if casts.version() >= 2 {
                    casts.stream_virtual_output(name.into(), w, h, scale, POINTER_METADATA, &qh, ())
                } else {
                    return Err("this KWin adds no virtual monitor (screen cast version 2)".into());
                }
            }
            What::Output(global) => {
                let output: wl_output::WlOutput = globals.registry().bind(global, 1, &qh, ());
                casts.stream_output(&output, POINTER_METADATA, &qh, ())
            }
        };
        let mut state = State::default();
        let started = Instant::now();
        while state.node.is_none() {
            if let Some(why) = state.failed.take() {
                stream.close();
                return Err(format!("KWin did not record the monitor: {why}").into());
            }
            if state.closed || started.elapsed() > WAIT {
                return Err("KWin did not record the monitor".into());
            }
            queue.roundtrip(&mut state)?;
            if state.node.is_none() {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let node = state.node.unwrap_or_default();
        Ok(Self {
            connection,
            stream,
            node,
            _queue: queue,
        })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stream.close();
        let _ = self.connection.flush();
    }
}

impl Dispatch<ZkdeScreencastStreamUnstableV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZkdeScreencastStreamUnstableV1,
        event: stream::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            stream::Event::Created { node } => state.node = Some(node),
            stream::Event::Failed { error } => state.failed = Some(error),
            stream::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<ZkdeScreencastUnstableV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZkdeScreencastUnstableV1,
        _: <ZkdeScreencastUnstableV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_output::WlOutput,
        _: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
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
