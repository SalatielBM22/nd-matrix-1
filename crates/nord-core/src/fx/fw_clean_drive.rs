//! The firmware Amp **drive of a layer with no amp model** (FX routine `0x12500A`), opt-in with
//! `FirmwareFx::clean_drive`.
//!
//! `kAmpTypeNew` 0 (off), 8 (`LP24`) and 9 (`HP24`) install this routine after the Amp EQ (and
//! after the `LP24` / `HP24` pair) on the synth and piano units, and `kAmpDrive` writes only its
//! target word. The organ unit installs the same instructions as `0x125371` (PNO core 1). Per block
//! of one DSP frame group (4 frames on synth units, 2 on the piano and organ units):
//!
//! `s <- t + k (s - t)`, `g1 = 128 A(s)`, `g2 = B(s) (16 s + 8)`, `m = min(20 s, 1)`; per frame
//! `y = x - x1 + (1 - r) y1`, `v = clip(g2 C(clip(g1 y)), 3)`, `out = x + m (v - x)`.
//!
//! `A`, `B`, `C` are the tables of the amp drive stage (`fw_drive_tables.rs`). At `kAmpDrive` 0
//! the output is the input, bit for bit.
//!
//! VERIFIED: the port matches the `sharc-fx` oracle vectors of `tests_fw_clean_drive_golden.rs`
//! (`tools/fx_clean_drive.py`), the table words equal the image's, and the scale words are the
//! ARM's boot writes (`docs/research/fx-clean-drive.md`). The scale of the engine samples at its
//! input is EMPIRICAL (`fw_clean_drive_stage::INPUT_SCALE`, D1198); no hardware clip.

use super::fw_drive_tables::{A, B, C, C_CENTER};
use super::fw_words::{clip, fix_by, smooth};

/// VERIFIED: smoothing factor per block, an immediate of the routine.
const K: f32 = f32::from_bits(0x3F7A_233A);
/// VERIFIED: pole distance of the DC blocker ahead of the shaper, an immediate of the routine.
const R: f32 = f32::from_bits(0x39BD_B6AF);
/// VERIFIED: shaper input bound, image word `c[-0x15]`.
const INPUT_BOUND: f32 = f32::from_bits(0x3F7F_FFFE);
/// VERIFIED: shaper output bound and the `g1` scale, `g2` slope and `g2` offset the ARM sends at
/// boot (`c[-0x11]`, `c[-0x10]`, `c[-0x0F]`, `c[-0x0E]`).
const OUTPUT_BOUND: f32 = 3.0;
const G1_SCALE: f32 = 128.0;
const G2_SLOPE: f32 = 16.0;
const G2_OFFSET: f32 = 8.0;
/// The largest smoothed state: exactly 1.0 would overflow `FIX BY 31` and silence the stage. The
/// 40-bit glide stalls short of it (`docs/research/fx-amp-drive-127.md`).
const STATE_MAX: f32 = f32::from_bits(0x3F7F_FF94);

/// `lerp(table, index, frac)` in the order of the routine; out of range reads give zero.
#[inline]
fn lerp(table: &[f32], index: i64, frac: f32) -> f32 {
    let at = |i: i64| {
        usize::try_from(i)
            .ok()
            .and_then(|i| table.get(i).copied())
            .unwrap_or(0.0)
    };
    let lo = at(index);
    (lo + frac * at(index + 1)) - frac * lo
}

/// State of one instance of the routine.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct FwCleanDrive {
    /// Smoothed drive, both channels.
    state: [f32; 2],
    /// Last input of the DC blocker.
    x1: [f32; 2],
    /// Last output of the DC blocker.
    y1: [f32; 2],
}

