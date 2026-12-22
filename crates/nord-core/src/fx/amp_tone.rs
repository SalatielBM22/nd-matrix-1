//! The firmware Amp EQ and layer compressor of the per-layer FX chain, and the opt-in that runs
//! them at the DSP frame rate (`FirmwareFx::eq_comp_rate`).
//!
//! Both routines run once per DSP frame on the chip (`F = 43,402.34 Hz`,
//! `docs/research/dsp-frame-rate.md`, VERIFIED) and their words carry no sample rate. Once per
//! 48 kHz host frame the tone stack's response sits `fs / F = 1.106` times higher in Hz and the
//! gain computer's attack and release run as much faster. With `eq_comp_rate` the two stages run
//! behind a [`RateMatch`] of their own, as the amp (D180) and reverb (D410) stages do.

use super::*;

impl LayerFxChain {
    /// Builds or updates the firmware Amp EQ for this frame; `false` when `firmware_fx.eq` is off.
    /// `LP24` / `HP24` use the Mid knob as resonance, so the mid band is neutral there.
    pub(super) fn prepare_fw_eq(&mut self) -> bool {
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
        let wanted = if self.firmware_fx.eq_unit_calls {
            self.mod1_unit_frames
        } else {
            self.eq_frames
        };
        // there are two routines: anything but 4 is the 2-frame one, as in `Stack::new`
        let frames = if wanted == 4 { 4 } else { 2 };
        let laws = self.firmware_fx.eq_word_laws;
        match &mut self.fw_eq {
            Some(st) if st.frames() == frames && st.laws() == laws => {
                let freq = st.freq_index_of_hz(self.eq_mid_freq_hz);
                st.set(bass, mid, treble, freq, false);
            }
            slot => {
                let freq = fw_eq::freq_index_of_hz(self.eq_mid_freq_hz);
                *slot = Some(fw_eq::FwEqStage::with_words(
                    laws, frames, bass, mid, treble, freq,
                ));
            }
        }
        true
    }

    /// Builds or updates the firmware compressor for this frame (`FirmwareFx::compressor`). The
    /// stage exists even while `comp_enabled` is false (amount 0, unity) so the layer latency does
    /// not change.
    pub(super) fn prepare_fw_compressor(&mut self) {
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
    }

    /// One frame through the prepared compressor.
    pub(super) fn process_fw_compressor(&mut self, l: f32, r: f32) -> [f32; 2] {
        match &mut self.fw_comp {
            Some(st) => st.process_frame([l, r]),
            None => [l, r],
        }
    }

