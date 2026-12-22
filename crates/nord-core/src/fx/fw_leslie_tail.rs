//! The 370 tap tail of the Leslie cabinet convolution (SHARC+ FIR0, `docs/research/b3-leslie-fir-tail.md`).
//!
//! The cabinet row routine (`0x1237F8`) runs a 32 tap FIR itself and adds `d`, the output of the
//! SHARC+ FIR0 accelerator for the older 370 taps (`x[n-401 .. n-32]`), from the second buffer
//! `c[-20]` (`docs/research/b3-leslie-fir-accel.md` s2). The firmware port ([`super::fw_leslie`])
//! has no accelerator, so `d` stays 0 and the cabinet misses its body (native `--leslie firmware`
//! is +8.44 dB too bright at 2 to 8 kHz against the LLE chain). [`LeslieTail`] computes `d`:
//! after every call it reads the cabinet input `x'` (`2^-7 x`) back from the history ring, and
//! before the next call it writes `d` for the next 2 frames into the second buffer slot that the
//! routine reads (pointer `c[-8]` plus `c[-3]`), for both cabinets (left `0xE359E`, right
//! `0xE31A6`) and both lanes.
//!
//! The 2 x 370 coefficients are firmware-derived and are never tracked (D20, D128): they are read
//! at run time from a file written by `tools/fx_leslie_tail.py` (`NS4_LESLIE_TAIL`).
//!
//! Allocation free after construction; the multiply-add is single precision.

use super::fw_ext40::Fp;
use super::fw_leslie_core::Core;
use super::fw_leslie_ring::{RINGS, RING_LEN, SECOND, SECOND_LEN};

/// Taps per cabinet in the accelerator (`CFIR = 0x172`, `TAPLEN = 0x171`).
///
/// VERIFIED: `docs/research/b3-leslie-fir-accel.md` s2 (CCES ArchDef, TCB words in the boot log).
pub const TAPS: usize = 370;
/// The 32 newest taps are the routine's own FIR; the tail starts at lag 32.
pub const SW_TAPS: usize = 32;
/// Frames per call of the processor.
const FRAMES: usize = 2;
/// History length per lane (power of two above `TAPS + SW_TAPS + FRAMES`); doubled for slices.
const HIST: usize = 512;

/// The tail coefficients of both cabinets, in the order of the DM runs (oldest first, so index 0
/// is lag 401 and index 369 is lag 32): `[left cabinet (0x967FE..), right cabinet (0x96634..)]`.
#[derive(Clone, Debug, PartialEq)]
pub struct TailTaps {
    taps: [Box<[f32]>; 2],
}

impl TailTaps {
    /// Taps from `2 * TAPS` words: the left cabinet run, then the right cabinet run.
    pub fn from_words(words: &[u32]) -> Result<Self, String> {
        if words.len() != 2 * TAPS {
            return Err(format!(
                "leslie tail: {} words, expected {}",
                words.len(),
                2 * TAPS
            ));
        }
        let f = |w: &[u32]| -> Box<[f32]> { w.iter().map(|&x| f32::from_bits(x)).collect() };
        Ok(Self {
            taps: [f(&words[..TAPS]), f(&words[TAPS..])],
        })
    }

    /// Taps from the bytes of the file written by `tools/fx_leslie_tail.py` (little endian words).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != 8 * TAPS {
            return Err(format!(
                "leslie tail: {} bytes, expected {}",
                bytes.len(),
                8 * TAPS
            ));
        }
        let words: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        Self::from_words(&words)
    }

    /// Taps from the file named by the text of `NS4_LESLIE_TAIL` (`Ok(None)` when unset).
    pub fn from_setting(value: Option<&str>) -> Result<Option<std::sync::Arc<Self>>, String> {
        static CACHE: crate::dsp_image::cache::ImageCache<TailTaps> =
            crate::dsp_image::cache::ImageCache::new();
        CACHE.get(value, |p| {
            let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
            Self::from_bytes(&bytes)
        })
    }

    /// The taps named by `NS4_LESLIE_TAIL` in the environment.
    pub fn from_env() -> Option<std::sync::Arc<Self>> {
        Self::from_setting(std::env::var("NS4_LESLIE_TAIL").ok().as_deref()).unwrap_or(None)
    }
}

/// History of the cabinet inputs and the injection of the tail output.
#[derive(Clone, Debug)]
pub struct LeslieTail {
    taps: std::sync::Arc<TailTaps>,
    /// `hist[cabinet][lane]`: `x'` per frame, written twice (`n % HIST` and `+ HIST`).
    hist: [[Box<[f32]>; 2]; 2],
    /// Frames seen so far.
    n: usize,
}

impl LeslieTail {
    /// Forgets the input history, as a new tail (no allocation).
    pub(super) fn clear(&mut self) {
        for cabinet in &mut self.hist {
            for lane in cabinet {
                lane.fill(0.0);
            }
        }
        self.n = 0;
    }

