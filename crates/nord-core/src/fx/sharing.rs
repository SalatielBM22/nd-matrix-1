//! Settings sharing between layer FX chains: GROUP mode (Piano / Synth sections) and GLOBAL mode
//! (Delay, Compressor, Reverb). Manual p.48-49: entering a shared mode applies the focused layer's
//! settings to the other layers. Only user settings are copied; DSP state (delay lines, envelopes,
//! LFO phases) stays per chain, so no allocation happens here.

use super::*;

impl LayerFxChain {
    /// Copies the Compressor settings (`comp_*`) of `src`.
    pub fn copy_comp_settings_from(&mut self, src: &LayerFxChain) {
        self.comp_enabled = src.comp_enabled;
        self.comp_amount = src.comp_amount;
        self.comp_fast = src.comp_fast;
    }

    /// Copies the Delay settings (time, sync, filter, feedback effect, mix and morph) of `src`.
    pub fn copy_delay_settings_from(&mut self, src: &LayerFxChain) {
        self.delay_enabled = src.delay_enabled;
        self.delay_time_ms = src.delay_time_ms;
        self.delay_clock_sync = src.delay_clock_sync;
        self.delay_subdivision = src.delay_subdivision;
        self.delay_sync_beats = src.delay_sync_beats;
        self.delay_analog = src.delay_analog;
        self.delay_ping_pong = src.delay_ping_pong;
        self.delay_filter = src.delay_filter;
        self.delay_fx = src.delay_fx;
        self.delay_fx_variation = src.delay_fx_variation;
        self.delay_feedback = src.delay_feedback;
        self.delay_feedback_knob = src.delay_feedback_knob;
        self.delay_mix = src.delay_mix;
        self.delay_rate_raw = src.delay_rate_raw;
        self.morph.delay_mix = src.morph.delay_mix;
        self.morph.delay_feedback = src.morph.delay_feedback;
        self.morph.delay_rate = src.morph.delay_rate;
    }

    /// Copies the Reverb settings (model, colour, mix and morph) of `src`.
    pub fn copy_reverb_settings_from(&mut self, src: &LayerFxChain) {
        self.reverb_model = src.reverb_model;
        self.reverb_color = src.reverb_color;
        self.reverb_variation = src.reverb_variation;
        self.reverb_mix = src.reverb_mix;
        self.firmware_fx.reverb_mix = src.firmware_fx.reverb_mix;
        self.firmware_fx.reverb = src.firmware_fx.reverb;
        self.firmware_fx.reverb_sharc_bounds = src.firmware_fx.reverb_sharc_bounds;
        self.morph.reverb_amount = src.morph.reverb_amount;
    }

    /// Copies every user setting of `src` (GROUP mode). `bypass_reverb` and DSP state are kept.
    pub fn copy_all_settings_from(&mut self, src: &LayerFxChain) {
        self.mod1_type = src.mod1_type;
        self.mod1_rate_hz = src.mod1_rate_hz;
        self.mod1_amount = src.mod1_amount;
        self.mod1_variation = src.mod1_variation;
        self.mod1_ped = src.mod1_ped;
        self.mod1_ped_pos = src.mod1_ped_pos;
        self.mod1_sync_beats = src.mod1_sync_beats;
        self.mod1_program_beats = src.mod1_program_beats;
        self.mod2_type = src.mod2_type;
        self.mod2_rate_hz = src.mod2_rate_hz;
        self.mod2_amount = src.mod2_amount;
        self.mod2_variation = src.mod2_variation;
        self.mod1_type_raw = src.mod1_type_raw;
        self.mod1_rate_raw = src.mod1_rate_raw;
        self.mod1_rate_frac = src.mod1_rate_frac;
        self.mod2_type_raw = src.mod2_type_raw;
        self.mod2_rate_raw = src.mod2_rate_raw;
        self.amp_cabinet = src.amp_cabinet;
        self.amp_variation = src.amp_variation;
        self.amp_fw_coeffs = src.amp_fw_coeffs;
        self.eq_filter_res = src.eq_filter_res;
        self.drive_amount = src.drive_amount;
        self.eq_bass_db = src.eq_bass_db;
        self.eq_mid_db = src.eq_mid_db;
        self.eq_mid_freq_hz = src.eq_mid_freq_hz;
        self.eq_mid_freq_index = src.eq_mid_freq_index;
        self.eq_treble_db = src.eq_treble_db;
        self.copy_comp_settings_from(src);
        self.copy_delay_settings_from(src);
        self.copy_reverb_settings_from(src);
        self.firmware_fx = src.firmware_fx;
        self.morph = src.morph;
    }

    /// Drops the loaded program's raw Mod 2 words (`kFx2Type`, `kFx2RateClkDiv`) so the engine
    /// Mod 2 (`mod2_type`, `mod2_rate_hz`, `mod2_variation`) runs again. The firmware stage reads
    /// only the raw words, so an edit of type, rate or variation that left them in place would be
    /// ignored (D163: the firmware Mod 2 is the default). Call it from every user edit of those
    /// three controls; the amount is read live and needs no call.
    pub fn clear_mod2_firmware_words(&mut self) {
        self.mod2_type_raw = None;
        self.mod2_rate_raw = None;
    }

