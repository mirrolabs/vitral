// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: what merges as it is queued, and what waits at most.

use std::time::Instant;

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

fn key(key: u32, pressed: bool) -> Message {
    Message::Key { key, pressed }
}

fn moves(messages: &[Message]) -> usize {
    let is_move = |m: &&Message| {
        matches!(
            m,
            Message::Touch {
                phase: touch::MOVE,
                ..
            }
        )
    };
    messages.iter().filter(is_move).count()
}

/// What waits once `messages` were queued, and how many fingers' moves
/// were merged.
fn merged(messages: Vec<Message>) -> (Vec<Message>, usize) {
    let mut waiting = Waiting::new();
    let now = Instant::now();
    let before = moves(&messages);
    for msg in messages {
        waiting.push((now, msg)).unwrap();
    }
    let left: Vec<Message> = std::iter::from_fn(|| waiting.pop())
        .map(|(_, m)| m)
        .collect();
    let n = before - moves(&left);
    (left, n)
}

#[test]
fn a_fingers_queued_moves_merge_into_its_last_and_its_touch_and_lift_stay() {
    let (left, n) = merged(vec![
        finger(1, touch::DOWN, 0),
        finger(1, touch::MOVE, 1),
        finger(1, touch::MOVE, 2),
        finger(1, touch::MOVE, 3),
        finger(1, touch::UP, 3),
    ]);
    assert_eq!(
        left,
        [
            finger(1, touch::DOWN, 0),
            finger(1, touch::MOVE, 3),
            finger(1, touch::UP, 3)
        ]
    );
    assert_eq!(n, 2);
}

#[test]
fn each_finger_keeps_its_own_order_among_others() {
    let (left, n) = merged(vec![
        finger(1, touch::MOVE, 10),
        finger(2, touch::MOVE, 20),
        finger(1, touch::MOVE, 11),
        finger(2, touch::DOWN, 0),
        finger(2, touch::MOVE, 21),
        finger(1, touch::MOVE, 12),
    ]);
    // Finger 1's last move takes the place of its first; finger 2's move
    // before its touch is not merged across it.
    assert_eq!(
        left,
        [
            finger(1, touch::MOVE, 12),
            finger(2, touch::MOVE, 20),
            finger(2, touch::DOWN, 0),
            finger(2, touch::MOVE, 21),
        ]
    );
    assert_eq!(n, 2);
}

#[test]
fn nothing_merges_across_a_lift_a_cancel_or_a_key() {
    let lifted = vec![
        finger(1, touch::MOVE, 1),
        finger(1, touch::UP, 1),
        finger(1, touch::DOWN, 5),
        finger(1, touch::MOVE, 6),
    ];
    assert_eq!(merged(lifted.clone()), (lifted, 0));
    let cancelled = vec![
        finger(1, touch::MOVE, 1),
        finger(2, touch::CANCEL, 0),
        finger(1, touch::MOVE, 2),
    ];
    assert_eq!(merged(cancelled.clone()), (cancelled, 0));
    let typed = vec![
        finger(1, touch::MOVE, 1),
        key(30, true),
        finger(1, touch::MOVE, 2),
    ];
    assert_eq!(merged(typed.clone()), (typed, 0));
}

#[test]
fn pointer_motions_merge_but_not_across_a_button() {
    let press = Message::PointerButton {
        button: 0x110,
        pressed: true,
    };
    let (left, n) = merged(vec![
        pointer(1),
        finger(1, touch::MOVE, 1),
        pointer(2),
        finger(1, touch::MOVE, 2),
        press.clone(),
        pointer(3),
        pointer(4),
    ]);
    assert_eq!(
        left,
        [pointer(2), finger(1, touch::MOVE, 2), press, pointer(4)]
    );
    // Only fingers' moves are counted.
    assert_eq!(n, 1);
}

#[test]
fn a_move_taken_off_the_queue_is_not_merged_into() {
    let mut waiting = Waiting::new();
    let now = Instant::now();
    waiting.push((now, finger(1, touch::MOVE, 1))).unwrap();
    waiting.push((now, pointer(1))).unwrap();
    assert_eq!(waiting.pop().map(|h| h.1), Some(finger(1, touch::MOVE, 1)));
    assert_eq!(waiting.pop().map(|h| h.1), Some(pointer(1)));
    waiting.push((now, finger(1, touch::MOVE, 2))).unwrap();
    waiting.push((now, pointer(2))).unwrap();
    waiting.push((now, finger(1, touch::MOVE, 3))).unwrap();
    waiting.push((now, pointer(3))).unwrap();
    let left: Vec<Message> = std::iter::from_fn(|| waiting.pop())
        .map(|(_, m)| m)
        .collect();
    assert_eq!(left, [finger(1, touch::MOVE, 3), pointer(3)]);
    assert!(waiting.moves.is_empty() && waiting.motion.is_none());
}

#[test]
fn moves_and_motions_however_many_wait_as_one_each() {
    let mut waiting = Waiting::new();
    let now = Instant::now();
    for x in 0..200_000 {
        let msg = match x % 3 {
            0 => pointer(x),
            _ => finger(x as u32 % 7, touch::MOVE, x),
        };
        waiting.push((now, msg)).unwrap();
    }
    // One motion and the last move of each finger.
    assert_eq!(waiting.queue.len(), 8);
}

#[test]
fn keys_beyond_the_most_that_wait_are_refused_but_releases_have_room() {
    let mut waiting = Waiting::new();
    let now = Instant::now();
    for _ in 0..MAX_WAITING {
        waiting.push((now, key(30, true))).unwrap();
    }
    assert_eq!(waiting.push((now, key(30, true))), Err(Refused::Full));
    assert_eq!(
        waiting.push((now, finger(1, touch::DOWN, 0))),
        Err(Refused::Full)
    );
    // A motion that would wait on its own is refused too; releases are not.
    assert_eq!(waiting.push((now, pointer(1))), Err(Refused::Full));
    for _ in 0..RELEASE_ROOM {
        waiting.push((now, key(30, false))).unwrap();
    }
    assert_eq!(waiting.push((now, key(30, false))), Err(Refused::Full));
    assert_eq!(waiting.queue.len(), MAX_WAITING + RELEASE_ROOM);
    // Played, room comes back.
    waiting.pop();
    waiting.push((now, key(31, true))).unwrap_err();
    waiting.push((now, key(31, false))).unwrap();
    for _ in 0..=RELEASE_ROOM {
        waiting.pop();
    }
    waiting.push((now, key(31, true))).unwrap();
}

#[test]
fn nothing_is_taken_once_closed() {
    let mut waiting = Waiting::new();
    waiting.open = false;
    assert_eq!(
        waiting.push((Instant::now(), key(30, true))),
        Err(Refused::Stopped)
    );
}
