//! Per-wheel weights of the B3 path (`ToneWheelSource::B3Wheels`): `A[wheel] * W(key, footage)`
//! summed over held keys and drawbars, ramped, and the dry sum of the processor `0x121E2B`.
//!
//! Spec: `docs/specs/organ-engine.md` section 3.1.6. The processor forms
//! `s = sum over ring notes n of W[n] * ring[n]` with `ring[n] = A[n] * wheel table(phase_n)`
//! and adds `s * DM(0xB44C0)` to the stream (`docs/research/b3-generator.md` section 4). The
//! tables `A` and `W` are the captured key-down values ([`super::b3_keys`]); neither depends on
//! velocity, so held keys have no velocity gain on this path. Real-time safe: fixed arrays.

use super::b3_key_taper::B3KeyTaper;
use super::b3_keys::{
    fold_wheel, footage_column, key_footage_weights, upper_footage_ratio, WHEEL_GAIN,
};
use super::b3_perc_weights::B3PercWeights;
use super::b3_wheel_law::B3WheelLaw;
use super::drawbar::{drawbar_gain_law, DrawbarLaw, DRAWBAR_OFFSETS};
use super::types::NUM_TONEWHEELS;
use super::{OrganLayer, OrganModel, ToneWheelSource};
use crate::engine::TonewheelMode;
use std::sync::Arc;

/// Dry gain of the B3 processor, `DM(0xB44C0)`.
///
/// VERIFIED: 1.0 = the value the ARM boot writes (PNO core 1, three times, int sender
/// `0xC001FF18`; `tools/arm_bulk_tables.py capture`, then the rows of `0xb44c0` in
/// `boot_log.jsonl`; `docs/research/arm-boot-state.md` section 2). The other writer is the
/// percussion setting: 0.7 on, 1.0 off (`b3_perc_fw.rs`), which the engine applies as the dry dip.
/// The oracle output at 1.0 equals `A * W * wheel` times the processor tail's frequency response
/// `G(f)` (`b3_tail.rs`, applied in the wheel tables), so the tail table is only valid for this
/// value.
pub const DRY_GAIN: f32 = 1.0;

/// ASSUMED: weights ramp to their targets in 2 ms (the firmware weight writes are instantaneous;
/// the ramp only avoids a click, as in the Vox source).
const RAMP_SECONDS: f32 = 0.002;

/// Weight state of one B3 layer.
#[derive(Debug, Clone)]
pub(super) struct B3Weights {
    target: [f32; NUM_TONEWHEELS],
    current: [f32; NUM_TONEWHEELS],
    delta: [f32; NUM_TONEWHEELS],
    remaining: u32,
    ramp_samples: u32,
    seen_drawbars: [u8; 9],
    seen_octave: i8,
    seen_law: DrawbarLaw,
    dirty: bool,
    /// Firmware wheel law (`b3_wheel_law.rs`, needs an OS update file) and the Sound-menu options it follows.
    wheel_law: Option<Arc<B3WheelLaw>>,
    wheel_options: (TonewheelMode, bool),
    /// Firmware key taper (`b3_key_taper.rs`), on by default with an OS update file (D1158).
    key_taper: Option<Arc<B3KeyTaper>>,
    /// Opt-in firmware percussion key weights (`b3_perc_weights.rs`).
    perc_weights: Option<Arc<B3PercWeights>>,
}

impl B3Weights {
    /// Silent state for engine rate `fs`.
    pub(super) fn new(fs: f32) -> Self {
        Self {
            target: [0.0; NUM_TONEWHEELS],
            current: [0.0; NUM_TONEWHEELS],
            delta: [0.0; NUM_TONEWHEELS],
            remaining: 0,
            ramp_samples: Self::ramp_for(fs),
            seen_drawbars: [0; 9],
            seen_octave: 0,
            seen_law: DrawbarLaw::Firmware,
            dirty: false,
            wheel_law: None,
            wheel_options: (TonewheelMode::Vintage1, false),
            key_taper: None,
            perc_weights: None,
        }
    }

    pub(super) fn set_taper(&mut self, taper: Option<Arc<B3KeyTaper>>) {
        // Removing a table that was never installed must not wake an idle bank.
        self.dirty |= self.key_taper.is_some() || taper.is_some();
        self.key_taper = taper;
    }

    pub(super) fn taper(&self) -> Option<Arc<B3KeyTaper>> {
        self.key_taper.clone()
    }

