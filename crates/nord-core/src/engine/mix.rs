//! The per-frame stages of `Stage4Engine`: the layers, and the mix after the FX racks (rotary bus,
//! output routing, master). [`super::block`] runs them around the racks.
//!
//! Split out of `mod.rs` so the four-output mix (see `output_routing.rs`) has room. With the default
//! routing every source feeds outputs 1-2 in the order of the previous stereo mix, so the Main
//! pair is bit-identical (`output_routing::tests::default_routing_is_bit_identical_to_the_stereo_mix`
//! and the render hash tests).

use super::output_routing::LAYER_SOURCE;
use super::*;

impl Stage4Engine {
    /// Renders one frame of all four physical outputs `[1, 2, 3, 4]`. Outputs 1-2 are the Main
    /// pair that [`Self::render_frame`] returns. Allocation free. A block of one frame: longer
    /// buffers go through [`Self::process_block_multi`].
    pub fn render_frame_multi(&mut self) -> [f32; 4] {
        let mut out = [[0.0; 4]];
        self.render_chunk(&mut out);
        out[0]
    }

    /// The generate stage of one frame: clock, controllers and morph, then the seven layers.
    pub(super) fn generate_frame(&mut self) -> [[f32; 2]; 7] {
        self.master_clock.advance(self.sample_rate);
        self.pedals.triple.tick();
        self.tick_organ_trigger();
        self.sync_synth_clock();
        self.sync_vibrato_controllers();

        let ctrl = self.render_controllers();
        // Apply Morphing Matrix to Synth filter cutoffs via OS v1.66 14 Hz .. 32 kHz curve
        for i in 0..3 {
            let m = &self.synth_cutoff_morph[i];
            if m.delta_wheel.abs() > 1e-5
                || m.delta_pedal.abs() > 1e-5
                || m.delta_aftertouch.abs() > 1e-5
            {
                let norm = m.evaluate(&ctrl);
                let norm = if self.firmware_morph {
                    crate::synth_morph::sender_norm(norm)
                } else {
                    norm
                };
                let cut = crate::cbin::cutoff_norm_to_hz(norm);
                match i {
                    0 => self.synth_a.cutoff_hz = cut,
                    1 => self.synth_b.cutoff_hz = cut,
                    _ => self.synth_c.cutoff_hz = cut,
                }
            }
        }

        let osc_env = self.synth_osc_env_morph && self.firmware_morph;
        self.synth_a.osc_env_fw_pitch = osc_env;
        self.synth_b.osc_env_fw_pitch = osc_env;
        self.synth_c.osc_env_fw_pitch = osc_env;
        if self.firmware_morph {
            self.synth_morph[0].apply_with(&ctrl, &mut self.synth_a, osc_env);
            self.synth_morph[1].apply_with(&ctrl, &mut self.synth_b, osc_env);
            self.synth_morph[2].apply_with(&ctrl, &mut self.synth_c, osc_env);
        } else {
            // The firmware morph is a prerequisite of the Osc Env Amount slot: put back what it wrote.
            self.synth_morph[0].release_osc_env(&mut self.synth_a);
            self.synth_morph[1].release_osc_env(&mut self.synth_b);
            self.synth_morph[2].release_osc_env(&mut self.synth_c);
            for synth in [&mut self.synth_a, &mut self.synth_b, &mut self.synth_c] {
                synth.arp_range_morphed = None;
            }
        }

        let mut raw_layers = [
            self.organ_a.render_frame(),
            // Organ B takes A's tonewheel waveforms while their phases are bit-identical.
            self.organ_b
                .render_frame_sharing(Some(self.organ_a.wheel_cache())),
            self.piano_a.render_frame(),
            self.piano_b.render_frame(),
            self.synth_a.render_frame(),
            self.synth_b.render_frame(),
            self.synth_c.render_frame(),
        ];
        self.apply_organ_swell(&mut raw_layers);
        raw_layers
    }

