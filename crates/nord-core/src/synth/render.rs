//! Per-sample rendering of `SynthLayer`: LFO, envelopes, oscillators, filter and mix.

use super::*;
use crate::phase_wrap::wrap_pos;
use crate::synth_osc_env_word::{osc_env_pitch_semitones, OSC_ENV_FULL_STEPS};

/// VERIFIED: oscillator stage output constant `P[16] = 0.25` (`docs/specs/synth-engine.md`, "Oracle level of
/// the table rows", oracle tap at the filter input, noise peak 0.25, within 0.1 dB).
const VOICE_OSC_SCALE: f32 = 0.25;

impl SynthLayer {
    /// Renders a single stereo frame `[left, right]` across all 16 polyphonic voices.
    pub fn render_frame(&mut self) -> [f32; 2] {
        let inv_fs = 1.0 / self.sample_rate;
        let strip = if self.strip_chain() {
            Some(self.strip_params())
        } else {
            None
        };
        if self.gain_dezipper || self.strip_chain() {
            self.control_tick();
        }

        self.update_hold();

        // Opt-in firmware pass smoother of the resonance position (runs while idle, like the strip).
        let smoothed_pos = match strip {
            Some(p)
                if self.fw_res_smooth && (self.fw_resonance || self.fw_filter_law.is_some()) =>
            {
                let target = self.resonance.clamp(0.0, 1.0) - 0.5;
                self.res_smoother.advance(target, 1.0, p.period_frames);
                self.res_smoother.position()
            }
            _ => None,
        };

        // 1. Advance LFO
        let lfo_hz = self.lfo_hz();
        self.lfo_phase = wrap_pos(self.lfo_phase + TAU * lfo_hz * inv_fs, TAU);
        let lfo_val = match self.lfo_shape {
            LfoShape::Triangle => 1.0 - 4.0 * ((self.lfo_phase / TAU) - 0.5).abs(),
            LfoShape::Saw => 2.0 * (self.lfo_phase / TAU) - 1.0,
            LfoShape::SawDown => 1.0 - 2.0 * (self.lfo_phase / TAU),
            LfoShape::Square => {
                if self.lfo_phase < PI {
                    1.0
                } else {
                    -1.0
                }
            }
            LfoShape::SampleAndHold => {
                if self.lfo_phase < (TAU * lfo_hz * inv_fs) {
                    self.lfo_sh_val = ((self.lfo_phase * 1234.56).sin() * 43_758.547).fract();
                }
                self.lfo_sh_val
            }
        };

        // 2. Advance Arpeggiator
        self.tick_arpeggiator(inv_fs);

        // 3. Render and sum polyphonic voices
        let mut mix_l = 0.0f32;
        let mut mix_r = 0.0f32;

        let eff_cutoff = match self.lfo_dest {
            // Opt-in `fw_env_law` (D207): the LFO adds `128 amount lfo` semitones to the index sum.
            LfoDestination::FilterCutoff
                if strip.is_some() && (self.fw_env_law || self.fw_lfo_law) =>
            {
                let law = if self.fw_lfo_unipolar {
                    super::fw_lfo_output::unipolar_cutoff_hz
                } else {
                    super::fw_cutoff_env::fw_lfo_cutoff_hz
                };
                law(self.cutoff_hz, self.lfo_amount, lfo_val).clamp(14.0, 0.48 * self.sample_rate)
            }
            LfoDestination::FilterCutoff => (self.cutoff_hz
                * (1.0 + self.lfo_amount * lfo_val * 0.8))
                .clamp(14.0, 0.48 * self.sample_rate),
            _ => self.cutoff_hz,
        };

        let pitch_mod = match self.lfo_dest {
            // VERIFIED depth curve (firmware table, see `synth_tables.rs`): 0..48 semitones.
            LfoDestination::OscPitch => {
                2.0f32.powf(lfo_pitch_semitones(self.lfo_amount) * lfo_val / 12.0)
            }
            _ => 1.0,
        };
        // Pitch stick: exactly 1.0 (no powf) while the stick is centred.
        let pitch_cents = self.bend_cents + self.master_tune_cents;
        let pitch_mod = if pitch_cents == 0.0 {
            pitch_mod
        } else {
            pitch_mod * 2.0f32.powf(pitch_cents / 1200.0)
        };

        let bank = wavetable_bank();
        let sample_sound = self.sample_sound.as_deref();
        // Opt-in `osc_ctrl_fixed`: the DSP stages of these sounds never read the spread word.
        let fixed_width = self
            .pure_pulse_width
            .filter(|_| self.osc_ctrl_fixed && self.osc_mode == SynthOscMode::Analog);
        let fixed_wave = self.osc_ctrl_fixed && self.osc_mode == SynthOscMode::Wavetable;
        let pulse_lfo_amount = if fixed_width.is_some() && self.lfo_dest == LfoDestination::OscCtrl
        {
            0.0
        } else {
            self.lfo_amount
        };
        let wt_pos_base = if self.lfo_dest == LfoDestination::OscCtrl {
            (self.wavetable_position + self.lfo_amount * lfo_val * 0.5).clamp(0.0, 1.0)
        } else {
            self.wavetable_position.clamp(0.0, 1.0)
        };
        let fm_ratio = self.fm_ratio.clamp(0.25, 16.0);
        let fm_sub_ratio = self.fm_sub_ratio.clamp(0.25, 16.0);
        let fm_fb_amt = self.fm_feedback.clamp(0.0, 1.0);
        let fm_sub_amt = self.fm_sub_amount.clamp(0.0, 1.0);
        let fm_env_amt = self.fm_env_amount.clamp(0.0, 1.0);
        let mod_decay_tau = self.decay_sec.max(0.015);
        let mod_decay_coeff = (-inv_fs / mod_decay_tau).exp();
        // Constant-rate glide: semitones travelled per sample (see `glide_sec`).
        let glide_step_semi = if self.glide_sec > 0.0 {
            12.0 * inv_fs / self.glide_sec.max(0.001)
        } else {
            0.0
        };
        self.vib_phase = wrap_pos(
            self.vib_phase + TAU * self.vibrato_rate_hz.clamp(0.1, 20.0) * inv_fs,
            TAU,
        );
        let vib_sin = self.vib_phase.sin();
        // Opt-in measured laws (`measured.rs`); the defaults keep the older scales.
        let (tau_frac, env_octaves, oenv_pitch_oct) = if self.measured_laws {
            (
                ENV_DECAY_TAU_FRACTION_MEASURED,
                FILTER_ENV_OCTAVES_MEASURED,
                OSC_ENV_PITCH_OCTAVES_MEASURED,
            )
        } else {
            (ENV_DECAY_TAU_FRACTION, FILTER_ENV_OCTAVES, 1.0)
        };
        let vib_scale = if self.measured_laws {
            VIBRATO_DEPTH_SCALE_MEASURED
        } else {
            1.0
        };
        let uni_level = usize::from(self.unison.min(3));
        let uni_count = UNISON_VOICE_COUNT[uni_level];
        // Per voice gains over the partner voices, measured weak-channel leakage. The firmware
        // words are known for the oscillator stages only: SAMPLES keep the default sum.
        let fw_weights = self.unison_fw_weights
            && matches!(
                self.osc_mode,
                SynthOscMode::Analog | SynthOscMode::Wavetable
            );
        let uni_voice_gain = if uni_count > 0 {
            self.unison_gain.clamp(0.0, 8.0) * unison_voice_gain(uni_count, fw_weights)
        } else {
            0.0
        };
        let weak = UNISON_WEAK_CHANNEL_GAIN;
        let pan_norm = 1.0 / (1.0 + weak * weak).sqrt();

        // ASSUMED (strip chain only): the ANALOG SHAPE category is built from the saw helper
        // `0x12501F`, so a decoded `Triangle` of that category plays as the firmware saw.
        // Opt-in `p_block` (empirical fit, `p_block.rs`): its shape word stands in for an unset
        // `strip_shape`, its gain and second oscillator apply to the saw / shape stages.
        // The per-wave table replaces the single block and scales every oscillator path.
        let table_block = self
            .p_table
            .filter(|_| strip.is_some())
            .map(|t| t.block(self.p_wave));
        let p_block = if strip.is_some() {
            table_block.or(self.p_block)
        } else {
            None
        };
        let shape_stage = if strip.is_some()
            && self.osc_shape_category
            && self.waveform == VaWaveform::Triangle
        {
            // Table mode: the shape word follows the Osc Ctrl knob (`row.shape` scales it).
            self.strip_shape
                .or(table_block.map(|b| (b.shape * self.supersaw_detune).clamp(0.0, 1.0)))
                .or(p_block.map(|p| p.shape))
        } else {
            None
        };
        // Table mode: the row's gain scales every oscillator path except the shape stage, whose
        // mix applies it itself.
        let table_gain = match table_block {
            Some(b) if shape_stage.is_none() => b.gain,
            _ => 1.0,
        };
        let waveform = if strip.is_some()
            && self.osc_shape_category
            && self.waveform == VaWaveform::Triangle
            && shape_stage.is_none()
        {
            VaWaveform::Saw
        } else {
            self.waveform
        };
        // ASSUMED (opt-in `strip_stages`): the modelled ANALOG stages play instead of the legacy
        // waveform; the shape word of Shape Square is the strip shape (idle 0.5), SUPER spread = Osc Ctrl.
        let stage_osc = if strip.is_some() && self.strip_stages {
            self.strip_stage
        } else {
            None
        };
        // Verified-words table (the default since D81, `--synth-p verified`): the unison stages read the ARM words.
        let stage_words = self
            .stage_words
            .filter(|_| self.p_table.is_some_and(|t| t.words));
        let stage_ctrl = if self.strip_stage == Some(FwStage::ShapeSquare) {
            self.strip_shape.unwrap_or(0.5)
        } else {
            self.supersaw_detune
        };
        let saw_model = if strip.is_some() {
            SawModel::FirmwareSy
        } else {
            self.saw_model
        };
        let dezip = self.gain_dezipper || strip.is_some();
        let dezip_pole = if dezip {
            gain_pole_for(self.sample_rate)
        } else {
            0.0
        };

        for (v, uni_stage) in self.voices.iter_mut().zip(&mut self.uni_stages) {
            if !v.active {
                continue;
            }

            // Envelope advance (OS v1.66 hardware floors: 0.5 ms attack, 3.0 ms decay/release, >=44 s decay = Hold)
            if let Some(sp) = &strip {
                let (amp, fenv) = v.strip.advance(sp, v.gate);
                v.amp_env = amp;
                v.fenv = fenv;
                if !v.gate && amp < 1e-4 {
                    v.amp_env = 0.0;
                    v.active = false;
                    continue;
                }
            } else if v.gate {
                if v.amp_env < 0.999 {
                    let atk = self.attack_sec.max(0.0005);
                    v.amp_env += (1.0 - v.amp_env) * (inv_fs / atk).min(1.0);
                } else if self.decay_sec < 44.0 {
                    let dec = self.decay_sec.max(0.003);
                    v.amp_env += (self.sustain_level - v.amp_env) * (inv_fs / dec).min(1.0);
                }
            } else {
                let rel = self.release_sec.max(0.003);
                v.amp_env *= (-inv_fs / rel).exp();
                if v.amp_env < 1e-4 {
                    v.amp_env = 0.0;
                    v.active = false;
                    continue;
                }
            }
            v.mod_env *= mod_decay_coeff;

            let glide_step_semi = if v.glide_rate > 0.0 {
                v.glide_rate * inv_fs
            } else {
                glide_step_semi
            };
            if glide_step_semi > 0.0 && v.freq_hz != v.target_freq_hz {
                let d = 12.0 * (v.target_freq_hz / v.freq_hz.max(1.0)).log2();
                if d.abs() <= glide_step_semi {
                    v.freq_hz = v.target_freq_hz;
                } else {
                    v.freq_hz *= 2.0f32.powf(d.signum() * glide_step_semi / 12.0);
                }
            } else {
                v.freq_hz = v.target_freq_hz;
            }
            v.age_sec += inv_fs;

            // Oscillator envelope (ADR); `osc_env_velocity` scales its depth by velocity.
            if v.gate {
                if !v.oenv_attack_done {
                    let atk = self.osc_env_attack_sec.max(0.0005);
                    v.oenv += (1.0 - v.oenv) * (inv_fs / atk).min(1.0);
                    if v.oenv >= 0.999 {
                        v.oenv = 1.0;
                        v.oenv_attack_done = true;
                    }
                } else if self.osc_env_decay_sec < 44.0 {
                    let dec = (self.osc_env_decay_sec * tau_frac).max(0.003);
                    v.oenv -= v.oenv * (inv_fs / dec).min(1.0);
                    if self.osc_env_fw_pitch && self.osc_env_to_pitch {
                        // VERIFIED (D217): the oracle osc chain `F + 6` stops at 0.5 (Wooden
                        // Queen, Circus Box, Saw Horn: 3 of 3 programs, pitch steady at
                        // `24 * word`), as the amp and filter chains do (D210).
                        v.oenv = v.oenv.max(0.5);
                    }
                }
            } else {
                let rel = self.osc_env_release_sec.max(0.003);
                v.oenv *= (-inv_fs / rel).exp();
            }
            let oenv_depth = if self.osc_env_velocity {
                self.osc_env_amount * v.velocity
            } else {
                self.osc_env_amount
            };
            let osc_env_mod = oenv_depth * v.oenv;
            let osc_ctrl_mod = if self.osc_env_to_pitch {
                0.0
            } else {
                osc_env_mod
            };
            // Osc Ctrl (plus its LFO and oscillator-envelope modulation) as the FM depth `0..1`;
            // the legacy placeholder's own depth knob, shared with the firmware FM path below.
            let fm_amt = if self.lfo_dest == LfoDestination::OscCtrl {
                (self.fm_amount + self.lfo_amount * lfo_val * 0.4 + osc_ctrl_mod * 0.4)
                    .clamp(0.0, 1.0)
            } else {
                (self.fm_amount + osc_ctrl_mod * 0.4).clamp(0.0, 1.0)
            };
            // EMPIRICAL: +/-12 semitones of pitch at full Env Amt (Env To Pitch); Audible Genius "pitch
            // blip" clip, Env Amt +5.5 shows ~6-7 semitone onset peaks (+6.6 predicted), accuracy
            // limited to ~1 semitone by 5 ms onset detection. ASSUMED: +/-0.5 of Osc Ctrl range.
            let env_pitch = if self.osc_env_to_pitch && self.osc_env_fw_pitch {
                // VERIFIED (D217): the ORG core 2 pitch path adds `48 * word * level` semitones.
                // VERIFIED (D222): with `kOscEnvVel` on the pitch scales by `G / 128`, the filter
                // envelope factor of the key byte `g` (`tools/synth_osc_env_pitch.py velocity`,
                // Wooden Queen with the bit patched: 6 of 6 key bytes within 0.05 st).
                let vel = if self.osc_env_velocity {
                    super::fw_velocity::filter_factor(super::fw_velocity::key_byte(v.velocity))
                } else {
                    1.0
                };
                let st =
                    osc_env_pitch_semitones(self.osc_env_amount * OSC_ENV_FULL_STEPS, v.oenv * vel);
                2.0f32.powf(st / 12.0)
            } else if self.osc_env_to_pitch {
                2.0f32.powf(osc_env_mod * oenv_pitch_oct)
            } else {
                1.0
            };
            let wt_pos = if fixed_wave {
                0.0
            } else {
                (wt_pos_base + osc_ctrl_mod * 0.5).clamp(0.0, 1.0)
            };
            let vib_amount = match self.vibrato_mode {
                VibratoMode::Off => 0.0,
                VibratoMode::On => 1.0,
                // EMPIRICAL: onset at the displayed delay, full depth ~0.45 s later (hardware clip,
                // Delay 0.7 s: onset 0.74 s, full depth 1.15 s).
                VibratoMode::Delay => {
                    ((v.age_sec - self.vibrato_delay_sec) / VIBRATO_DELAY_RAMP_SEC).clamp(0.0, 1.0)
                }
                VibratoMode::Wheel | VibratoMode::Aftertouch | VibratoMode::Pedal => {
                    self.vibrato_ctrl.clamp(0.0, 1.0)
                }
            };
            // 2^0 is exactly 1.0, so a silent vibrato skips the `powf` without changing a bit.
            let vib_octaves = vib_amount * self.vibrato_depth_cents * vib_scale * vib_sin / 1200.0;
            let vib_pitch = if vib_octaves == 0.0 {
                1.0
            } else {
                2.0f32.powf(vib_octaves)
            };

            // Filter envelope: dedicated ADR, or mirror the amp decay (legacy).
            let fenv_vel = if self.firmware_velocity {
                super::fw_velocity::filter_factor(super::fw_velocity::key_byte(v.velocity))
            } else {
                v.velocity
            };
            let fenv_peak = 1.0 - self.filter_env_vel_amount.clamp(0.0, 1.0) * (1.0 - fenv_vel);
            let filter_env_level = if strip.is_some() && self.filter_env_dedicated {
                v.fenv * fenv_peak
            } else if self.filter_env_dedicated {
                if v.gate {
                    if !v.fenv_attack_done {
                        let atk = self.filter_env_attack_sec.max(0.0005);
                        v.fenv += (1.0 - v.fenv) * (inv_fs / atk).min(1.0);
                        if v.fenv >= 0.999 {
                            v.fenv = 1.0;
                            v.fenv_attack_done = true;
                        }
                    } else if self.filter_env_decay_sec < 44.0 {
                        let dec = (self.filter_env_decay_sec * tau_frac).max(0.003);
                        v.fenv -= v.fenv * (inv_fs / dec).min(1.0);
                    }
                } else {
                    let rel = self.filter_env_release_sec.max(0.003);
                    v.fenv *= (-inv_fs / rel).exp();
                }
                v.fenv * fenv_peak
            } else {
                v.mod_env * fenv_peak
            };

            let eff_freq = v.freq_hz * pitch_mod * env_pitch * vib_pitch;
            let dt = (eff_freq * inv_fs).clamp(1e-5, 0.49);
            let t = v.phase;

            let (raw_osc_l, raw_osc_r) = match self.osc_mode {
                SynthOscMode::Analog => {
                    let unison = self
                        .stage_unison_words
                        .as_ref()
                        .filter(|_| self.stage_unison && uni_level > 0);
                    // MULTI and SUPER read the Unison rows as `StageWords`, never as lane weights:
                    // without the P words (`--synth-p off` / `fitted`) they ignore the knob.
                    let lanes = |s: &FwStage| {
                        !matches!(
                            s,
                            FwStage::Multi | FwStage::Super | FwStage::Super1 | FwStage::Super24
                        )
                    };
                    if let Some(stage) =
                        stage_osc.filter(|s| unison.is_some() && stage_words.is_none() && lanes(s))
                    {
                        let mix = &unison.expect("filtered above").mix[uni_level];
                        let mut s = [0.0f32; 4];
                        let used = if mix.second_oscillator() { 4 } else { 2 };
                        for (k, out) in s.iter_mut().enumerate().take(used) {
                            let ratio = mix.ratios[k / 2][k % 2];
                            let dt_k = (dt * ratio).clamp(1e-5, 0.49);
                            let t_k = v.uni_phase[k];
                            let state = match k {
                                0 => &mut v.stage,
                                _ => &mut uni_stage[k - 1],
                            };
                            *out = state.sample(stage, t_k, dt_k, eff_freq * ratio, stage_ctrl);
                            v.uni_phase[k] = wrap_pos(t_k + dt_k, 1.0);
                        }
                        let (l, r) = mix.mix(s);
                        (l, Some(r))
                    } else if let Some(stage) = stage_osc {
                        let words = match (&stage_words, unison) {
                            (Some(_), Some(u)) => Some(u.words[uni_level]),
                            (w, _) => *w,
                        };
                        let y = match &words {
                            Some(w) => v.stage.sample_words(stage, t, dt, eff_freq, stage_ctrl, w),
                            None => v.stage.sample(stage, t, dt, eff_freq, stage_ctrl),
                        };
                        (y, None)
                    } else if uni_count > 0 {
                        let mut acc = (0.0f32, 0.0f32);
                        for (k, voice) in UNISON_VOICES[uni_level][..uni_count]
                            .iter()
                            .copied()
                            .enumerate()
                        {
                            let f_k = eff_freq * voice.ratio;
                            let dt_k = (f_k * inv_fs).clamp(1e-5, 0.49);
                            let t_k = v.uni_phase[k];
                            let s_k = Self::render_va(
                                waveform,
                                saw_model,
                                shape_stage,
                                p_block,
                                self.supersaw_detune,
                                self.measured_laws,
                                fixed_width.unwrap_or(self.pulse_width),
                                self.lfo_dest,
                                pulse_lfo_amount,
                                lfo_val,
                                t_k,
                                dt_k,
                                f_k,
                                inv_fs,
                                &mut v.uni_supersaw[k],
                            );
                            v.uni_phase[k] = wrap_pos(t_k + dt_k, 1.0);
                            let (gl, gr) = unison_pan(voice.strong_left, weak, pan_norm);
                            acc.0 += s_k * uni_voice_gain * gl;
                            acc.1 += s_k * uni_voice_gain * gr;
                        }
                        (acc.0, Some(acc.1))
                    } else {
                        (
                            Self::render_va(
                                waveform,
                                saw_model,
                                shape_stage,
                                p_block,
                                self.supersaw_detune,
                                self.measured_laws,
                                fixed_width.unwrap_or(self.pulse_width),
                                self.lfo_dest,
                                pulse_lfo_amount,
                                lfo_val,
                                t,
                                dt,
                                eff_freq,
                                inv_fs,
                                &mut v.supersaw_phases,
                            ),
                            None,
                        )
                    }
                }
                SynthOscMode::Wavetable => {
                    if strip.is_some() && self.wave_bank {
                        let tab = super::fw_wave::wave_table(usize::from(self.wavetable_index));
                        let i_sy = eff_freq / super::gain_dezip::SY_FRAME_RATE_HZ;
                        let y = super::fw_wave::wave_bank_sample(
                            &mut v.stage.wb,
                            tab,
                            super::fw_wave_words::WaveWords::for_unison(self.unison),
                            dt,
                            i_sy,
                        );
                        (y, None)
                    } else if uni_count > 0 {
                        let mut acc = (0.0f32, 0.0f32);
                        for (k, voice) in UNISON_VOICES[uni_level][..uni_count]
                            .iter()
                            .copied()
                            .enumerate()
                        {
                            let dt_k = (eff_freq * voice.ratio * inv_fs).clamp(1e-5, 0.49);
                            let t_k = v.uni_phase[k];
                            let s_k =
                                sample_wavetable(bank, self.wavetable_index, wt_pos, t_k, dt_k);
                            v.uni_phase[k] = wrap_pos(t_k + dt_k, 1.0);
                            let (gl, gr) = unison_pan(voice.strong_left, weak, pan_norm);
                            acc.0 += s_k * uni_voice_gain * gl;
                            acc.1 += s_k * uni_voice_gain * gr;
                        }
                        (acc.0, Some(acc.1))
                    } else {
                        (
                            sample_wavetable(bank, self.wavetable_index, wt_pos, t, dt),
                            None,
                        )
                    }
                }
                SynthOscMode::Fm => {
                    // Opt-in (D305): if a program is live, a captured table exists for the
                    // current (bank, category, wave); fall back to the placeholder otherwise
                    // (no table, or the flag flipped back off) instead of a panic. `sync_type`
                    // rebuilds the stream (fresh phase, no stale table) if an edit changed the
                    // selection's strip type while this voice kept sounding.
                    match (self.fw_fm_voice, &self.fw_fm_program) {
                        (true, Some(program)) => {
                            let stream = v
                                .fw_fm
                                .get_or_insert_with(|| FmVoiceStream::new(program.ty));
                            stream.sync_type(program.ty);
                            // The firmware voice tracks the full pitch chain (octave, cents,
                            // glide, vibrato, bend) every sample, same as the legacy placeholder;
                            // the table and P / ARM words are the layer-constant program (TD-05),
                            // only the position word, pitch term and depth are rebuilt per sample.
                            let inp = program.inputs_at(fm_midi_of_freq(eff_freq), fm_amt);
                            let (l, r) = stream.next_sample(&inp, &program.table, self.sample_rate);
                            (l, Some(r))
                        }
                        _ if self.fm_unison && uni_count > 0 => {
                            let (l, r) = super::fm_unison::render(
                                v,
                                &UNISON_VOICES[uni_level][..uni_count],
                                super::fm_unison::FmDepths {
                                    feedback: fm_fb_amt,
                                    sub: fm_sub_amt,
                                    env: fm_env_amt,
                                    amount: fm_amt,
                                },
                                super::fm_unison::FmSteps {
                                    dt,
                                    ratio: fm_ratio,
                                    sub_ratio: fm_sub_ratio,
                                },
                            );
                            (l, Some(r))
                        }
                        _ => Self::render_fm_placeholder(
                            v, fm_fb_amt, fm_sub_amt, fm_env_amt, fm_amt, t,
                        ),
                    }
                }
                SynthOscMode::Sample => {
                    if let Some((sound, z_idx)) = sample_sound.zip(v.sample_zone_idx) {
                        if let Some(zone) = sound.zones.get(z_idx) {
                            let kernel_key = self
                                .sample_kernel_by_key
                                .then(|| crate::sinc::key_rule::kernel_for_key(v.note));
                            let step = v.sample_step * f64::from(pitch_mod);
                            let (sl, sr) = if uni_count > 0 {
                                // Unison (manual p.36): detuned, panned copies of the same recording.
                                let mut acc = (0.0f32, 0.0f32);
                                let mut any_alive = false;
                                for (k, voice) in UNISON_VOICES[uni_level][..uni_count]
                                    .iter()
                                    .copied()
                                    .enumerate()
                                {
                                    let mut alive = true;
                                    let (l, r) = Self::render_sample_zone_stereo(
                                        &self.sinc_kernels,
                                        zone,
                                        &mut v.uni_sample_pos[k],
                                        step * f64::from(voice.ratio),
                                        &mut alive,
                                        kernel_key,
                                    );
                                    any_alive |= alive;
                                    let (gl, gr) = unison_pan(voice.strong_left, weak, pan_norm);
                                    acc.0 += l * uni_voice_gain * gl;
                                    acc.1 += r.unwrap_or(l) * uni_voice_gain * gr;
                                }
                                v.active &= any_alive;
                                // Keep the dry head where the copies are, so turning Unison off
                                // continues the recording instead of resuming a frozen position.
                                v.sample_pos = v.uni_sample_pos[0];
                                (acc.0, Some(acc.1))
                            } else {
                                let out = Self::render_sample_zone_stereo(
                                    &self.sinc_kernels,
                                    zone,
                                    &mut v.sample_pos,
                                    step,
                                    &mut v.active,
                                    kernel_key,
                                );
                                // A live Unison switch starts its copies at the current position.
                                v.uni_sample_pos = [v.sample_pos; 4];
                                out
                            };
                            let fl = Self::apply_sample_timbre(
                                self.sample_timbre,
                                sl,
                                &mut v.sample_lp_state,
                            );
                            let fr = sr.map(|r| {
                                Self::apply_sample_timbre(
                                    self.sample_timbre,
                                    r,
                                    &mut v.sample_lp_state_right,
                                )
                            });
                            (fl, fr)
                        } else {
                            (0.0, None)
                        }
                    } else {
                        let va = Self::render_va(
                            waveform,
                            saw_model,
                            shape_stage,
                            p_block,
                            self.supersaw_detune,
                            self.measured_laws,
                            fixed_width.unwrap_or(self.pulse_width),
                            self.lfo_dest,
                            pulse_lfo_amount,
                            lfo_val,
                            t,
                            dt,
                            eff_freq,
                            inv_fs,
                            &mut v.supersaw_phases,
                        );
                        (va, None)
                    }
                }
            };

            let raw_osc_l = raw_osc_l * table_gain;
            let raw_osc_r = raw_osc_r.map(|r| r * table_gain);
            v.phase = wrap_pos(t + dt, 1.0);
            v.mod_phase = wrap_pos(v.mod_phase + fm_ratio * dt, 1.0);
            v.op3_phase = wrap_pos(v.op3_phase + fm_sub_ratio * dt, 1.0);

            let kb_track_scale = if self.kb_track > 0 {
                let frac = f32::from(self.kb_track.min(3)) / 3.0;
                2.0f32.powf(((f32::from(v.note) - 60.0) / 12.0) * frac)
            } else {
                1.0
            };
            let fw_env = strip.is_some() && self.fw_env_law;
            let env_scale = if fw_env || self.filter_env_amount.abs() <= 1e-4 {
                1.0
            } else {
                2.0f32
                    .powf(self.filter_env_amount.clamp(-1.0, 1.0) * env_octaves * filter_env_level)
            };
            // Opt-in `--synth-knob-words`: the static cutoff is the corner of the firmware word;
            // envelope and key tracking multiply it (semitones in the same index).
            let knob_words = self.knob_words && strip.is_some();
            let word_ratio = if knob_words {
                super::fw_knob_words::cutoff_word_ratio(eff_cutoff, self.cutoff_knob)
            } else {
                1.0
            };
            let base_cutoff = eff_cutoff * word_ratio * kb_track_scale * env_scale;
            let voice_cutoff = if fw_env {
                super::fw_cutoff_env::fw_env_cutoff_hz(
                    base_cutoff,
                    self.filter_env_amount,
                    filter_env_level,
                )
            } else {
                base_cutoff
            }
            .clamp(14.0, 0.48 * self.sample_rate);

            // Firmware filter family: coefficients once per voice and sample (no allocation).
            // ASSUMED (opt-in `strip_stages`): `Ladder24` runs the modelled stage `0x12549D`
            let fw_kind = if strip.is_some() && self.fw_stage3 && self.filter_raw3 {
                // opt-in `--synth-stage3`: raw `kFltType` 3 runs the modelled stage `0x1257B2`
                FwFilterType::Stage3
            } else if strip.is_some() && (self.strip_stages || self.fw_ladder_law) {
                FwFilterType::from_model_stages(self.filter_model)
            } else {
                FwFilterType::from_model(self.filter_model)
            };
            // Opt-in `--synth-ladder-law`: the Ladder stage reads the firmware cutoff position and the
            // type factor of the Ladder24 model is dropped (D276).
            let ladder_law =
                strip.is_some() && self.fw_ladder_law && fw_kind == FwFilterType::Ladder;
            let ladder_position = |hz: f32| {
                if knob_words {
                    super::fw_ladder_law::ladder_position_of_word_hz(hz)
                } else {
                    super::fw_ladder_law::ladder_position_of_hz(hz)
                }
            };
            let fw_co =
                (strip.is_some() || self.filter_engine == FilterEngine::Firmware).then(|| {
                    let fc = if strip.is_some() {
                        let scaled = voice_cutoff
                            * if let Some(u) = self.fw_filter_law {
                                u
                            } else if self.p_table.is_some() {
                                row_type_cutoff_scale_with(
                                    self.p_wave,
                                    p_block.map_or(1.0, |p| p.cutoff_scale),
                                    self.filter_model,
                                    self.super_lp24_scale
                                        .unwrap_or(super::p_type::SUPER_LP24_TYPE_SCALE),
                                ) / if ladder_law {
                                    super::p_type::type_cutoff_scale(self.filter_model)
                                } else {
                                    1.0
                                }
                            } else {
                                p_block.map_or(1.0, |p| p.cutoff_scale)
                            };
                        if knob_words {
                            // no idle-ramp round trip: only the firmware `R` clip
                            scaled.min(super::fw_hz_of_r(super::FW_R_CLIP))
                        } else {
                            v.fw_memo.strip_cutoff(scaled)
                        }
                    } else {
                        voice_cutoff
                    };
                    let res =
                        if strip.is_some() && (self.fw_resonance || self.fw_filter_law.is_some()) {
                            match smoothed_pos {
                                Some(pos) => pos / 127.0,
                                None => super::fw_filter_law::resonance_for_table(self.resonance),
                            }
                        } else {
                            self.resonance
                        };
                    if ladder_law && (self.fw_ladder_rate || self.fw_ladder_host_rate) {
                        // Pole of the firmware position (Hz at the stage rate), matched at the host
                        // rate; the default keeps the 48 kHz cutoff of the D276 fit (D337).
                        let scale = if self.fw_ladder_rate {
                            1.0
                        } else {
                            super::fw_ladder_law::COMPAT_POLE_SCALE
                        };
                        let pole =
                            scale * super::fw_ladder_law::pole_hz_of_position(ladder_position(fc));
                        v.fw_memo.get(fw_kind, pole, res, self.sample_rate)
                    } else if ladder_law {
                        // Position of the firmware ramp; the memo keys on Hz and would hide it.
                        FwCoefs::new_strip(
                            fw_kind,
                            ladder_position(fc),
                            TablePos::from_resonance(res),
                        )
                    } else {
                        v.fw_memo.get(fw_kind, fc, res, self.sample_rate)
                    }
                });

            let type_gain = if self.filter_on && self.filter_type_gain {
                super::filter_gain::filter_gain(self.filter_model)
            } else {
                1.0
            };
            // Strip chain: the ARM key word carries `g(vel)` (ASSUMED linear level, `key_velocity.rs`).
            let vel_level = if strip.is_some() && self.strip_key_velocity {
                key_velocity_gain(v.velocity)
            } else {
                v.velocity
            };
            let amp_vel = if self.firmware_velocity {
                let setting = (self.amp_velocity.clamp(0.0, 1.0) * 3.0).round() as u8;
                super::fw_velocity::amp_gain(setting, super::fw_velocity::key_byte(v.velocity))
            } else {
                (1.0 - self.amp_velocity.clamp(0.0, 1.0))
                    + self.amp_velocity.clamp(0.0, 1.0) * vel_level
            };
            let voice_gain = if dezip {
                v.smoothed_gain(dezip_pole)
            } else {
                v.gain
            };
            // `--synth-osc-pre-filter` (D340, default since D363 through `FirmwareOptions`): the
            // oscillator stage constant 0.25 scales the filter input, where the ORG core 2 chain has
            // it (oracle tap at the filter input:
            // noise peak 0.25 = `P[16]`), and not the filter output. Identical for a linear
            // filter; for the Ladder24 loop the saturated ring (0.12 to 0.2 at the filter output)
            // no longer shrinks by 12 dB. Envelope, velocity and voice gain stay after the filter.
            let pre_osc = self.fw_osc_pre_filter && self.filter_on;
            let (pre_gain, env_gain) = if pre_osc {
                (
                    VOICE_OSC_SCALE,
                    v.amp_env * amp_vel * voice_gain * type_gain,
                )
            } else {
                (
                    1.0,
                    v.amp_env * amp_vel * voice_gain * VOICE_OSC_SCALE * type_gain,
                )
            };
            let raw_osc_l = raw_osc_l * pre_gain;
            let raw_osc_r = raw_osc_r.map(|r| r * pre_gain);
            let filtered_l = if !self.filter_on {
                raw_osc_l
            } else if let Some(co) = &fw_co {
                v.fw_filter.process(raw_osc_l, co, fw_kind)
            } else {
                v.filter.process(
                    raw_osc_l,
                    self.filter_model,
                    voice_cutoff,
                    self.resonance,
                    self.filter_drive,
                    self.sample_rate,
                )
            };

            let (mut out_l, mut out_r) = (filtered_l * env_gain, filtered_l * env_gain);
            if let Some(osc_r) = raw_osc_r {
                let filtered_r = if !self.filter_on {
                    osc_r
                } else if let Some(co) = &fw_co {
                    v.fw_filter_right.process(osc_r, co, fw_kind)
                } else {
                    v.filter_right.process(
                        osc_r,
                        self.filter_model,
                        voice_cutoff,
                        self.resonance,
                        self.filter_drive,
                        self.sample_rate,
                    )
                };
                out_r = filtered_r * env_gain;
            }
            if v.pan != 0.0 {
                let (gl, gr) = pan_gains(v.pan);
                out_l *= gl;
                out_r *= gr;
            }
            mix_l += out_l;
            mix_r += out_r;
        }

        if self.arp_mode == ArpMode::Gate {
            let g = self.perf.gate_level;
            if self.perf.pattern_on && self.perf.cur_pan != PatternPan::Center {
                let (gl, gr) = pan_gains(self.perf.cur_pan.position());
                return [mix_l * g * gl, mix_r * g * gr];
            }
            return [mix_l * g, mix_r * g];
        }
        [mix_l, mix_r]
    }

