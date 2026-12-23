//! Decoded FX chain and FX morph application for `Stage4Engine::apply_program`.

use super::*;

/// The delay feedback effect a stored `delay_fb_fx_type` names (odd values are the variation).
pub(super) fn feedback_fx_of(raw: u8) -> crate::fx::DelayFeedbackFx {
    use crate::fx::DelayFeedbackFx as F;
    match raw {
        2 | 3 => F::Ensemble,
        4 | 5 => F::Vibe,
        6 | 7 => F::Chorus,
        8 | 9 => F::Flam,
        10 | 11 => F::Space,
        _ => F::Off,
    }
}

impl Stage4Engine {
    /// Allocates the lazily built firmware Mod 1 / Mod 2 and reverb stages of every FX chain (the
    /// seven layers and the shared reverb) once, so rendering, a program load or an FX type change
    /// on the audio thread only re-initialises them in place (TD-18, D480,
    /// `LayerFxChain::reserve_firmware_stages`), and the opt-in firmware Leslie of both organ
    /// layers (D483), and the organ tables and stages of the OS update file, if one is named
    /// (D1200), and the synth units' amp cabinets of that file (D1248). Call it where the engine is
    /// built for the audio thread. Rendering is unchanged.
    pub fn reserve_audio_stages(&mut self) {
        for fx in self.fx_chains.iter_mut() {
            fx.reserve_firmware_stages();
        }
        self.global_reverb.reserve_firmware_stages();
        crate::render_opts::reserve_leslie(self);
        self.organ_a.reserve_firmware_parts();
        self.organ_b.reserve_firmware_parts();
        crate::render_opts_synth_cab::attach(
            self,
            std::env::var(crate::render_opts_wave::WAVE_TABLES_ENV)
                .ok()
                .as_deref(),
        );
        // the WAVE stage tables are parsed once per process, here and not on the first switch
        crate::synth::prepare_wave_bank();
    }

