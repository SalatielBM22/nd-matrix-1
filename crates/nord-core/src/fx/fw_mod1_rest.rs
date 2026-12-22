//! Firmware Mod 1 stages RM (`kFx1Type` 4, 5), A-WAH (6, 7), WAH (8, 9) and PUMP (10, 11), behind
//! `FirmwareFx::mod1` (opt-in, D22).
//!
//! The routines ([`super::fw_rm`] `0x1239D0`, [`super::fw_awah`] `0x123E9B`, [`super::fw_wah`]
//! `0x123DD2`, [`super::fw_pump`] `0x122D2C`) are VERIFIED against the oracle. The piano unit
//! calls them on **one block of two stereo frames** (the boot words `c[-16]`, `c[4]`, `c[7]`,
//! `c[-8]` are 1), so the stage collects 2 frames and releases them one call later: **latency 2
//! frames (46 us at 44.1 kHz)**. The phase increment words are per call and are scaled by
//! `FIRMWARE_FRAME_RATE_HZ / fs`, so a carrier or an LFO keeps its frequency in Hz; the one-pole
//! coefficients of the filters stay those of 43.4 kHz (ASSUMED, a few percent in cutoff).
//!
//! Words (`docs/research/fx-mod-types.md` s7): the instance row is the image under the boot words
//! ([`super::fw_mod1_data`]), then the words the type switch writes, then the 11 samples of the
//! `kFx1Amt` / `kFx1RateClkDiv` laws (VERIFIED at the samples, EMPIRICAL between them). Self
//! pointers of the row are relocated to the context of the port.

use super::fw_chorus::CTX_I1;
use super::fw_mod1_data as d;
use super::fw_mod1_dense as dense;
use super::fw_mod2_data::{Law, SAMPLES};
use super::fw_mod2_run::{process, Mod2State, Routine};
use super::fw_pump_clock::{multiplier, ClockWord, CLOCK_ADDRESS, CLOCK_WORD};

/// PUMP position pointer `c[-29]` and phase multiplier `c[-28]` (rewritten by the ARM under MST CLK).
const PUMP_POINTER: i32 = -29;
const PUMP_MULTIPLIER: i32 = -28;

/// One wired type: routine, instance row (and its `I1`), type words, laws, phase words.
struct Spec {
    routine: Routine,
    base: u32,
    row: &'static [(i32, u32)],
    words: &'static [(i32, u32)],
    amt: &'static [Law],
    rate: &'static [Law],
    /// Integer words that are phase increments per call (scaled by `F / fs`).
    phase: &'static [i32],
}

fn spec(ty: u8) -> Option<Spec> {
    let (routine, base, row, words, amt, rate, phase): (_, _, _, _, _, _, &[i32]) = match ty {
        4 => (
            Routine::Rm,
            0xB04B4,
            d::ROW_RM,
            d::WORDS_4,
            d::AMT_4,
            d::RATE_4,
            &[-32],
        ),
        5 => (
            Routine::Rm,
            0xB04B4,
            d::ROW_RM,
            d::WORDS_5,
            d::AMT_5,
            d::RATE_5,
            &[-32],
        ),
        6 => (
            Routine::Awah,
            0xC1946,
            d::ROW_AWAH,
            d::WORDS_6,
            d::AMT_6,
            d::RATE_6,
            &[],
        ),
        7 => (
            Routine::Awah,
            0xC1946,
            d::ROW_AWAH,
            d::WORDS_7,
            d::AMT_7,
            d::RATE_7,
            &[],
        ),
        8 => (
            Routine::Wah,
            0xC1884,
            d::ROW_WAH,
            d::WORDS_8,
            d::AMT_8,
            d::RATE_8,
            &[-32],
        ),
        9 => (
            Routine::Wah,
            0xC1884,
            d::ROW_WAH,
            d::WORDS_9,
            d::AMT_9,
            d::RATE_9,
            &[-32],
        ),
        10 => (
            Routine::Pump,
            0xC16CA,
            d::ROW_PUMP,
            d::WORDS_10,
            d::AMT_10,
            d::RATE_10,
            &[-32],
        ),
        11 => (
            Routine::Pump,
            0xC16CA,
            d::ROW_PUMP,
            d::WORDS_11,
            d::AMT_11,
            d::RATE_11,
            &[-32],
        ),
        _ => return None,
    };
    Some(Spec {
        routine,
        base,
        row,
        words,
        amt,
        rate,
        phase,
    })
}

fn index(offset: i32) -> usize {
    (offset + 0x20) as usize
}