    /// Drops the loaded program's raw Mod 1 words (`kFx1Type`, `kFx1RateClkDiv`) so the engine
    /// Mod 1 (`mod1_type`, `mod1_rate_hz`, `mod1_variation`, `mod1_ped`) runs again. The firmware
    /// stage (`FirmwareFx::mod1`, the default since D173) reads only the raw words, so an edit of
    /// type, rate, variation or PED that left them in place was ignored: switching a loaded
    /// program to WAH or A-WAH kept playing its own Mod 1 (issue #929). Call it from every user
    /// edit of those controls; the amount and the pedal position are read live. Frees nothing
    /// (the parked stage is re-initialised in place by the next load).
    pub fn clear_mod1_firmware_words(&mut self) {
        self.mod1_type_raw = None;
        self.mod1_rate_raw = None;
        self.mod1_rate_frac = 0.0;
        self.mod1_program_beats = None;
        self.retire_fw_mod1();
    }

    /// Runs only the Reverb stage on a stereo frame (the shared GLOBAL reverb after the layer mix).
    #[inline]
    pub fn process_reverb_frame(&mut self, frame: [f32; 2]) -> [f32; 2] {
        // D329: behind the converter of a host that is not at 48 kHz, like `process_frame_with_bpm`.
        match self.canon.take() {
            None => self.process_reverb_native(frame),
            Some(mut c) => {
                let out = c.process_frame(frame, |f| self.process_reverb_native(f));
                self.canon = Some(c);
                out
            }
        }
    }

    fn process_reverb_native(&mut self, frame: [f32; 2]) -> [f32; 2] {
        self.process_reverb(frame[0], frame[1], 1.0 / self.sample_rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_all_settings_copies_the_mod1_firmware_words_too() {
        // GROUP mode (#929): a member must not keep its own raw Mod 1 words under the source's type.
        let mut src = LayerFxChain::new(48_000.0);
        src.mod1_type = Mod1Type::Wah;
        let mut dst = LayerFxChain::new(48_000.0);
        dst.mod1_type_raw = Some(2);
        dst.mod1_rate_raw = Some(50);
        dst.copy_all_settings_from(&src);
        assert_eq!((dst.mod1_type_raw, dst.mod1_rate_raw), (None, None));
        src.mod1_type_raw = Some(9);
        src.mod1_rate_raw = Some(7);
        dst.copy_all_settings_from(&src);
        assert_eq!((dst.mod1_type_raw, dst.mod1_rate_raw), (Some(9), Some(7)));
    }
    #[test]
    fn copy_all_settings_matches_source_and_keeps_bypass() {
        let mut src = LayerFxChain::new(48_000.0);
        src.mod1_type = Mod1Type::Wah;
        src.mod2_variation = true;
        src.mod2_type_raw = Some(5);
        src.mod2_rate_raw = Some(90);
        src.delay_sync_beats = Some(0.375);
        src.reverb_color = ReverbColor::Dark;
        src.comp_amount = 0.7;
        let mut dst = LayerFxChain::new(48_000.0);
        dst.bypass_reverb = true;
        dst.copy_all_settings_from(&src);
        assert_eq!(dst.mod1_type, Mod1Type::Wah);
        assert!(dst.mod2_variation);
        assert_eq!((dst.mod2_type_raw, dst.mod2_rate_raw), (Some(5), Some(90)));
        assert_eq!(dst.delay_sync_beats, Some(0.375));
        assert_eq!(dst.reverb_color, ReverbColor::Dark);
        assert_eq!(dst.comp_amount, 0.7);
        assert!(dst.bypass_reverb);
    }

    #[test]
    fn copy_delay_settings_carries_the_feedback_knob_above_the_loop_ceiling() {
        // GROUP / GLOBAL mode: `kDlyFbkAmt` 127 is 0.95 in the loop and 1.0 on the knob.
        let mut src = LayerFxChain::new(48_000.0);
        (src.delay_feedback, src.delay_feedback_knob) = (0.95, 1.0);
        let mut dst = LayerFxChain::new(48_000.0);
        dst.copy_delay_settings_from(&src);
        assert_eq!((dst.delay_feedback, dst.delay_feedback_knob), (0.95, 1.0));
    }

    #[test]
    fn the_shared_reverb_runs_the_signed_bounds_only_with_the_flag() {
        // GLOBAL Reverb: the shared chain takes its settings from `copy_reverb_settings_from`.
        let run = |signed| {
            let mut src = LayerFxChain::new(48_000.0);
            src.reverb_model = ReverbModel::Hall;
            src.reverb_mix = 1.0;
            src.firmware_fx.reverb_sharc_bounds = signed;
            let mut shared = LayerFxChain::new(48_000.0);
            shared.copy_reverb_settings_from(&src);
            (0..24_000)
                .map(|n| {
                    let x = if n == 0 { 1.0 } else { 0.0 };
                    shared.process_reverb_frame([x, x]).map(f32::to_bits)
                })
                .collect::<Vec<_>>()
        };
        assert_ne!(run(true), run(false));
    }

    #[test]
    fn reverb_frame_is_finite_and_has_a_tail() {
        let mut fx = LayerFxChain::new(48_000.0);
        let mut tail = 0.0f32;
        // the firmware routine (default since D410) echoes after about 100 ms
        for n in 0..16_384 {
            let x = if n == 0 { 1.0 } else { 0.0 };
            let [l, r] = fx.process_reverb_frame([x, x]);
            assert!(l.is_finite() && r.is_finite());
            if n > 8000 {
                tail += l.abs();
            }
        }
        assert!(tail > 0.0);
    }
}
