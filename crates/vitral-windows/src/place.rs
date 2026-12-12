// SPDX-License-Identifier: AGPL-3.0-only
//! Where the monitor shown is on the desktop, kept up to date. Windows may
//! move a monitor while it arranges a new set of them (as when the virtual
//! monitor that extends the desktop appears, or the user arranges them), and
//! the cursor and the receivers' input are placed by where it is now, not
//! where it was when sharing started. It is looked for, by its name, every
//! second.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use vitral_sender::screen::Latest;

use crate::capture::{self, Shown};
use crate::input::Area;

/// How often the monitor is looked for.
const EVERY: Duration = Duration::from_secs(1);

/// The monitor's place and name, shared.
pub struct Place {
    area: Mutex<Area>,
    name: Mutex<String>,
}

impl Place {
    /// The monitor's place now.
    pub fn area(&self) -> Area {
        self.area.lock().map_or_else(|e| *e.into_inner(), |a| *a)
    }

    /// The monitor's name now, as `\\.\DISPLAY7`: Windows may give a
    /// virtual monitor another one when the driver makes its monitors again.
    pub fn name(&self) -> String {
        self.name
            .lock()
            .map_or_else(|e| e.into_inner().clone(), |n| n.clone())
    }

    /// `shown` as it is now: its name and place.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn now(&self, shown: &Shown) -> Shown {
        let area = self.area();
        Shown {
            name: self.name(),
            x: area.x,
            y: area.y,
            width: area.width,
            height: area.height,
            ..shown.clone()
        }
    }

    fn set(&self, area: Area) {
        if let Ok(mut current) = self.area.lock() {
            *current = area;
        }
    }

    fn rename(&self, name: &str) {
        if let Ok(mut current) = self.name.lock() {
            name.clone_into(&mut current);
        }
    }
}

/// The place of `shown`.
pub fn area_of(shown: &Shown) -> Area {
    Area {
        x: shown.x,
        y: shown.y,
        width: shown.width,
        height: shown.height,
    }
}

/// The monitor among `monitors` named `name`, else the one at the place of
/// `area`, which a monitor made again under another name keeps.
pub fn located<'a>(monitors: &'a [Shown], name: &str, area: Area) -> Option<&'a Shown> {
    monitors
        .iter()
        .find(|m| m.name == name)
        .or_else(|| monitors.iter().find(|m| (m.x, m.y) == (area.x, area.y)))
}

/// Starts following where `shown` is, by its name, or by its place if its
/// name changes; stops once `latest` closes.
pub fn follow(shown: &Shown, latest: Arc<Latest>) -> vitral_sender::Result<Arc<Place>> {
    let place = Arc::new(Place {
        area: Mutex::new(area_of(shown)),
        name: Mutex::new(shown.name.clone()),
    });
    let followed = Arc::clone(&place);
    thread::Builder::new()
        .name("monitor place".into())
        .spawn(move || loop {
            thread::sleep(EVERY);
            if latest.is_closed() {
                break;
            }
            let Ok(monitors) = capture::monitors() else {
                continue;
            };
            let shown: Vec<Shown> = monitors.into_iter().map(|(_, m)| m).collect();
            let Some(now) = located(&shown, &followed.name(), followed.area()) else {
                continue;
            };
            if now.name != followed.name() {
                say!("the monitor at {},{} is now {}", now.x, now.y, now.name);
                followed.rename(&now.name);
            }
            let area = area_of(now);
            if area != followed.area() {
                say!(
                    "the monitor moved to {},{} ({}x{})",
                    area.x,
                    area.y,
                    area.width,
                    area.height
                );
                followed.set(area);
            }
        })?;
    Ok(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(name: &str, x: i32) -> Shown {
        Shown {
            name: name.into(),
            model: String::new(),
            x,
            y: 0,
            width: 1920,
            height: 1080,
            primary: false,
        }
    }

    #[test]
    fn a_monitor_is_found_by_its_name_else_by_its_place() {
        let monitors = [monitor(r"\\.\DISPLAY1", 0), monitor(r"\\.\DISPLAY9", 1920)];
        let area = area_of(&monitor("", 1920));
        let by_name = located(&monitors, r"\\.\DISPLAY1", area).unwrap();
        assert_eq!(by_name.x, 0);
        // Made again as DISPLAY9 where DISPLAY6 was.
        let by_place = located(&monitors, r"\\.\DISPLAY6", area).unwrap();
        assert_eq!(by_place.name, r"\\.\DISPLAY9");
        assert!(located(&monitors, "gone", area_of(&monitor("", 5000))).is_none());
    }
}
