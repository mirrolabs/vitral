// SPDX-License-Identifier: AGPL-3.0-only
//! The input script: commands that drive the sender with pointer and
//! keyboard input, so that scenarios are repeatable.

use std::time::Duration;

use vitral_proto::{buttons, Message};

use crate::Result;

/// Input to send for one output: batches of messages, each followed by a pause.
pub(crate) type Steps = Box<dyn Fn(u16) -> Vec<(Vec<Message>, Duration)>>;

pub(crate) enum Command {
    Wait(u64),
    Mark,
    Input(Steps),
    End,
}

const FRAME: Duration = Duration::from_millis(16);

fn motion(output: u16, x: i32, y: i32) -> Message {
    Message::PointerMotion { output, x, y }
}

fn button(pressed: bool) -> Message {
    Message::PointerButton {
        button: buttons::LEFT,
        pressed,
    }
}

/// Reads a script: one command per line, `#` starts a comment.
pub(crate) fn parse(script: &str) -> Result<Vec<Command>> {
    let mut out = Vec::new();
    for (number, line) in script.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let command = command(line)
            .ok_or_else(|| format!("script line {}: cannot read {line:?}", number + 1))?;
        out.push(command);
    }
    Ok(out)
}

/// One command; `None` if the line is not one.
fn command(line: &str) -> Option<Command> {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    match word {
        "wait" => rest.trim().parse().ok().map(Command::Wait),
        "mark" => Some(Command::Mark),
        "end" => Some(Command::End),
        "type" => {
            let (cps, text) = rest.split_once(' ')?;
            Some(Command::Input(typing(cps.parse().ok()?, text)))
        }
        _ => {
            let numbers: Option<Vec<i32>> =
                rest.split_whitespace().map(|n| n.parse().ok()).collect();
            input(word, &numbers?).map(Command::Input)
        }
    }
}

/// The input of a command that takes numbers only.
fn input(word: &str, numbers: &[i32]) -> Option<Steps> {
    Some(match (word, numbers) {
        ("move", &[x, y]) => Box::new(move |o| vec![(vec![motion(o, x, y)], FRAME)]),
        ("click", &[x, y]) => click(x, y),
        ("drag", &[x0, y0, x1, y1, ms]) => drag((x0, y0), (x1, y1), ms),
        ("key", &[code]) if code >= 0 => key(code as u32),
        ("wheel", &[steps, times, ms]) if times >= 0 && ms >= 0 => wheel(steps, times, ms),
        _ => return None,
    })
}

fn click(x: i32, y: i32) -> Steps {
    Box::new(move |o| {
        vec![
            (vec![motion(o, x, y), button(true)], FRAME),
            (vec![button(false)], FRAME),
        ]
    })
}

/// Press at `from`, move to `to` in `ms`, one step a frame, and release.
fn drag(from: (i32, i32), to: (i32, i32), ms: i32) -> Steps {
    Box::new(move |o| {
        let steps = (ms.max(16) / 16) as usize;
        let mut v = vec![(vec![motion(o, from.0, from.1), button(true)], FRAME)];
        for i in 1..=steps {
            let f = i as f64 / steps as f64;
            let x = from.0 + (f64::from(to.0 - from.0) * f).round() as i32;
            let y = from.1 + (f64::from(to.1 - from.1) * f).round() as i32;
            v.push((vec![motion(o, x, y)], FRAME));
        }
        v.push((vec![button(false)], FRAME));
        v
    })
}

fn key(key: u32) -> Steps {
    Box::new(move |_| {
        vec![(
            vec![
                Message::Key { key, pressed: true },
                Message::Key {
                    key,
                    pressed: false,
                },
            ],
            FRAME,
        )]
    })
}

/// Scroll `steps` notches, `times` times, `ms` apart.
fn wheel(steps: i32, times: i32, ms: i32) -> Steps {
    Box::new(move |_| {
        (0..times)
            .map(|_| {
                (
                    vec![Message::PointerAxis {
                        horizontal: 0,
                        vertical: steps * 120,
                    }],
                    Duration::from_millis(ms as u64),
                )
            })
            .collect()
    })
}

/// Type `text` at `cps` characters a second, on a US layout.
fn typing(cps: u64, text: &str) -> Steps {
    let pause = Duration::from_millis(1000 / cps.max(1));
    let keys: Vec<(u32, bool)> = text.chars().filter_map(us_key).collect();
    Box::new(move |_| {
        keys.iter()
            .map(|&(key, shift)| (typed(key, shift), pause))
            .collect()
    })
}

/// Key presses and releases for one character, with Shift if needed.
fn typed(key: u32, shift: bool) -> Vec<Message> {
    const SHIFT: u32 = 42;
    let mut v = Vec::new();
    if shift {
        v.push(Message::Key {
            key: SHIFT,
            pressed: true,
        });
    }
    v.push(Message::Key { key, pressed: true });
    v.push(Message::Key {
        key,
        pressed: false,
    });
    if shift {
        v.push(Message::Key {
            key: SHIFT,
            pressed: false,
        });
    }
    v
}

/// The Linux key code and Shift state that type `c` on a US layout.
fn us_key(c: char) -> Option<(u32, bool)> {
    const ROWS: [(&str, u32); 4] = [
        ("1234567890", 2),
        ("qwertyuiop", 16),
        ("asdfghjkl", 30),
        ("zxcvbnm", 44),
    ];
    let lower = c.to_ascii_lowercase();
    for (row, first) in ROWS {
        if let Some(i) = row.find(lower) {
            return Some((first + i as u32, c.is_ascii_uppercase()));
        }
    }
    Some(match c {
        ' ' => (57, false),
        '.' => (52, false),
        ',' => (51, false),
        '-' => (12, false),
        '\'' => (40, false),
        '?' => (53, true),
        '!' => (2, true),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_parse_and_expand() {
        let script = "# comment\nwait 10\nmark\ndrag 0 0 32 16 32\ntype 50 Hi!\nend\n";
        let commands = parse(script).unwrap();
        assert_eq!(commands.len(), 5);
        let Command::Input(drag) = &commands[2] else {
            panic!("drag is input");
        };
        let steps = drag(0);
        // Press, two moves (32 ms at 16 ms per frame), release.
        assert_eq!(steps.len(), 4);
        assert_eq!(steps[2].0, [motion(0, 32, 16)]);
        let Command::Input(text) = &commands[3] else {
            panic!("type is input");
        };
        // "H" and "!" need Shift; "i" does not.
        let sizes: Vec<usize> = text(0).iter().map(|(m, _)| m.len()).collect();
        assert_eq!(sizes, [4, 2, 4]);
        assert!(parse("drag 1 2").is_err());
        assert!(parse("fly 1").is_err());
    }
}