    /// Applies a decoded program FX block to a layer chain, exactly as a program load does
    /// (public for the offline measurement tools, `nord-tools` `fx_engine_vs_fw`).
    pub fn apply_fx_chain(fx: &mut LayerFxChain, dec: &crate::cbin::FxDecoded) {
        fx.program_loaded = true;
        fx.mod1_type = dec.mod1_type();
        fx.mod1_rate_hz = crate::fx::mod1_rate_hz_of_norm(fx.mod1_type, dec.mod1_rate);
        // PED variation of the Wah (`kFx1Type` 9, the odd one of the pair 8 / 9 "Wah LFO / Pedal",
        // `docs/specs/cbin-and-presets.md`): the filter position comes from the Control Pedal
        // (`Stage4Engine::route_wah_pedal`), not from the rate. Before #929 the load left PED off,
        // so the firmware WAH kept the stored rate word as a fixed position (no wah).
        fx.mod1_ped = dec.mod1_enabled && dec.mod1_type_raw == 9;
        // 7 bit `kFx1RateClkDiv` value for the opt-in firmware Mod 1 (`FirmwareFx::mod1`).
        fx.mod1_type_raw = Some(dec.mod1_type_raw);
        fx.mod1_rate_raw = Some((dec.mod1_rate.clamp(0.0, 1.0) * 127.0).round() as u8);
        fx.mod1_rate_frac = 0.0;
        fx.mod1_amount = if dec.mod1_enabled {
            dec.mod1_amount.clamp(0.0, 1.0)
        } else {
            0.0
        };
        // MST CLK: the stored flag switches the Master Clock on; the 7 bit rate selects the phase
        // multiplier `N` the ARM writes, `N / 32` cycles per beat (`fx::sync_beats`, VERIFIED ARM
        // run, EMPIRICAL on A:25). PUMP follows it; A-PAN and TREM only under `mod1_clock`.
        let stored = (dec.mod1_enabled && dec.mod1_clock_sync).then(|| {
            let raw = (dec.mod1_rate.clamp(0.0, 1.0) * 127.0).round() as u32;
            crate::fx::pump_sync_beats(raw)
        });
        fx.load_mod1_clock(dec.mod1_type_raw, stored);
        fx.mod2_type_raw = Some(dec.mod2_type_raw);
        fx.mod2_rate_raw = Some((dec.mod2_rate.clamp(0.0, 1.0) * 127.0).round() as u8);
        fx.mod2_type = dec.mod2_type();
        fx.mod2_rate_hz = 0.1 + dec.mod2_rate.clamp(0.0, 1.0) * 9.9;
        fx.mod2_amount = if dec.mod2_enabled {
            dec.mod2_amount.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if dec.amp_enabled {
            let mode = dec.amp_mode();
            fx.amp_cabinet = match mode {
                1 | 2 => AmpCabinet::Twin,
                3 | 4 => AmpCabinet::Jc,
                5 | 6 => AmpCabinet::Small,
                7 => AmpCabinet::ToRotary,
                8 => AmpCabinet::LpFilter,
                9 => AmpCabinet::HpFilter,
                _ => AmpCabinet::Off,
            };
            fx.amp_variation = matches!(mode, 2 | 4 | 6);
            fx.eq_filter_res = dec.amp_filter_res();
            fx.drive_amount = (dec.amp_drive / 10.0).clamp(0.0, 1.0);
            fx.eq_bass_db = dec.eq_bass_db;
            fx.eq_mid_db = dec.eq_mid_db;
            fx.eq_mid_freq_hz = dec.eq_mid_freq_hz();
            fx.eq_mid_freq_index = Some(dec.eq_mid_freq_index());
            fx.eq_treble_db = dec.eq_treble_db;
        } else {
            fx.amp_cabinet = AmpCabinet::Off;
            fx.drive_amount = 0.0;
            fx.eq_bass_db = 0.0;
            fx.eq_mid_db = 0.0;
            fx.eq_treble_db = 0.0;
        }
        fx.prepare_firmware_mod1();
        fx.comp_enabled = dec.comp_enabled;
        fx.comp_amount = if dec.comp_enabled {
            dec.comp_amount.clamp(0.0, 1.0)
        } else {
            0.0
        };
        fx.comp_fast = dec.comp_fast;
        fx.delay_enabled = dec.delay_enabled;
        fx.delay_time_ms = dec.delay_time_ms();
        // 14 bit `kDlyRateClkDiv` value for the opt-in firmware time law (`FirmwareFx::delay_time`).
        fx.delay_rate_raw = Some((dec.delay_rate_norm.clamp(0.0, 1.0) * 16383.0).round() as u16);
        fx.delay_clock_sync = dec.delay_clock_sync;
        fx.delay_sync_beats = dec.delay_clock_sync.then(|| dec.delay_sync_beats());
        fx.delay_analog = dec.delay_analog_on();
        fx.delay_ping_pong = dec.delay_ping_pong_on();
        fx.delay_filter = match dec.delay_filter_type() {
            1 => DelayFilterMode::Lp,
            2 => DelayFilterMode::Hp,
            3 => DelayFilterMode::Bp,
            _ => DelayFilterMode::Off,
        };
        // `Delay Feedback Effect`: 0/1 none, 2/3 ENS, 4/5 VIBE, 6/7 CHOR, 8/9 FLAM, 10/11 SPACE (odd = variation).
        fx.delay_fx = feedback_fx_of(dec.delay_fb_fx_type);
        fx.delay_fx_variation = dec.delay_fb_fx_type >= 2 && (dec.delay_fb_fx_type & 1) == 1;
        fx.delay_feedback_knob = dec.delay_feedback;
        fx.delay_feedback = dec.delay_feedback.clamp(0.0, 0.95);
        fx.delay_mix = if dec.delay_enabled {
            dec.delay_mix.clamp(0.0, 1.0)
        } else {
            0.0
        };
        fx.reverb_model = dec.reverb_model();
        fx.reverb_variation = dec.reverb_variation();
        // Reverb Color: 0 none, 1 DARK, 2 BRIGHT (EMPIRICAL, `ns4decode`; the string `Dark` is in the
        // firmware at 0x2cc938). The variation of Stage/Hall/Cathedral is CHORALE (VERIFIED names);
        // it stays in `reverb_variation` so it combines with DARK / BRIGHT (manual p.52-53).
        fx.reverb_color = match dec.reverb_color {
            1 => ReverbColor::Dark,
            2 => ReverbColor::Bright,
            _ => ReverbColor::Normal,
        };
        fx.reverb_mix = if dec.reverb_enabled {
            dec.reverb_amount.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self::apply_fx_morph(fx, dec);
    }

    /// Loads `Wheel` / `A.T.` / `CtrlPed` morph bases and deltas; disabled slots stay un-morphed.
    fn apply_fx_morph(fx: &mut LayerFxChain, dec: &crate::cbin::FxDecoded) {
        fn set(
            slot: &mut crate::morph::MorphParameter,
            on: bool,
            base: f32,
            d: crate::cbin::MorphDeltas,
        ) {
            *slot = crate::morph::MorphParameter::new(base.clamp(0.0, 1.0));
            if on {
                slot.delta_wheel = d.wheel;
                slot.delta_aftertouch = d.aftertouch;
                slot.delta_pedal = d.ctrl_pedal;
            }
        }
        let m = &mut fx.morph;
        set(
            &mut m.mod1_rate,
            dec.mod1_enabled,
            dec.mod1_rate,
            dec.mod1_rate_morph,
        );
        set(
            &mut m.mod1_amount,
            dec.mod1_enabled,
            dec.mod1_amount,
            dec.mod1_amount_morph,
        );
        set(
            &mut m.mod2_rate,
            dec.mod2_enabled,
            dec.mod2_rate,
            dec.mod2_rate_morph,
        );
        set(
            &mut m.mod2_amount,
            dec.mod2_enabled,
            dec.mod2_amount,
            dec.mod2_amount_morph,
        );
        set(
            &mut m.eq_mid_freq,
            dec.amp_enabled,
            dec.eq_mid_freq_norm,
            dec.eq_mid_freq_morph,
        );
        set(
            &mut m.amp_drive,
            dec.amp_enabled,
            dec.amp_drive / 10.0,
            dec.amp_drive_morph,
        );
        set(
            &mut m.delay_mix,
            dec.delay_enabled,
            dec.delay_mix,
            dec.delay_mix_morph,
        );
        set(
            &mut m.delay_feedback,
            dec.delay_enabled,
            dec.delay_feedback,
            dec.delay_feedback_morph,
        );
        set(
            &mut m.reverb_amount,
            dec.reverb_enabled,
            dec.reverb_amount,
            dec.reverb_amount_morph,
        );
        set(
            &mut m.delay_rate,
            dec.delay_enabled,
            dec.delay_rate_norm,
            dec.delay_rate_morph,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_decoded_fx_applies_without_panicking() {
        let mut fx = LayerFxChain::new(48_000.0);
        let dec = crate::cbin::FxDecoded::default();
        Stage4Engine::apply_fx_chain(&mut fx, &dec);
    }
}
