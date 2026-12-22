//! Skip of the multi-tap reverb core while its delay line has never held a sample (D1098).
//!
//! Until the first non-zero input word since the last buffer clear, every sample in the two rings
//! and the six biquads is `+0.0`, so a call on a silent block returns `+0.0` and only moves the
//! modulator: the two ring pointers step back and the LFO phase pair advances in integer
//! arithmetic. Such calls are counted instead of run. Before anything reads or writes the machine
//! again the count is applied in closed form (`jump`) and the last calls are run for real, which
//! rebuilds every derived word and register. The cost of that catch-up does not depend on how long
//! the reverb slept. Allocation free.
//!
//! A reverb that was fed once is never skipped: its tail ends in a residue around `1e-36` that
//! does not reach exact zero (`docs/research/fx-idle-skip.md`).
//!
//! VERIFIED: `docs/research/fx-idle-skip.md`; the tests below compare the whole memory image,
//! the registers and the output with a machine that ran every call, for every type and colour.

use super::{Fp, Frame, ReverbMulti};
use crate::fx::fw_rvbm_words::ROW;

/// Calls run for real after the closed form jump. They rebuild the delayed copies of the phase and
/// the pointers, the tap offsets and the registers.
const REPLAY: u64 = 4;
/// Calls run for real before the first skip, so that every derived word has been written once.
const WARMUP: u32 = 8;

/// Row offsets (from `c[-32]`) of the words the closed form moves.
/// The two words that glide to a target after an amount change: the send copy `c[-29]` (offset 3)
/// and `c[-28]`. The closed form does not move them, so both must rest before a skip.
const SMOOTHERS: [u32; 2] = [3, 4];
const RING_PTRS: [u32; 2] = [10, 11];
const LINE_PTRS: [u32; 2] = [19, 20];
/// The LFO phase pair of each bank: `(step word, [first, second] phase words)`.
const PHASES: [(u32, [u32; 2]); 2] = [(81, [82, 83]), (97, [98, 99])];
/// Row offsets of the `(base, length)` words of the DM ring and of the SDRAM line.
const RING_DAG: (u32, u32) = (8, 9);
const LINE_DAG: (u32, u32) = (17, 18);
/// Words one pair of calls moves the ring pointer and the line pointer back.
const RING_STEP: u64 = 4;
const LINE_STEP: u64 = 2;

/// Skip state of one reverb.
#[derive(Clone, Copy, Debug)]
pub(super) struct Idle {
    /// No non-zero input word since the last buffer clear.
    silent_since_clear: bool,
    /// Consecutive real silent calls that left both smoother words unchanged.
    settled: u32,
    /// Calls counted but not run.
    pending: u64,
}

impl Default for Idle {
    fn default() -> Self {
        Self {
            silent_since_clear: true,
            settled: 0,
            pending: 0,
        }
    }
}

impl Idle {
    /// Amount or colour words were rewritten: wait until the smoothers rest again.
    pub(super) fn unsettle(&mut self) {
        self.settled = 0;
    }
}

impl<F: Fp> ReverbMulti<F> {
    /// Takes the call over when it cannot change anything but the modulator; otherwise brings the
    /// machine up to date and returns `false`.
    pub(super) fn skip_silent(&mut self, frames: &mut [Frame; 4]) -> bool {
        if !self.idle.silent_since_clear {
            return false;
        }
        // `-0.0` counts as signal: it would be stored in the rings with its sign.
        if frames.iter().flatten().any(|v| v.to_bits() != 0) {
            self.catch_up();
            self.idle.silent_since_clear = false;
            return false;
        }
        if self.idle.settled >= WARMUP {
            self.idle.pending += 1;
            return true;
        }
        let before = SMOOTHERS.map(|at| self.core.rd(ROW + at));
        self.run_block4(frames);
        let rests = SMOOTHERS.map(|at| self.core.rd(ROW + at)) == before;
        self.idle.settled = if rests { self.idle.settled + 1 } else { 0 };
        true
    }

    /// Makes this reverb run every call, as the reference of the tests.
    #[cfg(test)]
    pub(in crate::fx) fn never_skip(&mut self) {
        self.catch_up();
        self.idle.silent_since_clear = false;
    }