impl FwCleanDrive {
    /// Processes one block of stereo frames in place; `target` is `kAmpDrive / 127`.
    pub(super) fn process_block(&mut self, target: f32, frames: &mut [[f32; 2]]) {
        for s in &mut self.state {
            *s = smooth(target, *s, K).min(STATE_MAX);
        }
        // both channels take their gains from the left state
        let s = self.state[0];
        let word = fix_by(s, 31);
        let (index, frac) = (
            i64::from(word >> 24),
            (word & 0x00FF_FFFF) as f32 / 16_777_216.0,
        );
        let g1 = lerp(&A, index, frac) * G1_SCALE;
        let g2 = lerp(&B, index, frac) * (s * G2_SLOPE + G2_OFFSET);
        let mix = clip(s * 20.0, 1.0);
        for frame in frames {
            for (ch, x) in frame.iter_mut().enumerate() {
                let y = ((*x - self.x1[ch]) + self.y1[ch]) - R * self.y1[ch];
                self.x1[ch] = *x;
                self.y1[ch] = y;
                let w = fix_by(clip(y * g1, INPUT_BOUND), 31);
                let shaped = lerp(
                    &C,
                    C_CENTER as i64 + i64::from((w as i32) >> 22),
                    (w & 0x003F_FFFF) as f32 / 4_194_304.0,
                );
                let v = clip(shaped * g2, OUTPUT_BOUND);
                *x += mix * (v - *x);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests_fw_clean_drive_golden as g;
    use super::*;

    /// Runs the port over a golden case and returns the worst absolute output error.
    fn worst(ins: &[u32], outs: &[u32], target: f32, start: f32, frames: usize) -> f32 {
        let mut st = FwCleanDrive {
            state: [start; 2],
            ..FwCleanDrive::default()
        };
        let mut worst = 0.0f32;
        for (inp, out) in ins.chunks(2 * frames).zip(outs.chunks(2 * frames)) {
            let mut block: Vec<[f32; 2]> = inp
                .chunks(2)
                .map(|f| [f32::from_bits(f[0]), f32::from_bits(f[1])])
                .collect();
            st.process_block(target, &mut block);
            for (got, want) in block.iter().flatten().zip(out) {
                worst = worst.max((got - f32::from_bits(*want)).abs());
            }
        }
        worst
    }

    /// Measured worst case 2.0e-7: the oracle keeps 40-bit registers.
    const TOLERANCE: f32 = 1.0e-6;

    #[test]
    fn matches_the_oracle_on_a_settled_setting_a_ramp_and_the_two_frame_block() {
        let settled = 64.0_f32 / 127.0;
        let piano = 100.0_f32 / 127.0;
        for (name, err) in [
            (
                "settled",
                worst(&g::SETTLED_IN, &g::SETTLED_OUT, settled, settled, 4),
            ),
            ("ramp", worst(&g::RAMP_IN, &g::RAMP_OUT, 1.0, 0.0, 4)),
            ("piano", worst(&g::PIANO_IN, &g::PIANO_OUT, piano, piano, 2)),
        ] {
            assert!(err < TOLERANCE, "{name}: {err}");
        }
    }

    #[test]
    fn drive_zero_leaves_the_signal_bit_for_bit() {
        let mut st = FwCleanDrive::default();
        let dry: Vec<[f32; 2]> = (0..64)
            .map(|n| [(n as f32 * 0.3).sin(), -(n as f32 * 0.11).cos()])
            .collect();
        let mut wet = dry.clone();
        for block in wet.chunks_mut(4) {
            st.process_block(0.0, block);
        }
        assert_eq!(wet, dry);
    }

    #[test]
    fn the_top_of_the_knob_stays_finite_and_audible() {
        let mut st = FwCleanDrive::default();
        let mut peak = 0.0f32;
        for n in 0..20_000 {
            let mut block = [[0.1 * (n as f32 * 0.02).sin(); 2]; 4];
            st.process_block(1.0, &mut block);
            assert!(block.iter().flatten().all(|v| v.is_finite()));
            if n > 10_000 {
                peak = peak.max(block[0][0].abs());
            }
        }
        assert!(st.state[0] < 1.0 && peak > 0.01, "{:?} {peak}", st.state);
    }
}
