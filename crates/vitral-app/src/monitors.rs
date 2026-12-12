// SPDX-License-Identifier: AGPL-3.0-only
//! The monitors of this computer a device may mirror, as the sender lists
//! them (`--list-monitors`, one a line: `1: HDMI-1 (primary) 2560x1440 at
//! 1920,0 · DELL U2720Q`); the one chosen is named to it by its identity
//! (`mode DEVICE mirror MONITOR`).

/// A monitor, as offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// What the sender is told: `HDMI-1`, `\\.\DISPLAY2`.
    pub id: String,
    /// Its place in the list, from 0.
    pub number: usize,
    pub primary: bool,
    /// What it says it is, if it says: "DELL U2720Q".
    pub model: Option<String>,
}

impl Monitor {
    /// What the window calls it: its model, or `word` (such as "Monitor")
    /// and its number from 1.
    pub fn label(&self, word: &str) -> String {
        match &self.model {
            Some(model) => model.clone(),
            None => format!("{word} {}", self.number + 1),
        }
    }
}

/// The monitors the sender lists, but for those Vitral's own driver adds
/// for devices ("Vitral 1"), which no device mirrors.
pub fn read(lines: &[String]) -> Vec<Monitor> {
    lines
        .iter()
        .filter_map(|line| parse(line))
        .filter(|m| !m.model.as_deref().is_some_and(|m| m.starts_with("Vitral")))
        .collect()
}

/// The monitor a line of the list gives, if it is one.
fn parse(line: &str) -> Option<Monitor> {
    let (number, rest) = line.split_once(": ")?;
    let number = number.trim().parse().ok()?;
    let (rest, model) = match rest.split_once(" · ") {
        Some((rest, model)) => (rest, Some(model.trim().to_owned())),
        None => (rest, None),
    };
    let id = rest.split_whitespace().next()?.to_owned();
    // A size, "2560x1440", says it is a monitor's line.
    let sized = rest.split_whitespace().any(|w| {
        w.split_once('x')
            .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok())
    });
    sized.then(|| Monitor {
        id,
        number,
        primary: rest.contains(" (primary)"),
        model: model.filter(|m| !m.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sender_s_monitors_are_read() {
        let lines = [
            r"0: \\.\DISPLAY1 (primary) 2560x1440 at 0,0 · DELL U2720Q".to_owned(),
            "1: HDMI-1 1920x1080 at 2560,0".to_owned(),
            r"2: \\.\DISPLAY3 1920x1200 at 4480,0 · Vitral 1".to_owned(),
            "some other line".to_owned(),
        ];
        let found = read(&lines);
        assert_eq!(found.len(), 2, "Vitral's own monitor is left out");
        assert_eq!(found[0].id, r"\\.\DISPLAY1");
        assert!(found[0].primary && !found[1].primary);
        assert_eq!(found[0].label("Monitor"), "DELL U2720Q");
        assert_eq!(found[1].id, "HDMI-1");
        assert_eq!(found[1].label("Monitor"), "Monitor 2");
    }
}
