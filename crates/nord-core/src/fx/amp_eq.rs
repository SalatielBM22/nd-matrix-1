//! Amp / cabinet, drive, EQ and compressor stage of the per-layer FX chain.

use super::fw_coeffs::{amp_fw_case_for, amp_fw_sets};
use super::*;

impl LayerFxChain {
    /// Runs the firmware drive stage on `(l, r)` when `firmware_fx.amp` is on and the amp has one;
    /// returns whether it did (the caller then skips the engine drive and cabinet).
    fn process_fw_amp(&mut self, l: &mut f32, r: &mut f32) -> bool {
        let kind = fw_amp_types::type_for(self.amp_cabinet, self.amp_variation);
        let (Some(kind), true) = (kind, self.firmware_fx.amp) else {
            self.fw_amp = None;
            return false;
        };
        let drive_ui = fw_map::unit_to_ui(self.drive_amount);
        match &mut self.fw_amp {
            Some(st) if st.kind() == kind => st.set_drive(drive_ui),
            slot => *slot = fw_amp_stage::FwAmpStage::new(kind, drive_ui),
        }
        match &mut self.fw_amp {
            Some(st) => {
                [*l, *r] = match &mut self.fw_rate_match {
                    Some(rm) => rm.process_frame([*l, *r], |f| st.process_frame(f)),
                    None => st.process_frame([*l, *r]),
                };
                true
            }
            None => false,
        }
    }

    /// Runs the firmware LP24 / HP24 pair on `(l, r)` when `firmware_fx.lp24` is on and the amp is
    /// one of them; returns whether it did (the caller then skips the engine biquads).
    fn process_fw_lp24(&mut self, l: &mut f32, r: &mut f32) -> bool {
        let mode = match self.amp_cabinet {
            AmpCabinet::LpFilter => fw_lp24::Lp24Mode::Low,
            AmpCabinet::HpFilter => fw_lp24::Lp24Mode::High,
            _ => {
                self.fw_lp24 = None;
                return false;
            }
        };
        if !self.firmware_fx.lp24 {
            self.fw_lp24 = None;
            return false;
        }
        let freq = fw_eq::freq_index(self.eq_mid_freq_hz, self.eq_mid_freq_index);
        let mid = fw_lp24::mid_counts_of_res(self.eq_filter_res);
        match &mut self.fw_lp24 {
            Some(st) if st.mode() == mode => st.set(freq, mid, false),
            slot => *slot = Some(fw_lp24::FwLp24::new(mode, freq, mid)),
        }
        if let Some(st) = &mut self.fw_lp24 {
            // The routine has no rate word: its cutoff word is a per-frame coefficient, so the stage
            // must run once per DSP frame at `F` like the drive stage (D314, rate scale).
            [*l, *r] = match &mut self.fw_rate_match {
                Some(rm) => rm.process_frame([*l, *r], |f| st.process_frame(f)),
                None => st.process_frame([*l, *r]),
            };
        }
        true
    }

    /// Runs the firmware Amp EQ on `(l, r)` when `firmware_fx.eq` is on; returns whether it did.
    /// `LP24` / `HP24` use the Mid knob as resonance, so the mid band is neutral there.
    fn process_fw_eq(&mut self, l: &mut f32, r: &mut f32) -> bool {
        if !self.firmware_fx.eq {
            self.fw_eq = None;
            return false;
        }
        let mid_is_res = matches!(
            self.amp_cabinet,
            AmpCabinet::LpFilter | AmpCabinet::HpFilter
        );
        let bass = fw_eq::counts_of_db(self.eq_bass_db);
        let mid = if mid_is_res {
            0.0
        } else {
            fw_eq::counts_of_db(self.eq_mid_db)
        };
        let treble = fw_eq::counts_of_db(self.eq_treble_db);
        match &mut self.fw_eq {
            Some(st) => {
                let freq = st.freq_index_of_hz(self.eq_mid_freq_hz);
                st.set(bass, mid, treble, freq, false);
            }
            slot => {
                let freq = fw_eq::freq_index_of_hz(self.eq_mid_freq_hz);
                *slot = Some(fw_eq::FwEqStage::new(bass, mid, treble, freq));
            }
        }
        if let Some(st) = &mut self.fw_eq {
            [*l, *r] = st.process_frame([*l, *r]);
        }
        true
    }

