//! Skip of the firmware amp stage while it is at rest (D<PR>).
//!
//! A block is skipped when its input is `+0.0`, the cabinet history holds only `+0.0` and the last
//! block that ran on such input left every drive context word unchanged and returned `+0.0`. The
//! drive is then at a fixed point and the cabinet sum over an all zero history is `+0.0` (its taps
//! hold positive values on both sides of every split), so only the history indices move.
//! A stage that was fed decays into a residue and does not come to rest
//! (`docs/research/fx-idle-skip.md`). Allocation free.

use super::super::fw_cabinet::LEN;
use super::FwAmpStage;

/// Skip state of one amp stage.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Idle {
    /// Frames of `+0.0` given to the cabinet in a row, saturating.
    quiet: usize,
    /// The drive is at its fixed point for silence.
    rests: bool,
    #[cfg(test)]
    never: bool,
}

impl Idle {
    /// The drive words were rewritten.
    pub(super) fn wake(&mut self) {
        self.rests = false;
    }
}

fn silent(block: &[[f32; 2]; 4]) -> bool {
    block.iter().flatten().all(|v| v.to_bits() == 0)
}

impl FwAmpStage {
    /// Runs or skips the block collected in `input`.
    pub(super) fn process_block(&mut self) {
        let quiet_in = silent(&self.input);
        #[cfg(test)]
        let quiet_in = quiet_in && !self.idle.never;
        let history_silent = self.idle.quiet >= LEN;
        if quiet_in && history_silent && self.idle.rests {
            self.output = [[0.0; 2]; 4];
            self.cabinet.push_silent4();
            self.cabinet_out = [[0.0; 2]; 4];
            return;
        }
        let before = (quiet_in && history_silent).then_some(self.drive);
        self.run_block();
        self.idle.rests = before.is_some_and(|d| d == self.drive) && silent(&self.output);
        self.idle.quiet = if silent(&self.output) {
            self.idle.quiet.saturating_add(4)
        } else {
            0
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(f: [f32; 2]) -> [u32; 2] {
        f.map(f32::to_bits)
    }

    #[test]
    fn a_resting_stage_equals_one_that_runs_every_block_through_notes_and_drive_changes() {
        for kind in 1..=6u8 {
            let Some(mut skip) = FwAmpStage::new(kind, 40.0) else {
                continue;
            };
            let mut full = skip;
            full.idle.never = true;
            let mut rested = 0;
            for n in 0..60_000usize {
                if n == 20_000 {
                    skip.set_drive(100.0);
                    full.set_drive(100.0);
                }
                let note = (30_000..31_000).contains(&n) || (50_000..50_500).contains(&n);
                let x = if note {
                    (n as f32 * 0.07).sin() * 0.4
                } else {
                    0.0
                };
                // `0.0 - x`, not `-x`: `-0.0` counts as signal.
                let frame = [x, 0.0 - x];
                let (a, b) = (skip.process_frame(frame), full.process_frame(frame));
                assert_eq!(bits(a), bits(b), "kind {kind} frame {n}");
                rested += usize::from(skip.idle.rests);
            }
            assert!(skip.drive == full.drive, "kind {kind}");
            assert!(
                rested > 10_000,
                "kind {kind}: the silent start rested {rested} frames"
            );
        }
    }
}
