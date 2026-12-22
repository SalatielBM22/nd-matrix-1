//! Runtime instruction set choice for the cabinet block kernel ([`super::fw_cabinet`], D501,
//! issue #691).
//!
//! The portable x86-64 build is SSE2. The kernel's eight sums (four frames, two channels) are
//! independent, so the same Rust source compiled for AVX2 runs them in wider registers. Rust
//! never fuses a multiply with an add, and each sum keeps its order, so both builds give the same
//! bits (tests here and `docs/research/cabinet-avx2-691.md`). Detection runs when a cabinet is
//! built, not on the audio path.

use super::fw_cabinet::FwCabinet;

/// Whether this CPU runs the AVX2 build. Call outside the audio thread.
pub(super) fn wide_available() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn block4_avx2(cab: &mut FwCabinet, frames: [[f32; 2]; 4]) -> [[f32; 2]; 4] {
    cab.block4(frames)
}

impl FwCabinet {
    /// Four frames through the cabinet, on the widest build this CPU runs.
    #[inline]
    pub(super) fn process_block4(&mut self, frames: [[f32; 2]; 4]) -> [[f32; 2]; 4] {
        #[cfg(target_arch = "x86_64")]
        if self.wide {
            // SAFETY: `wide` is set only when the CPU reports AVX2 (`wide_available`).
            return unsafe { block4_avx2(self, frames) };
        }
        self.block4(frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wide_build_gives_the_scalar_bits() {
        for kind in [1u8, 3, 5] {
            let mut wide = FwCabinet::new(kind).expect("cabinet");
            assert_eq!(wide.wide, wide_available());
            let mut scalar = wide;
            scalar.wide = false;
            let mut state = 0x1234_5678u32;
            let mut next = || {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f32 / 16_777_216.0 - 0.5
            };
            // long enough to wrap the history buffer and pass every tap split
            for n in 0..600 {
                let frames = std::array::from_fn(|_| [next(), next()]);
                let a = wide.process_block4(frames).map(|f| f.map(f32::to_bits));
                let b = scalar.process_block4(frames).map(|f| f.map(f32::to_bits));
                assert_eq!(a, b, "kind {kind} block {n}");
            }
        }
    }
}
