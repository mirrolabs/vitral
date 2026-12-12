// SPDX-License-Identifier: AGPL-3.0-only
//! This desktop's windows, for a device to bring one to its screen or send
//! it to another monitor ([`vitral_sender::bring`], `docs/bring-windows.md`):
//! listed and moved through `vitral_win32::windows`, the monitors named by
//! their device names (`\\.\DISPLAY2`), and the text field that has the
//! keyboard found by UI Automation or the system's text cursor
//! (`vitral_win32::text_focus`). On other systems, where this
//! program is tested on X11, devices are not offered the list.

use std::sync::{Arc, OnceLock};

use vitral_sender::bring::{Desk, Here};

use crate::place::Place;

/// The desk of this program's screens, once started.
static DESK: OnceLock<Option<Arc<Desk>>> = OnceLock::new();

/// Starts looking after the desktop's windows, once, and gives the desk.
pub fn start(program: &'static str) -> Option<Arc<Desk>> {
    DESK.get_or_init(|| start_desk(program)).clone()
}

/// The desk, once started.
pub fn desk() -> Option<Arc<Desk>> {
    DESK.get()?.clone()
}

/// The window list of a screen recording the monitor `place` follows.
pub fn here(place: &Arc<Place>) -> Option<Here> {
    let desk = DESK.get()?.clone()?;
    let place = Arc::clone(place);
    Some(Here {
        desk,
        monitor: Arc::new(move || Some(place.name())),
    })
}

#[cfg(windows)]
fn start_desk(program: &'static str) -> Option<Arc<Desk>> {
    Some(Desk::start(program, Box::new(listing::Listing::default())))
}

#[cfg(not(windows))]
fn start_desk(_: &'static str) -> Option<Arc<Desk>> {
    None
}

#[cfg(windows)]
mod listing {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use vitral_sender::bring::{Desktop, Monitor, Window};
    use vitral_sender::Result;
    use vitral_win32::text_field;
    use vitral_win32::window_place::Edges;
    use vitral_win32::windows::{self, moves};

    /// How long the monitors' models stay known before they are read again.
    const MODELS_KEPT: Duration = Duration::from_secs(10);

    /// The windows of Windows, and the models of its monitors as they name
    /// themselves, read now and then: reading them costs more than a look.
    #[derive(Default)]
    pub struct Listing {
        models: Mutex<Option<(Instant, HashMap<String, String>)>>,
    }

    impl Listing {
        /// The model of each monitor by its device name.
        fn models(&self) -> HashMap<String, String> {
            let mut kept = self.models.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((at, models)) = kept.as_ref() {
                if at.elapsed() < MODELS_KEPT {
                    return models.clone();
                }
            }
            let models: HashMap<String, String> = crate::capture::monitors()
                .map(|all| all.into_iter().map(|(_, s)| (s.name, s.model)).collect())
                .unwrap_or_default();
            *kept = Some((Instant::now(), models.clone()));
            models
        }
    }

    impl Desktop for Listing {
        fn monitors(&self) -> Result<Vec<Monitor>> {
            let models = self.models();
            Ok(windows::monitors()
                .into_iter()
                .map(|m| Monitor {
                    name: models
                        .get(&m.device)
                        .filter(|model| !model.is_empty())
                        .cloned()
                        .unwrap_or_else(|| m.device.clone()),
                    key: m.device,
                    primary: m.primary,
                })
                .collect())
        }

        fn windows(&self) -> Result<Vec<Window>> {
            Ok(windows::list()
                .into_iter()
                .map(|w| Window {
                    key: w.handle,
                    title: w.title,
                    app: w.program,
                    monitor: (!w.monitor.is_empty()).then_some(w.monitor),
                    minimized: w.minimized,
                    elevated: w.elevated,
                })
                .collect())
        }

        fn bring(&self, key: u64, monitor: &str) -> Result<()> {
            if !moves::bring(key, monitor)? {
                say!(
                    "Windows kept another window in the foreground; the window \
                     moved is above the others of {monitor}"
                );
            }
            Ok(())
        }

        fn can_scale(&self) -> bool {
            true
        }

        fn can_make_primary(&self) -> bool {
            true
        }

        /// The monitor of the text field UI Automation finds focused, or
        /// of the system's text cursor ([`text_field::monitor`]).
        fn text_focus(&self) -> Option<String> {
            let field = vitral_win32::text_focus::field();
            let caret =
                vitral_win32::caret::position().map(|c| (c.x, c.y, c.x + c.width, c.y + c.height));
            if field.is_none() && caret.is_none() {
                return None;
            }
            let monitors: Vec<(String, Edges)> = windows::monitors()
                .into_iter()
                .map(|m| (m.device, m.bounds))
                .collect();
            text_field::monitor(&monitors, field, caret).map(str::to_owned)
        }
    }
}