    /// Firmware compressor stage (`FirmwareFx::compressor`) on one frame, built on first use.
    /// It runs even while `comp_enabled` is false (amount 0, unity) so the layer latency does not
    /// change.
    fn process_fw_compressor(&mut self, l: f32, r: f32) -> [f32; 2] {
        let amount = if self.comp_enabled {
            fw_map::unit_to_ui(self.comp_amount)
        } else {
            0.0
        };
        let row = self.firmware_fx.compressor_row;
        if self.fw_comp.is_none() {
            self.fw_comp_fast = false;
        }
        let stage = self.fw_comp.get_or_insert_with(|| {
            fw_stage::FwCompressorStage::new(if row {
                fw_params::compressor_for_amount_row(amount)
            } else {
                fw_params::compressor_for_amount(amount)
            })
        });
        if amount != self.fw_comp_amount {
            fw_params::set_compressor_amount(stage.compressor_mut(), amount, false);
        }
        self.fw_comp_amount = amount;
        let fast = self.firmware_fx.compressor_response && self.comp_fast;
        if fast != self.fw_comp_fast {
            fw_params::set_compressor_response(stage.compressor_mut(), fast);
            self.fw_comp_fast = fast;
        }
        stage.process_frame([l, r])
    }

    pub(super) fn process_amp_eq_comp(&mut self, mut l: f32, mut r: f32, inv_fs: f32) -> [f32; 2] {
        // Opt-in `compressor_first` (D214): the firmware gain computer runs ahead of the amp, so its
        // block-rate gain steps meet the amp / LP24 low-pass instead of the output.
        if self.firmware_fx.compressor && self.firmware_fx.compressor_first {
            [l, r] = self.process_fw_compressor(l, r);
        }

        // Opt-in firmware drive stage (`FirmwareFx::amp`): replaces the tube drive and the cabinet
        // voicing below for the amps whose type switch installs drive stage words.
        let fw_amp = self.process_fw_amp(&mut l, &mut r);

        // Soft-clipping tube drive
        let to_rotary_bypass =
            self.firmware_fx.to_rotary_no_drive && self.amp_cabinet == AmpCabinet::ToRotary;
        // Opt-in `clean_drive`: the firmware's own drive for these amp types runs after the EQ.
        let clean_drive = self.clean_drive_active();
        if !fw_amp && !to_rotary_bypass && !clean_drive && self.drive_amount > 0.001 {
            let drv = 1.0 + 4.0 * self.drive_amount.clamp(0.0, 1.0);
            l = (drv * l).tanh();
            r = (drv * r).tanh();
        }

        // Cabinet voicing: 2nd-order Butterworth HP + LP, a peaking mid band and a treble shelf.
        // Direction VERIFIED by the vendor manual (v1.6X p.51): Twin and JC boost the treble range
        // (especially non-variation); Twin variation = less treble boost and a different mid; JC variation
        // = reduced treble and a different mid; Small = Wurlitzer 200A internal speaker, variation = an even
        // smaller amp/speaker. ASSUMED: every Hz and dB value below (no firmware source; one-clip checks only,
        // see docs/research/hardware-audio-reference-fx.md).
        // Optional firmware path: the two cascaded biquad sets of the ARM Amp type switch replace the
        // RBJ voicing for the modes `fw_coeffs::amp_fw_case_for` maps (default off, output unchanged).
        let fw = if self.amp_fw_coeffs && !fw_amp {
            amp_fw_case_for(self.amp_cabinet, self.amp_variation).and_then(amp_fw_sets)
        } else {
            None
        };
        if let Some([s1, s2]) = fw {
            self.cab_hp.c = s1;
            self.cab_lp.c = s2;
            for (ch, sig) in [&mut l, &mut r].into_iter().enumerate() {
                let x = self.cab_hp.process(ch, *sig);
                *sig = self.cab_lp.process(ch, x);
            }
        }
        let cab = fw.is_none()
            && !fw_amp
            && matches!(
                self.amp_cabinet,
                AmpCabinet::Small | AmpCabinet::Jc | AmpCabinet::Twin
            );
        if cab {
            let key = (self.amp_cabinet, self.amp_variation);
            if self.cab_cache != Some(key) {
                let var = self.amp_variation;
                // (hp_hz, lp_hz, mid_hz, mid_db, shelf_hz, shelf_db)
                let (hp_hz, lp_hz, mid_hz, mid_db, shelf_hz, shelf_db) =
                    match (self.amp_cabinet, var) {
                        (AmpCabinet::Twin, false) => (65.0, 14_000.0, 650.0, -2.5, 3000.0, 6.0),
                        (AmpCabinet::Twin, true) => (65.0, 12_000.0, 900.0, 1.0, 3000.0, 2.0),
                        (AmpCabinet::Jc, false) => (70.0, 14_000.0, 2800.0, 2.5, 3000.0, 6.0),
                        (AmpCabinet::Jc, true) => (70.0, 9_000.0, 1800.0, 1.5, 3000.0, -3.0),
                        (_, false) => (140.0, 3400.0, 900.0, 3.2, 3000.0, 0.0),
                        (_, true) => (220.0, 2600.0, 1100.0, 2.0, 3000.0, 0.0),
                    };
                let fs = self.sample_rate;
                self.cab_hp
                    .set(BiquadKind::HighPass, hp_hz, fs, EQ_SHELF_Q, 0.0);
                self.cab_lp
                    .set(BiquadKind::LowPass, lp_hz, fs, EQ_SHELF_Q, 0.0);
                self.cab_mid.set(BiquadKind::Peak, mid_hz, fs, 1.0, mid_db);
                self.cab_shelf
                    .set(BiquadKind::HighShelf, shelf_hz, fs, EQ_SHELF_Q, shelf_db);
                self.cab_cache = Some(key);
            }
            for (ch, sig) in [&mut l, &mut r].into_iter().enumerate() {
                let x = self.cab_hp.process(ch, *sig);
                let x = self.cab_lp.process(ch, x);
                let x = self.cab_mid.process(ch, x);
                *sig = self.cab_shelf.process(ch, x);
            }
        } else {
            self.cab_cache = None;
        }

        // `LP24` / `HP24`: 24 dB/oct (2 cascaded 2nd-order sections), cutoff = EQ Mid Freq knob,
        // resonance = Mid knob. VERIFIED: names `LP24`/`HP24` (0x2cc6cc). ASSUMED: Butterworth-4 section Q
        // (0.5412 / 1.3066) with resonance scaling the second section's Q; real topology unknown.
        if self.process_fw_lp24(&mut l, &mut r) {
            // handled by the firmware pair (opt-in `FirmwareFx::lp24`)
        } else if matches!(
            self.amp_cabinet,
            AmpCabinet::LpFilter | AmpCabinet::HpFilter
        ) {
            let mode = if self.amp_cabinet == AmpCabinet::LpFilter {
                0.0
            } else {
                1.0
            };
            let now = [mode, self.eq_mid_freq_hz, self.eq_filter_res];
            if now != self.flt_cache {
                let kind = if mode == 0.0 {
                    BiquadKind::LowPass
                } else {
                    BiquadKind::HighPass
                };
                let res = (self.eq_filter_res / 10.0).clamp(0.0, 1.0);
                let q2 = (1.3066 * (1.0 + 2.0 * res)).min(10.0);
                self.flt_a
                    .set(kind, self.eq_mid_freq_hz, self.sample_rate, 0.5412, 0.0);
                self.flt_b
                    .set(kind, self.eq_mid_freq_hz, self.sample_rate, q2, 0.0);
                self.flt_cache = now;
            }
            for (ch, sig) in [&mut l, &mut r].into_iter().enumerate() {
                let x = self.flt_a.process(ch, *sig);
                *sig = self.flt_b.process(ch, x);
            }
        }

        // Opt-in firmware Amp EQ (`FirmwareFx::eq`): the tone stack `0x1243F4` with the ARM words
        // replaces the three biquads below (latency 2 frames).
        if self.process_fw_eq(&mut l, &mut r) {
            // handled
        } else {
            // 3-band EQ: bass low shelf, sweepable mid peak (200 Hz .. 8 kHz), treble high shelf.
            // True 2nd-order biquads per channel (stereo image preserved); redesigned only on change.
            let eq_now = [
                self.eq_bass_db,
                self.eq_mid_db,
                self.eq_mid_freq_hz,
                self.eq_treble_db,
            ];
            if eq_now != self.eq_cache {
                let fs = self.sample_rate;
                let mid_fc = self.eq_mid_freq_hz.clamp(200.0, 8000.0);
                self.eq_bass.set(
                    BiquadKind::LowShelf,
                    EQ_BASS_HZ,
                    fs,
                    EQ_SHELF_Q,
                    self.eq_bass_db.clamp(-15.0, 15.0),
                );
                self.eq_mid.set(
                    BiquadKind::Peak,
                    mid_fc,
                    fs,
                    firmware_q(EQ_MID_Q_IDX),
                    self.eq_mid_db.clamp(-15.0, 15.0),
                );
                self.eq_treble.set(
                    BiquadKind::HighShelf,
                    EQ_TREBLE_HZ,
                    fs,
                    EQ_SHELF_Q,
                    self.eq_treble_db.clamp(-15.0, 15.0),
                );
                self.eq_cache = eq_now;
            }
            if self.eq_bass_db.abs() > 0.1 {
                l = self.eq_bass.process(0, l);
                r = self.eq_bass.process(1, r);
            }
            let mid_is_res = matches!(
                self.amp_cabinet,
                AmpCabinet::LpFilter | AmpCabinet::HpFilter
            );
            if !mid_is_res && self.eq_mid_db.abs() > 0.1 {
                l = self.eq_mid.process(0, l);
                r = self.eq_mid.process(1, r);
            }
            if self.eq_treble_db.abs() > 0.1 {
                l = self.eq_treble.process(0, l);
                r = self.eq_treble.process(1, r);
            }
        }

        if clean_drive {
            [l, r] = self.process_clean_drive([l, r]);
        } else {
            self.fw_clean_drive = None;
        }

        // Opt-in firmware gain computer with the `kCmpAmt` words (latency 4 frames); with
        // `compressor_first` it already ran above.
        if self.firmware_fx.compressor {
            return if self.firmware_fx.compressor_first {
                [l, r]
            } else {
                self.process_fw_compressor(l, r)
            };
        }
        self.fw_comp = None;

        // Per-layer compressor (`comp_enabled`, `comp_fast` 1.5 ms vs 12 ms attack)
        if self.comp_enabled && self.comp_amount > 0.001 {
            let peak = l.abs().max(r.abs());
            let atk_tau = if self.comp_fast { 0.0015 } else { 0.012 };
            let rel_tau = 0.085;
            let coeff = if peak > self.comp_env {
                (inv_fs / atk_tau).min(1.0)
            } else {
                (inv_fs / rel_tau).min(1.0)
            };
            self.comp_env += coeff * (peak - self.comp_env);
            let amt = self.comp_amount.clamp(0.0, 1.0);
            let gain = if self.comp_env > 0.35 {
                1.0 / (1.0 + amt * 2.5 * (self.comp_env - 0.35))
            } else {
                1.0 + 0.12 * amt
            };
            l *= gain;
            r *= gain;
        }

        [l, r]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amp_eq_stage_is_finite_for_a_loud_input() {
        let mut fx = LayerFxChain::new(48_000.0);
        fx.drive_amount = 1.0;
        for n in 0..512 {
            let x = (n as f32 * 0.05).sin();
            let [l, r] = fx.process_amp_eq_comp(x, -x, 1.0 / 48_000.0);
            assert!(l.is_finite() && r.is_finite());
        }
    }

    /// RMS of the amp stage for a fixed 1 kHz sine at 0.3 on a `To Rotary` chain at drive 0.5.
    fn to_rotary_rms(bypass: bool, cab: AmpCabinet, drive: f32) -> f32 {
        let mut fx = LayerFxChain::new(48_000.0);
        fx.amp_cabinet = cab;
        fx.drive_amount = drive;
        fx.firmware_fx.to_rotary_no_drive = bypass;
        let mut e = 0.0_f32;
        for n in 0..9600 {
            let x = 0.3 * (std::f32::consts::TAU * 1000.0 * n as f32 / 48_000.0).sin();
            let [l, _] = fx.process_amp_eq_comp(x, x, 1.0 / 48_000.0);
            if n >= 4800 {
                e += l * l;
            }
        }
        (e / 4800.0).sqrt()
    }

    #[test]
    fn to_rotary_bypass_skips_the_engine_drive_only_on_type_7() {
        let on = to_rotary_rms(true, AmpCabinet::ToRotary, 0.5);
        let off = to_rotary_rms(false, AmpCabinet::ToRotary, 0.5);
        let drive0 = to_rotary_rms(false, AmpCabinet::ToRotary, 0.0);
        // the bypass keeps the dry signal: not silent, and equal to the drive 0 chain
        assert!(on > 0.05, "bypass lost the signal: {on}");
        assert!(
            (on - drive0).abs() < 1e-6,
            "bypass {on} vs drive 0 {drive0}"
        );
        // default keeps the tanh drive (louder, saturated)
        assert!(off > on * 1.5, "default {off} bypass {on}");
        // the flag leaves every other amp alone
        assert_eq!(
            to_rotary_rms(true, AmpCabinet::Twin, 0.5),
            to_rotary_rms(false, AmpCabinet::Twin, 0.5)
        );
    }

    #[test]
    fn firmware_amp_sets_are_opt_in_and_only_voice_small_speaker() {
        use crate::fx::support::{cab_chain, tone_gain_db};
        let mut rbj = cab_chain(AmpCabinet::Small, false);
        let mut fw = cab_chain(AmpCabinet::Small, false);
        fw.amp_fw_coeffs = true;
        let (a, b) = (
            tone_gain_db(&mut rbj, 1000.0),
            tone_gain_db(&mut fw, 1000.0),
        );
        assert!(
            (a - b).abs() > 0.2,
            "firmware set must differ from RBJ: {a} vs {b}"
        );
        // case 5: high pass then low pass, band limited (see fw_coeffs tests for the exact shape)
        let lo = tone_gain_db(&mut fw, 60.0);
        let hi = tone_gain_db(&mut fw, 18_000.0);
        assert!(lo < b - 15.0 && hi < b - 25.0, "lo {lo} mid {b} hi {hi}");
        // unmapped modes ignore the flag
        let mut twin = cab_chain(AmpCabinet::Twin, false);
        let mut twin_fw = cab_chain(AmpCabinet::Twin, false);
        twin_fw.amp_fw_coeffs = true;
        assert_eq!(
            tone_gain_db(&mut twin, 3000.0),
            tone_gain_db(&mut twin_fw, 3000.0)
        );
    }
}