/// A law at `v` (`0..=127`): linear between the neighbouring samples, exact at them.
pub(super) fn eval(law: &Law, v: u32) -> f32 {
    let v = v.min(127);
    let k = SAMPLES.iter().rposition(|&s| s <= v).unwrap_or(0).min(9);
    let (x0, x1) = (SAMPLES[k], SAMPLES[k + 1]);
    let t = (v - x0) as f32 / (x1 - x0) as f32;
    let (a, b) = (law.words[k], law.words[k + 1]);
    if law.float {
        let (a, b) = (f32::from_bits(a), f32::from_bits(b));
        a + (b - a) * t
    } else {
        let (a, b) = (a as i32 as f32, b as i32 as f32);
        a + (b - a) * t
    }
}

/// The word of `x` for a law (a float word or an integer).
pub(super) fn to_word(law: &Law, x: f32) -> u32 {
    if law.float {
        x.to_bits()
    } else {
        x.round() as i32 as u32
    }
}

/// Exact `kFx1RateClkDiv` phase increment `c[-32]` of RM (`kFx1Type` 4, 5) at every `0..=127`
/// value.
///
/// Provenance: `VERIFIED` at all 44 `fw_mod2_dense::KNOTS` against `fw_mod1_dense::RATES[0]`
/// (test `rm_and_awah_exact_laws_match_arm_between_knots`) and `VERIFIED` across `v = 2..=127`
/// by ARM harness capture (`tools/fx_mod2_dense.py --slot Fx1` on `bank0_CODE.bin` /
/// `bank0_SRAM.bin` with `settled.snap`, `0` differing words; `v = 0, 1` from
/// `fw_mod1_data::RATE_4`, `docs/research/fx-mod1-validation.md` s4).
#[rustfmt::skip]
const RM_RATE_128: [u32; 128] = [
    0x38400, 0x3b700, 0x3ed00, 0x42600, 0x46300, 0x4a300, 0x4e700, 0x52e00, 0x57a00, 0x5ca00, 0x61e00, 0x67800, 0x6d600, 0x73a00, 0x7a400, 0x81300,
    0x88900, 0x90600, 0x98900, 0xa1500, 0xaa800, 0xb4300, 0xbe800, 0xc9600, 0xd4d00, 0xe1000, 0xedd00, 0xfb600, 0x109b00, 0x118d00, 0x128e00, 0x139d00,
    0x14bb00, 0x15e900, 0x172900, 0x187b00, 0x19e100, 0x1b5b00, 0x1cea00, 0x1e9000, 0x204e00, 0x222600, 0x241800, 0x262700, 0x285400, 0x2aa100, 0x2d0f00, 0x2fa100,
    0x325800, 0x353700, 0x384000, 0x3b7500, 0x3ed800, 0x426e00, 0x463700, 0x4a3800, 0x4e7400, 0x52ed00, 0x57a700, 0x5ca700, 0x61ef00, 0x678500, 0x6d6c00, 0x73a900,
    0x7a4100, 0x813a00, 0x889800, 0x906200, 0x989e00, 0xa15100, 0xaa8400, 0xb43d00, 0xbe8400, 0xc96100, 0xd4dc00, 0xe10000, 0xedd400, 0xfb6300, 0x109b900, 0x118df00,
    0x128e300, 0x139d100, 0x14bb500, 0x15e9f00, 0x1729d00, 0x187bf00, 0x19e1500, 0x1b5b100, 0x1cea600, 0x1e90700, 0x204ea00, 0x2226300, 0x2418a00, 0x2627800, 0x2854700, 0x2aa1200,
    0x2d0f600, 0x2fa1200, 0x3258500, 0x3537300, 0x3840000, 0x3b75000, 0x3ed8e00, 0x426e400, 0x4637f00, 0x4a38e00, 0x4e74400, 0x52ed700, 0x57a7f00, 0x5ca7600, 0x61efd00, 0x6785600,
    0x6d6c700, 0x73a9a00, 0x7a41f00, 0x813a800, 0x8898d00, 0x9062a00, 0x989e300, 0xa151e00, 0xaa84a00, 0xb43d900, 0xbe84800, 0xc961700, 0xd4dce00, 0xe100000, 0xedd4300, 0xfb63b00,
];

/// Phase increment word of the RM rate at the 7 bit value `v` (`RM_RATE_128`), for the engine's
/// Hz law ([`super::mod1_rate`]); the ratio between two entries is exact, the Hz scale is not.
pub(super) fn rm_rate_word(v: usize) -> u32 {
    RM_RATE_128[v.min(127)]
}

