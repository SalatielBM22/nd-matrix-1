//! Encoder turns for the real ARM0: the Gray sequence that the firmware's scan decoder reads from
//! the key matrix, advanced one state per dwell (`ArmHost::panel` for `PanelEvent::Encoder`).
//!
//! Python twin: `tools/arm_keys.py::encoder_steps` and `tools/arm_screens.py::Session.turn`.

use nord_arm::machine::panel::KeyMatrix;
use std::collections::VecDeque;

/// VERIFIED: strobe column of the encoder lines (`tools/arm_keys.py::ENCODER_STROBE`, the scan
/// `0xC0082A9C` decodes them; research note s15 of `arm-oled-render.md`).
pub const ENCODER_STROBE: u8 = 0x80;
/// EMPIRICAL: ticks each Gray state is held, because the scan reads the column only once per
/// about 10 ticks (`tools/arm_screens.py::Session.turn`, `dwell=30`).
pub const DWELL_TICKS: u32 = 30;
/// `(port, first bit)` of encoder pairs 0..4 (`tools/arm_keys.py::ENCODER_PAIRS`). VERIFIED by
/// the Python harness (the dials answer to them).
const PAIRS: [(u8, u8); 5] = [(0, 0), (0, 2), (1, 0), (1, 2), (1, 4)];
/// Gray cycle of `(A, B)` levels of one detent, positive direction; EMPIRICAL (the step decoder
/// adds +1 three times per cycle with this order, `arm_keys.GRAY_CYCLE`).
const GRAY: [(u8, u8); 4] = [(1, 1), (1, 0), (0, 0), (0, 1)];

/// Encoder pair that posts events with firmware id `id`: PIANO SELECT 7, Program 6, synth dials
/// 15, 14, 13 (`tools/arm_events.py::ENCODER_PAIR_OF_ID`, VERIFIED by hooks there).
pub fn pair_of_id(id: u8) -> Option<usize> {
    match id {
        7 => Some(0),
        6 => Some(1),
        15 => Some(2),
        14 => Some(3),
        13 => Some(4),
        _ => None,
    }
}

type Held = Vec<(u8, u8, u8)>;

/// Held-key sets that turn `pair` by `detents` (negative: backwards), four per detent.
pub fn steps(pair: usize, detents: i16) -> Vec<Held> {
    let (port, bit) = PAIRS[pair];
    let mut cycle: Vec<(u8, u8)> = GRAY[1..].iter().chain(&GRAY[..1]).copied().collect();
    if detents < 0 {
        cycle = vec![cycle[2], cycle[1], cycle[0], cycle[3]];
    }
    let mut out = Vec::new();
    for _ in 0..detents.unsigned_abs() {
        for &(a, b) in &cycle {
            let mut held = Vec::new();
            if a == 0 {
                held.push((ENCODER_STROBE, port, bit));
            }
            if b == 0 {
                held.push((ENCODER_STROBE, port, bit + 1));
            }
            out.push(held);
        }
    }
    out
}

/// The turns waiting to be played into the key matrix.
#[derive(Debug, Default)]
pub struct PanelSeq {
    queue: VecDeque<Held>,
    left: u32,
    held: Held,
}

impl PanelSeq {
    /// Queues a turn of encoder `id` by `delta` detents; `false` for an id that is no encoder.
    pub fn push(&mut self, id: u8, delta: i16) -> bool {
        let Some(pair) = pair_of_id(id) else {
            return false;
        };
        self.queue.extend(steps(pair, delta));
        true
    }

    /// One engine tick: holds the current state for [`DWELL_TICKS`], then plays the next.
    pub fn advance(&mut self, keys: &mut KeyMatrix) {
        if self.left > 0 {
            self.left -= 1;
            return;
        }
        let Some(next) = self.queue.pop_front() else {
            return;
        };
        for (s, p, b) in self.held.drain(..) {
            keys.release(s, p, b);
        }
        for &(s, p, b) in &next {
            keys.press(s, p, b);
        }
        self.held = next;
        self.left = DWELL_TICKS - 1;
    }

    /// True while states are waiting or the last one is still held.
    pub fn busy(&self) -> bool {
        !self.queue.is_empty() || self.left > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_detent_is_four_states_and_the_ids_map_to_pairs() {
        assert_eq!(steps(1, 1).len(), 4);
        assert_eq!(steps(1, -2).len(), 8);
        assert!(steps(1, 0).is_empty());
        assert_eq!(pair_of_id(7), Some(0));
        assert_eq!(pair_of_id(6), Some(1));
        assert_eq!(pair_of_id(1), None);
    }

    #[test]
    fn forward_and_backward_turns_hold_the_gray_levels_in_opposite_order() {
        // pair 1 = (port 0, bit 2): forward (1,0), (0,0), (0,1), (1,1)
        let f = steps(1, 1);
        assert_eq!(f[0], vec![(ENCODER_STROBE, 0, 3)]);
        assert_eq!(f[1], vec![(ENCODER_STROBE, 0, 2), (ENCODER_STROBE, 0, 3)]);
        assert_eq!(f[2], vec![(ENCODER_STROBE, 0, 2)]);
        assert!(f[3].is_empty());
        let b = steps(1, -1);
        assert_eq!(b[0], vec![(ENCODER_STROBE, 0, 2)]);
        assert_eq!(b[2], vec![(ENCODER_STROBE, 0, 3)]);
    }

    #[test]
    fn the_sequence_presses_one_state_per_dwell_and_ends_idle() {
        let mut seq = PanelSeq::default();
        let mut keys = KeyMatrix::default();
        assert!(seq.push(6, 1));
        assert!(!seq.push(99, 1));
        seq.advance(&mut keys);
        assert!(keys.held.contains(&(ENCODER_STROBE, 0, 3)));
        for _ in 0..DWELL_TICKS - 1 {
            seq.advance(&mut keys);
        }
        assert_eq!(keys.held.len(), 1, "still the first state");
        seq.advance(&mut keys);
        assert_eq!(keys.held.len(), 2, "the second state replaced it");
        for _ in 0..3 * DWELL_TICKS {
            seq.advance(&mut keys);
        }
        assert!(keys.held.is_empty() && !seq.busy());
    }
}