    /// ASSUMED two-operator phase-modulation placeholder for `SynthOscMode::Fm` (no firmware
    /// stage behind it): used when the opt-in firmware voice (`fw_fm_voice`) is off, or has no
    /// captured table for the current selection.
    fn render_fm_placeholder(
        v: &mut SynthVoice,
        fm_fb_amt: f32,
        fm_sub_amt: f32,
        fm_env_amt: f32,
        fm_amt: f32,
        t: f32,
    ) -> (f32, Option<f32>) {
        let op3 = (TAU * v.op3_phase).sin();
        let fb = fm_fb_amt * 1.8 * v.mod_feedback_state;
        let mod_sig = (TAU * v.mod_phase + fb + fm_sub_amt * 3.5 * op3).sin();
        v.mod_feedback_state = 0.5 * (v.mod_feedback_state + mod_sig);
        let dyn_env = (1.0 - fm_env_amt) + fm_env_amt * v.mod_env;
        ((TAU * t + 4.0 * fm_amt * dyn_env * mod_sig).sin(), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_layer_renders_silence() {
        let mut s = SynthLayer::new(48_000.0);
        for _ in 0..64 {
            assert_eq!(s.render_frame(), [0.0, 0.0]);
        }
    }

    /// D305 review: Osc Ctrl (the FM depth knob) must still do something on the firmware voice,
    /// the same `fm_amt` the legacy placeholder reads, via the ASSUMED `x` mapping.
    #[test]
    fn firmware_fm_osc_ctrl_changes_the_audio() {
        let render = |fm_amount: f32| {
            let mut s = SynthLayer::new(48_000.0);
            s.osc_mode = SynthOscMode::Fm;
            s.fw_fm_voice = true;
            s.fw_fm_program = FmProgram::select(1, 0, 8);
            s.filter_on = false;
            s.fm_amount = fm_amount;
            s.note_on(60, 100);
            (0..200).map(|_| s.render_frame()).collect::<Vec<_>>()
        };
        assert_ne!(render(0.0), render(1.0));
    }

    /// D305 review: an edit that replaces the layer's FM program (a different wave, hence a
    /// different strip type) on an already-sounding voice must not panic and must not keep
    /// running the old stage function against the new table.
    #[test]
    fn firmware_fm_program_change_mid_note_does_not_panic() {
        let mut s = SynthLayer::new(48_000.0);
        s.osc_mode = SynthOscMode::Fm;
        s.fw_fm_voice = true;
        s.fw_fm_program = FmProgram::select(1, 0, 8); // type 49
        s.note_on(60, 100);
        for _ in 0..50 {
            s.render_frame();
        }
        s.fw_fm_program = FmProgram::select(2, 2, 12); // a different strip type
        let frames: Vec<_> = (0..200).map(|_| s.render_frame()).collect();
        assert!(frames.iter().all(|f| f[0].is_finite() && f[1].is_finite()));
    }

    /// D305 review: the program can also disappear mid-note (the selection no longer has a
    /// captured table); the voice must fall back to the placeholder, not panic.
    #[test]
    fn firmware_fm_program_removed_mid_note_falls_back_without_panicking() {
        let mut s = SynthLayer::new(48_000.0);
        s.osc_mode = SynthOscMode::Fm;
        s.fw_fm_voice = true;
        s.fw_fm_program = FmProgram::select(1, 0, 8);
        s.note_on(60, 100);
        for _ in 0..50 {
            s.render_frame();
        }
        s.fw_fm_program = None;
        let frames: Vec<_> = (0..200).map(|_| s.render_frame()).collect();
        assert!(frames.iter().all(|f| f[0].is_finite() && f[1].is_finite()));
        assert!(
            frames.iter().any(|f| f[0].abs() > 0.0),
            "placeholder still sounds"
        );
    }
}