/// Firmware routine of a Mod 1 type plus the 2-frame buffers.
#[derive(Debug, Clone)]
pub(super) struct FwMod1Rest {
    ty: u8,
    exact_laws: bool,
    /// Fraction of a step above the rate value (a Morph, `fx::mod1_rate_morph`).
    rate_frac: f32,
    st: Mod2State,
    phase_scale: f64,
    input: [[f32; 2]; 4],
    output: [[f32; 2]; 4],
    pos: usize,
    /// Frames per routine call: 2 (one block, the piano unit's boot word) or 4 (two blocks,
    /// the live pass of the oracle harness, `docs/research/fx-vs-oracle.md`).
    frames: usize,
    /// PUMP only: Master Clock division period in engine frames (`None`: free run).
    clock_period: Option<f64>,
    /// Phase multiplier `N` written to `c[-28]` under the clock (`fw_pump_clock`).
    clock_n: u32,
    clock: ClockWord,
    /// Opt-in `FirmwareFx::pump_clock_law`: the clock word comes from the chain's PNO accumulator
    /// (`set_clock_word`, it outlives this stage) and no sync switch restarts it.
    exact_clock: bool,
    ext_word: u32,
}

impl FwMod1Rest {
    /// Stage for `kFx1Type` `ty` (4..=11), `kFx1RateClkDiv` and `kFx1Amt` in `0..=127`, at `fs`;
    /// `None` for the other types.
    pub(super) fn new(ty: u8, rate: u32, amount: u32, fs: f32) -> Option<Self> {
        let sp = spec(ty)?;
        let mut st = Mod2State::new();
        for &(o, w) in sp.row {
            // Self pointers of the image / boot words address the row of the unit: relocate them.
            let lo = sp.base.wrapping_sub(0x20);
            st.ctx[index(o)] = if (lo..=sp.base + 0x2A).contains(&w) {
                CTX_I1 + w - sp.base
            } else {
                w
            };
        }
        for &(o, w) in sp.words {
            st.ctx[index(o)] = if (sp.base - 0x20..=sp.base + 0x2A).contains(&w) {
                CTX_I1 + w - sp.base
            } else {
                w
            };
        }
        let mut me = Self {
            ty,
            exact_laws: false,
            rate_frac: 0.0,
            st,
            phase_scale: crate::organ::FIRMWARE_FRAME_RATE_HZ / f64::from(fs),
            input: [[0.0; 2]; 4],
            output: [[0.0; 2]; 4],
            pos: 0,
            frames: 2,
            clock_period: None,
            clock_n: 1,
            clock: ClockWord::default(),
            exact_clock: false,
            ext_word: 0,
        };
        me.set_params(rate, amount);
        Some(me)
    }

    /// The context, rings and routine (live install export).
    pub(super) fn state(&self) -> (Routine, &Mod2State) {
        (spec(self.ty).map_or(Routine::Rm, |s| s.routine), &self.st)
    }

    /// Frames per routine call: 2 (default, one block) or 4 (two blocks); anything else is 2.
    /// A change drops the collected frames.
    pub(super) fn set_frames_per_call(&mut self, frames: usize) {
        let frames = if frames == 4 { 4 } else { 2 };
        if frames != self.frames {
            self.frames = frames;
            self.pos = 0;
        }
    }

    /// Parks the stage: the type no longer matches any request, so the next use re-initialises
    /// it (`ty` 255 has no `spec`).
    pub(super) fn retire(&mut self) {
        self.ty = u8::MAX;
        self.clock_period = None;
    }

    /// The `kFx1Type` this stage was built for.
    pub(super) fn ty(&self) -> u8 {
        self.ty
    }

    /// Follows the Master Clock (PUMP types 10, 11 only): `Some((period, beats))` is the division
    /// of `beats` beats lasting `period` engine frames; it points `c[-29]` at the clock word and
    /// sets `c[-28]` to `N = 32 / beats` like the ARM (`fw_pump_clock`). `None` is free run (own
    /// phase, `N` = 1). Other types ignore it.
    pub(super) fn set_clock_period(&mut self, clock: Option<(f64, f32)>) {
        let clock = clock.filter(|_| matches!(self.ty, 10 | 11));
        let was_synced = self.clock_period.is_some();
        if clock.is_some() != was_synced && !self.exact_clock {
            self.clock.restart();
        }
        self.clock_period = clock.map(|c| c.0);

        self.clock_n = clock.map_or(1, |c| multiplier(c.1));
        // Free run that was never synced keeps its boot words untouched.
        if clock.is_some() || was_synced {
            self.st.ctx[index(PUMP_POINTER)] = if clock.is_some() {
                CLOCK_ADDRESS
            } else {
                CTX_I1 - 31
            };
            self.st.ctx[index(PUMP_MULTIPLIER)] = self.clock_n;
        }
    }

