//! Per-voice phase state and resampler for an [`FmProgram`] (fixed at the native [`STAGE_RATE`] =
//! `2 * F_SY` rate), so a polyphonic `SynthLayer` voice can read it at an arbitrary host sample
//! rate.
//!
//! Only the phase accumulators and the resampler ring live here (TD-05: a tiny, `Copy` value per
//! voice); the 361-word table and the P / ARM words are the layer-constant [`FmProgram`], passed
//! in by reference on every call instead of duplicated per voice.
//!
//! VERIFIED: at `host_rate == STAGE_RATE` the linear interpolation fraction is always `0.0`, so
//! [`FmVoiceStream::next_sample`] reproduces [`fm_stage1`] / [`fm_stage2`] sample for sample (test
//! `at_the_native_rate_the_stream_reproduces_the_stage_exactly`). EMPIRICAL / ASSUMED at any other
//! rate: the firmware never resamples this stage (it drives the DSP's own fixed-rate DAC), so
//! linear interpolation here is a reasonable, unverified stand-in with no hardware or LLE
//! measurement behind it yet (`docs/research/fm-banks-1-2.md` s9, D305).

use super::{fm_stage1, fm_stage2, FmInputs, FmState, FmTable};
use crate::synth::fw_cutoff_env::FW_STAGE_RATE_HZ;

/// Native-rate samples buffered ahead of the read cursor. Four [`fm_stage1`] / [`fm_stage2`]
/// samples land at once; `16` keeps two blocks of slack at host rates far from [`STAGE_RATE`]
/// (8 kHz .. 192 kHz) without ever overflowing (checked by
/// `a_wide_span_of_host_rates_never_overflows_the_ring`).
const RING_CAP: usize = 16;

/// Below this, `STAGE_RATE / host_rate` would not fit a bounded `f32` cursor step (at the limit,
/// `f32::MIN_POSITIVE` makes it infinite and the drain loop in `next_sample` would never
/// terminate); well under any real host rate, so it only guards the fallback path.
const MIN_HOST_RATE: f32 = 1.0;

/// Native sample rate of `fm_stage1` / `fm_stage2` (4 samples per pass = 2 bus frames at
/// `F_SY = 43,402.34375 Hz`). EMPIRICAL: `docs/research/synth-e2e-oracle-vs-native.md` s1 (2 of 5
/// programs under 1 cent, pass = 2 frames ASSUMED in D116/D121); checked in this crate by
/// `stream_at_48khz_tracks_midi_60_fundamental_at_261_hz` (`inc = FIX(e * p0 * r, 31)` wraps mod
/// `2^32`, so `p0 = f / F_SY` advances by `0.5 * f / F_SY` cycles per sample, giving `f` Hz at
/// `2 * F_SY`). Re-measured against the LLE on `Synth Clarinet` (261.8 Hz, native 261.6 Hz):
/// `docs/research/lle-synth-fm-wavetable-gaps.md` s6.
pub const STAGE_RATE: f64 = FW_STAGE_RATE_HZ as f64;

/// Per-voice phase state and resampler of an [`FmProgram`]. `Copy`, fixed size (no table), so it
/// fits a polyphonic voice slot without allocating or blowing the voice's stack-footprint budget.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FmVoiceStream {
    ty: u8,
    state: FmState,
    ring: [[f32; 2]; RING_CAP],
    /// Valid samples currently queued, oldest at `head`.
    len: usize,
    head: usize,
    /// Fractional position between `ring[head]` and `ring[head + 1]`, native-sample units.
    frac: f32,
}

impl FmVoiceStream {
    /// A fresh phase state for strip type `ty` ([`FmProgram::select`]'s type); the ring starts
    /// empty and fills on first use.
    pub fn new(ty: u8) -> Self {
        Self {
            ty,
            state: FmState::default(),
            ring: [[0.0; 2]; RING_CAP],
            len: 0,
            head: 0,
            frac: 0.0,
        }
    }

    /// The strip type this stream is currently running (`fm_stage1` for 49 / 53, `fm_stage2`
    /// otherwise). Compare against the live `FmProgram::ty` to detect a changed selection.
    pub fn ty(&self) -> u8 {
        self.ty
    }

