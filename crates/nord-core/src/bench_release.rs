//! `ns4 bench --scenario release`: the release tail of the worst case (D441).
//!
//! The other scenarios hold their keys or never press any, so none of them decays through the
//! subnormal range. This one presses all 88 keys, releases them and times the tail.

use crate::bench::{press_all_keys, worst_case_engine, BLOCK_FRAMES, KEY_RANGE};
use crate::engine::Stage4Engine;
use crate::flush_denormals::FlushDenormals;
use crate::midi::MidiEvent;

/// Blocks rendered with the keys held, then after the release, before the engine is handed to the
/// bench (1 s and 2 s at 48 kHz).
/// EMPIRICAL: without flush-to-zero the block cost reaches its peak between 1 and 2 s after the
/// release (`docs/research/release-tail-denormals.md`).
const HELD_BLOCKS: usize = 375;
const DECAY_BLOCKS: usize = 750;

/// The worst-case engine 2 s after all keys were released.
pub fn released_engine(sample_rate: f32) -> Stage4Engine {
    let _flush = FlushDenormals::enable();
    let mut e = worst_case_engine(sample_rate);
    press_all_keys(&mut e);
    let (mut l, mut r) = ([0.0f32; BLOCK_FRAMES], [0.0f32; BLOCK_FRAMES]);
    for _ in 0..HELD_BLOCKS {
        e.process_block(&mut l, &mut r);
    }
    for note in KEY_RANGE {
        e.handle_midi(MidiEvent::NoteOff {
            channel: 0,
            note,
            velocity: 0,
        });
    }
    for _ in 0..DECAY_BLOCKS {
        e.process_block(&mut l, &mut r);
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_released_engine_is_quiet_but_still_sounding() {
        let mut e = released_engine(48_000.0);
        let (mut l, mut r) = ([0.0f32; BLOCK_FRAMES], [0.0f32; BLOCK_FRAMES]);
        e.process_block(&mut l, &mut r);
        let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.0 && peak < 0.5, "peak {peak}");
    }
}