    /// Enables or disables the firmware clock word law (`FirmwareFx::pump_clock_law`).
    pub(super) fn set_exact_clock(&mut self, on: bool) {
        self.exact_clock = on;
    }

    /// The clock word in the routine context, as the last call left it (tests).
    #[cfg(test)]
    pub(super) fn clock_word(&self) -> u32 {
        self.st.ctx[index(CLOCK_WORD)]
    }

    /// The chain's current PNO clock word (read at the next call under `exact_clock`).
    pub(super) fn set_clock_word(&mut self, word: u32) {
        self.ext_word = word;
    }

    /// Enables or disables the exact 128-value `RM` and `A-WAH` rate laws (`FirmwareFx::mod_fx_laws`).
    pub(super) fn set_exact_laws(&mut self, on: bool) {
        self.exact_laws = on;
    }

    /// Writes the targets of `kFx1RateClkDiv` and `kFx1Amt`.
    pub(super) fn set_params(&mut self, rate: u32, amount: u32) {
        let Some(sp) = spec(self.ty) else { return };
        for (laws, v, is_rate) in [(sp.amt, amount, false), (sp.rate, rate, true)] {
            for law in laws {
                let mut x = self.law_value(law, v, is_rate);
                // A Morph fraction: the word between the two neighbouring steps.
                if is_rate && self.rate_frac > 0.0 {
                    let next = self.law_value(law, v + 1, true);
                    x += (next - x) * self.rate_frac;
                }
                if sp.phase.contains(&law.off) {
                    x = (f64::from(x) * self.phase_scale).round() as f32;
                }
                self.st.ctx[index(law.off)] = to_word(law, x);
            }
        }
    }

    /// The value of one parameter word law at the 7 bit value `v`, before the phase scaling.
    fn law_value(&self, law: &Law, v: u32, is_rate: bool) -> f32 {
        // The RM phase increment and the A-WAH rate are not linear between the 11 samples:
        // they have 44 knots (`fw_mod1_dense`, VERIFIED at the knots, D100). With
        // `exact_laws` (`FirmwareFx::mod_fx_laws`), RM uses the 128-entry ARM table and
        // A-WAH uses `(v / 256)^2` (VERIFIED at all 0..=127 values).
        if is_rate && self.exact_laws && matches!(self.ty, 4 | 5) && law.off == -32 {
            RM_RATE_128[v.min(127) as usize] as i32 as f32
        } else if is_rate && self.exact_laws && matches!(self.ty, 6 | 7) && law.off == -20 {
            let s = v.min(127) as f32 / 256.0;
            s * s
        } else {
            match is_rate.then(|| dense::dense(self.ty, law.off)).flatten() {
                Some(w) => dense::eval(w, law.float, v),
                None => eval(law, v),
            }
        }
    }

    /// Fraction added to the rate value by the next [`Self::set_params`].
    pub(super) fn set_rate_fraction(&mut self, frac: f32) {
        self.rate_frac = frac;
    }

    /// Pushes one frame and returns the frame of the previous block at the same position.
    #[inline]
    pub(super) fn process_frame(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let out = self.output[self.pos];
        self.input[self.pos] = frame;
        self.pos += 1;
        if self.pos == self.frames {
            self.pos = 0;
            let routine = spec(self.ty).map_or(Routine::Rm, |s| s.routine);
            if self.exact_clock {
                self.st.ctx[index(CLOCK_WORD)] = self.ext_word;
            } else if let Some(period) = self.clock_period {
                // The clock word wraps every `N` divisions; one call is two frames.
                self.st.ctx[index(CLOCK_WORD)] = self
                    .clock
                    .advance(self.frames as f64, period * f64::from(self.clock_n));
            }
            let mut block: [f32; 8] = std::array::from_fn(|i| self.input[i / 2][i % 2]);
            process(routine, &mut self.st, &mut block[..2 * self.frames]);
            self.output = std::array::from_fn(|k| [block[2 * k], block[2 * k + 1]]);
        }
        out
    }
}

#[cfg(test)]
mod sync_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod own_tests {
    use super::*;

    #[test]
    fn types_4_to_11_build_and_the_others_do_not() {
        for ty in 4..12u8 {
            assert!(FwMod1Rest::new(ty, 64, 64, 43_402.344).is_some(), "{ty}");
        }
        assert!(FwMod1Rest::new(0, 64, 64, 43_402.344).is_none());
    }
}
