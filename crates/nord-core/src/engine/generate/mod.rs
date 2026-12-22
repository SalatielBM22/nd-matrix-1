//! The generate stage of a block: one job per layer over the whole range (organ A and B share one),
//! and the control work that used to run between the layers of a frame
//! (`docs/specs/fx-worker-pool.md`).
//!
//! A job borrows its layers, their signal columns and the control state only they use, so the jobs
//! may run in any order. What the layers share is constant over a range: morph controllers, tempo,
//! swell and every switch change only between render calls.

use super::block::MIN_PARALLEL_FRAMES;
use super::pedals::apply_organ_swell;
use super::*;
use crate::synth_morph::SynthMorphSet;

/// Jobs of one range.
pub(super) const GEN_JOBS: usize = 6;

// A synth job records its clock resets as one bit per frame of a `u64`.
const _: () = assert!(BLOCK_MAX <= u64::BITS as usize);

/// What the control work of the three Synth layers reads.
#[derive(Debug, Clone, Copy)]
pub(super) struct SynthControl {
    /// Controllers as the render weighs them ([`Stage4Engine::render_controllers`]).
    ctrl: MorphControllers,
    /// Raw wheel and aftertouch positions, for the vibrato depth.
    wheel: f32,
    pressure: f32,
    bpm: f32,
    firmware_morph: bool,
    osc_env: bool,
}

impl SynthControl {
    /// The control work of one frame of one layer, in the order the frame by frame render had it.
    /// `true` when the layer asked for a Master Clock reset.
    fn apply(
        &self,
        synth: &mut SynthLayer,
        morph: &mut SynthMorphSet,
        cutoff: &MorphParameter,
    ) -> bool {
        synth.perf.master_bpm = self.bpm;
        let reset = synth.take_clock_reset();
        super::vibrato_ctrl::follow_controller(synth, self.wheel, self.pressure);
        // Apply Morphing Matrix to Synth filter cutoffs via OS v1.66 14 Hz .. 32 kHz curve
        if cutoff.delta_wheel.abs() > 1e-5
            || cutoff.delta_pedal.abs() > 1e-5
            || cutoff.delta_aftertouch.abs() > 1e-5
        {
            let norm = cutoff.evaluate(&self.ctrl);
            let norm = if self.firmware_morph {
                crate::synth_morph::sender_norm(norm)
            } else {
                norm
            };
            synth.cutoff_hz = crate::cbin::cutoff_norm_to_hz(norm);
        }
        synth.osc_env_fw_pitch = self.osc_env;
        if self.firmware_morph {
            morph.apply_with(&self.ctrl, synth, self.osc_env);
        } else {
            // The firmware morph is a prerequisite of the Osc Env Amount slot: put back what it
            // wrote.
            morph.release_osc_env(synth);
            synth.arp_range_morphed = None;
        }
        reset
    }
}

/// One layer (or the organ pair) over one range.
#[derive(Debug)]
pub(super) enum GenJob<'a> {
    /// Both organ layers, frame by frame: B takes A's tonewheel waveforms of the same frame.
    Organ {
        a: &'a mut OrganLayer,
        b: &'a mut OrganLayer,
        trigger: &'a mut OrganTrigger,
        swell: [f32; 2],
        io: [&'a mut [[f32; 2]]; 2],
    },
    Piano {
        layer: &'a mut PianoLayer,
        io: &'a mut [[f32; 2]],
    },
    Synth {
        layer: &'a mut SynthLayer,
        morph: &'a mut SynthMorphSet,
        cutoff: MorphParameter,
        control: SynthControl,
        io: &'a mut [[f32; 2]],
        /// Bit `f` set: frame `f` resets the Master Clock.
        resets: &'a mut u64,
    },
}

impl GenJob<'_> {
    /// Renders the range. Allocation free, touches only what the job borrows.
    pub(super) fn run(self) {
        match self {
            Self::Organ {
                a,
                b,
                trigger,
                swell,
                io: [io_a, io_b],
            } => {
                for (x, y) in io_a.iter_mut().zip(io_b) {
                    trigger.tick(a, b);
                    *x = a.render_frame();
                    // Organ B takes A's tonewheel waveforms while their phases are bit-identical.
                    *y = b.render_frame_sharing(Some(a.wheel_cache()));
                    apply_organ_swell([x, y], swell);
                }
            }
            Self::Piano { layer, io } => {
                for x in io {
                    *x = layer.render_frame();
                }
            }
            Self::Synth {
                layer,
                morph,
                cutoff,
                control,
                io,
                resets,
            } => {
                for (f, x) in io.iter_mut().enumerate() {
                    *resets |= u64::from(control.apply(layer, morph, &cutoff)) << f;
                    *x = layer.render_frame();
                }
            }
        }
    }
}