    /// No `dirty`: the table only scales the percussion partial, which is summed per sample.
    pub(super) fn set_perc_weights(&mut self, table: Option<Arc<B3PercWeights>>) {
        self.perc_weights = table;
    }

    pub(super) fn perc_weights(&self) -> Option<&Arc<B3PercWeights>> {
        self.perc_weights.as_ref()
    }

    pub(super) fn set_law(&mut self, law: Option<Arc<B3WheelLaw>>) {
        // Removing a law that was never installed must not wake an idle bank.
        self.dirty |= self.wheel_law.is_some() || law.is_some();
        self.wheel_law = law;
    }

    pub(super) fn law(&self) -> Option<Arc<B3WheelLaw>> {
        self.wheel_law.clone()
    }

    pub(super) fn has_law(&self) -> bool {
        self.wheel_law.is_some()
    }

    fn set_law_options(&mut self, mode: TonewheelMode, high: bool) {
        if self.wheel_law.is_some() && self.wheel_options != (mode, high) {
            self.wheel_options = (mode, high);
            self.dirty = true;
        }
    }

    fn ramp_for(fs: f32) -> u32 {
        (RAMP_SECONDS * fs.max(8000.0)).round().max(1.0) as u32
    }

    /// A key went down or up.
    pub(super) fn mark(&mut self) {
        self.dirty = true;
    }

    /// `true` while a wheel weight is still moving.
    pub(super) fn active(&self) -> bool {
        self.dirty || self.remaining > 0
    }

    /// Targets `A * W` of every wheel for the held keys, drawbars and octave shift. `gains` is
    /// the per-key layer gain of `note_on_with_gain` (the split crossfade, 1.0 outside it); there
    /// is no velocity on this path.
    #[cfg(test)]
    pub(super) fn targets(
        held: &[bool; 128],
        gains: &[f32; 128],
        drawbars: &[u8; 9],
        octave_shift: i32,
        law: DrawbarLaw,
    ) -> [f32; NUM_TONEWHEELS] {
        Self::targets_with(None, held, gains, drawbars, octave_shift, law)
    }

    /// [`Self::targets`] with the firmware key taper in place of the captured rows.
    fn targets_with(
        taper: Option<&B3KeyTaper>,
        held: &[bool; 128],
        gains: &[f32; 128],
        drawbars: &[u8; 9],
        octave_shift: i32,
        law: DrawbarLaw,
    ) -> [f32; NUM_TONEWHEELS] {
        let mut t = [0.0f32; NUM_TONEWHEELS];
        for (note, _) in held.iter().enumerate().filter(|(_, &h)| h) {
            let key = note as i32 + octave_shift;
            let w = key_footage_weights(key);
            let key_gain = gains[note];
            for (j, (&level, &off)) in drawbars.iter().zip(DRAWBAR_OFFSETS.iter()).enumerate() {
                if level == 0 {
                    continue;
                }
                let wheel = fold_wheel(key - 24 + off);
                // the default product keeps its order: a regroup would move the last bit
                let weighted = match taper {
                    Some(table) => key_gain * WHEEL_GAIN[wheel - 12] * table.weight(key, j),
                    None => {
                        key_gain
                            * WHEEL_GAIN[wheel - 12]
                            * w[footage_column(j)]
                            * upper_footage_ratio(j)
                    }
                };
                t[wheel] += weighted * drawbar_gain_law(level, law);
            }
        }
        t
    }

    /// Advances the ramp by one sample (retargeting first if keys, drawbars, octave or law
    /// changed) and returns the current weights.
    pub(super) fn step(
        &mut self,
        held: &[bool; 128],
        gains: &[f32; 128],
        drawbars: &[u8; 9],
        octave_shift: i32,
        law: DrawbarLaw,
    ) -> &[f32; NUM_TONEWHEELS] {
        let octave = octave_shift as i8;
        if self.dirty
            || *drawbars != self.seen_drawbars
            || octave != self.seen_octave
            || law != self.seen_law
        {
            self.dirty = false;
            self.seen_drawbars = *drawbars;
            self.seen_octave = octave;
            self.seen_law = law;
            let taper = self.key_taper.as_deref();
            self.target = Self::targets_with(taper, held, gains, drawbars, octave_shift, law);
            if let Some(l) = &self.wheel_law {
                let (mode, high) = self.wheel_options;
                l.apply(&mut self.target, mode, high);
            }
            let n = self.ramp_samples as f32;
            for ((d, &t), &c) in self.delta.iter_mut().zip(&self.target).zip(&self.current) {
                *d = (t - c) / n;
            }
            self.remaining = self.ramp_samples;
        }
        if self.remaining > 0 {
            self.remaining -= 1;
            if self.remaining == 0 {
                self.current = self.target;
            } else {
                for (c, &d) in self.current.iter_mut().zip(&self.delta) {
                    *c += d;
                }
            }
        }
        &self.current
    }

