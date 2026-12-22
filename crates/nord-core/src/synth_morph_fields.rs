//! The engine field behind each slot of `SynthMorphSet`: read, write and inverse.

use super::{active, lfo_norm_to_hz, SynthMorphSet, ARP_RANGE_SLOT};
use crate::morph::MorphControllers;
use crate::synth::{ArpMode, SynthLayer};

impl SynthMorphSet {
    /// The Range slot (last, outside the write-back loop): its base is the panel value and the
    /// result goes to `arp_range_morphed`, so neither a live edit nor a saved program sees it.
    pub(super) fn apply_arp_range(&mut self, ctrl: &MorphControllers, synth: &mut SynthLayer) {
        synth.arp_range_morphed = None;
        let on = synth.arp_range_law && synth.arp_mode != ArpMode::Gate;
        if on && active(&self.arp_range) {
            self.arp_range.base = field(synth, ARP_RANGE_SLOT);
            let norm = self.arp_range.evaluate(ctrl);
            write_field(synth, ARP_RANGE_SLOT, norm, self.pulse_base);
        }
    }
}

/// Engine field a slot drives, read back to spot live edits. Osc Ctrl is read through the
/// supersaw detune; an edit of only the FM amount or the pulse width is not seen.
pub(super) fn field(synth: &SynthLayer, k: usize) -> f32 {
    match k {
        0 => synth.supersaw_detune,
        1 => synth.resonance,
        2 => synth.lfo_rate_hz,
        3 => synth.lfo_amount,
        4 => synth.filter_env_amount,
        5 => synth.osc_env_amount,
        // The panel value: the morph never writes it (`SynthLayer::arp_range_morphed`).
        _ => synth.panel_range_raw() / 127.0,
    }
}

/// Writes knob position `norm` (`0..=1`) of slot `k` into the engine fields.
pub(super) fn write_field(synth: &mut SynthLayer, k: usize, norm: f32, pulse_base: f32) {
    match k {
        0 => crate::synth_params::set_osc_ctrl(synth, norm, pulse_base),
        // VERIFIED: position law `128 knob / 127` (`synth::fw_filter_law`, idle-harness knob).
        // ASSUMED: the stored 7-bit field equals that knob (the decode of
        // `cbin/synth_preset.rs`) and a morphed resonance adds in knob units like the base; no
        // recalled program or morphed DSP word was captured.
        1 => synth.resonance = norm,
        2 => synth.lfo_rate_hz = lfo_norm_to_hz(norm),
        3 => synth.lfo_amount = norm,
        4 => synth.filter_env_amount = norm,
        // VERIFIED: setter word = `steps / 60` (`synth-knob-laws.md`), `steps = 120 norm - 60`.
        5 => synth.osc_env_amount = norm * 2.0 - 1.0,
        // VERIFIED (ARM run, `morph-census.md` s6): a fraction of a step rounds half up.
        _ => synth.arp_range_morphed = Some((norm.clamp(0.0, 1.0) * 127.0).round() as u8),
    }
}

/// Knob position of an engine field value (inverse of [`write_field`]).
pub(super) fn field_to_norm(k: usize, value: f32) -> f32 {
    match k {
        0 | 3 | 4 | 6 => value.clamp(0.0, 1.0),
        5 => ((value.clamp(-1.0, 1.0) + 1.0) * 0.5).clamp(0.0, 1.0),
        1 => value.clamp(0.0, 1.0),
        _ => {
            // LFO rate: bisection on the monotonic table interpolation.
            let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
            for _ in 0..24 {
                let mid = 0.5 * (lo + hi);
                if lfo_norm_to_hz(mid) < value {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            0.5 * (lo + hi)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_slot_reads_back_as_its_norm() {
        let mut synth = SynthLayer::new(48_000.0);
        for k in [1, 3, 4] {
            let norm = 64.0 / 127.0;
            write_field(&mut synth, k, norm, 0.5);
            assert!(
                (field_to_norm(k, field(&synth, k)) - norm).abs() < 1e-6,
                "slot {k}"
            );
        }
    }

    #[test]
    fn a_written_range_leaves_the_panel_alone() {
        let mut synth = SynthLayer::new(48_000.0);
        write_field(&mut synth, 6, 64.0 / 127.0, 0.5);
        assert_eq!(synth.arp_range_morphed, Some(64));
        assert_eq!(field(&synth, 6), 0.0);
    }
}
