//! The layer jobs against the frame by frame generator they replaced.

use super::super::block::MIN_PARALLEL_FRAMES;
use super::*;
use crate::bench::Scenario;
use crate::engine::TriggerPoint;
use crate::midi::cc;

impl Stage4Engine {
    /// The reference: control work and the seven layers, one frame after the other.
    fn generate_frame(&mut self) -> [[f32; 2]; 7] {
        self.master_clock.advance(self.sample_rate);
        self.pedals.triple.tick();
        self.organ_trigger
            .tick(&mut self.organ_a, &mut self.organ_b);
        let bpm = self.master_clock.bpm;
        let mut reset = false;
        for synth in [&mut self.synth_a, &mut self.synth_b, &mut self.synth_c] {
            synth.perf.master_bpm = bpm;
            reset |= synth.take_clock_reset();
        }
        if reset {
            self.master_clock.beat_phase = 0.0;
        }
        let (wheel, pressure) = (
            self.morph_controllers.mod_wheel,
            self.morph_controllers.aftertouch,
        );
        for synth in [&mut self.synth_a, &mut self.synth_b, &mut self.synth_c] {
            super::super::vibrato_ctrl::follow_controller(synth, wheel, pressure);
        }

        let ctrl = self.render_controllers();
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
            self.synth_morph[0].release_osc_env(&mut self.synth_a);
            self.synth_morph[1].release_osc_env(&mut self.synth_b);
            self.synth_morph[2].release_osc_env(&mut self.synth_c);
            for synth in [&mut self.synth_a, &mut self.synth_b, &mut self.synth_c] {
                synth.arp_range_morphed = None;
            }
        }

        let mut raw_layers = [
            self.organ_a.render_frame(),
            self.organ_b
                .render_frame_sharing(Some(self.organ_a.wheel_cache())),
            self.piano_a.render_frame(),
            self.piano_b.render_frame(),
            self.synth_a.render_frame(),
            self.synth_b.render_frame(),
            self.synth_c.render_frame(),
        ];
        let swell = self.organ_swell_gains();
        let [organ_a, organ_b, ..] = &mut raw_layers;
        super::super::pedals::apply_organ_swell([organ_a, organ_b], swell);
        raw_layers
    }

    fn reference_chunk(&mut self, out: &mut [[f32; 4]]) {
        for f in 0..out.len() {
            let raw = self.generate_frame();
            for (column, x) in self.block.layers.iter_mut().zip(raw) {
                column[f] = x;
            }
        }
        self.fx_jobs(out.len()).for_each(crate::engine::FxJob::run);
        let ctrl = self.render_controllers();
        for (f, y) in out.iter_mut().enumerate() {
            *y = self.mix_frame(f, &ctrl);
        }
    }
}

/// Frame at which the arpeggiator of Synth B restarts.
const RESET_AT: usize = 700;

/// Worst case with a delayed organ trigger, KB Sync, morphs and vibrato on the wheel, organ swell.
fn busy(firmware_morph: bool) -> Stage4Engine {
    let mut e = Scenario::Worst.engine(48_000.0);
    e.firmware_morph = firmware_morph;
    e.organ_trigger.point = TriggerPoint::Low;
    e.pedals.swell = 0.4;
    e.synth_b.perf.arp_clock_sync = true;
    e.synth_c.vibrato_mode = crate::synth_types::VibratoMode::Wheel;
    e.synth_c.vibrato_depth_cents = 40.0;
    e.synth_cutoff_morph[0].delta_wheel = -0.3;
    e.synth_morph[1].resonance.delta_wheel = 0.5;
    e.handle_midi(MidiEvent::ControlChange {
        channel: 0,
        controller: cc::MOD_WHEEL,
        value: 90,
    });
    for note in [40, 64] {
        // Released and pressed again, so the organ note-on waits behind the trigger delay.
        e.handle_midi(MidiEvent::NoteOff {
            channel: 0,
            note,
            velocity: 0,
        });
        e.handle_midi(MidiEvent::NoteOn {
            channel: 0,
            note,
            velocity: 100,
        });
    }
    e
}

