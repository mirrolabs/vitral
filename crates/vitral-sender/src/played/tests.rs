// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: the thread that plays what waits.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use vitral_proto::touch;

use super::*;

fn finger(id: u32, phase: u8, x: i32) -> Message {
    Message::Touch {
        output: 0,
        id,
        phase,
        x,
        y: 0,
        size: 0,
    }
}

fn pointer(x: i32) -> Message {
    Message::PointerMotion { output: 0, x, y: 0 }
}

/// A desktop due once, `after` its last message, which counts its ticks
/// and when the one due was done.
struct Later {
    after: Duration,
    due: Option<Instant>,
    ticks: Arc<Mutex<(usize, Option<Instant>)>>,
}

impl Desktop for Later {
    fn play(&mut self, _msg: Message) -> Result<()> {
        self.due = Some(Instant::now() + self.after);
        Ok(())
    }

    fn due(&self) -> Option<Instant> {
        self.due
    }

    fn tick(&mut self, now: Instant) -> Result<()> {
        let mut ticks = crate::lock(&self.ticks);
        ticks.0 += 1;
        if self.due.is_some_and(|at| at <= now) {
            self.due = None;
            ticks.1 = Some(now);
        }
        Ok(())
    }
}

#[test]
fn the_desktop_is_woken_when_it_is_due_without_input_and_without_spinning() {
    let ticks = Arc::new(Mutex::new((0, None)));
    let desktop = Later {
        after: Duration::from_millis(50),
        due: None,
        ticks: Arc::clone(&ticks),
    };
    let mut input = Played::start("test", desktop).unwrap();
    let sent = Instant::now();
    input.deliver(pointer(1), sent).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let (count, done) = *crate::lock(&ticks);
    input.stop();
    let done = done.expect("the desktop was not woken");
    assert!(done >= sent + Duration::from_millis(50));
    // One tick before the message, one when due: no busy wait.
    assert!(count <= 4, "{count} ticks");
}

/// A desktop that takes `slow` to take each message, and keeps them.
struct Slow {
    played: Arc<Mutex<Vec<Message>>>,
    slow: Duration,
}

impl Desktop for Slow {
    fn play(&mut self, msg: Message) -> Result<()> {
        std::thread::sleep(self.slow);
        crate::lock(&self.played).push(msg);
        Ok(())
    }
}

#[test]
fn a_slow_desktop_gets_a_fast_drag_whole_in_order_with_moves_merged() {
    let played = Arc::new(Mutex::new(Vec::new()));
    let desktop = Slow {
        played: Arc::clone(&played),
        slow: Duration::from_millis(5),
    };
    let mut input = Played::start("test", desktop).unwrap();
    let now = Instant::now();
    input.deliver(finger(7, touch::DOWN, 0), now).unwrap();
    for x in 1..=100 {
        input.deliver(finger(7, touch::MOVE, x), now).unwrap();
    }
    input.deliver(finger(7, touch::UP, 100), now).unwrap();
    input.stop();
    let played = crate::lock(&played).clone();
    assert_eq!(played.first(), Some(&finger(7, touch::DOWN, 0)));
    assert_eq!(played.last(), Some(&finger(7, touch::UP, 100)));
    // The last move is played, where the finger lifted.
    assert_eq!(played[played.len() - 2], finger(7, touch::MOVE, 100));
    let xs: Vec<i32> = played
        .iter()
        .filter_map(|m| match *m {
            Message::Touch {
                phase: touch::MOVE,
                x,
                ..
            } => Some(x),
            _ => None,
        })
        .collect();
    assert!(xs.windows(2).all(|w| w[0] < w[1]), "{xs:?}");
    // Queued faster than played: most moves were merged.
    assert!(xs.len() < 50, "{} moves played", xs.len());
    assert!(input.deliver(finger(7, touch::DOWN, 0), now).is_err());
}

#[test]
fn a_desktop_that_takes_nothing_holds_at_most_what_may_wait() {
    /// A desktop that takes nothing until told.
    struct Stuck(std::sync::mpsc::Receiver<()>);
    impl Desktop for Stuck {
        fn play(&mut self, _msg: Message) -> Result<()> {
            let _ = self.0.recv();
            Ok(())
        }
    }
    let (go, wait) = std::sync::mpsc::channel();
    let input = Played::start("test", Stuck(wait)).unwrap();
    let feed = input.feed();
    let now = Instant::now();
    let press = |key| Message::Key { key, pressed: true };
    // The first may be taken off the queue, and wait in the desktop.
    let refused = (0..2 * MAX_WAITING as u32)
        .position(|i| feed.deliver(press(i % 0x100), now).is_err())
        .expect("a flood of keys is refused");
    assert!(
        (MAX_WAITING..=MAX_WAITING + 1).contains(&refused),
        "{refused}"
    );
    assert_eq!(feed.deliver(press(1), now), Err(Refused::Full));
    // Let go, the desktop plays what waits; stopped, it takes nothing more.
    drop(go);
    let mut input = input;
    input.stop();
    assert_eq!(feed.deliver(press(1), now), Err(Refused::Stopped));
}