    /// Resets to a fresh phase state for `ty` when it differs from the current one (an edit
    /// changed the layer's FM selection on an already-sounding voice): a mismatched `ty` would
    /// otherwise run the wrong stage function on the new table. A no-op, and never a phase
    /// discontinuity, when `ty` is unchanged.
    pub fn sync_type(&mut self, ty: u8) {
        if self.ty != ty {
            *self = Self::new(ty);
        }
    }

    fn push_block(&mut self, inp: &FmInputs, table: &FmTable) {
        debug_assert!(self.len + 4 <= RING_CAP, "ring overflow");
        let out = match self.ty {
            49 | 53 => fm_stage1(&mut self.state, inp, table),
            _ => fm_stage2(&mut self.state, inp, table),
        };
        for s in out {
            let idx = (self.head + self.len) % RING_CAP;
            self.ring[idx] = s;
            self.len += 1;
        }
    }

    fn pop_front(&mut self) -> [f32; 2] {
        let v = self.ring[self.head];
        self.head = (self.head + 1) % RING_CAP;
        self.len -= 1;
        v
    }

    /// One sample pair (L, R) at `host_rate` Hz, linearly interpolated from the native [`STAGE_RATE`]
    /// stream of `program`'s stage (`inp` carries this voice's note, see
    /// [`FmProgram::inputs_at`]). A `host_rate` that is not finite or under [`MIN_HOST_RATE`]
    /// (far below any real host rate) reads as [`STAGE_RATE`] (no resampling) rather than looping
    /// or panicking: below that floor `STAGE_RATE / host_rate` would not fit a bounded `f32` step.
    pub fn next_sample(&mut self, inp: &FmInputs, table: &FmTable, host_rate: f32) -> (f32, f32) {
        let rate = if host_rate.is_finite() && host_rate >= MIN_HOST_RATE {
            host_rate
        } else {
            STAGE_RATE as f32
        };
        while self.len < 2 {
            self.push_block(inp, table);
        }
        let a = self.ring[self.head];
        let b = self.ring[(self.head + 1) % RING_CAP];
        let out = (
            a[0] + (b[0] - a[0]) * self.frac,
            a[1] + (b[1] - a[1]) * self.frac,
        );
        self.frac += STAGE_RATE as f32 / rate;
        while self.frac >= 1.0 {
            self.frac -= 1.0;
            self.pop_front();
            if self.len < 2 {
                self.push_block(inp, table);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::voice::X_DEFAULT;
    use super::super::FmProgram;
    use super::*;

    fn program() -> FmProgram {
        FmProgram::select(1, 0, 8).expect("FM-H 8")
    }

    #[test]
    fn at_the_native_rate_the_stream_reproduces_the_stage_exactly() {
        let p = program();
        let inp = p.inputs_at(60.0, X_DEFAULT);
        let mut direct_state = FmState::default();
        let mut stream = FmVoiceStream::new(p.ty);
        for _ in 0..20 {
            for want in fm_stage1(&mut direct_state, &inp, &p.table) {
                let got = stream.next_sample(&inp, &p.table, STAGE_RATE as f32);
                assert_eq!((want[0], want[1]), got);
            }
        }
    }

    #[test]
    fn output_is_finite_at_common_host_rates() {
        let p = program();
        let inp = p.inputs_at(60.0, X_DEFAULT);
        for rate in [44_100.0f32, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
            let mut s = FmVoiceStream::new(p.ty);
            for _ in 0..2000 {
                let (l, r) = s.next_sample(&inp, &p.table, rate);
                assert!(l.is_finite() && r.is_finite(), "rate {rate}");
            }
        }
    }

    #[test]
    fn a_wide_span_of_host_rates_never_overflows_the_ring() {
        // 8 kHz is the engine's own floor (`SynthLayer::new` clamps the sample rate there); well
        // above F_SY is a safety margin, not a real host rate.
        let p = program();
        let inp = p.inputs_at(60.0, X_DEFAULT);
        for rate in [8_000.0f32, 11_025.0, 22_050.0, 384_000.0] {
            let mut s = FmVoiceStream::new(p.ty);
            for _ in 0..500 {
                s.next_sample(&inp, &p.table, rate);
                assert!(s.len <= RING_CAP, "rate {rate} len {}", s.len);
            }
        }
    }

    #[test]
    fn a_non_finite_or_non_positive_rate_falls_back_to_stage_rate_instead_of_panicking() {
        let p = program();
        let inp = p.inputs_at(60.0, X_DEFAULT);
        let mut s = FmVoiceStream::new(p.ty);
        for bad in [0.0f32, -48_000.0, f32::NAN, f32::INFINITY] {
            let (l, r) = s.next_sample(&inp, &p.table, bad);
            assert!(l.is_finite() && r.is_finite(), "{bad}");
        }
    }

    #[test]
    fn changing_the_note_between_calls_changes_the_audio_without_resetting_the_queue() {
        let p = program();
        let inp60 = p.inputs_at(60.0, X_DEFAULT);
        let inp72 = p.inputs_at(72.0, X_DEFAULT);
        let mut s = FmVoiceStream::new(p.ty);
        for _ in 0..8 {
            s.next_sample(&inp60, &p.table, 48_000.0);
        }
        // Two copies of the same (warmed-up) queue and cursor: one keeps the note, the other
        // bends it, so the difference below is only the pitch change, not continued warm-up.
        let mut same_note = s;
        let mut new_note = s;
        let held: Vec<(f32, f32)> = (0..8)
            .map(|_| same_note.next_sample(&inp60, &p.table, 48_000.0))
            .collect();
        let bent: Vec<(f32, f32)> = (0..8)
            .map(|_| new_note.next_sample(&inp72, &p.table, 48_000.0))
            .collect();
        assert_ne!(held, bent);
        assert!(bent.iter().all(|(l, r)| l.is_finite() && r.is_finite()));
    }

    #[test]
    fn sync_type_resets_only_on_a_changed_type() {
        let mut s = FmVoiceStream::new(49);
        let p = program();
        let inp = p.inputs_at(60.0, X_DEFAULT);
        s.next_sample(&inp, &p.table, 48_000.0);
        let before = s;
        s.sync_type(49);
        assert_eq!(s, before, "same type: no reset");
        s.sync_type(50);
        assert_eq!(s.ty(), 50);
        assert_eq!(s, FmVoiceStream::new(50), "changed type: fresh state");
    }

    #[test]
    fn a_pathologically_tiny_positive_rate_falls_back_to_stage_rate_instead_of_hanging() {
        // `STAGE_RATE / f32::MIN_POSITIVE` overflows to infinity; without the floor, `self.frac`
        // would never cross back under 1.0 and the drain loop in `next_sample` would never
        // terminate.
        let p = program();
        let inp = p.inputs_at(60.0, X_DEFAULT);
        let mut s = FmVoiceStream::new(p.ty);
        let (l, r) = s.next_sample(&inp, &p.table, f32::MIN_POSITIVE);
        assert!(l.is_finite() && r.is_finite());
    }

    #[test]
    fn stream_at_48khz_tracks_midi_60_fundamental_at_261_hz() {
        // `fm_stage1` emits 4 samples per pass at `2 * F_SY = 86,804.6875 Hz` (`p0 = f / F_SY`,
        // `inc = FIX(e * p0 * r, 31)` wraps mod 2^32). Stepping at `F_SY` plays an octave low
        // (130.8 Hz) instead of MIDI 60 (261.63 Hz).
        let p = FmProgram::select(1, 0, 2).expect("FM-H 2");
        let inp = p.inputs_at(60.0, 0.0); // pure carrier sine at MIDI 60
        let mut s = FmVoiceStream::new(p.ty);
        let rate = 48_000.0f32;
        let n = 4800; // 100 ms
        let samples: Vec<f32> = (0..n)
            .map(|_| s.next_sample(&inp, &p.table, rate).0)
            .collect();
        let crossings = samples
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count();
        let f_est = crossings as f32 * rate / n as f32;
        assert!(
            (f_est - 261.63).abs() < 15.0,
            "expected MIDI 60 fundamental near 261.63 Hz, got {f_est:.1} Hz"
        );
    }
}
