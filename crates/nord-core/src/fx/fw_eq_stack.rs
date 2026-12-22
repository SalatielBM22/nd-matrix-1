//! The two tone stack routines of the FX image behind one interface, for [`super::fw_eq`].
//!
//! `0x1243F4` ([`FwToneStack2`], two frames per call) and `0x124497` ([`FwToneStack4`], four frames
//! per call) read the same context words; both are VERIFIED against the oracle
//! (`fw_tone_stack.rs`). Allocation free and `Copy`.

use super::fw_tone_stack::{FwToneStack2, FwToneStack4, CTX_WORDS};

/// The tone stack routine a stage runs.
#[derive(Debug, Clone, Copy)]
pub(super) enum Stack {
    /// `0x1243F4`, two frames per call.
    Two(FwToneStack2),
    /// `0x124497`, four frames per call.
    Four(FwToneStack4),
}

impl Stack {
    /// Zero context of the routine for `frames` frames per call: 4 picks `0x124497`, anything else
    /// `0x1243F4`.
    pub(super) fn new(frames: usize) -> Self {
        if frames == 4 {
            Self::Four(FwToneStack4::default())
        } else {
            Self::Two(FwToneStack2::default())
        }
    }

    pub(super) fn set_value(&mut self, offset: i32, value: f32) {
        match self {
            Self::Two(s) => s.set_value(offset, value),
            Self::Four(s) => s.set_value(offset, value),
        }
    }

    /// The 32 context words.
    pub(super) fn words(&self) -> &[u32; CTX_WORDS] {
        match self {
            Self::Two(s) => s.words(),
            Self::Four(s) => s.words(),
        }
    }

    /// Frames per call.
    pub(super) const fn frames(&self) -> usize {
        match self {
            Self::Two(_) => 2,
            Self::Four(_) => 4,
        }
    }

    /// One call of the routine on the first [`Self::frames`] frames of `block`.
    #[inline]
    pub(super) fn process(&mut self, block: &mut [[f32; 2]; 4]) {
        match self {
            Self::Two(s) => {
                let mut f = [block[0][0], block[0][1], block[1][0], block[1][1]];
                s.process(&mut f);
                [block[0], block[1]] = [[f[0], f[1]], [f[2], f[3]]];
            }
            Self::Four(s) => {
                let mut f: [f32; 8] = std::array::from_fn(|k| block[k / 2][k % 2]);
                s.process(&mut f);
                *block = std::array::from_fn(|n| [f[2 * n], f[2 * n + 1]]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_routine_runs_its_own_number_of_frames_and_shares_the_context() {
        for frames in [2usize, 4] {
            let mut s = Stack::new(frames);
            assert_eq!(s.frames(), frames);
            s.set_value(-0xE, 1.0);
            assert_eq!(s.words()[(0x20 - 0xE) as usize], 1.0f32.to_bits());
        }
        assert_eq!(Stack::new(0).frames(), 2);
    }

    #[test]
    fn a_zero_context_passes_the_called_frames_through() {
        for frames in [2usize, 4] {
            let mut s = Stack::new(frames);
            let x = [[0.5, -0.25], [1.0, 0.125], [0.0, 0.75], [-1.0, 0.5]];
            let mut block = x;
            s.process(&mut block);
            assert_eq!(block, x, "{frames}");
        }
    }
}