type Rendered = (Vec<[u32; 4]>, Vec<u32>);

/// Output bits and the Master Clock phase after every range; a KB Sync restart at [`RESET_AT`].
fn render(
    firmware_morph: bool,
    block: usize,
    chunk: fn(&mut Stage4Engine, &mut [[f32; 4]]),
) -> Rendered {
    render_from(busy(firmware_morph), block, chunk)
}

fn render_from(
    mut e: Stage4Engine,
    block: usize,
    chunk: fn(&mut Stage4Engine, &mut [[f32; 4]]),
) -> Rendered {
    let mut out = vec![[0.0f32; 4]; 1600];
    let mut phases = Vec::new();
    let (first, rest) = out.split_at_mut(RESET_AT);
    for c in first.chunks_mut(block) {
        chunk(&mut e, c);
        phases.push(e.master_clock.beat_phase.to_bits());
    }
    e.synth_b.perf.clock_reset_pending = true;
    for c in rest.chunks_mut(block) {
        chunk(&mut e, c);
        phases.push(e.master_clock.beat_phase.to_bits());
    }
    (out.iter().map(|f| f.map(f32::to_bits)).collect(), phases)
}

#[test]
fn layer_jobs_render_the_frame_by_frame_generator_bit_for_bit() {
    for firmware_morph in [true, false] {
        for block in [1, 2, 5, 31, 63, BLOCK_MAX] {
            let want = render(firmware_morph, block, Stage4Engine::reference_chunk);
            let got = render(firmware_morph, block, Stage4Engine::render_chunk);
            assert!(want.0.iter().any(|f| f[0] != 0), "the engine sounds");
            assert_eq!(
                got.0.iter().zip(&want.0).position(|(a, b)| a != b),
                None,
                "{firmware_morph} {block}"
            );
            assert_eq!(got.1, want.1, "clock phase, {firmware_morph} {block}");
        }
    }
}

#[test]
fn the_busy_engine_exercises_the_trigger_and_the_clock_reset() {
    let mut e = busy(true);
    assert!(e.organ_trigger.waiting() > 0, "a note-on waits");
    e.synth_b.perf.clock_reset_pending = true;
    e.master_clock.beat_phase = 0.5;
    e.run_generate_stage(1);
    assert_eq!(e.master_clock.beat_phase, 0.0);
    e.run_generate_stage(BLOCK_MAX);
    assert!(e.master_clock.beat_phase > 0.0);
}

#[test]
fn jobs_run_in_any_order() {
    let run = |reverse: bool| {
        let mut e = busy(true);
        let mut all = Vec::new();
        for _ in 0..12 {
            let mut resets = [0; 3];
            let mut jobs: Vec<_> = e.gen_jobs(BLOCK_MAX, &mut resets).into();
            if reverse {
                jobs.reverse();
            }
            jobs.into_iter().for_each(GenJob::run);
            all.extend(e.block.layers.iter().flatten().map(|f| f.map(f32::to_bits)));
        }
        all
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn a_pool_renders_the_frame_by_frame_generator_bit_for_bit() {
    let _flush = crate::flush_denormals::FlushDenormals::enable();
    let pool = std::sync::Arc::new(crate::fx_pool::FxPool::new(3, || {}).expect("threads start"));
    for block in [MIN_PARALLEL_FRAMES - 1, MIN_PARALLEL_FRAMES, BLOCK_MAX] {
        let want = render(true, block, Stage4Engine::reference_chunk);
        let mut e = busy(true);
        e.set_fx_pool(Some(pool.clone()));
        let got = render_from(e, block, Stage4Engine::render_chunk);
        assert!(got == want, "pooled output differs at {block}");
    }
}