    pub fn new(taps: std::sync::Arc<TailTaps>) -> Self {
        let h = || vec![0.0f32; 2 * HIST].into_boxed_slice();
        Self {
            taps,
            hist: [[h(), h()], [h(), h()]],
            n: 0,
        }
    }

    /// `d[n]` for frame `n` (not yet pushed), `sum_j h_j x'[n - j]` over lags 32..=401.
    fn tail(&self, cab: usize, lane: usize, frame: usize) -> f32 {
        let q = (self.n + frame + HIST - (TAPS + SW_TAPS - 1)) % HIST;
        let x = &self.hist[cab][lane][q..q + TAPS];
        x.iter()
            .zip(self.taps.taps[cab].iter())
            .map(|(a, b)| a * b)
            .sum()
    }

    /// Writes `d` for the next call into the second buffers (call before [`Core::call`]).
    pub(super) fn inject<F: Fp>(&self, core: &mut Core<F>) {
        let k = core.calls();
        let ptrs = core.ring().pointers(k);
        for cab in 0..2 {
            let ctx = RINGS[cab].0 + 10;
            let c3 = core.rd(ctx - 3) as i32;
            let base = SECOND[cab].1;
            let rel = (ptrs[2 + cab].1 - base) as i32 + c3;
            let at = base + rel.rem_euclid(SECOND_LEN as i32) as u32;
            for f in 0..FRAMES {
                for lane in 0..2 {
                    let d = self.tail(cab, lane, f);
                    let a = base + (at - base + (2 * f + lane) as u32) % SECOND_LEN;
                    core.wr(a, d.to_bits());
                }
            }
        }
    }

    /// Reads the cabinet inputs written by the call just made (call after [`Core::call`]; `k` is
    /// the index of that call, `core.calls() - 1`).
    pub(super) fn capture<F: Fp>(&mut self, core: &Core<F>) {
        let k = core.calls().wrapping_sub(1);
        let ptrs = core.ring().pointers(k);
        for cab in 0..2 {
            let ctx = RINGS[cab].0 + 10;
            let c5 = core.rd(ctx - 5);
            let base = RINGS[cab].1;
            let rel = ptrs[cab].1 - base + c5;
            for f in 0..FRAMES {
                let mut x = [0.0f32; 2];
                for (lane, v) in x.iter_mut().enumerate() {
                    let a = base + (rel + (2 * f + lane) as u32) % RING_LEN;
                    *v = f32::from_bits(core.rd(a));
                }
                let p = (self.n + f) % HIST;
                for (lane, &v) in x.iter().enumerate() {
                    self.hist[cab][lane][p] = v;
                    self.hist[cab][lane][p + HIST] = v;
                }
            }
        }
        self.n += FRAMES;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taps_with(cab: usize, idx: usize, v: f32) -> TailTaps {
        let mut w = vec![0u32; 2 * TAPS];
        w[cab * TAPS + idx] = v.to_bits();
        TailTaps::from_words(&w).unwrap()
    }

    #[test]
    fn word_and_byte_counts_are_checked() {
        assert!(TailTaps::from_words(&[0; 10])
            .unwrap_err()
            .contains("expected 740"));
        assert!(TailTaps::from_bytes(&[0; 12])
            .unwrap_err()
            .contains("expected 2960"));
        let b: Vec<u8> = (0..2 * TAPS as u32).flat_map(|w| w.to_le_bytes()).collect();
        let t = TailTaps::from_bytes(&b).unwrap();
        assert_eq!(t.taps[0][1].to_bits(), 1);
        assert_eq!(t.taps[1][0].to_bits(), TAPS as u32);
        assert_eq!(TailTaps::from_setting(None), Ok(None));
    }

    #[test]
    fn the_last_tap_is_lag_32_and_the_first_is_lag_401() {
        let mut t = LeslieTail::new(std::sync::Arc::new(taps_with(0, TAPS - 1, 1.0)));
        // an impulse in frame 0 reaches `tail` at frame 32 (lag 32) and no earlier
        t.hist[0][0][0] = 1.0;
        t.hist[0][0][HIST] = 1.0;
        t.n = 31;
        assert_eq!(t.tail(0, 0, 0), 0.0);
        t.n = 32;
        assert_eq!(t.tail(0, 0, 0), 1.0);
        let mut u = LeslieTail::new(std::sync::Arc::new(taps_with(1, 0, 0.5)));
        u.hist[1][1][0] = 2.0;
        u.hist[1][1][HIST] = 2.0;
        u.n = 401;
        assert_eq!(u.tail(1, 1, 0), 1.0);
        u.n = 402;
        assert_eq!(u.tail(1, 1, 0), 0.0, "lag 402 is out of the filter");
    }
}