    /// The mix stage of frame `f` of the block: faders, rotary bus, routing, shared reverb, volume
    /// pedal and the Main master bus, on the racks' outputs.
    pub(super) fn mix_frame(&mut self, f: usize, ctrl: &MorphControllers) -> [f32; 4] {
        let dest = self
            .output_routing
            .destinations(self.rotary_follow_source());
        let mut acc = [0.0f32; 4];
        // Share of the layers' output that skips the shared reverb (bypassed racks, GLOBAL Reverb only).
        let mut dry = [0.0f32; 4];
        let global_reverb = self.fx_sharing.reverb_global.is_some();
        let mut rot_in = 0.0f32;
        let mut rot_used = false;

        for i in 0..7 {
            let [fx_l, fx_r] = self.block.layers[i][f];
            let level = self.layer_levels[i].evaluate(ctrl);
            // organ layers follow the firmware level law `(v / 127)^2` when it is selected
            let level = match i {
                0 => self.organ_a.level_law().layer_gain(level),
                1 => self.organ_b.level_law().layer_gain(level),
                2 => crate::piano::downstream::layer_gain(level, self.piano_a.firmware_layer_law),
                3 => crate::piano::downstream::layer_gain(level, self.piano_b.firmware_layer_law),
                _ => crate::piano::downstream::layer_gain(level, self.synth_layer_law),
            };
            let gain = level * self.program_gain;
            // A rack that is bypassed (or fading, the 5 ms ramp) passes its input dry: only its wet
            // `share` takes the TO ROTARY route or feeds the shared reverb, the rest joins the mix
            // at once, so switching the power is a crossfade, not a switch.
            let share = self.block.wet_share[i][f];
            let skip = 1.0 - share;
            // TO ROTARY (Piano / Synth layers): the mono sum after the fader feeds the shared rotary.
            if i >= 2 && self.fx_chains[i].amp_cabinet == AmpCabinet::ToRotary {
                rot_in += 0.5 * (fx_l + fx_r) * gain * share;
                rot_used = true;
                if skip > 0.0 {
                    let bus = if global_reverb { &mut dry } else { &mut acc };
                    dest[LAYER_SOURCE[i]].add(bus, fx_l * gain * skip, fx_r * gain * skip);
                }
                continue;
            }
            if global_reverb && skip > 0.0 {
                // Only the wet share feeds the shared reverb; the dry share joins after it.
                dest[LAYER_SOURCE[i]].add(&mut dry, fx_l * gain * skip, fx_r * gain * skip);
                dest[LAYER_SOURCE[i]].add(&mut acc, fx_l * gain * share, fx_r * gain * share);
            } else {
                dest[LAYER_SOURCE[i]].add(&mut acc, fx_l * gain, fx_r * gain);
            }
        }
        if rot_used {
            self.rotary_bus.mirror_rotary_settings(&self.organ_a);
            let [rl, rr] = self.rotary_bus.process_external_rotary(rot_in);
            dest[super::output_routing::SRC_ROTARY].add(&mut acc, rl, rr);
        }
        if global_reverb {
            self.global_reverb.apply_morph(ctrl);
            [acc[0], acc[1]] = self.global_reverb.process_reverb_frame([acc[0], acc[1]]);
            // The bypassed share of the racks joins after the reverb: it neither feeds nor hears it.
            for (a, d) in acc.iter_mut().zip(dry) {
                *a += d;
            }
        }

        let volume = self.master_volume_gain();
        if volume != 1.0 {
            for a in &mut acc {
                *a *= volume;
            }
        }
        // The master bus (compressor, EQ) and Mono Output act on the Main pair (ASSUMED).
        let main = self.master_bus.process_frame([acc[0], acc[1]]);
        let main = if self.settings.mono_output {
            let mid = 0.5 * (main[0] + main[1]);
            [mid, mid]
        } else {
            main
        };
        let trim = self.output_routing.trim_gains();
        [
            main[0] * trim[0],
            main[1] * trim[1],
            self.master_bus.sub_clip(acc[2]) * trim[2],
            self.master_bus.sub_clip(acc[3]) * trim[3],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_engine_renders_four_silent_outputs() {
        let mut e = Stage4Engine::new(48_000.0);
        for _ in 0..16 {
            assert_eq!(e.render_frame_multi(), [0.0; 4]);
        }
    }

    #[test]
    fn sub_outputs_hard_clip_at_full_scale_like_the_main_pair() {
        let mut e = Stage4Engine::new(44_100.0);
        e.scene.scene_1_mask = 1 << LayerId::PianoA as u8;
        e.output_routing.global_out[2] = 1; // Piano A -> 3-4
        e.program_gain = 1000.0;
        e.handle_midi(MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 127,
        });
        let mut peak = 0.0f32;
        for _ in 0..4096 {
            let f = e.render_frame_multi();
            peak = peak.max(f[2].abs()).max(f[3].abs());
        }
        assert_eq!(peak, 1.0, "a hot Sub pair stops at full scale, never above");
    }

    #[test]
    fn mono_output_acts_on_the_main_pair_only() {
        let mut e = Stage4Engine::new(44_100.0);
        e.scene.scene_1_mask = 1 << LayerId::PianoA as u8;
        e.output_routing.global_out[2] = 6; // 12+34
        e.set_global_settings(GlobalSettings {
            mono_output: true,
            ..GlobalSettings::default()
        });
        e.handle_midi(MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        });
        let mut sub_differs = false;
        for _ in 0..4096 {
            let f = e.render_frame_multi();
            assert_eq!(f[0], f[1]);
            sub_differs |= f[2] != f[3];
        }
        assert!(sub_differs, "the sub pair keeps its stereo image");
    }