    /// The prepared EQ (`eq`), the `clean_drive` routine when active, then the compressor
    /// (`comp`) on one host frame. With `eq_comp_rate` and
    /// the FX rate match on they run once per DSP frame behind `fw_rate_match_tone` (about 0.8 ms
    /// more latency at 48 kHz); otherwise once per host frame.
    pub(super) fn process_fw_tone(&mut self, x: [f32; 2], eq: bool, comp: bool) -> [f32; 2] {
        let matched = self.firmware_fx.eq_comp_rate && self.fw_rate_match.is_some();
        let target = self.prepare_clean_drive(!matched);
        if !eq && !comp && target.is_none() {
            return x;
        }
        let (eq_st, comp_st) = (&mut self.fw_eq, &mut self.fw_comp);
        let drive_st = &mut self.fw_clean_drive;
        let mut stages = |mut f: [f32; 2]| {
            if let (true, Some(st)) = (eq, eq_st.as_mut()) {
                f = st.process_frame(f);
            }
            if let (Some(t), Some(st)) = (target, drive_st.as_mut()) {
                f = st.process_frame(t, f);
            }
            if let (true, Some(st)) = (comp, comp_st.as_mut()) {
                f = st.process_frame(f);
            }
            f
        };
        match &mut self.fw_rate_match_tone {
            Some(rm) if matched => rm.process_frame(x, stages),
            _ => stages(x),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organ::FIRMWARE_FRAME_RATE_HZ as F;

    fn chain(eq_comp_rate: bool) -> LayerFxChain {
        let mut fx = LayerFxChain::new(48_000.0);
        fx.reverb_model = ReverbModel::Off;
        fx.firmware_fx = FirmwareFx {
            eq: true,
            compressor: true,
            compressor_row: true,
            eq_comp_rate,
            ..FirmwareFx::OFF
        };
        fx
    }

    /// Gain in dB of the steady sine of `hz` for a source sampled at `fs`.
    fn gain_db(fs: f64, hz: f64, mut f: impl FnMut([f32; 2]) -> [f32; 2]) -> f64 {
        let (mut s, mut c, mut n) = (0.0f64, 0.0f64, 0.0f64);
        for k in 0..30_000 {
            let ph = std::f64::consts::TAU * hz * f64::from(k) / fs;
            let y = f64::from(f([0.01 * ph.sin() as f32; 2])[0]);
            if k > 10_000 {
                s += y * ph.sin();
                c += y * ph.cos();
                n += 1.0;
            }
        }
        20.0 * (2.0 * (s * s + c * c).sqrt() / n / 0.01).log10()
    }

    /// The reference is the bare tone stack (bit exact with the oracle) clocked at `F`.
    #[test]
    fn the_matched_tone_stack_has_the_response_of_the_frame_rate_in_hz() {
        let set = |fx: &mut LayerFxChain| {
            fx.eq_mid_db = 15.0;
            fx.eq_mid_freq_hz = 1000.0;
            // the engine gain computer is off: the compressor runs at amount 0 (unity)
            fx.comp_enabled = false;
        };
        let (mut worst_on, mut worst_off) = (0.0f64, 0.0f64);
        for hz in [300.0, 600.0, 1000.0, 1800.0, 3000.0] {
            let mut bare = fw_eq::FwEqStage::new(
                0.0,
                fw_eq::counts_of_db(15.0),
                0.0,
                fw_eq::freq_index_of_hz(1000.0),
            );
            let fw = gain_db(F, hz, |x| bare.process_frame(x));
            for (rate, worst) in [(true, &mut worst_on), (false, &mut worst_off)] {
                let mut fx = chain(rate);
                set(&mut fx);
                let got = gain_db(48_000.0, hz, |x| {
                    fx.process_amp_eq_comp(x[0], x[1], 1.0 / 48_000.0)
                });
                *worst = worst.max((got - fw).abs());
            }
        }
        assert!(worst_on < 0.2, "matched: {worst_on} dB");
        assert!(
            worst_off > 2.0 * worst_on && worst_off > 0.3,
            "host rate: {worst_off} dB"
        );
    }

    /// Milliseconds after a loud tone stops until a quiet tone is back within 1 dB of its own
    /// steady level, for a stage clocked at `fs`.
    fn release_ms(fs: f64, mut f: impl FnMut([f32; 2]) -> [f32; 2]) -> f64 {
        let tone =
            |k: usize, a: f64| (a * (std::f64::consts::TAU * 1000.0 * k as f64 / fs).sin()) as f32;
        let loud = (0.5 * fs) as usize;
        let total = (2.5 * fs) as usize;
        let block = (0.004 * fs) as usize;
        let out: Vec<f32> = (0..total)
            .map(|k| f([tone(k, if k < loud { 0.8 } else { 0.01 }); 2])[0])
            .collect();
        let peak = |s: &[f32]| s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let end = peak(&out[total - block..]);
        let at = (loud + block..total - block)
            .step_by(block)
            .find(|&k| peak(&out[k..k + block]) > 0.89 * end)
            .expect("released");
        1000.0 * (at - loud) as f64 / fs
    }

    /// The reference is the bare gain computer (bit exact with the oracle) clocked at `F`.
    #[test]
    fn the_matched_compressor_releases_in_the_time_of_the_frame_rate() {
        let mut bare =
            fw_stage::FwCompressorStage::new(fw_params::compressor_for_amount_row(127.0));
        let fw = release_ms(F, |x| bare.process_frame(x));
        let at = |rate: bool| {
            let mut fx = chain(rate);
            fx.comp_enabled = true;
            fx.comp_amount = 1.0;
            release_ms(48_000.0, |x| {
                fx.process_amp_eq_comp(x[0], x[1], 1.0 / 48_000.0)
            })
        };
        let (on, off) = (at(true), at(false));
        assert!(
            (on - fw).abs() < 0.04 * fw,
            "matched {on} ms, firmware {fw} ms"
        );
        assert!(off < 0.94 * fw, "host rate {off} ms, firmware {fw} ms");
    }

    #[test]
    fn eq_frames_picks_the_routine_and_changes_only_the_latency() {
        let run = |frames: usize| {
            let mut fx = chain(false);
            fx.firmware_fx.compressor = false;
            fx.eq_frames = frames;
            fx.eq_treble_db = 12.0;
            (0..256)
                .map(|n| {
                    let x = 0.1 * (n as f32 * 0.4).sin();
                    fx.process_amp_eq_comp(x, x, 1.0 / 48_000.0)[0]
                })
                .collect::<Vec<_>>()
        };
        let (two, four) = (run(2), run(4));
        assert_eq!(&four[..4], &[0.0; 4]);
        for n in 4..256 {
            assert!((four[n] - two[n - 2]).abs() < 1e-6, "frame {n}");
        }
    }

    #[test]
    fn eq_unit_calls_takes_the_routine_of_the_units_call_length() {
        let frames = |unit_frames: usize, on: bool| {
            let mut fx = chain(false);
            fx.firmware_fx.eq_unit_calls = on;
            fx.mod1_unit_frames = unit_frames;
            assert!(fx.prepare_fw_eq());
            fx.fw_eq.as_ref().expect("eq stage").frames()
        };
        assert_eq!(
            (frames(2, true), frames(4, true), frames(4, false)),
            (2, 4, 2)
        );
    }

    #[test]
    fn an_unknown_unit_call_length_runs_the_2_frame_stack_without_rebuilding_it() {
        let run = |unit_frames: usize| {
            let mut fx = chain(false);
            fx.firmware_fx.compressor = false;
            fx.firmware_fx.eq_unit_calls = true;
            fx.mod1_unit_frames = unit_frames;
            fx.eq_treble_db = 12.0;
            (0..64)
                .map(|n| {
                    let x = 0.1 * (n as f32 * 0.4).sin();
                    fx.process_amp_eq_comp(x, x, 1.0 / 48_000.0)[0]
                })
                .collect::<Vec<_>>()
        };
        assert!(run(2).iter().any(|&v| v != 0.0));
        assert_eq!(run(3), run(2));
    }

    #[test]
    fn eq_word_laws_change_a_joint_mid_setting_and_rebuild_the_stage() {
        let run = |laws: bool| {
            let mut fx = chain(false);
            fx.firmware_fx.compressor = false;
            fx.firmware_fx.eq_word_laws = laws;
            (fx.eq_mid_db, fx.eq_mid_freq_hz) = (-15.0, 8000.0);
            (0..256)
                .map(|n| {
                    let x = 0.1 * (n as f32 * 0.4).sin();
                    fx.process_amp_eq_comp(x, x, 1.0 / 48_000.0)[0]
                })
                .collect::<Vec<_>>()
        };
        assert_ne!(run(false), run(true));
        let mut fx = chain(false);
        assert!(fx.prepare_fw_eq());
        fx.firmware_fx.eq_word_laws = true;
        assert!(fx.prepare_fw_eq());
        assert!(fx.fw_eq.as_ref().expect("eq stage").laws());
    }

    #[test]
    fn the_flag_alone_adds_no_latency_without_the_rate_match() {
        let (mut a, mut b) = (chain(true), chain(false));
        a.set_fx_rate_match(false);
        b.set_fx_rate_match(false);
        for n in 0..512 {
            let x = (n as f32 * 0.07).sin();
            assert_eq!(
                a.process_amp_eq_comp(x, -x, 1.0 / 48_000.0),
                b.process_amp_eq_comp(x, -x, 1.0 / 48_000.0),
                "frame {n}"
            );
        }
    }
}