/// Runs the job in a pool slot (the pool hands out `&mut`, [`GenJob::run`] consumes).
fn run_slot(job: &mut Option<GenJob<'_>>) {
    if let Some(job) = job.take() {
        job.run();
    }
}

impl Stage4Engine {
    /// The generate stage of `frames` frames (at most [`BLOCK_MAX`]) into the layer columns.
    pub(super) fn run_generate_stage(&mut self, frames: usize) {
        let mut resets = [0u64; 3];
        // A second handle so the jobs can borrow the engine (a count, no allocation); the engine
        // keeps its own, so a panicking job never leaves the workers to be joined here.
        let pool = self.fx_pool.clone();
        match &pool {
            Some(pool) if frames >= MIN_PARALLEL_FRAMES => {
                let mut slots = self.gen_jobs(frames, &mut resets).map(Some);
                if !pool.run(&mut slots, run_slot) {
                    // Another engine holds the workers: this range runs on one core.
                    slots.iter_mut().for_each(run_slot);
                }
            }
            _ => self
                .gen_jobs(frames, &mut resets)
                .into_iter()
                .for_each(GenJob::run),
        }
        self.advance_clocks(frames, resets.iter().fold(0, |all, r| all | r));
    }

    /// The jobs of a range, the longest first (a pool claims them in order).
    /// EMPIRICAL: with 88 keys held, a synth layer takes about 0.22 ms per 128 frames, the organ
    /// pair 0.15 ms and a piano layer 0.10 ms (temporary timers on `main` @ `6b77d355`, one
    /// thread). Only affects timing.
    pub(super) fn gen_jobs<'a>(
        &'a mut self,
        frames: usize,
        resets: &'a mut [u64; 3],
    ) -> [GenJob<'a>; GEN_JOBS] {
        debug_assert!(frames <= BLOCK_MAX);
        let swell = self.organ_swell_gains();
        let control = SynthControl {
            ctrl: self.render_controllers(),
            wheel: self.morph_controllers.mod_wheel,
            pressure: self.morph_controllers.aftertouch,
            bpm: self.master_clock.bpm,
            firmware_morph: self.firmware_morph,
            osc_env: self.synth_osc_env_morph && self.firmware_morph,
        };
        let mut columns = self.block.layers.iter_mut().map(|c| &mut c[..frames]);
        let mut column = || columns.next().expect("seven columns");
        let (organ_a, organ_b) = (column(), column());
        let (piano_a, piano_b) = (column(), column());
        let synth_io = [column(), column(), column()];
        let [morph_a, morph_b, morph_c] = &mut self.synth_morph;
        let [resets_a, resets_b, resets_c] = resets;
        let [cutoff_a, cutoff_b, cutoff_c] = self.synth_cutoff_morph;
        let [io_a, io_b, io_c] = synth_io;
        let synth = |layer, morph, cutoff, io, resets| GenJob::Synth {
            layer,
            morph,
            cutoff,
            control,
            io,
            resets,
        };
        [
            synth(&mut *self.synth_a, morph_a, cutoff_a, io_a, resets_a),
            synth(&mut *self.synth_b, morph_b, cutoff_b, io_b, resets_b),
            synth(&mut *self.synth_c, morph_c, cutoff_c, io_c, resets_c),
            GenJob::Organ {
                a: &mut self.organ_a,
                b: &mut self.organ_b,
                trigger: &mut self.organ_trigger,
                swell,
                io: [organ_a, organ_b],
            },
            GenJob::Piano {
                layer: &mut self.piano_a,
                io: piano_a,
            },
            GenJob::Piano {
                layer: &mut self.piano_b,
                io: piano_b,
            },
        ]
    }

    /// The engine wide clocks of a range, after the jobs: no layer reads them. `resets` has bit `f`
    /// set when a Synth layer reset the Master Clock at frame `f`.
    pub(super) fn advance_clocks(&mut self, frames: usize, resets: u64) {
        for f in 0..frames {
            self.master_clock.advance(self.sample_rate);
            self.pedals.triple.tick();
            if resets >> f & 1 != 0 {
                self.master_clock.beat_phase = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_clocks {
    use super::*;

    #[test]
    fn a_recorded_reset_restarts_the_beat_phase_at_its_frame() {
        let mut e = Stage4Engine::new(48_000.0);
        let mut want = Stage4Engine::new(48_000.0).master_clock;
        e.advance_clocks(10, 1 << 4);
        // Frames 5..10 advance from zero; frame 4 resets after its own advance.
        for _ in 0..5 {
            want.advance(48_000.0);
        }
        assert_eq!(e.master_clock.beat_phase, want.beat_phase);
    }
}
