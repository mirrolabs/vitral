// SPDX-License-Identifier: AGPL-3.0-only
//! Fingers on a touch screen of the desktop (GNOME's, or KWin's fake input):
//! each finger a receiver sends, by its id, gets one of the touch slots
//! while it touches, the lowest free, as a touch screen numbers them.

use vitral_proto::touch;

/// The most fingers at once.
pub const MOST: usize = 10;

/// What to tell GNOME for a finger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Down(u32),
    Motion(u32),
    Up(u32),
}

/// The slot each finger touching holds, by the receiver's id.
#[derive(Debug, Default)]
pub struct Fingers {
    slots: [Option<u32>; MOST],
}

impl Fingers {
    /// What finger `id` doing `phase` means: a finger taken away lifts
    /// every finger, as GNOME has no cancel; nothing for a finger it does
    /// not know, or one too many.
    pub fn apply(&mut self, id: u32, phase: u8) -> Vec<Event> {
        let held = self.slots.iter().position(|s| *s == Some(id));
        match (phase, held) {
            (touch::DOWN, None) => match self.slots.iter().position(Option::is_none) {
                Some(slot) => {
                    self.slots[slot] = Some(id);
                    vec![Event::Down(slot as u32)]
                }
                None => Vec::new(),
            },
            (touch::DOWN | touch::MOVE, Some(slot)) => vec![Event::Motion(slot as u32)],
            (touch::UP, Some(slot)) => {
                self.slots[slot] = None;
                vec![Event::Up(slot as u32)]
            }
            (touch::CANCEL, _) => self.lift_all(),
            _ => Vec::new(),
        }
    }

    /// Lifts every finger touching, as when the receiver leaves.
    pub fn lift_all(&mut self) -> Vec<Event> {
        let lifted = (0..MOST)
            .filter(|&slot| self.slots[slot].is_some())
            .map(|slot| Event::Up(slot as u32))
            .collect();
        self.slots = [None; MOST];
        lifted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_finger_holds_the_lowest_free_slot_while_it_touches() {
        let mut f = Fingers::default();
        assert_eq!(f.apply(70, touch::DOWN), [Event::Down(0)]);
        assert_eq!(f.apply(71, touch::DOWN), [Event::Down(1)]);
        assert_eq!(f.apply(70, touch::MOVE), [Event::Motion(0)]);
        assert_eq!(f.apply(70, touch::UP), [Event::Up(0)]);
        // The slot freed is taken again.
        assert_eq!(f.apply(72, touch::DOWN), [Event::Down(0)]);
        // Taken away: every finger lifts.
        assert_eq!(f.apply(71, touch::CANCEL), [Event::Up(0), Event::Up(1)]);
        assert!(f.lift_all().is_empty());
    }

    #[test]
    fn strange_fingers_change_nothing() {
        let mut f = Fingers::default();
        assert!(f.apply(5, touch::MOVE).is_empty());
        assert!(f.apply(5, touch::UP).is_empty());
        assert!(f.apply(5, 9).is_empty());
        for id in 0..MOST as u32 {
            assert_eq!(f.apply(id, touch::DOWN).len(), 1);
        }
        // One finger too many.
        assert!(f.apply(99, touch::DOWN).is_empty());
    }
}
