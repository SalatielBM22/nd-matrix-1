//! Opt-in (`--vox-key-queue on`): the order and ticks in which the firmware sends the weight
//! messages of one Vox key. `vox_timeline.rs` holds the default (a fixed delay per slot), which
//! equals this law for the default drawbars on every fourth note.
//!
//! VERIFIED: `tools/arm_vox_queue.py` runs the key-down and key-up of all 127 combinations of the
//! drawbar slot groups on the ARM (0 mismatches, `docs/research/organ-vox-queue.md`). One message
//! per lit slot, in slot order; the list is rotated by `note & (2^floor(log2 n) - 1)` for the
//! key-down and sent in exactly the reverse order for the key-up; two messages of one row keep
//! slot order. The first message leaves at once, the rest in drains 30 ticks apart.
//! ASSUMED: the drain phase (17 ticks after a key-down, 7 after a key-up, as in the earlier
//! capture); on the hardware it free-runs against the keys.

use super::vox_keys;

const SLOTS: usize = 20;
/// Ticks between two drains of the weight queue.
const DRAIN_PERIOD: u32 = 30;

/// Key-down and key-up delay in ticks of every slot (0 for a slot without a message).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct KeyDelays {
    pub on: [u32; SLOTS],
    pub off: [u32; SLOTS],
}

/// Drain that carries message `p >= 1` of `n`.
fn drain(p: usize, n: usize) -> u32 {
    let first = if n <= 8 { 2 } else { 3 };
    p.saturating_sub(first).min(5) as u32
}

/// Delays of the lit slots of `levels` for engine note `note` (MIDI key plus octave shift).
/// Allocation free.
pub(super) fn key_delays(note: i32, levels: &[f32; SLOTS]) -> KeyDelays {
    let mut out = KeyDelays {
        on: [0; SLOTS],
        off: [0; SLOTS],
    };
    let mut slot = [0_usize; SLOTS];
    let mut row = [0_usize; SLOTS];
    let mut n = 0;
    for (s, _) in levels.iter().enumerate().filter(|(_, &l)| l != 0.0) {
        slot[n] = s;
        row[n] = vox_keys::slot_row(note, s);
        n += 1;
    }
    if n == 0 {
        return out;
    }
    let mask = (1_usize << n.ilog2()) - 1;
    let shift = note.max(0) as usize & mask;
    let mut rows = [0_usize; SLOTS];
    for i in 0..n {
        rows[(i + shift) % n] = row[i];
    }
    for (up, delays) in [(false, &mut out.on), (true, &mut out.off)] {
        let mut used = [false; SLOTS];
        for p in 0..n {
            let target = rows[if up { n - 1 - p } else { p }];
            let Some(i) = (0..n).find(|&i| !used[i] && row[i] == target) else {
                continue;
            };
            used[i] = true;
            delays[slot[i]] = match (up, p) {
                (false, 0) => 3,
                (false, _) => 17 + DRAIN_PERIOD * drain(p, n),
                (true, 0) => 1,
                (true, _) => 7 + DRAIN_PERIOD * drain(p, n),
            };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(slots: &[usize]) -> [f32; SLOTS] {
        let mut l = [0.0; SLOTS];
        slots.iter().for_each(|&s| l[s] = 0.1);
        l
    }

    fn pick(d: [u32; SLOTS], slots: &[usize]) -> Vec<u32> {
        slots.iter().map(|&s| d[s]).collect()
    }

    #[test]
    fn default_drawbars_rotate_with_the_note() {
        const S: [usize; 4] = [0, 2, 5, 10];
        let at = |note| key_delays(note, &lit(&S));
        assert_eq!(pick(at(60).on, &S), [3, 17, 17, 47]);
        assert_eq!(pick(at(60).off, &S), [37, 7, 7, 1]);
        assert_eq!(pick(at(61).on, &S), [17, 17, 47, 3]);
        assert_eq!(pick(at(61).off, &S), [7, 7, 1, 37]);
        assert_eq!(pick(at(62).on, &S), [17, 47, 3, 17]);
        assert_eq!(pick(at(63).on, &S), [47, 3, 17, 17]);
    }

    #[test]
    fn a_lone_slot_leaves_at_once_and_long_lists_spread_over_the_drains() {
        for s in 0..SLOTS {
            let d = key_delays(61, &lit(&[s]));
            assert_eq!((d.on[s], d.off[s]), (3, 1));
        }
        let all: Vec<usize> = vec![0, 2, 3, 5, 8, 10, 11, 13, 15, 16, 17, 18, 19];
        let d = key_delays(64, &lit(&all));
        let mut on = pick(d.on, &all);
        on.sort_unstable();
        assert_eq!(
            on,
            [3, 17, 17, 17, 47, 77, 107, 137, 167, 167, 167, 167, 167]
        );
    }

    #[test]
    fn nothing_lit_gives_no_delays() {
        let d = key_delays(60, &[0.0; SLOTS]);
        assert_eq!((d.on, d.off), ([0; SLOTS], [0; SLOTS]));
    }
}