    /// Brings the machine to the state it would have after every counted call.
    pub(super) fn catch_up(&mut self) {
        let pending = std::mem::take(&mut self.idle.pending);
        if pending == 0 {
            return;
        }
        // An even number of calls: the routine alternates between two banks.
        let jumped = pending.saturating_sub(REPLAY) & !1;
        self.jump(jumped / 2);
        for _ in jumped..pending {
            self.run_block4(&mut [[0.0; 2]; 4]);
        }
    }

    /// Applies `pairs` pairs of silent calls to the pointers and to the phase pair.
    fn jump(&mut self, pairs: u64) {
        let core = &mut self.core;
        for (ptrs, (base, len), step) in [
            (RING_PTRS, RING_DAG, RING_STEP),
            (LINE_PTRS, LINE_DAG, LINE_STEP),
        ] {
            let base = core.rd(ROW + base);
            let len = u64::from(core.rd(ROW + len));
            let back = (pairs % len) * step % len;
            for at in ptrs {
                let offset = u64::from(core.rd(ROW + at).wrapping_sub(base));
                let moved = (offset + len - back) % len;
                core.wr(ROW + at, base + moved as u32);
            }
        }
        // Per pair `p1 += 2 p0`, then `p0 += step`, all modulo 2^32, so after `n` pairs
        // `p1 += 2 n p0 + step n (n - 1)`.
        let n = pairs as u32;
        let tri = pairs.wrapping_mul(pairs.wrapping_sub(1)) as u32;
        for (step, phase) in PHASES {
            let step = core.rd(ROW + step).wrapping_mul(2);
            let [p0, p1] = phase.map(|at| core.rd(ROW + at));
            core.wr(ROW + phase[0], p0.wrapping_add(step.wrapping_mul(n)));
            core.wr(
                ROW + phase[1],
                p1.wrapping_add(p0.wrapping_mul(2).wrapping_mul(n))
                    .wrapping_add(step.wrapping_mul(tri)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::fw_ext40::E40;
    use crate::fx::fw_rvbm::FwReverbMultiF32;
    use crate::fx::{LayerFxChain, ReverbModel};

    /// Memory and registers of the machine, as bits.
    fn image<F: Fp>(r: &ReverbMulti<F>) -> (Vec<u32>, String) {
        let c = &r.core;
        let regs = format!("{:?}{:x?}{:x?}{:x?}{:x?}", c.rg, c.i, c.m, c.l, c.b);
        (c.mem.to_vec(), regs)
    }

    fn bits(f: [Frame; 4]) -> [[u32; 2]; 4] {
        f.map(|x| x.map(f32::to_bits))
    }

    /// `skip` through the public call, `full` through the routine every time.
    fn silent_then_impulse<F: Fp>(t: usize, color: usize, calls: u64) {
        let new = || {
            let mut r = ReverbMulti::<F>::new(t).unwrap();
            r.set_color(color);
            r.set_amount(38.0, true);
            r
        };
        let (mut skip, mut full) = (new(), new());
        for _ in 0..calls {
            let mut a = [[0.0; 2]; 4];
            let mut b = a;
            skip.process_block4(&mut a);
            full.run_block4(&mut b);
            assert_eq!(bits(a), bits(b), "type {t} colour {color}");
        }
        for k in 0..600 {
            let x = if k == 0 {
                [[0.7, -0.4]; 4]
            } else {
                [[0.0; 2]; 4]
            };
            let (mut a, mut b) = (x, x);
            skip.process_block4(&mut a);
            full.run_block4(&mut b);
            assert_eq!(
                bits(a),
                bits(b),
                "type {t} colour {color} after {calls}, call {k}"
            );
            if k == 0 {
                assert!(
                    image(&skip) == image(&full),
                    "state: type {t} colour {color} after {calls} silent calls"
                );
            }
        }
        assert!(image(&skip) == image(&full));
    }

    #[test]
    fn a_skipped_start_equals_running_every_call_for_every_type_and_colour() {
        for t in FwReverbMultiF32::TYPES {
            for color in 0..3 {
                silent_then_impulse::<E40>(t, color, 3001 + t as u64);
            }
        }
    }

    #[test]
    fn every_wake_up_distance_and_a_long_sleep_land_on_the_same_state() {
        for calls in (0..40).chain([4097, 6144, 100_003]) {
            silent_then_impulse::<f32>(11, 0, calls);
        }
        silent_then_impulse::<E40>(2, 1, 2001);
    }

    /// The amount (not settled, so the smoothers glide) or the colour changes during the silence.
    #[test]
    fn a_change_during_silence_equals_running_every_call() {
        let changes: [fn(&mut FwReverbMultiF32); 4] = [
            |r| r.set_amount(100.0, false),
            |r| r.set_amount(0.0, false),
            |r| r.set_amount(127.0, true),
            |r| assert!(r.set_color(2)),
        ];
        for (c, change) in changes.into_iter().enumerate() {
            for wait in [0, 9, 40, 1000, 20_000] {
                let new = || {
                    let mut r = FwReverbMultiF32::new(8).unwrap();
                    r.set_amount(38.0, true);
                    r
                };
                let (mut skip, mut full) = (new(), new());
                full.never_skip();
                for k in 0..12_000 + wait + 600 {
                    if k == 12_000 {
                        change(&mut skip);
                        change(&mut full);
                    }
                    let v = if k == 12_000 + wait { 0.7 } else { 0.0 };
                    let (mut a, mut b) = ([[v; 2]; 4], [[v; 2]; 4]);
                    skip.process_block4(&mut a);
                    full.process_block4(&mut b);
                    assert_eq!(bits(a), bits(b), "change {c}, wait {wait}, call {k}");
                }
                assert!(image(&skip) == image(&full), "change {c}, wait {wait}");
            }
        }
    }

    #[test]
    fn silence_is_counted_not_run_and_a_fed_reverb_is_never_skipped() {
        let mut r = FwReverbMultiF32::new(2).unwrap();
        for _ in 0..1000 {
            r.process_block4(&mut [[0.0; 2]; 4]);
        }
        assert!(r.idle.pending > 900);
        r.set_amount(20.0, false);
        assert_eq!(
            r.idle.pending, 0,
            "a new amount applies to the current state"
        );
        r.process_block4(&mut [[-0.0; 2]; 4]);
        assert!(!r.idle.silent_since_clear);
        for _ in 0..1000 {
            r.process_block4(&mut [[0.0; 2]; 4]);
        }
        assert_eq!(r.idle.pending, 0);
        assert!(r.set_type(9));
        assert!(r.idle.silent_since_clear, "cleared buffers may sleep again");
    }

    /// A Hall chain: silent while asleep, a note, its tail until it is far below audibility, and the
    /// note again, against a chain whose reverb runs every call. A fed reverb stays awake.
    #[test]
    fn a_chain_that_slept_then_decayed_and_restarts_is_bit_identical() {
        let chain = || {
            let mut c = LayerFxChain::new(48_000.0);
            c.reverb_model = ReverbModel::Hall;
            c.reverb_mix = 0.3;
            c.process_frame([0.0; 2]);
            c
        };
        let (mut skip, mut full) = (chain(), chain());
        full.fw_reverb_multi
            .as_mut()
            .expect("Hall is multi-tap")
            .never_skip();
        let mut slept = 0;
        for n in 0..300_000usize {
            let note = (20_000..22_000).contains(&n) || (280_000..282_000).contains(&n);
            let x = if note {
                (n as f32 * 0.05).sin() * 0.3
            } else {
                0.0
            };
            let a = skip.process_frame([x, x]).map(f32::to_bits);
            let b = full.process_frame([x, x]).map(f32::to_bits);
            assert_eq!(a, b, "frame {n}");
            let idle = skip.fw_reverb_multi.as_ref().expect("built").idle;
            slept = slept.max(idle.pending);
            if n >= 25_000 {
                assert_eq!(idle.pending, 0, "a tail is never skipped, frame {n}");
            }
        }
        assert!(slept > 2_000, "the silent start was skipped: {slept} calls");
    }
}