    #[test]
    fn synth_layer_law_squares_the_fader_only_when_selected() {
        let rms = |law: bool| {
            let mut e = Stage4Engine::new(44_100.0);
            e.scene.scene_1_mask = 1 << LayerId::SynthA as u8;
            e.synth_layer_law = law;
            e.layer_levels[LayerId::SynthA as usize] = MorphParameter::new(0.5);
            e.handle_midi(MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            });
            let mut sum = 0.0f64;
            for _ in 0..8192 {
                let f = e.render_frame_multi();
                sum += f64::from(f[0]) * f64::from(f[0]) + f64::from(f[1]) * f64::from(f[1]);
            }
            sum.sqrt()
        };
        let (linear, squared) = (rms(false), rms(true));
        assert!(linear > 0.0, "the synth sounds");
        assert!(
            (squared / linear - 0.5).abs() < 0.02,
            "{}",
            squared / linear
        );
    }

    /// The firmware has no synth layer pan (`docs/research/lle-synth-layer-gain-path.md`, finding
    /// 3): the native fader scales both channels alike, so the L / R energy ratio of a held note
    /// does not depend on the layer level.
    #[test]
    fn synth_layer_level_has_no_pan() {
        let lr = |level: f32| {
            let mut e = Stage4Engine::new(44_100.0);
            e.scene.scene_1_mask = 1 << LayerId::SynthA as u8;
            e.layer_levels[LayerId::SynthA as usize] = MorphParameter::new(level);
            e.handle_midi(MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            });
            let (mut l, mut r) = (0.0f64, 0.0f64);
            for _ in 0..8192 {
                let f = e.render_frame_multi();
                l += f64::from(f[0]) * f64::from(f[0]);
                r += f64::from(f[1]) * f64::from(f[1]);
            }
            assert!(l > 0.0 && r > 0.0);
            l / r
        };
        let (a, b) = (lr(67.0 / 127.0), lr(25.0 / 127.0));
        assert!((a / b - 1.0).abs() < 1e-3, "{a} {b}");
    }

    #[test]
    fn piano_layer_law_squares_the_fader_only_when_selected() {
        let rms = |law: bool| {
            let mut e = Stage4Engine::new(44_100.0);
            e.scene.scene_1_mask = 1 << LayerId::PianoA as u8;
            e.piano_a.firmware_layer_law = law;
            e.layer_levels[LayerId::PianoA as usize] = MorphParameter::new(0.5);
            e.handle_midi(MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            });
            let mut sum = 0.0f64;
            for _ in 0..8192 {
                let f = e.render_frame_multi();
                sum += f64::from(f[0]) * f64::from(f[0]) + f64::from(f[1]) * f64::from(f[1]);
            }
            sum.sqrt()
        };
        let (linear, squared) = (rms(false), rms(true));
        assert!(linear > 0.0, "the piano sounds");
        // level 0.5: linear 0.5, firmware law 0.25 (the engine path is linear after the fader)
        assert!(
            (squared / linear - 0.5).abs() < 0.02,
            "{}",
            squared / linear
        );
    }
}