    /// Recomputes the ramp length for a new engine rate.
    pub(super) fn set_rate(&mut self, fs: f32) {
        self.ramp_samples = Self::ramp_for(fs);
    }
}

impl OrganLayer {
    /// `true` when the B3 per-key weight path is the tone source in force (`B3Wheels` on the B3
    /// model, not B3 Bass mode, which is a different processor).
    pub(super) fn b3_weights_active(&self) -> bool {
        self.model == OrganModel::B3
            && !self.b3_bass_mode
            && self.effective_tone_source() == ToneWheelSource::B3Wheels
    }

    /// Dry sum of the B3 weight path over the wheel bus `bus`, including the percussion partial
    /// (4' or 2 2/3' of the held keys with the `A * W(4')` weight, level relative to a full 4'
    /// drawbar as in the legacy percussion gains, ASSUMED). `--b3-percussion-weights on` takes the
    /// processor's partial instead, outside the dry dip (`b3_perc_response.rs`).
    pub(super) fn sum_b3_weights(&mut self, bus: &[f32; NUM_TONEWHEELS]) -> f32 {
        let shift = i32::from(self.octave_shift.clamp(-2, 2)) * 12;
        self.b3_weights.set_rate(self.sample_rate);
        self.b3_weights
            .set_law_options(self.globals.tonewheel_mode, self.globals.click_high);
        let drawbars = *self.active_drawbars();
        let w = *self.b3_weights.step(
            &self.held_notes,
            &self.note_gains,
            &drawbars,
            shift,
            self.drawbar_law,
        );
        let mut sum: f32 = w.iter().zip(bus.iter()).map(|(w, x)| w * x).sum();
        if self.b3_weights.perc_weights().is_none() && self.percussion_env > 1e-4 {
            let off = if self.percussion_third_harmonic {
                19
            } else {
                12
            };
            let gain = self.percussion_level() / 0.08;
            for (note, _) in self.held_notes.iter().enumerate().filter(|(_, &h)| h) {
                let key = note as i32 + shift;
                let wheel = fold_wheel(key - 24 + off);
                let a = WHEEL_GAIN[wheel - 12] * key_footage_weights(key)[3];
                sum += self.note_gains[note] * self.perc_env_for(note) * gain * a * bus[wheel];
            }
        }
        let dip = self.percussion_dip();
        let out = DRY_GAIN * self.level_law().bus_gain() * dip * sum;
        match self.b3_weights.perc_weights() {
            Some(table) if self.percussion_env > 1e-4 => {
                let partial = self.sum_b3_perc_partial(table, shift, bus);
                out + DRY_GAIN * self.level_law().bus_gain() * partial
            }
            _ => out,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D888: [u8; 9] = [8, 8, 8, 0, 0, 0, 0, 0, 0];
    const ONES: [f32; 128] = [1.0; 128];

    fn held(notes: &[usize]) -> [bool; 128] {
        let mut h = [false; 128];
        for &n in notes {
            h[n] = true;
        }
        h
    }

    #[test]
    fn clearing_an_absent_wheel_law_leaves_a_new_bank_idle() {
        let mut w = B3Weights::new(48_000.0);
        let before = w.dirty;
        w.set_law(None);
        assert_eq!(w.dirty, before);
    }

    #[test]
    fn single_key_weights_are_a_times_w_on_the_footage_wheels() {
        // key 60, 16' 5 1/3' 8': wheels 24 (16'), 43, 36 with the captured A and W (VERIFIED rows)
        let t = B3Weights::targets(&held(&[60]), &ONES, &D888, 0, DrawbarLaw::Firmware);
        let want = |wheel: usize, w: f32| WHEEL_GAIN[wheel - 12] * w;
        assert!((t[24] - want(24, 0.031733)).abs() < 1e-7);
        assert!((t[43] - want(43, 0.036577)).abs() < 1e-7);
        assert!((t[36] - want(36, 0.032944)).abs() < 1e-7);
        assert_eq!(t.iter().filter(|&&x| x != 0.0).count(), 3);
        // the 8' amplitude of C4: 0.294 * 0.032944 = 0.0097
        assert!((t[36] - 0.009_685).abs() < 2e-5, "{}", t[36]);
    }

    #[test]
    fn chords_add_on_shared_wheels_and_drawbar_levels_scale_by_the_curve() {
        // C4 5 1/3' (note 67) and G4 8' (note 67) share wheel 43
        let one = B3Weights::targets(&held(&[60]), &ONES, &D888, 0, DrawbarLaw::Firmware);
        let two = B3Weights::targets(&held(&[60, 67]), &ONES, &D888, 0, DrawbarLaw::Firmware);
        let g = B3Weights::targets(&held(&[67]), &ONES, &D888, 0, DrawbarLaw::Firmware);
        assert!((two[43] - one[43] - g[43]).abs() < 1e-7);
        // drawbar 4 of the 8' bar: curve 22 / 127
        let half = B3Weights::targets(
            &held(&[60]),
            &ONES,
            &[0, 0, 4, 0, 0, 0, 0, 0, 0],
            0,
            DrawbarLaw::Firmware,
        );
        let full = B3Weights::targets(
            &held(&[60]),
            &ONES,
            &[0, 0, 8, 0, 0, 0, 0, 0, 0],
            0,
            DrawbarLaw::Firmware,
        );
        assert!((half[36] / full[36] - 22.0 / 127.0).abs() < 1e-5);
    }

    #[test]
    fn keyboard_ends_fold_footages_onto_wheels_12_to_88() {
        let t = B3Weights::targets(&held(&[24]), &ONES, &[8; 9], 0, DrawbarLaw::Firmware);
        assert!(t[..12].iter().all(|&x| x == 0.0));
        assert!(t[89..].iter().all(|&x| x == 0.0));
        assert!(t[12] > 0.0);
    }

    #[test]
    fn ramp_reaches_the_target_in_two_milliseconds_and_releases_to_zero() {
        let fs = 48_000.0;
        let mut b = B3Weights::new(fs);
        let mut h = held(&[60]);
        b.mark();
        let first = b.step(&h, &ONES, &D888, 0, DrawbarLaw::Firmware)[36];
        let tgt = B3Weights::targets(&h, &ONES, &D888, 0, DrawbarLaw::Firmware)[36];
        assert!(first > 0.0 && first < tgt / 50.0);
        for _ in 0..200 {
            b.step(&h, &ONES, &D888, 0, DrawbarLaw::Firmware);
        }
        assert_eq!(b.current[36], tgt);
        assert!(!b.active());
        h[60] = false;
        b.mark();
        for _ in 0..200 {
            b.step(&h, &ONES, &D888, 0, DrawbarLaw::Firmware);
        }
        assert_eq!(b.current, [0.0; NUM_TONEWHEELS]);
        assert!(!b.active());
    }

    /// D225: the split crossfade gain of `note_on_with_gain` scales the key's weights and its
    /// percussion partial (the B3Wheels default must not play fading notes at full level).
    #[test]
    fn the_key_gain_scales_the_weights_and_is_not_a_velocity() {
        let mut g = ONES;
        g[60] = 0.25;
        let full = B3Weights::targets(&held(&[60]), &ONES, &D888, 0, DrawbarLaw::Firmware);
        let fade = B3Weights::targets(&held(&[60]), &g, &D888, 0, DrawbarLaw::Firmware);
        for w in [24, 36, 43] {
            assert!((fade[w] - 0.25 * full[w]).abs() < 1e-9, "wheel {w}");
        }
        let mut o = crate::organ::OrganLayer::new(48_000.0);
        o.drawbars = [0, 0, 8, 0, 0, 0, 0, 0, 0];
        o.percussion_enabled = false;
        o.rotary_enabled = false;
        o.key_click_enabled = false;
        let level = |gain: f32| {
            let mut o = o.clone();
            o.note_on_with_gain(60, gain);
            let mut e = 0.0f32;
            for _ in 0..9600 {
                let [l, _] = o.render_frame();
                e += l * l;
            }
            e
        };
        let ratio = (level(0.25) / level(1.0)).sqrt();
        assert!((ratio - 0.25).abs() < 0.02, "amplitude ratio {ratio}");
    }
}
